//! Effects that change actor values.
//!
//! What recovers is changed when the effect starts and given back when it ends. The rest is taken or given bit by bit,
//! or at once if the effect takes no time.

use f4_ai::values::{Known, Layer};
use f4_forms::{
    Form, FormId, Link,
    actor_value::{ActorValue, ActorValueKind},
    combat::DamageType,
    magic::{Archetype, Casting, SpellKind},
};
use f4_world::{ActorKey, events::Event};

use super::{ActiveEffect, Affected, Death, EffectKey, Hurt, Marks, Rules, Work, World};
use crate::magic::{
    Effect, EffectFlags, MagicItem,
    effects::{Growth, Jetpack},
};

/// The value that protects from radiation in food and water.
const EATEN_RADIATION: FormId = FormId(0x2e9);

/// What an effect has to remember that changes values.
#[derive(Clone, Debug, PartialEq)]
pub struct ValueWork {
    /// The value that it changes.
    pub value: Option<Link<ActorValue>>,
    /// By how much the value really changed the last time. Not in saves.
    pub last_change: f32,
    /// How it does that.
    pub kind: ValueKind,
}

/// What is special about an effect that changes values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ValueKind {
    /// Nothing.
    Plain,
    /// Of those with the same label, only the strongest works.
    Strongest {
        /// The one that works after it.
        next: Option<EffectKey>,
    },
    /// It changes a second value.
    Dual {
        /// The other value.
        second: Option<Link<ActorValue>>,
        /// How much that changes, as a part of the first.
        weight: f32,
    },
    /// What the target loses, the caster gets.
    Absorbs,
    /// It does damage of a kind, which has a spell of its own.
    Damage(Option<Link<DamageType>>),
    /// It heals, and the limbs as well.
    Stimpak {
        /// How much limbs get, as a part of the health.
        weight: f32,
        /// Whether it only brought a companion back to their feet, and heals no more.
        helped_up: bool,
    },
    /// It grows while it lasts.
    Grows(Growth),
    /// It is used up for flying.
    Jetpack(Jetpack),
    /// It enchants the weapons in somebody's hands, and makes them faster.
    Enchants {
        /// The speed of the other weapon, if somebody holds two.
        second: Option<Link<ActorValue>>,
        /// This is in saves and nothing else: the second weapon always gets as fast as the first.
        weight: f32,
    },
}

/// Whether effects of an archetype change a value in the way of this module, even if they do something else as well.
pub(super) fn is_about_a_value(archetype: Archetype) -> bool {
    steers_a_feeling(archetype)
        || matches!(
            archetype,
            Archetype::ValueModifier
                | Archetype::PeakValueModifier
                | Archetype::DualValueModifier
                | Archetype::AccumulatingMagnitude
                | Archetype::Absorb
                | Archetype::Damage
                | Archetype::Immunity
                | Archetype::Stimpak
                | Archetype::Darkness
                | Archetype::EnhanceWeapon
                | Archetype::Invisibility
                | Archetype::Chameleon
                | Archetype::Jetpack
                | Archetype::NightEye
                | Archetype::Paralyze
        )
}

/// Whether effects of an archetype set how brave or aggressive somebody is to a certain value.
pub(in crate::magic) fn steers_a_feeling(archetype: Archetype) -> bool {
    matches!(
        archetype,
        Archetype::Calm
            | Archetype::Demoralize
            | Archetype::Frenzy
            | Archetype::Rally
            | Archetype::Banish
            | Archetype::TurnUndead
    )
}

impl ValueWork {
    /// What an effect of this kind begins with. None, if it is of a kind that is not done here.
    pub(super) fn of(effect: &Effect<'_>, rules: &Rules<'_>) -> Option<Self> {
        let data = &effect.base.data;
        let value = effect.value.map(|value| Link::new(value.id));
        let damage = || data.associated.map(|form| Link::<DamageType>::new(form.id));
        let (value, kind) = match data.archetype? {
            Archetype::ValueModifier => (value, ValueKind::Plain),
            Archetype::PeakValueModifier => (value, ValueKind::Strongest { next: None }),
            Archetype::DualValueModifier | Archetype::Stimpak => {
                let second = effect.second_value.map(|value| Link::new(value.id));
                let weight = if second.is_some() { data.second_value_weight } else { 0.0 };
                if data.archetype == Some(Archetype::Stimpak) {
                    (Some(Known::Health.link()), ValueKind::Stimpak { weight, helped_up: false })
                } else {
                    (value, ValueKind::Dual { second, weight })
                }
            }
            Archetype::Absorb => (value, ValueKind::Absorbs),
            Archetype::Damage => (Some(Known::Health.link()), ValueKind::Damage(damage())),
            Archetype::Immunity => {
                let damage = damage().and_then(|damage| rules.forms.get(damage));
                (damage.map_or(value, |damage| damage.data.resistance), ValueKind::Plain)
            }
            Archetype::AccumulatingMagnitude => {
                (value, ValueKind::Grows(Growth { most: effect.magnitude(), ..Growth::default() }))
            }
            Archetype::Jetpack => (value, ValueKind::Jetpack(Jetpack::default())),
            Archetype::EnhanceWeapon => {
                let second = effect.second_value.map(|value| Link::new(value.id));
                let weight = if second.is_some() { data.second_value_weight } else { 0.0 };
                (value, ValueKind::Enchants { second, weight })
            }
            archetype if is_about_a_value(archetype) => (value, ValueKind::Plain),
            _ => return None,
        };
        Some(Self { value, last_change: 0.0, kind })
    }

    /// Whether only the strongest of its row works.
    pub(super) fn is_in_row(&self) -> bool {
        matches!(self.kind, ValueKind::Strongest { .. })
    }

    /// The effect behind it, if only the strongest works.
    pub(super) fn next_in_row(&self) -> Option<EffectKey> {
        if let ValueKind::Strongest { next } = self.kind { next } else { None }
    }
}

/// Whether it works all the time though it has no duration, and not just once.
fn needs_no_duration(item: &MagicItem<'_>, active: &ActiveEffect) -> bool {
    active.marks.contains(Marks::WORN)
        || item.casting() == Some(Casting::WhileHeld)
        || matches!(item.kind(), Some(SpellKind::Disease | SpellKind::Ability))
}

/// An effect on values, with what it needs to work.
struct Step<'a> {
    key: EffectKey,
    item: &'a MagicItem<'a>,
    effect: &'a Effect<'a>,
    work: ValueWork,
    /// Nothing happens to objects.
    target: Option<ActorKey>,
    caster: Option<ActorKey>,
}

impl Step<'_> {
    /// Whether the value is given back at the end.
    fn recovers(&self) -> bool {
        self.effect.flags().contains(EffectFlags::RECOVERS)
    }

    /// Whether it grows bit by bit although it gives everything back at the end.
    fn grows_first(&self) -> bool {
        const GROWS_FIRST: u32 = 1 << 30;
        matches!(self.work.kind, ValueKind::Grows(_)) && self.effect.base.data.flags & GROWS_FIRST != 0
    }

    /// Whether it changes values as time goes by, and not only once.
    fn goes_on(&self, active: &ActiveEffect) -> bool {
        !self.recovers() && (active.duration != 0.0 || needs_no_duration(self.item, active)) || self.grows_first()
    }

    /// Whether it changes values when it starts.
    fn is_at_once(&self, active: &ActiveEffect) -> bool {
        let has_no_time = self.effect.duration() == 0 && !needs_no_duration(self.item, active);
        (self.recovers() || has_no_time) && !self.grows_first()
    }

    /// Whether it may not take more of a value than there is. Effects with conditions may.
    fn stops_at_nothing(&self, active: &ActiveEffect, rules: &Rules<'_>) -> bool {
        let Some(value) = self.work.value else { return false };
        !active.marks.contains(Marks::HAS_CONDITIONS)
            && value != Known::Health.link()
            && matches!(rules.value_kind(value), ActorValueKind::Derived | ActorValueKind::Skill)
    }
}

impl<'a, W: World> Affected<'a, W> {
    /// An effect on values, or nothing if it is another one.
    fn value_step(&self, key: EffectKey) -> Option<Step<'a>> {
        let active = self.effects.get(key)?;
        let Work::Values(work) = &active.work else { return None };
        let rules = self.rules;
        let (item, effect) = rules.parts(active)?;
        let target = self.world.actor(active.target);
        Some(Step { key, item, effect, work: work.clone(), target, caster: active.caster })
    }

    /// An effect on values starts.
    pub(in crate::magic) fn start_values(&mut self, key: EffectKey) {
        let Some(mut step) = self.value_step(key) else { return };
        if let (ValueKind::Stimpak { .. }, Some(target)) = (step.work.kind, step.target) {
            if self.world.help_up(target) {
                self.change_work(key, |work| work.kind = ValueKind::Stimpak { weight: 0.0, helped_up: true });
                self.end(key, false);
                return;
            }
            let health = Known::Health.link();
            let whole = self.world.permanent_value(target, health);
            let kind = ValueKind::Stimpak { weight: self.rules.tuning.limits.other_limbs, helped_up: false };
            self.change_work(key, |work| (work.value, work.kind) = (Some(health), kind));
            if let Some(active) = self.effects.get_mut(key) {
                // It is in percent of the whole health.
                active.magnitude = whole * active.magnitude * 0.01;
            }
            let Some(changed) = self.value_step(key) else { return };
            step = changed;
        }
        if self.effects.get(key).is_some_and(|active| step.is_at_once(active)) {
            self.change_at_once(&step);
        }
    }

    /// Whether an effect changes its value when it starts, and not bit by bit.
    pub(in crate::magic) fn changes_at_once(&self, key: EffectKey) -> bool {
        self.effects.get(key).zip(self.value_step(key)).is_some_and(|(active, step)| step.is_at_once(active))
    }

    /// Whether an effect changes values as time goes by, and not only once.
    pub(super) fn goes_on_with_values(&self, key: EffectKey) -> bool {
        let active = self.effects.get(key);
        active.zip(self.value_step(key)).is_some_and(|(active, step)| step.goes_on(active))
    }

    /// Time goes by for an effect on values.
    pub(in crate::magic) fn go_on_with_values(&mut self, key: EffectKey, seconds: f32) {
        let Some(step) = self.value_step(key) else { return };
        let Some(active) = self.effects.get(key) else { return };
        if !step.goes_on(active) {
            return;
        }
        let amount = active.strength(step.effect) * seconds;
        if matches!(step.work.kind, ValueKind::Grows(_)) {
            if let Some(amount) = self.grow(key, step.target, seconds) {
                self.change_all(&step, step.target, amount);
            }
            return;
        }
        self.change_all(&step, step.target, amount);
        if step.work.kind == ValueKind::Absorbs {
            self.change_all(&step, step.caster, -amount);
        }
    }

    /// An effect on values ends, and gives back what it changed if it is one of those that do.
    pub(in crate::magic) fn finish_values(&mut self, key: EffectKey) {
        let Some(step) = self.value_step(key) else { return };
        if !step.recovers() || matches!(step.work.kind, ValueKind::Stimpak { helped_up: true, .. }) {
            return;
        }
        if let ValueKind::Grows(growth) = step.work.kind
            && let Some(active) = self.effects.get_mut(key)
        {
            active.magnitude = growth.gathered;
        }
        let amount = self.effects.get(key).map_or(0.0, |active| active.strength(step.effect));
        self.give_back(&step, step.caster, step.target, amount);
        if step.work.kind == ValueKind::Absorbs {
            self.give_back(&step, step.target, step.caster, -amount);
        }
    }

    /// Changes a value by all that the effect does to it. What it really took is its strength from then on.
    fn change_at_once(&mut self, step: &Step<'_>) {
        let Some(active) = self.effects.get(step.key) else { return };
        let mut amount = active.strength(step.effect);
        if let (Some(target), Some(value)) = (step.target, step.work.value)
            && step.stops_at_nothing(active, self.rules)
        {
            amount = self.not_below_nothing(target, value, amount);
        }
        let Some(active) = self.effects.get_mut(step.key) else { return };
        active.magnitude = amount;
        let amount = active.strength(step.effect);
        self.change_all(step, step.target, amount);
        if let Some(value) = step.work.value {
            self.resist_anew(value);
        }
        if step.work.kind == ValueKind::Absorbs {
            self.change_all(step, step.caster, -amount);
        }
    }

    /// What can be taken from a value so that it does not fall below 0.
    fn not_below_nothing(&mut self, who: ActorKey, value: Link<ActorValue>, amount: f32) -> f32 {
        if amount > 0.0 {
            return amount;
        }
        let left = self.world.value(who, value) + amount;
        if left < 0.0 { amount - left } else { amount }
    }

    /// Undoes what an effect did to a value. Nobody dies because a bonus to health ends.
    fn give_back(&mut self, step: &Step<'_>, by: Option<ActorKey>, who: Option<ActorKey>, amount: f32) {
        let health = Known::Health.link();
        let (Some(who), Some(value)) = (who, step.work.value) else { return };
        let Some(active) = self.effects.get(step.key) else { return };
        if amount > 0.0 {
            // What the value does not have any more counts as damage that is healed now.
            let taken = if step.stops_at_nothing(active, self.rules) {
                self.not_below_nothing(who, value, -amount)
            } else {
                -amount
            };
            let mut healed = taken + amount;
            let survives = self.health(who) + healed > amount + 1.0;
            if value == health && !survives {
                healed += 1.0;
            }
            if healed != 0.0 && !healed.is_nan() {
                self.world.change_value(who, Layer::Damage, value, healed, by);
            }
        }
        self.change_all(step, Some(who), -amount);
        self.resist_anew(value);
        if value == health && self.world.is_dead(who, Death::OrDown) {
            let left = self.world.value(who, health);
            if left > 0.0 {
                self.world.change_value(who, Layer::Damage, health, -left, None);
            }
        }
    }

    /// The health of somebody. Those who lie on the ground and cannot die count as healthy.
    pub(super) fn health(&mut self, who: ActorKey) -> f32 {
        const OF_THOSE_DOWN: f32 = 100.0;
        if self.world.is_dead(who, Death::OrDown) && !self.world.is_dead(who, Death::Real) {
            OF_THOSE_DOWN
        } else {
            self.world.value(who, Known::Health.link())
        }
    }

    /// Changes the value of an effect, and what it changes beside that.
    fn change_all(&mut self, step: &Step<'_>, who: Option<ActorKey>, amount: f32) {
        let (Some(who), Some(value)) = (who, step.work.value) else { return };
        match step.work.kind {
            ValueKind::Stimpak { helped_up: true, .. } => {}
            ValueKind::Stimpak { weight, .. } => {
                self.change_one(step, who, amount, value);
                let rules = self.rules;
                for &condition in rules.conditions() {
                    self.change_one(step, who, weight * amount, condition);
                }
            }
            ValueKind::Dual { second, weight } => {
                self.change_one(step, who, amount, value);
                if let Some(second) = second {
                    self.change_one(step, who, weight * amount, second);
                }
            }
            ValueKind::Enchants { second, .. } => {
                self.change_one(step, who, amount, value);
                if let Some(second) = second {
                    self.change_one(step, who, amount, second);
                }
            }
            ValueKind::Plain
            | ValueKind::Strongest { .. }
            | ValueKind::Absorbs
            | ValueKind::Damage(_)
            | ValueKind::Grows(_)
            | ValueKind::Jetpack(_) => self.change_one(step, who, amount, value),
        }
    }

    fn change_one(&mut self, step: &Step<'_>, who: ActorKey, amount: f32, value: Link<ActorValue>) {
        let is_own = step.work.value == Some(value);
        let before = if is_own { self.world.value(who, value) } else { 0.0 };
        if value == Known::Rads.link() && amount > 0.0 {
            let is_ingested = step.effect.resistance.is_some_and(|resistance| resistance.id == EATEN_RADIATION);
            let person = self.world.id(who.into());
            self.world.tell(Event::Irradiated { person, is_ingested });
        }
        let health = Known::Health.link();
        let gives = amount >= 0.0;
        let takes_health = value == health && !gives;
        let hostile = step.effect.flags().contains(EffectFlags::HOSTILE);
        let by = step.caster.filter(|_| hostile);
        if step.recovers() && self.is_for_good(step, who, value) {
            let after = before + amount;
            let survives = after > 0.0;
            if takes_health && !survives {
                // It leaves the last bit of life.
                self.world.restore_value(who, health, 1.0 - after);
            }
            self.world.change_value(who, Layer::Permanent, value, amount, None);
        } else if step.recovers() {
            self.world.change_value(who, Layer::Temporary, value, amount, by);
        } else if takes_health {
            let weapon = self.effects.get(step.key).and_then(|active| active.object);
            let magic = self.effects.get(step.key).map(|active| active.magic);
            let by = by.zip(magic).map(|(caster, magic)| Hurt { caster, weapon, magic });
            self.world.hurt(who, -amount, by);
        } else if self.world.player() != Some(who) || !self.world.is_god() {
            self.world.change_value(who, Layer::Damage, value, amount, by);
        }
        if is_own {
            let change = self.world.value(who, value) - before;
            self.change_work(step.key, |work| work.last_change = change);
        }
    }

    /// Whether what an effect adds counts as part of the player, and not as something for a time: abilities, what is
    /// worn, and what drugs do to health and the seven attributes.
    fn is_for_good(&self, step: &Step<'_>, who: ActorKey, value: Link<ActorValue>) -> bool {
        self.world.player() == Some(who)
            && match step.item.kind() {
                Some(SpellKind::Ability) => true,
                Some(SpellKind::Enchantment) => step.item.casting() == Some(Casting::AsLongAsWorn),
                Some(SpellKind::Potion) => {
                    !step.item.is_poison()
                        && (value == Known::Health.link() || self.rules.value_kind(value) == ActorValueKind::Attribute)
                }
                _ => false,
            }
    }

    /// Changes what an effect on values remembers.
    pub(in crate::magic) fn change_work(&mut self, key: EffectKey, change: impl FnOnce(&mut ValueWork)) {
        if let Some(ActiveEffect { work: Work::Values(work), .. }) = self.effects.get_mut(key) {
            change(work);
        }
    }

    /// Somebody protects themselves better or worse than before with this value. So all effects that it protects from
    /// are worked out again.
    pub fn resist_anew(&mut self, value: Link<ActorValue>) {
        for key in self.effects.keys() {
            let Some(active) = self.effects.get(key) else { continue };
            let Some((_, effect)) = self.rules.parts(active) else { continue };
            if effect.resistance.is_some_and(|resistance| resistance.id == value.id) {
                let part = self.part_let_through(key);
                self.work_out_again(key, part, None);
            }
        }
    }

    /// Whether an effect takes health or gives radiation bit by bit.
    fn harms(&self, active: &ActiveEffect, harmed: Known) -> bool {
        let Some((item, effect)) = self.rules.parts(active) else { return false };
        let link = |value: Option<&Form<ActorValue>>| value.map(|value| Link::new(value.id));
        // The second value that some change, and by what part of the first.
        let (value, second) = match &active.work {
            Work::Values(work) => match work.kind {
                ValueKind::Dual { second, weight } => (work.value, Some((second, weight))),
                ValueKind::Stimpak { weight, .. } => (work.value, Some((link(effect.second_value), weight))),
                ValueKind::Enchants { second, .. } => (work.value, Some((second, 1.0))),
                _ => (work.value, None),
            },
            Work::Deed(_) => return false,
        };
        let harmed_value = Some(harmed.link());
        let is_harm = |amount: f32| if harmed == Known::Rads { amount > 0.0 } else { amount < 0.0 };
        let strength = active.strength(effect);
        let first = value == harmed_value && is_harm(strength);
        let second = second.is_some_and(|(second, weight)| {
            // Without a magnitude it always counts as radiation, and never as harm to the health.
            let is_second_harm = if effect.flags().contains(EffectFlags::NO_MAGNITUDE) {
                harmed == Known::Rads
            } else {
                is_harm(weight * strength)
            };
            second == harmed_value && is_second_harm
        });
        let recovers = effect.flags().contains(EffectFlags::RECOVERS);
        (first || second) && !recovers && (active.duration != 0.0 || needs_no_duration(item, active))
    }

    /// Whether an effect takes health from them at the moment.
    pub fn is_losing_health(&self) -> bool {
        self.effects.iter().any(|(_, active)| active.is_active() && self.harms(active, Known::Health))
    }

    /// Whether an effect gives them radiation at the moment.
    pub fn is_getting_radiation(&self) -> bool {
        self.effects.iter().any(|(_, active)| active.is_active() && self.harms(active, Known::Rads))
    }
}
