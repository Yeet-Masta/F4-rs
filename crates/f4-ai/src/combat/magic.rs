//! Magic and potions in a fight: what they are worth, when it is time for them, and how somebody casts or drinks them.
//!
//! - [`appraise`](fn@appraise) says which effect of some magic counts, which of the 16 ways to use magic that makes, and how good it
//!   is. [`knows_enough`] and [`lasts_for_good`] belong to it.
//! - [`View::calls_for`] says whether it is time to take something with magic into the hands.
//! - A [`Plan`] is made once it is there. It knows when to begin and when to stop.
//! - [`Task`], [`Question`] and [`Memory`] are the part of the trees that casts and drinks: the trees `Magic` and
//!   `UsePotion` of [`outline`](super::tree::outline).
//!
//! All of it asks about the fighter and those around them through the trait [`Mage`].
//!
//! # How a spell is cast
//!
//! The tree enters a [`Spell`], which makes the [`Plan`] and an [aim](super::aim). Then it throws the dice with the
//! [chance](Plan::chance) of the plan, a part of it for both hands first. A spell that [works at once](Task::CastOnce)
//! is charged, held for a moment, and released when the target is in front of the hands. One that
//! [is held](Task::CastHeld) goes on until the plan says that it is enough, or the target is gone.

mod appraise;
mod cast;
mod known;
mod mage;
mod plan;
mod rules;
mod tasks;
#[cfg(test)]
mod tests;
mod view;

pub use self::{
    appraise::{appraise, knows_enough, lasts_for_good},
    cast::{Spell, Turn},
    known::{KnownEffect, KnownMagic},
    mage::{Mage, Progress, Source, With},
    plan::{Plan, Plans},
    rules::{Casting, Distances, LeastTimes, Pauses, Restoring, Rules, Spans, WardUse},
    tasks::{Held, Memory, Question, Task},
    view::{Arms, Charm, Moment, View},
};
