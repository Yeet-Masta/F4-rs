//! Who is moved, and what surrounds them, as plain values and questions.

use f4_forms::{Any, FormId, Link, navmesh::Place};
use f4_navigation::{
    Footing, Surroundings,
    avoid::{
        Size, Trouble,
        bounds::{BoundsSettings, Survey},
        choice::{ChoiceSettings, Obstacles},
        clearance::{ClearanceSettings, Probe},
        doors::Doors,
        others::{Crowd, OthersSettings},
        outline::MovingBall,
        progress::ProgressSettings,
    },
    controller::{drift::Push, gaze::GazeSettings, planning::Vigor},
    follow::{Around, Course, Hold, Sight, facing::Viewer, flyer::FlySettings, traveler::Places},
    walk::{Body, Step, correction::Rest, flight::FlightSettings, player::PlayerSettings, steering::Blend},
};
use glam::Vec3;

use super::{ControlSettings, errand::Errand};
use crate::movement::agents::{
    ordered::OrderSettings,
    sprint::{Change, SprintSettings},
    stairs::StairSettings,
    warp::{Arrival, Warp},
};

/// Somebody whom a controller moves, as they are at the start of a frame.
#[derive(Clone, Copy, Debug)]
pub struct Person<'a> {
    /// How they stand and move. [`Body::must_face`] does not matter here, as the controller knows that itself.
    pub body: &'a Body,
    /// The cell around them.
    pub place: Place,
    /// Whether the things in there are in the physics.
    pub is_attached: bool,
    /// What they stand on.
    pub footing: Footing,
    /// How large they are.
    pub size: Size,
    /// From where they look.
    pub viewer: Viewer,
    /// How they stay on a path.
    pub hold: Hold,
    /// How fast they really get ahead, in game units per second.
    pub current_speed: f32,
    /// How quickly they usually change how they move.
    pub vigor: Vigor,
    /// Whether they look out for others and for edges while they walk.
    pub evades: bool,
    /// Whether they run now, can run, and have legs that are too bad for it.
    pub legs: LegsNow,
    /// Whether they are on stairs.
    pub is_on_stairs: bool,
    /// How they fly.
    pub flight: Wings,
    /// What their animation does.
    pub animation: AnimationNow,
    /// Where the part of something else is that carries them along.
    pub carried_to: Option<Vec3>,
    /// How long the game runs already, in seconds.
    pub time: f32,
    /// How long the frame takes, in seconds.
    pub seconds: f32,
}

/// What somebody can do with their legs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LegsNow {
    /// Whether they run now.
    pub is_running: bool,
    /// Whether they can run, with what they carry and how their legs are.
    pub can_run: bool,
    /// Whether their legs are too bad for starting to sprint.
    pub is_lame: bool,
}

/// How somebody flies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wings {
    /// Which part of a turn they make in each of 30 frames per second.
    pub gain: f32,
    /// Whether they stay at a place in the air.
    pub hovers: bool,
    /// How far they can look down and lean, as angles.
    pub most: Vec3,
}

/// What the animation of somebody does in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AnimationNow {
    /// Whether the animations before still blend into it.
    pub blends: bool,
    /// What it still does by itself until it ends.
    pub rest: Rest,
}

/// Those who look for paths.
pub trait Guides {
    /// Begins to search. The answer goes to [`Controller::take_path`](super::Controller::take_path) with this round.
    /// Says whether the search could begin.
    fn search(&mut self, errand: &Errand, round: u32) -> bool;

    /// Brings a request up to date before the same way is searched for again, such as where it begins. Says whether
    /// that still makes sense.
    fn renew(&mut self, errand: &mut Errand) -> bool;

    /// Hears of a path before anybody else. [`Message::Renew`](super::messages::Message::Renew) says what for.
    fn accept(&mut self, errand: &Errand, course: &Course);
}

/// Who puts somebody elsewhere who does not get through. The meshes and the camera that [`Warp`] asks for are theirs.
pub trait Lifts {
    /// Lets [`Warp::next`] go on for a frame.
    fn next(&mut self, warp: &mut Warp, seconds: f32, angles: Vec3) -> Option<Arrival>;
}

/// What surrounds somebody. `A` are their animations, and `H` are the hands of the player.
pub struct Scene<'a, A, H> {
    /// The world close to them. What it says about others is not asked for, as the controller knows them itself.
    pub around: &'a mut dyn Around,
    /// Their animations.
    pub animations: &'a mut A,
    /// The hands that move them, if somebody plays them.
    pub hands: Option<&'a mut H>,
    /// Who finds paths.
    pub guides: &'a mut dyn Guides,
    /// Who puts them elsewhere.
    pub lifts: &'a mut dyn Lifts,
    /// Who else is there.
    pub crowd: &'a dyn Crowd<FormId>,
    /// The doors.
    pub doors: &'a dyn Doors,
    /// Where places are that are not loaded.
    pub places: &'a dyn Places,
    /// How much is loaded.
    pub cells: &'a dyn Surroundings,
    /// All settings.
    pub settings: &'a Settings,
}

/// All settings that matter for who moves.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    /// What the controller does by itself.
    pub control: ControlSettings,
    /// How they follow paths, and how they steer.
    pub follow: f4_navigation::follow::Settings,
    /// How they fly along a path.
    pub fly: FlySettings,
    /// How they turn while they fly.
    pub flight: FlightSettings,
    /// What they look at.
    pub gaze: GazeSettings,
    /// How they get around others.
    pub choice: ChoiceSettings,
    /// How they look out for others.
    pub others: OthersSettings,
    /// How they stay on the meshes.
    pub bounds: BoundsSettings,
    /// When they give up.
    pub progress: ProgressSettings,
    /// How much room they need.
    pub clearance: ClearanceSettings,
    /// How they go where a script says.
    pub order: OrderSettings,
    /// When they sprint.
    pub sprint: SprintSettings,
    /// How they climb stairs.
    pub stairs: StairSettings,
    /// How the hands of the player move them.
    pub player: PlayerSettings,
}

/// What comes out of a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// How they move by themselves, or with their animation.
    pub step: Step,
    /// How they are moved beside that.
    pub push: Push,
    /// Another direction that their legs have to blend into.
    pub blend: Option<Blend>,
    /// What is to be done, in this order.
    pub deeds: Vec<Deed>,
}

/// Something that a controller wants from others, and that does not have to wait for the end of the frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// Find the edges around them. The answer goes to [`Bounds::answer`](f4_navigation::avoid::bounds::Bounds::answer).
    Survey(Survey),
    /// Look whether something is in the way. The answer goes to
    /// [`Clearance::answer`](f4_navigation::avoid::clearance::Clearance::answer).
    Probe(Probe),
    /// Open a door.
    Open(Link<Any>),
    /// Begin or stop to sprint.
    Sprint(Change),
    /// Tell everybody to stay away from a place where they did not get through.
    Avoid(Trouble),
}

/// The world close to somebody, with the others whom they have to avoid.
#[derive(Debug)]
pub(super) struct AmongOthers<'a> {
    pub(super) around: &'a mut dyn Around,
    pub(super) balls: Vec<MovingBall>,
    pub(super) position: Vec3,
}

impl Around for AmongOthers<'_> {
    fn is_on(&self, footing: Footing) -> bool {
        self.around.is_on(footing)
    }

    fn has_others(&self) -> bool {
        !self.balls.is_empty()
    }

    fn seconds_to_others(&self, velocity: Vec3) -> Option<f32> {
        Obstacles { balls: &self.balls, outlines: &[] }.until_ball(self.position, velocity, false)
    }

    fn door_distance(&self, door: Link<Any>) -> f32 {
        self.around.door_distance(door)
    }

    fn door_heading(&self, door: Link<Any>) -> Option<f32> {
        self.around.door_heading(door)
    }

    fn look_along(&mut self, from: Vec3, to: Vec3, radius: f32) {
        self.around.look_along(from, to, radius);
    }

    fn sight(&mut self) -> Sight {
        self.around.sight()
    }
}
