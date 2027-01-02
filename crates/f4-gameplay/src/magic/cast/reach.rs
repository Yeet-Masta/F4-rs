//! Whom magic hits that leaves the hand, or that flew and lands.

use std::ptr;

use f4_forms::{
    FormId, Link,
    magic::{Archetype, Casting, Delivery, SpellKind},
    projectile::Projectile,
};
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;

use super::{AtWork, Blast, Choice, Progress, Scene, Shot, Sign, choice};
use crate::magic::{
    Associated, Effect, MagicItem, Traits,
    active::{Attempt, Cast, Hit},
};

/// How magic leaves the hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Release {
    /// What the strength of effects is multiplied by.
    pub strength: f32,
    /// Whether that only goes for hostile effects.
    pub only_hostile: bool,
    /// The weapon or the piece of clothing whose enchantment it is.
    pub object: Option<FormId>,
    /// Whether it comes back with a loaded game.
    pub is_loaded: bool,
}

impl Default for Release {
    fn default() -> Self {
        Self { strength: 1.0, only_hostile: false, object: None, is_loaded: false }
    }
}

/// Something that flew and hits now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    /// What flew. It counts for held magic, which comes out again and again.
    pub projectile: Option<Link<Projectile>>,
    /// The magic that it carries.
    pub magic: FormId,
    /// Who shot it. Otherwise it is who owns the channel.
    pub shooter: Option<ActorKey>,
    /// Where it lands.
    pub place: Vec3,
    /// What it strikes, if it strikes anything that one can name.
    pub struck: Option<ReferenceKey>,
    /// How strong it is.
    pub strength: f32,
    /// How far it reaches in game units, if that does not follow from its effects.
    pub radius: Option<f32>,
    /// Whether the effects work on everybody whom that reaches, and not only as far as the area of each says.
    pub hits_all: bool,
    /// Whether it was cast with both hands.
    pub with_both_hands: bool,
}

/// Where magic is cast, and at whom.
struct Goal {
    target: Option<ReferenceKey>,
    place: Vec3,
    /// Whether somebody appears there. What the magic does beside that, it does to the caster.
    summons: bool,
}

/// What is the same for all hits of one cast.
#[derive(Clone, Copy)]
struct Strike<'a> {
    magic: FormId,
    item: &'a MagicItem<'a>,
    caster: Option<ActorKey>,
    release: Release,
    place: Vec3,
    /// Where the player wants whom it summons. Others call somebody to where there is room near them.
    room: Option<Vec3>,
}

/// Counts to how many effects somebody is immune.
#[derive(Default)]
struct Immunity {
    counted: u32,
    immune: u32,
}

impl Immunity {
    fn count(&mut self, attempt: &Attempt) {
        if let Some(is_immune) = attempt.is_immune {
            self.counted += 1;
            self.immune += u32::from(is_immune);
        }
    }

    fn is_complete(&self) -> bool {
        self.immune != 0 && self.immune == self.counted
    }
}

impl<'a, S: Scene> AtWork<'a, S> {
    /// Lets magic leave the hand: it flies away, or hits at once. Gives how many effects did something, or nothing if
    /// it cannot be cast there.
    ///
    /// Nothing is checked and paid here.
    pub(super) fn hit_targets(&mut self, release: Release) -> Option<u32> {
        let rules = self.rules;
        let magic = self.channel.magic?;
        let item = rules.item(magic)?;
        self.channel.progress = Progress::Hitting;
        let is_held = item.casting() == Some(Casting::WhileHeld);
        if item.delivery() == Some(Delivery::Aimed) && !is_held {
            self.launch(item);
            self.finish();
            return Some(0);
        }
        let choice = Choice::of(item, rules);
        let goal = self.find_goal(item, magic, &choice)?;
        let near = self.explode(item, magic, &choice, goal.place);
        // For an object, only who is hit in an area knows whom to blame.
        let is_player = self.channel.who.person().is_some_and(|person| self.scene.player() == Some(person));
        let room = (goal.summons && is_player).then_some(goal.place);
        let strike = Strike { magic, item, caster: self.channel.who.caster(), release, place: goal.place, room };
        let hits = if goal.target.is_some() || !near.is_empty() { self.hit_all(&strike, &goal, &near) } else { 0 };
        let with_both_hands = self.channel.with_both_hands;
        let (who, target) = (self.channel.who, self.channel.target);
        let all_placed = choice.placed.iter().all(|&place| {
            let area = item.effects[place].area();
            self.scene.launch(&Shot { who, magic, place, target, from: Some(goal.place), area, with_both_hands })
        });
        if !is_held {
            self.finish();
        }
        all_placed.then_some(hits)
    }

    /// Lets something fly for aimed magic. Gives how long until held magic comes out again.
    pub(super) fn launch(&mut self, item: &MagicItem<'_>) -> f32 {
        /// Until another try if nothing flies.
        const IF_NOTHING_FLIES: f32 = 0.25;

        let rules = self.rules;
        let Some(magic) = self.channel.magic else { return IF_NOTHING_FLIES };
        let costs = &rules.tuning.costs;
        let main =
            item.main_effect(costs).and_then(|main| item.effects.iter().position(|effect| ptr::eq(effect, main)));
        let (Some(aimed), Some(place)) = (item.costliest(costs, Some(Delivery::Aimed), false), main) else {
            return IF_NOTHING_FLIES;
        };
        let projectile = item.effects[place].base.data.projectile.and_then(|projectile| rules.forms.get(projectile));
        let Some(projectile) = projectile else { return IF_NOTHING_FLIES };
        let shot = Shot {
            who: self.channel.who,
            magic,
            place,
            target: self.channel.target,
            from: None,
            area: aimed.area(),
            with_both_hands: self.channel.with_both_hands,
        };
        if self.scene.launch(&shot) { projectile.data.relaunch_time } else { IF_NOTHING_FLIES }
    }

    /// Finds out at whom and where magic is cast. Nothing if there is no such place.
    fn find_goal(&mut self, item: &MagicItem<'_>, magic: FormId, choice: &Choice) -> Option<Goal> {
        let who = self.channel.who;
        let caster = who.caster();
        let chosen = self.channel.target;
        let mut goal = Goal { target: None, place: self.scene.origin(who), summons: false };
        match item.delivery() {
            Some(Delivery::Caster) => {
                let chosen_person = chosen.filter(|&chosen| self.scene.actor(chosen).is_some());
                goal.target = chosen_person.or(caster.map(ReferenceKey::from));
                let middle = if caster.is_some() { Some(who.reference()) } else { chosen };
                if let Some(place) = middle.and_then(|middle| self.middle_of_explosion(item, choice, middle)) {
                    goal.place = place;
                }
            }
            Some(Delivery::Touched) => {
                let touched = match chosen {
                    Some(chosen) => self.scene.actor(chosen),
                    None => self.scene.in_reach(who),
                };
                goal.target = touched.map(ReferenceKey::from);
            }
            Some(Delivery::TargetActor) => {
                if let Some(chosen) = chosen {
                    (goal.target, goal.place) = (Some(chosen), self.scene.position(chosen));
                } else if let Some(aim) = who.person().and_then(|person| self.scene.aim(person, magic)) {
                    goal.target = aim.target.map(ReferenceKey::from);
                    goal.place = goal.target.map_or(aim.place, |target| self.scene.position(target));
                }
            }
            Some(Delivery::TargetLocation) => {
                if let Some(player) = caster.filter(|&caster| self.scene.player() == Some(caster)) {
                    goal.place = self.scene.aim(player, magic)?.place;
                }
                if let Some(caster) = caster {
                    goal.place = self.find_room(item, choice, caster, goal.place)?;
                }
                if item.summons_somebody() {
                    (goal.summons, goal.target) = (true, Some(who.reference()));
                }
            }
            // Held magic that flies has hit nobody yet.
            Some(Delivery::Aimed) | None => {}
        }
        Some(goal)
    }

    /// Where something explodes that somebody casts on themselves: as high as the explosion says.
    fn middle_of_explosion(&self, item: &MagicItem<'_>, choice: &Choice, middle: ReferenceKey) -> Option<Vec3> {
        let effect = &item.effects[choice.widest?];
        let explosion = self.rules.forms.get(effect.base.data.explosion?)?;
        let person = self.scene.actor(middle);
        let height = person.map_or(0.0, |person| self.scene.height(person) * explosion.data.vertical_offset);
        Some(self.scene.position(middle) + Vec3::Z * height)
    }

    /// Looks for room on the ground if the magic needs it. Only somebody very large cannot do without.
    fn find_room(&mut self, item: &MagicItem<'_>, choice: &Choice, caster: ActorKey, place: Vec3) -> Option<Vec3> {
        const NEEDS_ROOM: u32 = 1 << 3;
        if !choice.main.is_some_and(|main| item.effects[main].base.data.flags & NEEDS_ROOM != 0) {
            return Some(place);
        }
        let limits = &self.rules.tuning.limits;
        let radius = if choice.summons_giant { limits.room_for_giant } else { limits.room };
        let found = self.scene.find_room(caster, place, radius);
        found.or((!choice.summons_giant).then_some(place))
    }

    /// Lets the widest effect explode. Gives everybody whom that reaches, and what comes out of it.
    fn explode(&mut self, item: &MagicItem<'_>, magic: FormId, choice: &Choice, middle: Vec3) -> Vec<ReferenceKey> {
        let Some(place) = choice.widest else { return Vec::new() };
        let effect = &item.effects[place];
        let data = &effect.base.data;
        // What flies explodes itself, and who is near a cloak is found anew all the time.
        if data.delivery == Some(Delivery::Aimed) || data.archetype == Some(Archetype::Cloak) {
            return Vec::new();
        }
        let mut near = if choice::explosion_hits(effect, self.rules.forms) {
            Vec::new()
        } else {
            self.people_near(item, middle, effect.area() as f32 * self.rules.tuning.limits.units_per_foot)
        };
        near.extend(self.scene.explode(&Blast {
            who: self.channel.who,
            magic,
            place,
            middle,
            target: self.channel.target,
            with_both_hands: self.channel.with_both_hands,
        }));
        near
    }

    fn people_near(&mut self, item: &MagicItem<'_>, middle: Vec3, radius: f32) -> Vec<ReferenceKey> {
        let caster = self.channel.who.person();
        let near = self.scene.people_near(middle, radius, caster, !item.ignores_walls());
        near.into_iter().map(ReferenceKey::from).collect()
    }

    /// Lets all effects hit. Gives how many did something, where each effect with an area counts anew.
    fn hit_all(&mut self, strike: &Strike<'_>, goal: &Goal, near: &[ReferenceKey]) -> u32 {
        let caster = strike.caster;
        let around = Strike { caster: self.channel.who.person(), ..*strike };
        let mut hits = 0;
        let mut immunity = Immunity::default();
        for (place, effect) in choice::effects_that_count(strike.item).iter().enumerate() {
            if effect.area() > 0 && effect.base.data.archetype != Some(Archetype::Cloak) {
                hits = self.hit_near(&around, place, near, (None, false));
            } else if let Some(target) = goal.target {
                let is_caster = caster == self.scene.actor(target);
                let summons = effect.nature().is_some_and(|nature| nature.associated == Some(Associated::Person));
                if (!goal.summons || is_caster == summons)
                    && let Some(attempt) = self.hit(strike, place, target, false)
                {
                    immunity.count(&attempt);
                    hits += u32::from(attempt.succeeded());
                }
            }
            if strike.item.kind() == Some(SpellKind::Wortcraft) {
                break;
            }
        }
        if caster.is_some() && goal.target.is_some() && immunity.is_complete() {
            self.sign_of(strike.magic, Sign::DoesNothing);
        }
        if let Some(caster) = caster.filter(|_| strike.item.kind() == Some(SpellKind::Potion)) {
            self.scene.risk_addiction(caster, strike.magic);
        }
        hits
    }

    /// Lets one effect hit everybody in its area, apart from the caster and `spared`. Gives on how many it did
    /// something.
    fn hit_near(
        &mut self,
        strike: &Strike<'_>,
        place: usize,
        near: &[ReferenceKey],
        (spared, ignores_distance): (Option<ReferenceKey>, bool),
    ) -> u32 {
        let effect = &strike.item.effects[place];
        let radius = effect.area() as f32 * self.rules.tuning.limits.units_per_foot;
        let mut hits = 0;
        for &target in near {
            let person = self.scene.actor(target);
            let is_reached = |scene: &S| {
                ignores_distance || scene.position(target).distance_squared(strike.place) <= radius * radius
            };
            if Some(target) == spared
                || person.is_some_and(|person| {
                    strike.caster == Some(person) || !self.scene.has_model(target) || self.scene.is_ghost(person)
                })
                || !is_reached(self.scene)
            {
                continue;
            }
            let Some(attempt) = self.hit(strike, place, target, true) else { continue };
            hits += u32::from(attempt.succeeded());
            if effect.area() > 0
                && let Some(person) = person
                && self.scene.will_die_of(target, strike.magic, strike.caster)
            {
                self.push(effect, person, target);
            }
        }
        hits
    }

    fn push(&mut self, effect: &Effect<'_>, person: ActorKey, target: ReferenceKey) {
        let explosion = effect.base.data.explosion.and_then(|explosion| self.rules.forms.get(explosion));
        let force = explosion.map_or(0.0, |explosion| explosion.data.force);
        let force = force.min(self.rules.tuning.limits.highest_force);
        if force > 0.0 {
            let from = self.scene.position(target);
            self.scene.push(person, from, force);
        }
    }

    fn hit(&mut self, strike: &Strike<'_>, place: usize, target: ReferenceKey, is_from_afar: bool) -> Option<Attempt> {
        let with_both_hands = self.channel.with_both_hands;
        let cast = Cast {
            strength: strike.release.strength,
            only_hostile: strike.release.only_hostile,
            magnitude: self.channel.magnitude,
            with_both_hands,
            both_hands_strength: self.both_hands_strength(strike),
            is_loaded: strike.release.is_loaded,
            cloak: None,
        };
        let hit = Hit {
            magic: strike.magic,
            place,
            caster: strike.caster,
            hand: Some(self.channel.who.hand()),
            object: strike.release.object,
            cast,
            is_from_afar,
            room: strike.room,
        };
        self.scene.hit(target, &hit)
    }

    /// What both hands add to what somebody holds. For what flies, the projectile already has it in its strength.
    fn both_hands_strength(&self, strike: &Strike<'_>) -> Option<f32> {
        let super::Who::Person(person, _) = self.channel.who else { return None };
        let held = self.channel.magic.and_then(|magic| self.rules.item(magic))?;
        let counts = self.channel.with_both_hands && held.delivery() != Some(Delivery::Aimed);
        counts.then(|| {
            let cost = self.cost_of(strike.item, Some(person), false);
            self.rules.tuning.dual_casting.effect_factor(cost)
        })
    }

    /// Lets magic hit that flew: whom it struck, and then everybody near.
    pub fn land(&mut self, landing: &Landing) {
        let rules = self.rules;
        let Some(item) = rules.item(landing.magic) else { return };
        self.channel.use_both_hands(landing.with_both_hands);
        let choice = Choice::of(item, rules);
        let caster = landing.shooter.or(self.channel.who.person());
        let widest = choice.widest.map(|widest| &item.effects[widest]);
        let radius = landing
            .radius
            .unwrap_or_else(|| widest.map_or(0.0, |widest| widest.area() as f32 * rules.tuning.limits.units_per_foot));
        let finds_itself =
            landing.radius.is_none() && widest.is_some_and(|widest| choice::explosion_hits(widest, rules.forms));
        let near =
            if finds_itself || radius == 0.0 { Vec::new() } else { self.people_near(item, landing.place, radius) };
        let release = Release { strength: landing.strength, ..Release::default() };
        let strike = Strike { magic: landing.magic, item, caster, release, place: landing.place, room: None };
        // The original blames the owner of the channel for the rest, who is the same unless scripts shot it.
        let around = Strike { caster: self.channel.who.person(), ..strike };
        let owner = self.channel.who.reference();
        let mut immunity = Immunity::default();
        for (place, effect) in item.effects.iter().enumerate() {
            if let Some(struck) = landing.struck.filter(|&struck| struck != owner)
                && let Some(attempt) = self.hit(&strike, place, struck, true)
            {
                immunity.count(&attempt);
            }
            if !choice::explosion_hits(effect, rules.forms) {
                self.hit_near(&around, place, &near, (landing.struck, landing.hits_all));
            }
        }
        if caster.is_some() && immunity.is_complete() {
            self.sign_of(landing.magic, Sign::DoesNothing);
        }
        if landing.struck.is_none() && near.is_empty() {
            self.teach_without_target(item, &choice, caster, landing);
        }
    }

    /// Some magic teaches its caster something although it hit nobody, as a light does.
    fn teach_without_target(
        &mut self,
        item: &MagicItem<'_>,
        choice: &Choice,
        caster: Option<ActorKey>,
        landing: &Landing,
    ) {
        let rules = self.rules;
        let (Some(caster), Some(main)) = (caster, choice.main) else { return };
        let effect = &item.effects[main];
        let teaches = effect.nature().is_some_and(|nature| nature.traits.contains(Traits::TEACHES_WITHOUT_TARGET));
        let lesson = item.skill_use(&rules.tuning.costs, Some(effect)).filter(|_| teaches);
        let Some(lesson) = lesson.filter(|lesson| !lesson.in_its_own_way) else { return };
        let projectile = landing.projectile.and_then(|projectile| rules.forms.get(projectile));
        let share = match (item.casting(), projectile) {
            (Some(Casting::WhileHeld), Some(projectile)) => projectile.data.relaunch_time,
            _ => 1.0,
        };
        self.scene.learn(caster, lesson.skill, lesson.amount * share, Some(landing.magic));
    }
}
