//! The part of the trees that casts spells and takes potions.

use f4_formats::Result;
use f4_forms::{FormId, Link, magic::Casting};
use f4_save::{Reader, Writer};
use f4_world::time::{Clock, Timer};

use super::{Mage, Progress, Source, Spell, Turn};
use crate::combat::{
    board::{load_timer, save_timer},
    controller::{KeptKey, Loaded, Saved, Things},
    tree::{
        Next,
        outline::{Given, Words, casting},
    },
    weapons::Object,
};

/// What a node of the trees `Magic` and `UsePotion` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    /// Around all tasks that cast something: has the spell in the hands.
    Prepare,
    /// Around the tasks with a potion.
    PrepareToDrink,
    /// Casts something that works by itself once it was released.
    CastOnce {
        /// Whether both hands do it together.
        with_both_hands: bool,
    },
    /// Casts something that works for as long as it is held.
    CastHeld {
        /// Whether both hands do it together.
        with_both_hands: bool,
    },
    /// Waits until both hands can cast together, and lets the child do it.
    WaitForBothHands,
    /// Takes the potion.
    Drink,
}

/// What the trees ask about a spell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// How it is cast, as one of [`casting`].
    Casting,
    /// How likely the fighter casts it.
    Chance,
    /// How likely they cast it with both hands.
    ChanceForBothHands,
}

/// What a [`Task`] remembers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Memory {
    /// Nothing.
    Nothing,
    /// The spell in the hands.
    Spell(Spell),
    /// The potion in the hands, if it still exists.
    Potion(Spell, Option<Object>),
    /// What is cast.
    Cast(Held),
}

/// How far a task is that casts something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    /// Runs until the spell is released, or until the fighter looks again whether to go on.
    timer: Timer,
    with_both_hands: bool,
}

/// The fighter looks again after so many seconds whether the target is in front of them, and whether to go on.
const INTERVAL: f32 = 0.25;

impl Memory {
    /// The spell of a context.
    pub fn spell(&self) -> Option<&Spell> {
        match self {
            Self::Spell(spell) | Self::Potion(spell, _) => Some(spell),
            Self::Nothing | Self::Cast(_) => None,
        }
    }
}

impl Question {
    /// The question with this name in an [outline](crate::combat::tree::outline), if it is one of these.
    pub fn named(words: &Words) -> Option<Self> {
        match words.name {
            "ContextMagic::GetCastingType" => Some(Self::Casting),
            "ContextMagic::CalcCastMagicChance" => Some(Self::Chance),
            "ContextMagic::CalcDualCastMagicChance" => Some(Self::ChanceForBothHands),
            _ => None,
        }
    }

    /// The answer, if it is a whole number.
    pub fn choice(self, spell: &Spell, turn: &Turn<'_, impl Mage>) -> Option<u32> {
        match self {
            Self::Casting => Some(match spell.casting(turn) {
                Some(Casting::OnceStarted) => casting::ONCE,
                Some(Casting::WhileHeld) => casting::CONTINUOUS,
                Some(Casting::AsLongAsWorn) | None => 0,
            }),
            Self::Chance | Self::ChanceForBothHands => None,
        }
    }

    /// The answer, if it is a number.
    pub fn amount(self, spell: &Spell, turn: &mut Turn<'_, impl Mage>) -> Option<f32> {
        match self {
            Self::Casting => None,
            Self::Chance => Some(spell.chance(turn)),
            Self::ChanceForBothHands => Some(spell.chance_for_both(turn)),
        }
    }
}

impl Task {
    /// The task with this name in an [outline](crate::combat::tree::outline), if it is one of these.
    pub fn named(words: &Words) -> Option<Self> {
        let with_both_hands = words.given.first() == Some(&Given::Flag(true));
        match words.name {
            "ContextMagic" => Some(Self::Prepare),
            "ContextUsePotion" => Some(Self::PrepareToDrink),
            "CastImmediateSpell" => Some(Self::CastOnce { with_both_hands }),
            "CastConcentrationSpell" => Some(Self::CastHeld { with_both_hands }),
            "PrepareDualCast" => Some(Self::WaitForBothHands),
            "UsePotion" => Some(Self::Drink),
            _ => None,
        }
    }

    /// Begins a context around the item that the fighter has taken into their hands. Nothing if there is no magic in
    /// it.
    pub fn enter_context(self, item: KeptKey, turn: &mut Turn<'_, impl Mage>) -> Option<Memory> {
        match self {
            Self::Prepare => Spell::new(item, turn).map(Memory::Spell),
            Self::PrepareToDrink => {
                let potion = turn.moment.mage.item(item)?.object;
                Spell::new(item, turn).map(|spell| Memory::Potion(spell, potion))
            }
            Self::CastOnce { .. } | Self::CastHeld { .. } | Self::WaitForBothHands | Self::Drink => None,
        }
    }

    /// Starts a task within `context`.
    pub fn enter(self, context: &Memory, turn: &mut Turn<'_, impl Mage>) -> (Memory, Next) {
        let Some(spell) = context.spell() else { return (Memory::Nothing, Next::Fail) };
        let (memory, has_begun) = match self {
            Self::CastOnce { with_both_hands } => {
                let has_begun = spell.is_in_range(turn) && spell.can_begin(turn) && spell.cast(with_both_hands, turn);
                (Memory::Cast(Held { timer: Timer::STOPPED, with_both_hands }), has_begun)
            }
            Self::CastHeld { with_both_hands } => {
                /// The first look comes later.
                const FIRST: f32 = 1.0;

                let arc = turn.moment.rules.casting.arc;
                let has_begun = spell.is_in_range(turn)
                    && spell.can_begin(turn)
                    && spell.is_target_known(turn)
                    && spell.can_hit(arc, turn)
                    && spell.cast(with_both_hands, turn);
                let timer = if has_begun { Timer::start(FIRST, turn.moment.clock) } else { Timer::STOPPED };
                (Memory::Cast(Held { timer, with_both_hands }), has_begun)
            }
            Self::WaitForBothHands => {
                let can_wait = spell.is_for_both(turn) && spell.can_begin(turn) && spell.is_right_hand_free(turn);
                (Memory::Nothing, can_wait)
            }
            Self::Drink => {
                let has_drunk = drink(context, turn);
                return (Memory::Nothing, if has_drunk { Next::Succeed } else { Next::Fail });
            }
            Self::Prepare | Self::PrepareToDrink => (Memory::Nothing, false),
        };
        (memory, if has_begun { Next::Stay } else { Next::Fail })
    }

    /// Goes on with a task. `is_after_child` says that the child has ended just now.
    pub fn update(
        self,
        memory: &mut Memory,
        context: &Memory,
        is_after_child: bool,
        turn: &mut Turn<'_, impl Mage>,
    ) -> Next {
        let Some(spell) = context.spell() else { return Next::Fail };
        match (self, memory) {
            (Self::CastOnce { .. }, Memory::Cast(held)) => held.go_on_to_release(spell, turn),
            (Self::CastHeld { .. }, Memory::Cast(held)) => held.go_on_holding(spell, turn),
            (Self::WaitForBothHands, _) if is_after_child => Next::Ascend,
            (Self::WaitForBothHands, _) => wait_for_both_hands(spell, turn),
            _ => Next::Ascend,
        }
    }

    /// Cleans up after a task, however it ended. What is still cast is broken off.
    pub fn exit(self, context: &Memory, turn: &mut Turn<'_, impl Mage>) {
        if let Self::CastOnce { .. } | Self::CastHeld { .. } = self
            && let Some(spell) = context.spell()
            && spell.progress(turn) != Progress::Idle
        {
            spell.stop(turn);
        }
    }

    /// Cleans up after a context.
    pub fn exit_context(memory: Memory, turn: &mut Turn<'_, impl Mage>) {
        if let Memory::Spell(spell) | Memory::Potion(spell, _) = memory {
            spell.end(turn);
        }
    }

    /// Reads what [`Memory::save`] wrote for this task.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        self,
        loaded: &mut Loaded,
        things: &mut dyn Things,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<Memory> {
        Ok(match self {
            Self::Prepare => Memory::Spell(Spell::load(loaded, things, clock, reader)?),
            Self::PrepareToDrink => {
                let spell = Spell::load(loaded, things, clock, reader)?;
                let potion = Some(reader.form()?).filter(|&id| id != FormId(0));
                Memory::Potion(spell, potion.map(|id| Object { form: Link::new(id), parts: None }))
            }
            Self::CastOnce { .. } | Self::CastHeld { .. } => {
                let timer = load_timer(clock, reader)?;
                let with_both_hands = reader.read::<u8>()? != 0;
                Memory::Cast(Held { timer, with_both_hands })
            }
            Self::WaitForBothHands | Self::Drink => Memory::Nothing,
        })
    }
}

impl Memory {
    /// Writes all of it.
    pub fn save(&self, saved: &mut Saved, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        match self {
            Self::Nothing => {}
            Self::Spell(spell) => spell.save(saved, things, clock, writer),
            Self::Potion(spell, potion) => {
                spell.save(saved, things, clock, writer);
                writer.form(potion.map_or(FormId(0), |potion| potion.form.id));
            }
            Self::Cast(Held { timer, with_both_hands }) => {
                save_timer(*timer, clock, writer);
                writer.bytes([u8::from(*with_both_hands)]);
            }
        }
    }
}

impl Held {
    /// Waits until the spell is ready, holds it for a moment, and releases it as soon as it will hit.
    fn go_on_to_release(&mut self, spell: &Spell, turn: &mut Turn<'_, impl Mage>) -> Next {
        let progress = spell.progress(turn);
        if !self.timer.is_started() {
            match progress {
                Progress::Ready => {
                    let seconds = spell.ready(turn);
                    self.timer = Timer::start(seconds, turn.moment.clock);
                }
                // It was released and is gone.
                Progress::Idle => {
                    spell.stop(turn);
                    return Next::Ascend;
                }
                Progress::Requested
                | Progress::Charging
                | Progress::Starting
                | Progress::Releasing
                | Progress::Hitting
                | Progress::Failed => {}
            }
            return Next::Stay;
        }
        if !self.timer.is_over(turn.moment.clock) {
            return Next::Stay;
        }
        if progress == Progress::Idle {
            return Next::Fail;
        }
        let arc = turn.moment.rules.casting.arc;
        if spell.is_target_known(turn) && spell.can_hit(arc, turn) {
            spell.release(turn);
            self.timer = Timer::STOPPED;
        } else {
            self.timer = Timer::start(INTERVAL, turn.moment.clock);
        }
        Next::Stay
    }

    /// Goes on until it is enough or the target is gone. That is looked at now and then.
    fn go_on_holding(&mut self, spell: &Spell, turn: &mut Turn<'_, impl Mage>) -> Next {
        if !self.timer.is_over(turn.moment.clock) {
            return Next::Stay;
        }
        let casting = turn.moment.rules.casting;
        let goes_on = spell.progress(turn) != Progress::Idle
            && !spell.must_stop(turn)
            && spell.is_in_range(turn)
            && spell.can_hit(casting.held_arc * casting.arc, turn);
        if !goes_on {
            spell.stop(turn);
            return Next::Ascend;
        }
        self.timer = Timer::start(INTERVAL, turn.moment.clock);
        Next::Stay
    }
}

/// Lets the child cast once the right hand is ready. It lets go of what it holds if that takes too long.
fn wait_for_both_hands(spell: &Spell, turn: &mut Turn<'_, impl Mage>) -> Next {
    if !spell.is_in_both(turn) {
        return Next::Fail;
    }
    if turn.moment.mage.cast_now(Source::Right).is_some() {
        spell.free_right_hand(turn);
        Next::Stay
    } else if turn.moment.mage.can_cast(Source::Right) {
        Next::Descend
    } else {
        Next::Stay
    }
}

/// Takes the potion. Says whether that worked.
fn drink(context: &Memory, turn: &mut Turn<'_, impl Mage>) -> bool {
    let Memory::Potion(spell, Some(potion)) = *context else { return false };
    let mage = &mut *turn.moment.mage;
    let has_drunk = !mage.is_busy() && (mage.take_with_animation(potion) || mage.take(potion));
    if has_drunk {
        spell.note_drunk(turn);
    }
    has_drunk
}
