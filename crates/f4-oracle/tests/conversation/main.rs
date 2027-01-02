//! People in the world who talk: the game's own functions and ours let the same people greet the player, chat and talk
//! to nobody in particular, with the same lines at the same time.
//!
//! The people are made up. What they say comes from the quests and topics of the owner.

mod original;
mod parts;
mod passing;
mod remembered;
mod rules;
#[expect(dead_code, reason = "the other tests of dialogue need more of it")]
#[path = "../talking/stage.rs"]
mod stage;
mod steps;
mod street;
mod with_player;
mod words;
