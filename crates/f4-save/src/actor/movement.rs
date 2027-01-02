//! How somebody moves.

pub mod body;
pub mod helper;
pub mod message;
pub mod path;

use self::{
    helper::{Helper, Stage},
    message::{Message, PlayIdle, QueuedWarp},
};
use crate::fields::{LongList, fields};

fields! {
    /// How somebody moves, in the order of the file.
    pub struct Movement {
        /// What waits to be told to the helpers.
        pub messages: LongList<Message>,
        /// Places that somebody is to be put in, each after some of these messages.
        pub warps: LongList<QueuedWarp>,
        /// What moves them, by the numbers of the original. 2 is an animation.
        pub kind: u32,
        /// Whether they fly.
        pub is_flying: bool,
        /// Whether their controls are led.
        pub controls_are_led: bool,
        /// Whether somebody else decides each step.
        pub is_forced: bool,
        /// Whether somebody else decides where they go.
        pub is_plan_forced: bool,
        /// Whether helpers are there.
        pub has_helpers: bool,
        /// Whether all helpers are there, and not only those for somebody whom nobody sees.
        pub has_all_helpers: bool,
        /// Whether they stay on a path that is not worked out again.
        pub is_path_static: bool,
        /// What brings the work of helpers together.
        pub stages: LongList<Stage>,
        /// The helpers.
        pub helpers: LongList<Helper>,
        /// The idle that plays, if the game saves animations of them.
        pub idle: Option<Option<Box<PlayIdle>>>,
    }
}
