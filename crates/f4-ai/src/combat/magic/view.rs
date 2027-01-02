//! When it is time to take something with magic into the hands.

use std::f32::consts::{FRAC_PI_2, PI};

use f4_core::random::Random;
use f4_forms::{
    Link,
    actor_value::ActorValue,
    combat::EquipSlot,
    magic::{Archetype, Delivery},
};
use f4_world::{
    ActorKey,
    time::{Clock, Timer},
};
use glam::Vec3;

use super::{KnownEffect, KnownMagic, Mage, Progress, Rules, Source, With};
use crate::{
    combat::{
        board::{Board, Key, keys},
        controller::Fighter,
        weapons::{
            Category, Item, Kind, Object, Price, Purse, Use,
            magic::{Caster, Magic, Vessel},
        },
    },
    life::LifeState,
    values::Known,
};

/// What the choice of weapons knows, as far as magic looks at it. [`Weapons::arms`](crate::combat::weapons::Weapons)
/// fills it in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Arms {
    /// The least distance that the target will have soon.
    pub nearest: f32,
    /// How far the weapon reaches that reaches farthest.
    pub farthest: f32,
    /// The kind of the best thing to hurt others with.
    pub best: Option<Kind>,
    /// The score of the best one that can be used at the moment.
    pub best_score: f32,
}

/// Something with magic in it, and where somebody holds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Charm {
    /// The spell, the staff or the potion.
    pub object: Object,
    /// The slot that it takes.
    pub slot: Option<Link<EquipSlot>>,
    /// What it is good for.
    pub category: Category,
    /// Its magic.
    pub magic: Magic,
    /// Which of its effects counts, by its place.
    pub effect: u32,
}

impl Charm {
    /// The magic of an item. Nothing if it has none, or none that works.
    pub fn of(item: &Item) -> Option<Self> {
        let Use::Magic(magic) = item.usage else { return None };
        let (object, effect) = item.object.zip(magic.effect)?;
        Some(Self { object, slot: item.place.slot, category: item.category, magic, effect })
    }

    /// The effect that counts.
    pub(super) fn effect_of<'a>(&self, magic: &KnownMagic<'a>) -> Option<KnownEffect<'a>> {
        magic.effects.get(self.effect as usize).copied()
    }
}

/// Somebody who fights and uses magic, as they are at this moment.
#[derive(Debug)]
pub struct View<'a, M> {
    /// The fighter.
    pub fighter: &'a Fighter,
    /// What they know of their weapons.
    pub arms: Arms,
    /// What they ask.
    pub mage: &'a M,
    /// The settings.
    pub rules: &'a Rules,
    /// What time it is.
    pub clock: Clock,
}

/// The same for whoever changes something.
#[derive(Debug)]
pub struct Moment<'a, M> {
    /// The fighter.
    pub fighter: &'a mut Fighter,
    /// What they know of their weapons.
    pub arms: Arms,
    /// What they ask and do.
    pub mage: &'a mut M,
    /// The settings.
    pub rules: &'a Rules,
    /// The dice.
    pub random: &'a mut Random,
    /// What time it is.
    pub clock: Clock,
}

impl<M> Moment<'_, M> {
    /// Only to look.
    pub fn view(&self) -> View<'_, M> {
        View { fighter: self.fighter, arms: self.arms, mage: self.mage, rules: self.rules, clock: self.clock }
    }
}

impl<M> Clone for View<'_, M> {
    fn clone(&self) -> Self {
        *self
    }
}

// A derive would ask the same of `M`.
impl<M> Copy for View<'_, M> {}

/// Lets somebody wait until they may use a kind of magic again.
pub(super) fn pause(board: &mut Board, key: Key<Timer>, seconds: f32, clock: Clock) {
    board.set(key, Timer::start(seconds, clock));
}

impl<'a, M: Mage> View<'a, M> {
    /// Whether it is time to use something with magic. What the fighter has in their hands already does not count.
    pub fn calls_for(&self, item: &Item) -> bool {
        let Some(charm) = Charm::of(item) else { return false };
        let Some(magic) = self.mage.magic(charm.object) else { return false };
        // What heals or hides can help somebody to get away.
        let is_for_flight =
            matches!(charm.magic.caster, Caster::Ward | Caster::Restore | Caster::Invisibility | Caster::Chameleon);
        if self.fighter.is_fleeing() && !is_for_flight {
            return false;
        }
        if restriction(charm.magic.caster).is_some_and(|key| !self.may_again(key)) {
            return false;
        }
        match charm.magic.caster {
            Caster::Offensive | Caster::Stagger => true,
            Caster::Ward => self.wants_ward(&charm, &magic),
            Caster::Restore => self.can_pay(&charm) && self.wants_restoring(&charm, &magic),
            Caster::Summon => self.can_cast_on_oneself(&charm, &magic) && self.is_time_for(&charm),
            Caster::Disarm => self.target_for(&magic).is_some_and(|target| {
                self.mage.can_be_disarmed(target)
                    && self.can_pay(&charm)
                    && self.suits(&charm, Some(target))
                    && self.mage.range(target, self.fighter.actor, With::Items) + self.rules.distances.disarm
                        > self.arms.nearest
            }),
            Caster::Cloak => self.can_add_to_oneself(&charm, &magic) && self.cloak_reaches(&charm, &magic),
            Caster::Light => self.mage.is_searching() && self.can_add_to_oneself(&charm, &magic) && self.mage.is_dark(),
            Caster::Invisibility => self.can_add_to_oneself(&charm, &magic) && self.wants_to_hide(),
            Caster::Chameleon => self.can_add_to_oneself(&charm, &magic),
            Caster::BoundItem => self.can_cast_on_oneself(&charm, &magic) && self.is_better_armed_with(&charm, &magic),
            Caster::Armor => self.can_add_to_oneself(&charm, &magic) && self.wants_armor(&charm),
            Caster::TargetEffect | Caster::Script => self.can_cast(&charm, &magic),
            Caster::Reanimate => {
                self.mage.life(self.fighter.actor) != LifeState::Reanimated
                    && self.can_add_to_oneself(&charm, &magic)
                    && self.find_dead(&charm, &magic).is_some()
            }
            Caster::Paralyze => self.can_cast(&charm, &magic) && self.is_worth_paralyzing(&magic),
        }
    }

    /// Whether the time is over in which the fighter does not use some kind of magic again.
    pub(super) fn may_again(&self, key: Key<Timer>) -> bool {
        self.fighter.board.value(key).is_over(self.clock)
    }

    /// Whom magic is for: the fighter or their target.
    pub(super) fn target_for(&self, magic: &KnownMagic<'_>) -> Option<ActorKey> {
        if magic.is_for_oneself() { Some(self.fighter.actor) } else { self.fighter.target() }
    }

    /// What something takes from the fighter who uses it. Nothing if it is free.
    pub fn price(&self, charm: &Charm) -> Option<Price> {
        let amount = charm.magic.cost;
        if amount <= 0.0 {
            return None;
        }
        let from = self.mage.purse(charm.object, self.mage.source_of(charm.slot))?;
        Some(Price { from, amount })
    }

    /// Whether the fighter can pay for something.
    pub(super) fn can_pay(&self, charm: &Charm) -> bool {
        self.price(charm).is_none_or(|price| self.mage.value(self.fighter.actor, value_of(price.from)) > price.amount)
    }

    /// Whether magic works on somebody already. What is held does not count: it can go on.
    pub(super) fn is_at_work(&self, magic: &KnownMagic<'_>, person: Option<ActorKey>) -> bool {
        !magic.is_held() && person.is_some_and(|person| self.mage.is_under(person, magic.form))
    }

    /// Whether magic could work on somebody.
    pub(super) fn suits(&self, charm: &Charm, target: Option<ActorKey>) -> bool {
        self.mage.suits(charm.object, charm.effect, target)
    }

    /// Whether the fighter can have magic on themselves that they do not have yet. Nobody asks whether it suits them.
    fn can_add_to_oneself(&self, charm: &Charm, magic: &KnownMagic<'_>) -> bool {
        self.can_pay(charm) && !self.is_at_work(magic, Some(self.fighter.actor))
    }

    /// The same for magic that has to suit them.
    pub(super) fn can_cast_on_oneself(&self, charm: &Charm, magic: &KnownMagic<'_>) -> bool {
        self.can_add_to_oneself(charm, magic) && self.suits(charm, Some(self.fighter.actor))
    }

    /// Whether the fighter can cast something on whom it is for.
    pub(super) fn can_cast(&self, charm: &Charm, magic: &KnownMagic<'_>) -> bool {
        let target = self.target_for(magic);
        self.can_pay(charm) && !self.is_at_work(magic, target) && self.suits(charm, target)
    }

    /// Whether the fight has come so far that somebody uses magic of this duration.
    pub(super) fn is_time_for(&self, charm: &Charm) -> bool {
        if charm.magic.duration > self.rules.spans.long { self.is_target_detected() } else { self.is_engaged() }
    }

    pub(super) fn is_target_detected(&self) -> bool {
        self.fighter.state.target.report.is_detected
    }

    /// Whether the fighter really fights their target.
    pub(super) fn is_engaged(&self) -> bool {
        let target = self.fighter.target().map_or(Vec3::ZERO, |target| self.mage.place(target));
        let is_in_cover = self.mage.is_in_cover();
        self.fighter.state.target.is_engaged(is_in_cover, target, &self.rules.engagement, self.clock)
    }

    fn wants_ward(&self, charm: &Charm, magic: &KnownMagic<'_>) -> bool {
        /// How wide the target sees.
        const VIEW: f32 = PI / 180.0 * 120.0;

        let (mage, me) = (self.mage, self.fighter.actor);
        let is_fit = mage.part(me, Known::ActionPoints.link()) > self.rules.ward.least_to_begin
            && !self.is_at_work(magic, Some(me))
            && self.suits(charm, Some(me));
        let Some(target) = self.fighter.target().filter(|_| is_fit) else { return false };
        if !mage.is_in_range(target, me, self.rules.ward.margin) {
            return false;
        }
        match charm.magic.duration {
            duration if duration > self.rules.spans.long => self.is_target_detected(),
            duration if duration > self.rules.spans.short => self.is_engaged(),
            _ => mage.faces(target, mage.place(me), VIEW),
        }
    }

    fn wants_restoring(&self, charm: &Charm, magic: &KnownMagic<'_>) -> bool {
        let Some(effect) = charm.effect_of(magic) else { return false };
        self.target_for(magic).is_some_and(|target| {
            !self.is_at_work(magic, Some(target))
                && self.suits(charm, Some(target))
                && self.needs_restoring(Some(target), &effect, effect.value, 0.0)
        })
    }

    /// Whether somebody needs to be healed by an effect. `surplus` is how much more than usual they get.
    pub(super) fn needs_restoring(
        &self,
        target: Option<ActorKey>,
        effect: &KnownEffect<'_>,
        value: Option<Link<ActorValue>>,
        surplus: f32,
    ) -> bool {
        let Some(target) = target else { return false };
        if self.is_bleeding_out(target, value)
            || effect.base.archetype == Some(Archetype::Stimpak) && self.mage.is_crippled(target)
        {
            return true;
        }
        value.is_some_and(|value| surplus + self.part_to_restore(value) > self.mage.part(target, value))
    }

    /// Whether somebody is down, and `value` is the health that they need.
    pub(super) fn is_bleeding_out(&self, person: ActorKey, value: Option<Link<ActorValue>>) -> bool {
        value == Some(Known::Health.link()) && self.mage.life(person) == LifeState::BleedingOut
    }

    /// Below which part of an actor value the fighter does something about it. That is only so for health.
    pub(super) fn part_to_restore(&self, value: Link<ActorValue>) -> f32 {
        if value == Known::Health.link() { self.rules.healing.health_part(&self.mage.temper()) } else { 0.0 }
    }

    /// Whether a cloak would reach the target, or is there before the target attacks.
    pub(super) fn cloak_reaches(&self, charm: &Charm, magic: &KnownMagic<'_>) -> bool {
        let reach = self.cloak_reach(charm, magic) + self.rules.distances.cloak;
        reach > self.arms.nearest
            || charm.magic.duration >= self.rules.spans.tactical
                && self
                    .fighter
                    .target()
                    .is_some_and(|target| reach > self.mage.wanted_range(target, self.fighter.actor))
    }

    /// How far a cloak reaches.
    pub(super) fn cloak_reach(&self, charm: &Charm, magic: &KnownMagic<'_>) -> f32 {
        charm.effect_of(magic).map_or(0.0, |effect| effect.magnitude) * self.rules.casting.foot
    }

    /// Whether the fighter flees, or has to walk far to strike and can get there.
    fn wants_to_hide(&self) -> bool {
        self.fighter.is_fleeing()
            || self.arms.nearest > self.rules.distances.invisibility
                && self.arms.best == Some(Kind::Melee)
                && self.mage.can_reach_target(0.0)
    }

    /// Whether the weapon that magic makes is better than what the fighter has, and they can use it where they are.
    fn is_better_armed_with(&self, charm: &Charm, magic: &KnownMagic<'_>) -> bool {
        let Some(weapon) = charm.effect_of(magic).and_then(|effect| effect.base.associated) else { return false };
        if self.mage.score(weapon) - self.rules.casting.bound_bonus <= self.arms.best_score {
            return false;
        }
        let range = self.mage.weapon_range(weapon);
        range + self.rules.distances.bound_item > self.arms.nearest && self.mage.can_reach_target(range)
    }

    /// Whether the target has weapons against which armor helps, and is near enough or the armor lasts for long.
    fn wants_armor(&self, charm: &Charm) -> bool {
        let Some(target) = self.fighter.target() else { return false };
        let range = self.mage.range(target, self.fighter.actor, With::Weapons);
        range > 0.0
            && (charm.magic.duration >= self.rules.spans.tactical
                || range + self.rules.distances.armor > self.arms.nearest)
    }

    /// Whether one of both sides could attack if the target was a little nearer.
    fn is_worth_paralyzing(&self, magic: &KnownMagic<'_>) -> bool {
        let range_of = |target| self.mage.range(target, self.fighter.actor, With::Anything);
        let theirs = self.target_for(magic).map_or(0.0, range_of);
        let range = if theirs > self.arms.farthest { theirs } else { self.arms.farthest };
        range + self.rules.distances.paralyze > self.arms.nearest
    }

    /// Whether magic would find somebody whom it can make stagger.
    pub(super) fn can_stagger(&self, charm: &Charm, magic: &KnownMagic<'_>) -> bool {
        let Some(effect) = charm.effect_of(magic) else { return false };
        let me = self.fighter.actor;
        if effect.base.delivery == Some(Delivery::Caster) && effect.area > 0 {
            let radius = effect.area as f32 * self.rules.casting.foot;
            return self
                .people_around(self.mage.place(me), radius, charm)
                .any(|person| self.is_good_to_stagger(person));
        }
        self.target_for(magic).is_some_and(|target| self.is_good_to_stagger(target))
    }

    /// Whether somebody does something that staggering would end, or is near.
    fn is_good_to_stagger(&self, person: ActorKey) -> bool {
        let (mage, me) = (self.mage, self.fighter.actor);
        if mage.is_attacking(person) || mage.is_blocking(person) || mage.is_casting(person) {
            return true;
        }
        let reach = mage.extents(me, person) + self.rules.distances.stagger;
        mage.distance_squared(me, person) < reach * reach
    }

    /// Everybody else near a place for whom some magic is good, the player first.
    fn people_around(&self, place: Vec3, radius: f32, charm: &Charm) -> impl Iterator<Item = ActorKey> {
        let people = self.mage.player().into_iter().chain(self.mage.neighbors());
        people.filter(move |&person| {
            person != self.fighter.actor
                && self.mage.distance_squared_to(person, place) < radius * radius
                && self.suits(charm, Some(person))
        })
    }

    /// Whom magic that wakes the dead is for: the one with the highest level, or the fighter themselves if it works on
    /// everybody near them.
    pub(super) fn find_dead(&self, charm: &Charm, magic: &KnownMagic<'_>) -> Option<ActorKey> {
        let effect = charm.effect_of(magic)?;
        match effect.base.delivery? {
            Delivery::TargetActor => self.strongest_dead(charm),
            Delivery::Caster if effect.area > 0 => {
                let me = self.fighter.actor;
                let height = self.mage.explosion_height(effect.base).map_or(0.0, |part| part * self.mage.height(me));
                let place = self.mage.place(me) + Vec3::Z * height;
                let radius = effect.area as f32 * self.rules.casting.foot;
                let stops_at_walls = charm.magic.vessel == Vessel::Spell && !magic.ignores_walls;
                let mut around = self.people_around(place, radius, charm);
                let finds_one = around.any(|person| !stops_at_walls || self.mage.blast_reaches(place, person));
                finds_one.then_some(me)
            }
            Delivery::Caster | Delivery::Touched | Delivery::Aimed | Delivery::TargetLocation => None,
        }
    }

    fn strongest_dead(&self, charm: &Charm) -> Option<ActorKey> {
        let most = self.rules.distances.reanimate;
        let (mut strongest, mut highest_level) = (None, 0);
        for person in self.mage.neighbors() {
            if !self.mage.can_be_woken(person) {
                continue;
            }
            let level = self.mage.level(person);
            if level > highest_level
                && self.mage.distance_squared(self.fighter.actor, person) < most * most
                && self.suits(charm, Some(person))
            {
                (strongest, highest_level) = (Some(person), level);
            }
        }
        strongest
    }

    /// Whether somebody attacks the fighter right now. For a ward that is not there yet, only those count who have just
    /// begun.
    pub(super) fn is_under_attack(&self, has_ward: bool) -> bool {
        /// How wide the fighter sees.
        const VIEW: f32 = FRAC_PI_2;

        let (mage, me, ward) = (self.mage, self.fighter.actor, &self.rules.ward);
        let place = mage.place(me);
        mage.opponents().into_iter().any(|person| {
            if mage.target_of(person) != Some(me) && !mage.is_player(person) {
                return false;
            }
            let distance_squared = mage.distance_squared_to(person, place);
            if distance_squared > ward.most_for_shots * ward.most_for_shots || !mage.faces(me, mage.place(person), VIEW)
            {
                return false;
            }
            let is_in_reach = || {
                let reach = mage.range(person, me, With::MeleeWeapons);
                distance_squared < reach * reach
            };
            let strikes = mage.is_striking(person)
                && (has_ward || mage.begins_to_strike(person))
                && mage.strikes_at(person, me)
                && is_in_reach();
            let shoots = || {
                mage.is_shooting(person)
                    && (has_ward || self.begins_to_shoot(person))
                    && mage.aims_at(person, me, ward.gun_arc.to_radians())
            };
            let casts = || {
                mage.is_casting(person)
                    && mage.aims_at(person, me, self.rules.casting.arc.to_radians())
                    && self.casts_from(person, distance_squared, has_ward)
            };
            strikes || shoots() || casts()
        })
    }

    /// Whether somebody raises a gun or draws a bow.
    fn begins_to_shoot(&self, person: ActorKey) -> bool {
        /// From drawing until the shot is ready, and the same for guns that fire in bursts.
        fn is_beginning(stage: u32) -> bool {
            matches!(stage, 8..=11 | 15 | 16)
        }
        self.mage.attack_stages(person).into_iter().any(is_beginning)
    }

    /// Whether somebody casts anything hostile that flies so far.
    fn casts_from(&self, person: ActorKey, distance_squared: f32, has_ward: bool) -> bool {
        Source::ALL.into_iter().any(|source| {
            let (magic, progress) = self.mage.casts(person, source);
            let is_near = match progress {
                Progress::Ready | Progress::Starting => true,
                Progress::Charging => has_ward,
                Progress::Idle | Progress::Requested | Progress::Releasing | Progress::Hitting | Progress::Failed => {
                    false
                }
            };
            let flying = magic.filter(|magic| is_near && magic.is_hostile() && magic.delivery == Some(Delivery::Aimed));
            flying.and_then(|magic| magic.projectile).is_some_and(|projectile| {
                let range = self.mage.flight_range(projectile);
                range * range > distance_squared
            })
        })
    }

    /// Whether something flies towards the fighter.
    pub(super) fn is_shot_at(&self) -> bool {
        self.fighter.state.dangers.near.iter().any(|&danger| self.mage.flies(danger))
    }
}

/// How long the fighter does not use magic of a kind again, if that is so.
pub(super) fn restriction(caster: Caster) -> Option<Key<Timer>> {
    match caster {
        Caster::Restore => Some(keys::MAGIC_RESTORE),
        Caster::Summon => Some(keys::MAGIC_SUMMON),
        Caster::Stagger => Some(keys::MAGIC_STAGGER),
        Caster::Disarm => Some(keys::MAGIC_DISARM),
        Caster::Reanimate => Some(keys::MAGIC_REANIMATE),
        Caster::Paralyze => Some(keys::MAGIC_PARALYZE),
        Caster::Script => Some(keys::MAGIC_SCRIPT),
        Caster::Armor
        | Caster::BoundItem
        | Caster::Chameleon
        | Caster::Cloak
        | Caster::Invisibility
        | Caster::Light
        | Caster::Offensive
        | Caster::TargetEffect
        | Caster::Ward => None,
    }
}

/// The actor value from which something is paid.
pub(super) fn value_of(purse: Purse) -> Link<ActorValue> {
    let (Purse::Value(value) | Purse::Charge(value)) = purse;
    value
}
