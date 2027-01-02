//! Scenes: what actors do and say together.
//!
//! - A [`Plan`] is a scene with what it takes from its template.
//! - A [`Performance`] is a scene while it goes on, phase by phase.
//! - A [`Cast`] does what actors have to do in it, and knows where they are.
//! - A [`Company`] is the cast that the running game has. What it needs of the actors is in [`People`].
//! - [`Choice`] and [`Speaks`] say which topic an action is about, also if the player decides.
//!
//! A quest first [prepares](Performance::prepare) all of its scenes in each frame, and then lets all of them
//! [go on](Performance::play).

mod change;
mod choice;
mod company;
mod deed;
mod on_air;
mod packages;
mod people;
mod performance;
mod persuading;
mod plan;
mod reply;
mod saved;
mod small_talk;
mod speaks;
mod speech;
#[cfg(test)]
mod tests;

use f4_core::random::Random;
use f4_forms::{Link, quest::Quest, scene::Scene};
use f4_world::ReferenceKey;

use crate::dialogue::Circumstances;

pub use self::{
    company::{Company, CompanySettings, Scenes},
    deed::Deed,
    on_air::{OnAir, Turn},
    people::{Direction, Following, Menu, MenuCue, People, Person, Seat},
    performance::{Director, Disturbance, Event, Part, Performance, SceneSettings},
    persuading::Persuading,
    plan::Plan,
    small_talk::SmallTalk,
    speaks::{Choice, Speaks, speaks_about},
};

/// The number of an actor that stands for the player in every quest.
pub const PLAYER: u32 = u32::MAX - 1;

/// Somebody who should do something in a scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// Nobody has this number in the quest.
    Nobody,
    /// Something that is no actor, such as a radio.
    Thing {
        /// Whether it takes part in another scene.
        is_elsewhere: bool,
    },
    /// The player.
    Player,
    /// An actor.
    Actor {
        /// Whether they are disabled, or about to be.
        is_unavailable: bool,
        /// Whether they take part in another scene.
        is_elsewhere: bool,
    },
}

/// Whether somebody is done with an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    /// It goes on.
    GoesOn,
    /// It cannot even begin.
    IsImpossible,
    /// It goes on, but counts as done.
    IsComplete,
    /// It is over, or not possible.
    IsOver,
    /// It goes on, and lets the scene that it belongs to begin anew. The other actions have to wait for the next frame.
    BeginsSceneAnew,
    /// It begins again, as the actor had left it for something else. Packages can do this, also after they were over.
    BeginsAgain,
}

/// Those who take part in a scene.
///
/// Actions for actors are talking, following packages and being on the radio. Time, and which scene comes next, are
/// what a [`Performance`] does on its own. The numbers of actors are those of aliases in the quest, or [`PLAYER`].
pub trait Cast: Circumstances {
    /// Whether somebody is there.
    fn presence(&self, plan: &Plan, actor: u32) -> Presence;

    /// The reference that somebody is.
    fn reference(&self, quest: Link<Quest>, actor: u32) -> Option<ReferenceKey>;

    /// Whether somebody is where nothing happens, as their cell is not loaded. In a scene with the player, that counts
    /// as if the player had walked away.
    fn is_out_of_reach(&self, quest: Link<Quest>, actor: u32) -> bool;

    /// Whether a scene can go on without somebody, by what the scene or its quest says.
    fn is_optional(&self, plan: &Plan, actor: u32) -> bool;

    /// Whether all actors can begin with the scene, or go on with it. They leave other scenes for it if they can.
    fn can_begin(&mut self, scene: &mut Performance, dice: &mut Random) -> bool;

    /// Tells all actors that they are in the scene.
    fn gather(&mut self, scene: &mut Performance);

    /// Notes that the scene has begun.
    fn note_begin(&mut self, scene: &Performance);

    /// Tells all actors that they are not in the scene any more.
    fn dismiss(&mut self, scene: &mut Performance);

    /// Lets an actor begin with the action in this place, and tells whether it is over at once.
    fn start(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) -> Doing;

    /// Asks in each frame whether an actor is done with an action. Packages are asked until their phase is over, also
    /// after they ended.
    fn update(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) -> Doing;

    /// Lets an actor end an action, and tells whether they do. Somebody who still turns to another one goes on.
    fn end(&mut self, scene: &mut Performance, place: usize, dice: &mut Random) -> bool;

    /// Takes back what an action forbids, as all that was done in it is forgotten.
    fn forget(&mut self, scene: &mut Performance, place: usize);

    /// Whether an actor is talking. What is said again and again only begins anew if not.
    fn is_talking(&self, scene: &Performance, place: usize) -> bool;

    /// Lets an actor go from the packages of an action, as its phase or the scene is over. It may not have begun.
    fn leave(&mut self, scene: &mut Performance, place: usize);

    /// Tells the actors of a scene with the player whether they talk with the player now. This happens in each frame.
    fn heed_player(&mut self, scene: &Performance);

    /// Tells the one the player talks with in a scene that the player has walked away.
    fn lose_player(&mut self, scene: &Performance);

    /// Whether a disturbance that paused the scene is still there.
    fn is_disturbed(&self, plan: &Plan, by: Disturbance) -> bool;

    /// Whether the player takes part in another scene, or only hears this one from a holotape.
    fn player_is_elsewhere(&self, plan: &Plan) -> bool;

    /// How far the player is from the middle of a scene.
    fn distance(&self, scene: Link<Scene>) -> f32;

    /// Lets an actor end what they say, and greet the player.
    fn greet(&mut self, quest: Link<Quest>, actor: u32);

    /// Whether the game shows a menu, or the quest has ended, so that a scene can end without waiting for its scripts.
    fn ends_at_once(&self, quest: Option<Link<Quest>>) -> bool;
}
