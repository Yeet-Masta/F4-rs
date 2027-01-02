//! What an actor has done so far in an action of a scene.

use f4_forms::{Link, dialogue::Topic};

use super::Choice;

/// How far an action is that somebody speaks or moves in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Deed {
    /// Whether the actor has begun to say their line.
    pub has_spoken: bool,
    /// Whether the line begins the scene anew that it belongs to.
    pub begins_scene_anew: bool,
    /// Whether the player has begun to say what they chose.
    pub player_has_spoken: bool,
    /// Whether the actor has shown that they listen to the player.
    pub has_listened: bool,
    /// Whether others were told that the player can try to persuade somebody.
    pub told_challenge: bool,
    /// At which of its targets the actor looks, by the place in the list.
    pub head_target: usize,
    /// Seconds until the actor looks at another target.
    pub until_turn: f32,
    /// Which of the packages the actor follows, by the place in the list.
    pub package: usize,
    /// What the player has chosen.
    pub choice: Option<Choice>,
    /// Whether what it sent on the radio has ended on its own.
    pub is_off_air: bool,
    /// What is said, if the occasion decides over it.
    pub topic: Option<Link<Topic>>,
}
