//! People who talk and take part in scenes: the game's own actors and ours say the same lines for the same time, and do
//! the same in scenes.
//!
//! What belongs to other parts of the game, such as sounds and bodies, is made up, and the same on both sides.

mod acting;
mod actors;
mod backstage;
mod made_up;
mod original;
mod remembered;
#[expect(dead_code, reason = "the other tests of dialogue need more of it")]
#[path = "../talking/stage.rs"]
mod stage;
mod troupe;
mod voices;
