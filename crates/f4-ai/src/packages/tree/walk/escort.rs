//! Somebody brings others to a place, and waits for those who fall behind.
//!
//! Everybody but the player gets a package to follow. Close to the player, the game measures now and then how long the
//! ways to the goal still are for both. Who is closer to it than the others, and too far away from them, waits.

mod company;
mod far;
mod near;

use f4_core::{random::Random, settings::settings};
use f4_world::ReferenceKey;

pub use self::company::Lead;
use super::order::{Aim, Curves, Order, Walker, WayKey, Where};
use crate::{
    life::Movement,
    packages::{
        places::{Area, Nearness, Surroundings},
        range::Moment,
        rules::flags::Speed,
        tree::Outcome,
    },
};

settings! {
    /// How people escort others.
    pub struct EscortSettings {
        /// From so many times the distance of the package on, somebody waits outdoors.
        wait_outdoors: f32 = Game("fAIEscortWaitDistanceExterior", 2.0),
        /// From how far away somebody waits in rooms.
        wait_indoors: f32 = Game("fAIEscortWaitDistanceInterior", 512.0),
        /// How much further away the others have to be if somebody still walks.
        slack: f32 = Game("fAIEscortHysteresisWidth", 50.0),
        /// For how many seconds somebody does not change their mind.
        delay: f32 = Game("fAIEscortStartStopDelayTime", 1.0),
    }
}

/// What a package says about escorting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inputs {
    /// How many are escorted. Without it, it is one.
    pub count: Option<u32>,
    /// From how far away somebody waits, in game units.
    pub wait_distance: Option<f32>,
    /// How far the others stay behind, at least and at most. Without it, it depends on how large the goal is.
    pub range: [Option<f32>; 2],
    /// Whether everybody rides.
    pub rides: bool,
    /// Whether somebody goes on roads and paths. Without it, they do.
    pub prefers_roads: Option<bool>,
    /// How much longer the own way can be than that of the player before somebody runs.
    pub run_distance: Option<f32>,
    /// How much longer the way of the player can be before somebody walks slowly.
    pub walk_distance: Option<f32>,
    /// The curves in which somebody goes.
    pub curves: Option<Curves>,
    /// How many seconds there are between two animations of who waits, at least and at most.
    pub waves: [Option<f32>; 2],
}

/// What somebody remembers who escorts others.
#[derive(Clone, Debug, PartialEq)]
pub struct Escort {
    /// Where they go.
    pub goal: Option<Area>,
    /// Whom they bring there.
    pub escorted: Vec<ReferenceKey>,
    /// The way that they have asked for.
    pub way: Option<WayKey>,
    /// Whether the ways to the goal are being measured.
    pub is_measuring: bool,
    /// For how many seconds they go on as they do now.
    pub delay: f32,
    /// When they make a sign to those whom they wait for.
    pub next_wave: Moment,
    /// How long their own way to the goal is, and the shortest one of the others.
    pub distances: [f32; 2],
    /// Whether they have begun.
    pub has_begun: bool,
    /// Whether they stay on roads and paths.
    pub prefers_roads: bool,
    /// Whether they wait for somebody.
    pub waits: bool,
    /// Whether they are there.
    pub has_arrived: bool,
    /// Whether everybody is there.
    pub is_done: bool,
}

impl Default for Escort {
    fn default() -> Self {
        Self {
            goal: None,
            escorted: Vec::new(),
            way: None,
            is_measuring: false,
            delay: 0.0,
            // They make none until they wait.
            next_wave: Moment::after(0.0, f32::MAX),
            distances: [0.0; 2],
            has_begun: false,
            prefers_roads: false,
            waits: false,
            has_arrived: false,
            is_done: false,
        }
    }
}

/// Somebody who is escorted, if they are still in the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Escorted {
    /// Where they are.
    pub place: Where,
    /// Whether they are the player.
    pub is_player: bool,
    /// Whether they are disabled.
    pub is_disabled: bool,
    /// Whether they are deleted.
    pub is_deleted: bool,
    /// Whether they already follow because of a package that the game has made for that.
    pub follows: bool,
    /// Whether they are on furniture, or on the way to it.
    pub is_on_furniture: bool,
}

/// The one who escorts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    /// Where they are.
    pub place: Where,
    /// Which way they look.
    pub heading: f32,
    /// Whether they are on furniture, or on the way to it.
    pub is_on_furniture: bool,
    /// Whether they are about to get up from it, or sit down.
    pub is_busy_with_furniture: bool,
    /// Whether they really get ahead.
    pub is_moving: bool,
    /// How they move if nothing else matters, close to the goal.
    pub usual_movement: Movement,
    /// How they move now.
    pub movement: Movement,
    /// The speed that their package wants, if it does.
    pub package_speed: Option<Speed>,
    /// Whether a script wants them to run.
    pub must_run: bool,
}

/// Somebody who can escort others.
pub trait Escorter: Walker {
    /// The person themselves.
    fn guide(&self) -> Guide;

    /// Somebody else, if they are still in the world.
    fn escorted(&self, person: ReferenceKey) -> Option<Escorted>;

    /// Lets somebody get up from furniture.
    fn let_get_up(&mut self, person: ReferenceKey);

    /// Gives somebody a package to follow until they are at the goal.
    fn lead(&mut self, person: ReferenceKey, lead: Lead);

    /// Lets somebody go whom they have led.
    fn release(&mut self, person: ReferenceKey);

    /// Notes whom the package is about.
    fn set_target(&mut self, target: ReferenceKey);

    /// Notes whether they escort the player.
    fn set_escorts_player(&mut self, escorts: bool);

    /// Tells scripts that they begin to wait for others, or that they stop to do so.
    fn tell_waits(&mut self, waits: bool);

    /// Notes that what the package wants is done.
    fn complete(&mut self);

    /// Begins to measure how long the ways to the goal are, for them and for somebody else, who have to get so close. Both
    /// ways have to be wide enough for both. Nothing for `radius` stands for any distance.
    fn measure(&mut self, other: ReferenceKey, goal: Where, radius: Option<f32>);

    /// What was measured, once both are known: the own way first. Nothing stands for no way.
    fn measured(&mut self) -> Option<[Option<f32>; 2]>;

    /// Begins to look for a way from where they will be in so many seconds, and takes it when it is found.
    fn go_soon(&mut self, order: &Order, seconds: f32) -> Option<WayKey>;

    /// Takes the way from [`go_soon`](Self::go_soon), if it was found by now.
    fn take_way(&mut self);

    /// Whether a way does not lead anywhere, as they only stop or turn for it. So it is without a way.
    fn is_only_turning(&self, way: Option<WayKey>) -> bool;

    /// How fast they are to be at the end of a way.
    fn end_pace(&self, way: WayKey) -> f32;

    /// Whether they get up with an animation, and not at once. That is so near the player, and a bit farther around: where
    /// the game still looks after them [often](crate::packages::choose::Closeness::is_near).
    fn gets_up_slowly(&self, is_near_player: bool) -> bool {
        is_near_player
    }

    /// Is on their feet at once if they sat or slept, without an animation.
    fn stand(&mut self);

    /// Does not look at anything special any more.
    fn look_ahead(&mut self);

    /// Ends an animation that has to end before they walk.
    fn end_idle(&mut self);

    /// Does what people do who cannot go on.
    fn be_blocked(&mut self);

    /// Makes a sign to somebody for whom they wait.
    fn wave(&mut self, person: ReferenceKey);

    /// How long the way to a place is by what is known of cells that are not loaded, from the person or from somebody else.
    fn rough_distance(&self, from: Option<ReferenceKey>, goal: Where) -> f32;
}

/// What surrounds somebody who escorts others, for a frame.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a, W> {
    /// The person.
    pub person: ReferenceKey,
    /// What the package says.
    pub inputs: &'a Inputs,
    /// Where everything is.
    pub world: &'a W,
    /// How long the frame takes, in seconds.
    pub seconds: f32,
    /// Whether they are so close to the player that it matters how they go.
    pub is_near_player: bool,
    /// The time on the clock of the AI, in seconds.
    pub now: f32,
    /// How near is near.
    pub nearness: &'a Nearness,
    /// The settings.
    pub settings: &'a EscortSettings,
}

/// Whom a package means by the input for those who are escorted.
#[derive(Clone, Debug, PartialEq)]
pub enum Targets {
    /// One of these, or several: they are on a list.
    List(Vec<Option<ReferenceKey>>),
    /// This one.
    One(Option<ReferenceKey>),
}

impl Escort {
    /// Escorts others for a frame. `goal` and `targets` are what the package means. They are asked for when somebody begins.
    pub fn go_on<W: Surroundings, E: Escorter>(
        &mut self,
        scene: &Scene<'_, W>,
        goal: impl FnOnce() -> Option<Area>,
        targets: impl FnOnce() -> Targets,
        escorter: &mut E,
        random: &mut Random,
    ) -> Outcome {
        if self.is_done {
            return Outcome::Succeeded;
        }
        let begin = |escort: &mut Self, escorter: &mut E| escort.begin(scene, goal, targets, escorter);
        if scene.is_near_player {
            self.go_on_near(scene, begin, escorter, random)
        } else {
            self.go_on_far(scene, begin, escorter)
        }
    }

    /// Ends it, whether it was finished or not.
    pub fn stop(&mut self, escorter: &mut impl Escorter) {
        if self.waits {
            escorter.tell_waits(false);
        }
        escorter.set_escorts_player(false);
        for person in self.escorted.drain(..) {
            if escorter.escorted(person).is_some_and(|escorted| !escorted.is_disabled && escorted.follows) {
                escorter.release(person);
            }
        }
    }

    /// The goal, if it is still there.
    pub(super) fn goal(&self, world: &impl Surroundings) -> Option<&Area> {
        self.goal.as_ref().filter(|area| area.is_valid(world))
    }

    /// Where the goal is, and how close somebody has to get.
    fn place_of_goal(&mut self, world: &impl Surroundings) -> Option<(Where, f32)> {
        let area = self.goal.as_mut()?;
        let position = area.find_position(world)?;
        let space = area.spot(world).and_then(|spot| spot.space);
        Some((Where { position, space }, area.radius(world)))
    }

    /// What is asked for the way to the goal.
    fn order<W: Surroundings>(&self, goal: Where, radius: f32, escorts_player: bool, scene: &Scene<'_, W>) -> Order {
        let area = self.goal.as_ref();
        let aim = area.filter(|area| area.turns_at_end(scene.world)).map(|area| Aim {
            at: f4_navigation::Facing::Heading(area.heading(scene.world)),
            tolerance: Some(area.angle_tolerance(scene.nearness)),
        });
        Order { aim, waits_for_player: escorts_player, prefers_roads: self.prefers_roads, ..Order::new(goal, radius) }
    }
}
