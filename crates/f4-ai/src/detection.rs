//! Who sees and hears whom, and what they remember of it.
//!
//! What somebody notices of somebody else goes through these steps:
//!
//! 1. Somebody [asks](Detection::request) for it, or [listens](Detection::listen) to all that changes. How soon they
//!    need it is their [`Priority`], and that decides when the pair is looked at next. Every second or two, each
//!    observer [looks around](Detection::look_around) and begins to listen for those who matter to them: see [`rounds`].
//! 2. [`Detection::run`] looks at the pairs whose time has come, if they are within [`reach`]. A [`survey`] finds out what matters for one of them:
//!    how far away the target is, whether something is between the two, how much light there is. The formulas of
//!    [`f4_core::formulas::perception`] make two [`Levels`] out of that, one for sight and one for sound.
//! 3. If these say that the observer notices nothing, a shot of the target that flies by, or a [`Noise`] that they
//!    made, can still draw attention: see [`look`].
//! 4. The observer remembers the result as their [`Awareness`] of the target: the levels, and where and when they last
//!    saw or noticed them.
//! 5. [`Detection::tell`] hands it to the listeners, among them the one that [`reactions`] are for.
//!
//! A level above 0 means that the observer knows where the target is. At 0 they only know that something was there, and
//! below it they notice nothing.

pub mod attraction;
pub mod awareness;
pub mod collector;
pub mod cones;
mod extra;
pub mod knowledge;
pub mod levels;
pub mod light;
pub mod look;
pub mod noise;
mod queue;
pub mod reach;
pub mod reactions;
pub mod rounds;
pub mod sight;
pub mod stealth;
pub mod survey;

pub use self::{
    awareness::{Awareness, BodyPart, Cause, Look},
    collector::Collector,
    knowledge::{Detection, FightReaction, Glance, Hearers, Knowledge, KnowledgeKey, Pair, SavedKnowledge},
    levels::Levels,
    noise::Noise,
    queue::Priority,
};

/// Goes from the first of two results to the second while `value` goes from `start` to `end`, and stays there.
fn ramp(value: f32, [start, end]: [f32; 2], [first, second]: [f32; 2]) -> f32 {
    let part = (value - start) / (end - start);
    let part = if part > 1.0 {
        1.0
    } else if part >= 0.0 {
        part
    } else {
        0.0
    };
    (second - first) * part + first
}
