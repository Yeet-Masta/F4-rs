//! Effects that work on somebody: what they took, what hit them, what they wear and what is always with them.
//!
//! - [`ActiveEffects`] is the list of one person or object. [`ActiveEffect`] is one of them, with its time and strength.
//! - [`Rules`] joins the magic of the plugins with the settings, and is the same for all.
//! - [`Rules::on`] gives the two together with the [`World`] around them, as an [`Affected`]. That adds effects, lets
//!   time go by, and ends them.
//!
//! What an effect does to actor values is here ([`ValueWork`]), since nearly all of them do that. What each kind does
//! beside that, or in its place, is in [`effects`](super::effects).
//!
//! # When something happens
//!
//! In the original, an effect that hits somebody waits until the main thread puts it into the list. Here it is in the
//! list at once. It starts with the next [`Affected::update`] and is gone with the first one after its end.

mod addiction;
mod dispel;
mod order;
mod peaks;
mod questions;
mod rules;
mod saved;
mod target;
mod updating;
mod values;
mod world;

pub use dispel::{Chosen, FirstOf};
pub use rules::{Limits, Rules, Tuning};
pub use saved::{KnownState, SavedEffect, SavedState};
pub use target::{Affected, Attempt, Cast, Cloaked, Hit, Outcome, Refusal};
pub(super) use values::steers_a_feeling;
pub use values::{ValueKind, ValueWork};
pub use world::{Between, Death, Hurt, Notice, PerkQuestion, World};

use bitflags::bitflags;
use f4_core::formulas::magic::Taper;
use f4_forms::{FormId, magic::MagicEffect};
use f4_world::{ActorKey, ReferenceKey};
use slotmap::SlotMap;

use super::{Effect, EffectFlags, effects::Deed};
use crate::conditions::people::magic::Hand;

slotmap::new_key_type! {
    /// Holds on to one effect of somebody for as long as it is in the list.
    pub struct EffectKey;
}

bitflags! {
    /// How an [`ActiveEffect`] is doing. Saves have these bits.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Marks: u32 {
        /// Nothing is seen of it.
        const NOT_SEEN = 1;
        /// Something that was there before is loaded with it. It is not known what reads the first of these bits.
        const LOADED = 0b1_0100;
        /// Other ways not to be seen or heard. What tells them apart belongs to how magic looks.
        const QUIET = 0b1110;
        /// Its sound waits until the model of the target is there.
        const SOUND_WAITS = 1 << 5;
        /// What one sees of it waits until the model of the target is there.
        const LOOKS_WAIT = 1 << 6;
        /// Its magic gives conditions for it.
        const HAS_CONDITIONS = 1 << 7;
        /// It comes from something that is worn, and stays as long as that.
        const WORN = 1 << 8;
        /// It does not fade before its end.
        const DOES_NOT_FADE = 1 << 9;
        /// It is the strongest of those of which only one counts.
        const STRONGEST = 1 << 10;
        /// It is the next one after the strongest, which does not work at the moment.
        const TAKES_OVER = 1 << 11;
        /// It was cast with both hands.
        const BOTH_HANDS = 1 << 12;
        /// It works as long as its caster holds it.
        const HELD = 1 << 13;
        /// It has no end of its own.
        const ENDLESS = 1 << 14;
        /// It does not work at the moment.
        const INACTIVE = 1 << 15;
        /// It has started.
        const STARTED = 1 << 16;
        /// It has finished, and what it did is undone if it is of that kind.
        const FINISHED = 1 << 17;
        /// It is to end.
        const DISPELLED = 1 << 18;
        /// Its caster has learned from it.
        const TAUGHT = 1 << 19;
        /// It goes over to somebody else, and must not be taken away meanwhile.
        const MOVES = 1 << 30;
        /// It will be taken out of the list.
        const REMOVED = 1 << 31;
    }
}

bitflags! {
    /// More of how an effect works, from [`MagicEffect::flags`]. Only effects at work need these.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Conduct: u32 {
        /// Nobody is told that it hits.
        const NO_HIT = 1 << 4;
        /// It is worked out anew if it is cast again while it lasts.
        const RENEWS_STRENGTH = 1 << 5;
        /// It ends others that have the labels which it has for that.
        const DISPELS_BY_KEYWORD = 1 << 8;
        /// It is seen and heard for as long as it lasts.
        const LOOKS_LAST = 1 << 12;
        /// Nothing is seen of it on the target.
        const NOT_SEEN = 1 << 27;
        /// It goes on if the target dies.
        const OUTLIVES_TARGET = 1 << 28;
    }
}

impl Conduct {
    fn of(effect: &MagicEffect) -> Self {
        Self::from_bits_truncate(effect.flags)
    }
}

/// Whether the conditions of an effect hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Condition {
    /// There are none to ask.
    None,
    /// They do not hold, so it does not work.
    Fails,
    /// They hold, or nobody has asked them yet.
    #[default]
    Holds,
}

/// An effect that works on somebody, or waits until it can.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveEffect {
    /// The spell, enchantment, food or drug that it is from.
    pub magic: FormId,
    /// Which of the effects of that magic it is.
    pub place: usize,
    /// Who cast it.
    pub caster: Option<ActorKey>,
    /// On whom it works. This is whose list it is in, except for the few that
    /// [work on their caster](super::Traits::WORKS_ON_CASTER).
    pub target: ReferenceKey,
    /// The weapon or the piece of clothing whose enchantment it is.
    pub object: Option<FormId>,
    /// Magic that keeps it from working. An addiction has the drug here that it is for.
    pub displaced_by: Option<FormId>,
    /// How long it has worked, in seconds.
    pub elapsed: f32,
    /// How long it works, in seconds.
    pub duration: f32,
    /// How strong it is before it fades. Those that take something are below 0.
    pub magnitude: f32,
    /// How it is doing.
    pub marks: Marks,
    /// Whether its conditions hold.
    pub condition: Condition,
    /// The number by which scripts know it, or 0 if it has none.
    pub number: u16,
    /// From where it was cast.
    pub hand: Option<Hand>,
    /// What it does, and what it has to remember for that.
    pub work: Work,
}

/// What an effect does.
#[derive(Clone, Debug, PartialEq)]
pub enum Work {
    /// It changes actor values.
    Values(ValueWork),
    /// It does something else.
    Deed(Deed),
}

impl Work {
    /// How it changes actor values, if it does.
    pub fn values(&self) -> Option<&ValueWork> {
        if let Self::Values(work) = self { Some(work) } else { None }
    }
}

impl ActiveEffect {
    /// Whether it works at the moment, as far as conditions decide that.
    pub fn is_active(&self) -> bool {
        !self.marks.contains(Marks::INACTIVE)
    }

    /// How strong it is now. `effect` is its record.
    pub fn strength(&self, effect: &Effect<'_>) -> f32 {
        if self.marks.contains(Marks::DOES_NOT_FADE) {
            self.magnitude
        } else {
            taper(effect).magnitude(self.magnitude, self.duration - self.elapsed)
        }
    }
}

/// How an effect fades.
fn taper(effect: &Effect<'_>) -> Taper {
    if effect.flags().intersects(EffectFlags::NO_DURATION | EffectFlags::NO_MAGNITUDE) {
        return Taper { duration: 0.0, weight: 0.0, curve: 0.0 };
    }
    let data = &effect.base.data;
    Taper { duration: data.taper_seconds, weight: data.taper_weight, curve: data.taper_curve }
}

/// All effects of one person or object.
#[derive(Clone, Debug, Default)]
pub struct ActiveEffects {
    effects: SlotMap<EffectKey, ActiveEffect>,
    /// In which order they work, and menus show them. It is sorted when one comes in.
    order: Vec<EffectKey>,
    /// What is to end after the update that runs. None, if none runs.
    waiting: Option<Vec<dispel::Waiting>>,
    /// What is to leave the list after the update that runs. None, if none runs.
    leaving: Option<Vec<EffectKey>>,
}

impl ActiveEffects {
    /// The effects with their keys, in their order.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (EffectKey, &ActiveEffect)> {
        self.order.iter().filter_map(|&key| Some((key, self.effects.get(key)?)))
    }

    /// One of them, if it is still there.
    pub fn get(&self, key: EffectKey) -> Option<&ActiveEffect> {
        self.effects.get(key)
    }

    /// The same, to change it.
    pub fn get_mut(&mut self, key: EffectKey) -> Option<&mut ActiveEffect> {
        self.effects.get_mut(key)
    }

    /// How many there are, also those that do not work at the moment.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// The keys at this moment, so that the list can change meanwhile.
    pub(super) fn keys(&self) -> Vec<EffectKey> {
        self.order.clone()
    }

    /// The lowest number that none of them has. 0 if all are taken.
    fn free_number(&self) -> u16 {
        let mut numbers: Vec<_> = self.iter().map(|(_, effect)| effect.number).filter(|&number| number != 0).collect();
        numbers.sort_unstable();
        numbers.dedup();
        let in_a_row = (1..=u16::MAX).zip(numbers).take_while(|(free, taken)| free == taken).count();
        u16::try_from(in_a_row + 1).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use f4_world::ReferenceKey;

    use super::{ActiveEffect, ActiveEffects, Condition, Marks, ValueKind, ValueWork, Work};
    use crate::magic::effects::Deed;

    fn effect(number: u16, work: Work) -> ActiveEffect {
        ActiveEffect {
            magic: Default::default(),
            place: 0,
            caster: None,
            target: ReferenceKey::default(),
            object: None,
            displaced_by: None,
            elapsed: 0.0,
            duration: 0.0,
            magnitude: 0.0,
            marks: Marks::empty(),
            condition: Condition::default(),
            number,
            hand: None,
            work,
        }
    }

    #[test]
    fn numbers_fill_gaps() {
        let mut effects = ActiveEffects::default();
        for number in [0, 2, 1, 4, 2] {
            let key = effects.effects.insert(effect(number, Work::Deed(Deed::Plain)));
            effects.order.push(key);
        }
        assert_eq!(effects.free_number(), 3);
        assert_eq!(ActiveEffects::default().free_number(), 1);
    }

    #[test]
    fn a_row_that_leads_back_ends() {
        let work =
            |next| Work::Values(ValueWork { value: None, last_change: 0.0, kind: ValueKind::Strongest { next } });
        let mut effects = ActiveEffects::default();
        let first = effects.effects.insert(effect(0, work(None)));
        let second = effects.effects.insert(effect(0, work(Some(first))));
        effects.order = vec![first, second];
        effects.effects[first].work = work(Some(second));
        assert_eq!(effects.behind(first), [second, first]);
    }
}
