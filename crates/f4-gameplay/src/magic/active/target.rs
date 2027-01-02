//! Magic hits somebody.

use f4_forms::{
    Any, FormId, Link,
    equipment::{Ammo, Weapon},
    magic::{Archetype, Casting, Delivery, SpellKind},
};
use f4_world::{ActorKey, ReferenceKey, events::Event};

use super::{
    ActiveEffect, ActiveEffects, Between, Condition, Conduct, Death, EffectKey, Marks, PerkQuestion, Rules, ValueKind,
    ValueWork, Work, World,
    dispel::Chosen,
    taper,
    values::{is_about_a_value, steers_a_feeling},
};
use crate::{
    conditions::people::magic::Hand,
    magic::{Effect, EffectFlags, Enchantable, MagicItem, Strength, Traits},
};

/// The effects of somebody, with everything that is needed to let something happen to them.
pub struct Affected<'a, W> {
    pub(super) rules: &'a Rules<'a>,
    pub(super) effects: &'a mut ActiveEffects,
    pub(super) whose: ReferenceKey,
    pub(super) world: &'a mut W,
}

/// One effect of some magic that hits somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The magic.
    pub magic: FormId,
    /// Which of its effects.
    pub place: usize,
    /// Who cast it, or who is to blame for it.
    pub caster: Option<ActorKey>,
    /// From where it was cast.
    pub hand: Option<Hand>,
    /// The weapon or the piece of clothing whose enchantment it is.
    pub object: Option<FormId>,
    /// How well it was cast.
    pub cast: Cast,
    /// Whether it came with something that flew or worked in an area.
    pub is_from_afar: bool,
}

/// How well something was cast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cast {
    /// What the strength of each effect is multiplied by.
    pub strength: f32,
    /// Whether that only goes for hostile effects.
    pub only_hostile: bool,
    /// The magnitude in place of that of the record.
    pub magnitude: Option<f32>,
    /// Whether it was cast with both hands.
    pub with_both_hands: bool,
    /// What both hands change, if the caster holds the magic. What flies already has it in its strength.
    pub both_hands_strength: Option<f32>,
    /// Whether it comes back with a loaded game or a loaded person, so that it does not look as if it just began.
    pub is_loaded: bool,
}

impl Default for Cast {
    fn default() -> Self {
        Self {
            strength: 1.0,
            only_hostile: false,
            magnitude: None,
            with_both_hands: false,
            both_hands_strength: None,
            is_loaded: false,
        }
    }
}

/// What became of an effect that hit somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It works from now on.
    Begins(EffectKey),
    /// It was there already, and its time begins anew.
    Renewed,
    /// Nothing happens.
    Refused(Refusal),
}

/// Why an effect did nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// There is no such magic, or not that many effects.
    Unknown,
    /// The target is a ghost.
    Ghost,
    /// The caster may not harm the target.
    NotAllowed,
    /// The target took its strength for themselves.
    Absorbed,
    /// The target resists it completely.
    Resisted,
    /// Nothing harms the target.
    Invulnerable,
    /// The conditions of the effect do not hold.
    Conditions,
    /// It does not work on things like the target.
    WrongTarget,
    /// The level of the target is too high. The player is told of this.
    TooStrong,
    /// The uses of a drug do not count any more for who is addicted to it.
    Addicted,
    /// The target is too far away.
    TooFar,
}

/// What became of one effect, and what the caster may be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempt {
    /// What became of it.
    pub outcome: Outcome,
    /// Whether the target is immune. Nothing for effects that cost nothing, which do not count. If the target is
    /// immune to all effects of some magic, the game says so.
    pub is_immune: Option<bool>,
}

impl Attempt {
    fn refused(refusal: Refusal) -> Self {
        Self { outcome: Outcome::Refused(refusal), is_immune: None }
    }

    /// Whether the effect did something.
    pub fn succeeded(&self) -> bool {
        !matches!(self.outcome, Outcome::Refused(_))
    }
}

/// Places where perks are asked about magic.
mod place {
    use f4_ai::perks::Place;

    pub const MAGNITUDE: Place = Place(29);
    pub const DURATION: Place = Place(30);
    pub const SECOND_WEIGHT: Place = Place(31);
    pub const INCOMING_MAGNITUDE: Place = Place(41);
    pub const INCOMING_DURATION: Place = Place(42);
    pub const DAMAGE: Place = Place(112);
    pub const INCOMING_DAMAGE: Place = Place(113);
}

/// On whom effects of an archetype work.
#[derive(Clone, Copy, PartialEq)]
enum Need {
    /// On anything.
    Nothing,
    /// On people.
    Person,
    /// On people who live.
    Living,
    /// On people who live and whose level is not above the magnitude.
    Level,
    /// [`World::accepts`] says it.
    Other,
}

impl Need {
    fn of(archetype: Archetype) -> Self {
        match archetype {
            Archetype::ValueModifier
            | Archetype::Absorb
            | Archetype::DualValueModifier
            | Archetype::Stimpak
            | Archetype::AccumulatingMagnitude
            | Archetype::PeakValueModifier
            | Archetype::Damage => Self::Living,
            Archetype::Calm | Archetype::Demoralize | Archetype::Frenzy | Archetype::Rally | Archetype::Banish => {
                Self::Level
            }
            Archetype::Invisibility
            | Archetype::Chameleon
            | Archetype::Darkness
            | Archetype::NightEye
            | Archetype::SummonCreature
            | Archetype::CureDisease
            | Archetype::CureParalysis
            | Archetype::CureAddiction
            | Archetype::CurePoison
            | Archetype::Etherealize
            | Archetype::Immunity
            | Archetype::Jetpack => Self::Person,
            Archetype::Script
            | Archetype::Cloak
            | Archetype::SpawnHazard
            | Archetype::BoundWeapon
            | Archetype::Unused1
            | Archetype::Unused2
            | Archetype::Concussion => Self::Nothing,
            Archetype::Dispel
            | Archetype::Disarm
            | Archetype::CommandSummoned
            | Archetype::Light
            | Archetype::Lock
            | Archetype::Open
            | Archetype::DetectLife
            | Archetype::Telekinesis
            | Archetype::Paralyze
            | Archetype::Reanimate
            | Archetype::SoulTrap
            | Archetype::TurnUndead
            | Archetype::Guide
            | Archetype::Stagger
            | Archetype::SlowTime
            | Archetype::EnhanceWeapon
            | Archetype::SpawnScriptedReference
            | Archetype::Disguise
            | Archetype::PermanentReanimate => Self::Other,
        }
    }
}

impl<W: World> Affected<'_, W> {
    /// An effect hits the owner of these effects. Tells everybody who wants to know, and may make them angry.
    pub fn hit(&mut self, hit: &Hit) -> Attempt {
        let rules = self.rules;
        let Some(item) = rules.item(hit.magic) else { return Attempt::refused(Refusal::Unknown) };
        let Some(effect) = item.effects.get(hit.place) else { return Attempt::refused(Refusal::Unknown) };
        let target = self.world.actor(self.whose);
        if let Some(refusal) = target.and_then(|target| self.refuses_to_be_hit(target, item, effect, hit)) {
            return Attempt::refused(refusal);
        }
        let attempt = self.receive(item, effect, hit);
        if attempt.succeeded() {
            match target {
                Some(target) => self.tell_of_hit(target, item, effect, hit),
                // Nobody else lets time go by for objects.
                None => self.update(1.0),
            }
        }
        attempt
    }

    /// Why somebody is not even touched by an effect.
    fn refuses_to_be_hit(
        &self,
        target: ActorKey,
        item: &MagicItem<'_>,
        effect: &Effect<'_>,
        hit: &Hit,
    ) -> Option<Refusal> {
        let is_worn = item.kind() == Some(SpellKind::Enchantment) && item.casting() == Some(Casting::AsLongAsWorn);
        let passes_ghosts = !is_worn
            && if self.world.player() == Some(target) {
                !item.is_permanent()
            } else {
                item.kind() != Some(SpellKind::Ability)
            };
        if passes_ghosts && self.world.is_ghost(target) {
            return Some(Refusal::Ghost);
        }
        let caster = hit.caster.filter(|&caster| caster != target)?;
        let is_hostile = effect.flags().contains(EffectFlags::HOSTILE);
        (is_hostile && !self.world.can_attack(caster, target.into())).then_some(Refusal::NotAllowed)
    }

    /// Tells others that somebody was hit, who may fight back then.
    ///
    /// Nobody is told if both have the same record, such as two raiders of one kind.
    fn tell_of_hit(&mut self, target: ActorKey, item: &MagicItem<'_>, effect: &Effect<'_>, hit: &Hit) {
        let Some(caster) = hit.caster.filter(|&caster| self.world.base(caster) != self.world.base(target)) else {
            return;
        };
        if item.is_permanent() || Conduct::of(&effect.base.data).contains(Conduct::NO_HIT) {
            return;
        }
        let forms = self.rules.forms;
        let weapon = hit.object.filter(|&object| forms.get(Link::<Weapon>::new(object)).is_some());
        self.world.tell(Event::Hit(f4_world::events::Hit {
            target: Some(self.world.id(target.into())),
            cause: Some(self.world.id(caster.into())),
            source: Some(Link::<Any>::new(weapon.unwrap_or(hit.magic))),
            projectile: effect.base.data.projectile,
            material: None,
            strike: None,
        }));
        // The hit of the weapon itself makes them angry, and not its enchantment as well.
        let comes_with_weapon = item.kind() == Some(SpellKind::Enchantment) && item.fits(Enchantable::Weapon);
        let is_ammo = hit.object.is_some_and(|object| forms.get(Link::<Ammo>::new(object)).is_some());
        let is_hostile = item.effects.iter().any(|effect| effect.flags().contains(EffectFlags::HOSTILE));
        if is_hostile && (!comes_with_weapon || is_ammo && hit.is_from_afar) && item.kind() != Some(SpellKind::Potion) {
            self.world.attacked(target, caster, hit);
        }
    }

    /// An effect touches somebody: they may absorb it, or else it begins. The caster learns from it.
    fn receive(&mut self, item: &MagicItem<'_>, effect: &Effect<'_>, hit: &Hit) -> Attempt {
        let can_be_absorbed = effect.base.data.delivery != Some(Delivery::Caster)
            && !item.ignores_resistance()
            && !item.cannot_be_absorbed();
        if can_be_absorbed && self.absorbs(effect) {
            return Attempt::refused(Refusal::Absorbed);
        }
        let target = self.world.id(self.whose);
        let caster = hit.caster.map(|caster| self.world.id(caster.into()));
        let base = Some(Link::new(effect.base.id));
        self.world.tell(Event::EffectReceived { target, caster, effect: base });
        let attempt = self.add(item, effect, hit);
        if attempt.succeeded()
            && item.casting() == Some(Casting::OnceStarted)
            && let Some(caster) = hit.caster
            && let Some(lesson) = item.skill_use(&self.rules.tuning.costs, Some(effect))
            && !lesson.in_its_own_way
        {
            self.world.learn(caster, lesson.skill, lesson.amount, Some(hit.magic));
        }
        attempt
    }

    /// Lets magic begin that is always with somebody, such as an ability, a disease or the enchantment of `object`.
    /// Gives whether it works on them now and did not before.
    ///
    /// They cast it on themselves. Nothing happens if it works on them already.
    pub fn give(&mut self, magic: FormId, object: Option<FormId>, is_loaded: bool) -> bool {
        let rules = self.rules;
        let (Some(item), false) = (rules.item(magic), self.effects.has_magic(magic, rules)) else { return false };
        let caster = self.world.actor(self.whose);
        let mut works = false;
        for place in 0..item.effects.len() {
            let cast = Cast { is_loaded, ..Cast::default() };
            let hand = Some(Hand::Instant);
            works |= self.hit(&Hit { magic, place, caster, hand, object, cast, is_from_afar: false }).succeeded();
        }
        works
    }

    /// Whether the target takes the strength of magic for themselves. It gives them action points.
    fn absorbs(&mut self, effect: &Effect<'_>) -> bool {
        use f4_ai::values::{Known, Layer};
        /// The chance for it, in percent.
        const CHANCE: FormId = FormId(0x310);

        let Some(target) = self.world.actor(self.whose) else { return false };
        let roll = i32::from(self.world.percent());
        let chance = self.world.value(target, Link::new(CHANCE));
        if roll >= crate::magic::truncated(chance) {
            return false;
        }
        let gain = effect.cost(&self.rules.tuning.costs, None);
        self.world.change_value(target, Layer::Damage, Known::ActionPoints.link(), gain, None);
        true
    }

    /// Lets an effect begin, or begin anew.
    fn add(&mut self, item: &MagicItem<'_>, effect: &Effect<'_>, hit: &Hit) -> Attempt {
        let part = self.resisted(item, effect, hit);
        let between = Between { target: self.whose, caster: hit.caster, with_both_hands: hit.cast.with_both_hands };
        let holds = effect.base.data.conditions.0.is_empty() || self.world.holds(&effect.base.data.conditions, between);
        let is_immune = self.is_immune(effect, hit.caster, part, holds);
        let outcome = match self.find_refusal(item, effect, hit, part, holds) {
            Some(refusal) => Outcome::Refused(refusal),
            None => self.begin(item, effect, hit, part),
        };
        Attempt { outcome, is_immune }
    }

    /// Whether the target is immune to an effect. Effects that cost nothing do not count.
    fn is_immune(&self, effect: &Effect<'_>, caster: Option<ActorKey>, part: f32, holds: bool) -> Option<bool> {
        let skills = caster.and_then(|caster| self.world.skills(caster));
        let counts = effect.cost(&self.rules.tuning.costs, skills) > 0.0;
        let is_player = self.world.actor(self.whose).is_some_and(|target| self.world.player() == Some(target));
        counts.then(|| !holds && !is_player || part <= 0.0 && effect.resistance.is_some())
    }

    fn find_refusal(
        &mut self,
        item: &MagicItem<'_>,
        effect: &Effect<'_>,
        hit: &Hit,
        part: f32,
        holds: bool,
    ) -> Option<Refusal> {
        if part.is_nan() || part <= 0.0 {
            return Some(Refusal::Resisted);
        }
        if effect.flags().contains(EffectFlags::HOSTILE) && self.world.is_invulnerable(self.whose) {
            return Some(Refusal::Invulnerable);
        }
        if !holds {
            return Some(Refusal::Conditions);
        }
        let refusal = effect.base.data.archetype.and_then(|archetype| self.does_not_suit(archetype, item, effect, hit));
        if refusal.is_some() {
            return refusal;
        }
        let is_addicted =
            effect.is_usage_monitor() && item.kind() == Some(SpellKind::Potion) && self.is_addicted_to(hit.magic);
        is_addicted.then_some(Refusal::Addicted)
    }

    /// Why an archetype does not work on the target.
    fn does_not_suit(
        &mut self,
        archetype: Archetype,
        item: &MagicItem<'_>,
        effect: &Effect<'_>,
        hit: &Hit,
    ) -> Option<Refusal> {
        let target = self.world.actor(self.whose);
        let lives = target.is_some_and(|target| !self.world.is_dead(target, Death::Real));
        let suits = match Need::of(archetype) {
            Need::Nothing => true,
            Need::Person => target.is_some(),
            Need::Living | Need::Level => lives,
            Need::Other => self.world.accepts(archetype, self.whose, hit),
        };
        if !suits {
            return Some(Refusal::WrongTarget);
        }
        let is_too_strong = Need::of(archetype) == Need::Level
            && target.is_some_and(|target| {
                let level = self.world.level(target);
                f32::from(level) > self.highest_level(item, effect, hit)
            });
        is_too_strong.then_some(Refusal::TooStrong)
    }

    /// The highest level of people on whom an effect works, for those that change how people feel.
    pub fn highest_level(&mut self, item: &MagicItem<'_>, effect: &Effect<'_>, hit: &Hit) -> f32 {
        let magnitude = hit.cast.magnitude.unwrap_or_else(|| effect.magnitude());
        let question = PerkQuestion {
            place: place::MAGNITUDE,
            magic: Some(hit.magic),
            other: self.world.actor(self.whose).map(ReferenceKey::from),
            damage: None,
        };
        let level = match hit.caster {
            Some(caster) => self.world.ask_perks(caster, question, magnitude),
            None => magnitude,
        };
        let both_hands = EffectFlags::DUAL_CASTING_CHANGES_MAGNITUDE;
        if hit.cast.with_both_hands && hit.caster.is_some() && effect.flags().contains(both_hands) {
            self.both_hands_factor(item, hit.caster) * level
        } else {
            level
        }
    }

    /// How much stronger magic is that somebody casts with both hands.
    fn both_hands_factor(&self, item: &MagicItem<'_>, caster: Option<ActorKey>) -> f32 {
        let skills = caster.and_then(|caster| self.world.skills(caster));
        self.rules.tuning.dual_casting.effect_factor(item.cost(&self.rules.tuning.costs, skills))
    }

    /// The part of an effect that resistances let through, for one that hits now.
    fn resisted(&mut self, item: &MagicItem<'_>, effect: &Effect<'_>, hit: &Hit) -> f32 {
        if item.strength_varies() { self.part_that_hits(item, effect, hit.object) } else { 1.0 }
    }

    fn part_that_hits(&mut self, item: &MagicItem<'_>, effect: &Effect<'_>, object: Option<FormId>) -> f32 {
        let Some(target) = self.world.actor(self.whose) else { return 1.0 };
        let data = &effect.base.data;
        let is_worn = item.kind() == Some(SpellKind::Enchantment)
            && data.casting == Some(Casting::AsLongAsWorn)
            && data.delivery == Some(Delivery::Caster)
            && object.is_some_and(|object| self.world.wears(target, object));
        if is_worn {
            return 1.0;
        }
        let world = &mut *self.world;
        let points = [item.resistance, effect.resistance]
            .map(|value| value.map(|value| (value.id, world.value(target, Link::new(value.id)))));
        item.part_let_through(effect, &self.rules.tuning.resistances, |value: Link<_>| {
            points.iter().flatten().find(|(id, _)| *id == value.id).map_or(0.0, |(_, points)| *points)
        })
    }

    /// The same for an effect that works already.
    pub(super) fn part_let_through(&mut self, key: EffectKey) -> f32 {
        let rules = self.rules;
        let Some(active) = self.effects.get(key) else { return 1.0 };
        let object = active.object;
        rules.parts(active).map_or(1.0, |(item, effect)| self.part_that_hits(item, effect, object))
    }

    fn begin(&mut self, item: &MagicItem<'_>, effect: &Effect<'_>, hit: &Hit, part: f32) -> Outcome {
        if effect.is_usage_monitor()
            && let Some(key) = self.effects.find(|active| active.magic == hit.magic && active.place == hit.place)
        {
            self.count_use(key);
            return Outcome::Renewed;
        }
        let is_worn = self.is_worn(item, effect, hit);
        let is_held = item.casting() == Some(Casting::WhileHeld) || item.extends_duration();
        if !is_worn && is_held {
            if self.renew(item, effect, hit, part) {
                return Outcome::Renewed;
            }
        } else if effect.nature().is_some_and(|nature| !nature.traits.contains(Traits::STACKS)) {
            self.dispel(
                &Chosen { caster: hit.caster, object: hit.object, place: Some(hit.place), ..Chosen::magic(hit.magic) },
                None,
            );
        }
        if !self.world.can_have_effects(self.whose) {
            return Outcome::Refused(Refusal::TooFar);
        }
        let key = self.make(effect, hit, is_worn);
        self.adjust(key, hit.cast.strength, hit.cast.only_hostile);
        if let Some(both_hands) = hit.cast.both_hands_strength {
            self.adjust(key, both_hands, false);
        }
        self.adjust(key, part, false);
        self.ask_perks_about(key, hit.caster, Some(self.whose));
        if Conduct::of(&effect.base.data).contains(Conduct::DISPELS_BY_KEYWORD) {
            self.dispel_by_keywords(hit.magic, effect);
        }
        self.insert(key);
        Outcome::Begins(key)
    }

    /// Whether an effect comes from something that is worn, or from the body of a person whose record has it.
    fn is_worn(&self, item: &MagicItem<'_>, effect: &Effect<'_>, hit: &Hit) -> bool {
        let data = &effect.base.data;
        let Some(object) = hit.object else { return false };
        item.kind() == Some(SpellKind::Enchantment)
            && data.casting == Some(Casting::AsLongAsWorn)
            && data.delivery == Some(Delivery::Caster)
            && (self.rules.is_person(object)
                || self.world.actor(self.whose).is_some_and(|target| self.world.wears(target, object)))
    }

    /// A drug was used once more.
    ///
    /// The original wants to add how strong that use is to the uses so far, but what it adds is always 0. So only the
    /// time begins anew, and the number of uses stays at that of the first.
    fn count_use(&mut self, key: EffectKey) {
        let rules = self.rules;
        if let Some(active) = self.effects.get_mut(key)
            && let Some((_, effect)) = rules.parts(active)
        {
            active.magnitude = active.strength(effect);
            active.elapsed = 0.0;
        }
    }

    /// Lets the same effects of the same caster begin anew. Gives whether there were any.
    fn renew(&mut self, item: &MagicItem<'_>, effect: &Effect<'_>, hit: &Hit, part: f32) -> bool {
        let rules = self.rules;
        let mut found = false;
        for key in self.effects.keys() {
            let Some(active) = self.effects.get(key) else { continue };
            let Some((_, other)) = rules.parts(active) else { continue };
            let differs = active.marks.contains(Marks::DISPELLED)
                || active.magic != hit.magic
                || keeps_sources_apart(other) && (active.hand != hit.hand || active.object != hit.object)
                || hit.caster.is_some() && active.caster != hit.caster
                || !effect.is_same_as(other);
            if differs {
                continue;
            }
            self.begin_anew(key, item);
            found = true;
            if Conduct::of(&other.base.data).contains(Conduct::RENEWS_STRENGTH) {
                self.work_out_again(key, part, Some(hit));
            }
        }
        found
    }

    /// The time of an effect begins again. It gets stronger if its caster uses both hands now and did not before, and
    /// weaker the other way round.
    fn begin_anew(&mut self, key: EffectKey, item: &MagicItem<'_>) {
        let rules = self.rules;
        let Some(active) = self.effects.get_mut(key) else { return };
        active.elapsed = 0.0;
        let recovers = rules.parts(active).is_none_or(|(_, effect)| effect.flags().contains(EffectFlags::RECOVERS));
        let Some(caster) = active.caster.filter(|_| !recovers) else { return };
        let with_both_hands = self.world.casts_with_both_hands(caster);
        let had_both_hands = active.marks.contains(Marks::BOTH_HANDS);
        active.marks.set(Marks::BOTH_HANDS, with_both_hands);
        if had_both_hands != with_both_hands {
            let factor = self.both_hands_factor(item, Some(caster));
            self.adjust(key, if had_both_hands { 1.0 / factor } else { factor }, false);
        }
    }

    /// Works out how strong an effect is, as if it hit now. Its duration keeps what changed it before.
    pub(super) fn work_out_again(&mut self, key: EffectKey, part: f32, hit: Option<&Hit>) {
        let rules = self.rules;
        let Some(active) = self.effects.get_mut(key) else { return };
        let Some((_, effect)) = rules.parts(active) else { return };
        active.magnitude = effect.magnitude();
        if let Some(hit) = hit {
            active.take_cast(&hit.cast);
            self.adjust(key, hit.cast.strength, hit.cast.only_hostile);
            if let Some(both_hands) = hit.cast.both_hands_strength {
                self.adjust(key, both_hands, false);
            }
        }
        self.adjust(key, part, false);
        let Some(active) = self.effects.get(key) else { return };
        let (caster, target) = (hit.and_then(|hit| hit.caster).or(active.caster), active.target);
        self.ask_perks_about(key, caster, Some(target));
        self.join(key);
    }

    /// Makes an effect, which is not in the list yet.
    fn make(&mut self, effect: &Effect<'_>, hit: &Hit, is_worn: bool) -> EffectKey {
        let works_on_caster = effect.nature().is_some_and(|nature| nature.traits.contains(Traits::WORKS_ON_CASTER));
        let target = hit.caster.filter(|_| works_on_caster).map_or(self.whose, ReferenceKey::from);
        let mut active = ActiveEffect {
            target,
            caster: hit.caster,
            object: hit.object,
            hand: hit.hand,
            ..ActiveEffect::new(hit.magic, hit.place, effect, self.rules)
        };
        active.marks.set(Marks::WORN, is_worn);
        active.take_cast(&hit.cast);
        self.effects.effects.insert(active)
    }

    /// Changes how strong an effect is, as [`Strength::scaled`] says.
    fn adjust(&mut self, key: EffectKey, factor: f32, only_hostile: bool) {
        let rules = self.rules;
        let Some(active) = self.effects.get_mut(key) else { return };
        let Some((item, effect)) = rules.parts(active) else { return };
        if only_hostile && !effect.flags().contains(EffectFlags::HOSTILE) {
            return;
        }
        let strength = Strength { magnitude: active.magnitude, duration: active.duration };
        let strength = strength.scaled(item, effect, factor, active.marks.contains(Marks::BOTH_HANDS));
        (active.magnitude, active.duration) = (strength.magnitude, strength.duration);
    }

    /// Lets perks of the caster and of the target change an effect, and then the difficulty if it works on the player.
    fn ask_perks_about(&mut self, key: EffectKey, caster: Option<ActorKey>, target: Option<ReferenceKey>) {
        let rules = self.rules;
        let Some(active) = self.effects.get(key) else { return };
        let Some((_, effect)) = rules.parts(active) else { return };
        let target = target.and_then(|target| self.world.actor(target));
        let magic = Some(active.magic);
        let mut strength = Strength { magnitude: active.magnitude, duration: active.duration };
        let mut kind = if let Work::Values(work) = &active.work { Some(work.kind) } else { None };
        let of_caster = |place| PerkQuestion { place, magic, other: target.map(ReferenceKey::from), damage: None };
        let of_target = |place| PerkQuestion { place, magic, other: None, damage: None };
        if let Some(caster) = caster {
            strength.duration = self.world.ask_perks(caster, of_caster(place::DURATION), strength.duration);
            strength.magnitude = self.world.ask_perks(caster, of_caster(place::MAGNITUDE), strength.magnitude);
        }
        if let Some(target) = target {
            strength.duration = self.world.ask_perks(target, of_target(place::INCOMING_DURATION), strength.duration);
            strength.magnitude = self.world.ask_perks(target, of_target(place::INCOMING_MAGNITUDE), strength.magnitude);
            if self.world.player() == Some(target) {
                let tuning = &rules.tuning;
                strength = strength.for_player(effect, &tuning.difficulty_factors, tuning.difficulty);
            }
        }
        match &mut kind {
            Some(ValueKind::Dual { weight, .. } | ValueKind::Stimpak { weight, .. }) => {
                if let Some(caster) = caster {
                    *weight = self.world.ask_perks(caster, of_caster(place::SECOND_WEIGHT), *weight);
                }
            }
            Some(ValueKind::Damage(Some(damage))) => {
                let damage = *damage;
                let question = |place, other: Option<ActorKey>| PerkQuestion {
                    place,
                    magic,
                    other: other.map(ReferenceKey::from),
                    damage: Some(damage),
                };
                if let Some(caster) = caster {
                    let question = question(place::DAMAGE, target);
                    strength.magnitude = self.world.ask_perks(caster, question, strength.magnitude);
                }
                if let Some(target) = target {
                    let question = question(place::INCOMING_DAMAGE, caster);
                    strength.magnitude = self.world.ask_perks(target, question, strength.magnitude);
                }
                let spell = rules.forms.get(damage).and_then(|damage| damage.data.spell);
                if let (Some(caster), Some(spell), Some(target)) = (caster, spell, target) {
                    self.world.cast(caster, spell, target.into());
                }
            }
            _ => {}
        }
        let Some(active) = self.effects.get_mut(key) else { return };
        (active.magnitude, active.duration) = (strength.magnitude, strength.duration);
        if let (Work::Values(work), Some(kind)) = (&mut active.work, kind) {
            work.kind = kind;
        }
    }
}

impl ActiveEffect {
    /// The same by the number of its magic. Nothing, if there is no such effect.
    pub(super) fn from_record(magic: FormId, place: usize, rules: &Rules<'_>) -> Option<Self> {
        let effect = rules.item(magic)?.effects.get(place)?;
        Some(Self::new(magic, place, effect, rules))
    }

    /// An effect as its record has it, which has not hit anybody.
    fn new(magic: FormId, place: usize, effect: &Effect<'_>, rules: &Rules<'_>) -> Self {
        let taper = taper(effect);
        let work = ValueWork::of(effect, rules).map_or(Work::Other, Work::Values);
        let mut marks = Marks::empty();
        marks.set(Marks::HAS_CONDITIONS, !effect.applied.conditions.0.is_empty());
        let fades = !effect.flags().contains(EffectFlags::RECOVERS) && taper.duration != 0.0;
        marks.set(Marks::DOES_NOT_FADE, !fades);
        // Without a magnitude, a value changes by 1.
        let counts_as_one = effect.flags().contains(EffectFlags::NO_MAGNITUDE)
            && effect.base.data.archetype.is_some_and(is_about_a_value);
        Self {
            magic,
            place,
            caster: None,
            target: ReferenceKey::default(),
            object: None,
            displaced_by: None,
            elapsed: 0.0,
            duration: effect.duration() as f32 + taper.duration,
            magnitude: if counts_as_one { 1.0 } else { effect.magnitude() },
            marks,
            condition: Condition::Holds,
            number: 0,
            hand: None,
            work,
        }
    }

    /// Takes over how it was cast, except for what makes it stronger.
    fn take_cast(&mut self, cast: &Cast) {
        self.marks.set(Marks::BOTH_HANDS, cast.with_both_hands);
        if let Some(magnitude) = cast.magnitude {
            self.magnitude = magnitude;
        }
        if cast.is_loaded {
            self.marks |= Marks::LOADED;
        }
    }
}

/// Whether the same magic from two hands or two objects stays two effects.
fn keeps_sources_apart(effect: &Effect<'_>) -> bool {
    effect.base.data.archetype.is_some_and(|archetype| is_about_a_value(archetype) && !steers_a_feeling(archetype))
}
