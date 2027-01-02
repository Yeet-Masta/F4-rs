//! What somebody asks for who wants to go somewhere: everything about them that the search for a path and the walk along
//! it depend on.

use f4_core::settings::settings;
use f4_forms::{FormId, navmesh::Place};
use f4_navigation::{
    Allowance, ClosedDoors, Destination, Facing, Hazard, Moves, Preference, Request, Start, Walker,
    avoid::others::{self, Courtesy},
    follow::{Manner, Task},
    walk::steering::Usual,
};
use glam::Vec3;

use crate::{
    life::{Flight, Interacting},
    movement::{
        agents::warp::Search,
        body::{Nature, is_airborne},
        controller::{Errand, Terms},
        speed::pace::Quickness,
    },
};

/// A place to go to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    /// The position.
    pub position: Vec3,
    /// The cell around it.
    pub place: Place,
    /// How close is close enough. Nothing if that is as usual.
    pub radius: Option<f32>,
    /// Which way they look there.
    pub heading: Option<f32>,
    /// How exactly, in radians. Nothing if that is as [usual](Goer::angle_tolerance).
    pub tolerance: Option<f32>,
}

impl Goal {
    /// Any place, where it does not matter which way they look.
    pub fn new(position: Vec3, place: Place) -> Self {
        Self { position, place, radius: None, heading: None, tolerance: None }
    }
}

/// How somebody can get along: a race can walk, fly and need much room, and somebody can swim if nothing forbids it.
pub fn moves(nature: Nature, may_swim: bool, needs_much_room: bool) -> Moves {
    let can = |can, moves| if can { moves } else { Moves::empty() };
    can(nature.walks, Moves::WALK)
        | can(may_swim, Moves::SWIM)
        | can(nature.flies, Moves::FLY)
        | can(nature.floats, Moves::FLOAT)
        | can(needs_much_room, Moves::LARGE)
}

/// How much room somebody needs on a path, out of their width.
pub fn path_radius(width: f32) -> f32 {
    /// What is left free on each side.
    const MARGIN: f32 = 5.0;
    width * 0.5 + MARGIN
}

/// Who rides on somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rider {
    /// Nobody.
    #[default]
    None,
    /// Somebody, but nobody knows who.
    Unknown,
    /// They.
    Known(FormId),
}

/// Whose keys open the doors on a way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys {
    /// Those of whoever goes. They take doors that are only the
    /// [last resort](f4_navigation::Passage::LastResort) only if there is hardly another way.
    Own,
    /// Those of the player, whom they follow. Then it does not matter which doors are a last resort.
    OfPlayer,
}

settings! {
    /// How paths are searched for, if nobody says anything else.
    pub struct SearchSettings {
        /// How often to try at most. The original also takes 0, which [`Request::tries`] does not.
        tries: u32 = Ini("iDefaultRetryCount:Pathfinding", 3),
    }
}

/// Somebody who wants to go somewhere.
///
/// For who rides, this is the mount, as that is who walks.
#[derive(Clone, Debug, PartialEq)]
pub struct Goer {
    /// Where they are.
    pub position: Vec3,
    /// The cell around that.
    pub place: Place,
    /// What their race says about how they get along.
    pub nature: Nature,
    /// How they can [move](moves).
    pub moves: Moves,
    /// Whether and how they fly.
    pub flight: Flight,
    /// How much room they need on the ground, as [`path_radius`] says.
    pub path_radius: f32,
    /// How much room they need in the air.
    pub flight_radius: f32,
    /// How tall they are.
    pub height: f32,
    /// How far above the ground they float, or 0.
    pub float_height: f32,
    /// How exactly their race looks where it has to, in degrees. Nothing if they have no race.
    pub angle_tolerance: Option<f32>,
    /// Whether their race opens doors.
    pub opens_doors: bool,
    /// How fast they go, where 1 is walking and 2 is running.
    pub pace: f32,
    /// How quickly they get faster, slower and turned.
    pub quickness: Quickness,
    /// Who rides on them.
    pub rider: Rider,
    /// The player, if they do not get out of the player's way.
    pub ignored_player: Option<FormId>,
    /// Whether they follow the player.
    pub follows_player: bool,
    /// Other places from which they can start, as they get up from furniture that has more than one exit.
    pub exits: Vec<Start>,
    /// How often the search for a path [tries](SearchSettings::tries) at most.
    pub tries: u16,
}

impl Goer {
    /// What they ask for to get to a goal, without going through `hazards`.
    pub fn errand(&self, goal: &Goal, hazards: Vec<Hazard>) -> Errand {
        /// So close is close enough, if nobody says anything else.
        const USUAL_RADIUS: f32 = 35.0;

        let radius = goal.radius.filter(|radius| *radius > 0.0).unwrap_or(USUAL_RADIUS);
        let facing = goal.heading.map(Facing::Heading);
        let destination = Destination { radius, facing, ..Destination::new(goal.position, goal.place) };
        let start = Start { position: self.position, place: self.place, heading: None };
        let preference = if self.nature.avoids_roads { Preference::Avoid } else { Preference::Seek };
        let request =
            Request { other_starts: self.exits.clone(), preference, hazards, ..self.request(start, destination) };
        let radius = if is_airborne(self.flight) { self.flight_radius } else { self.path_radius };
        let closed_doors = if self.opens_doors { ClosedDoors::IfAllowed } else { ClosedDoors::Avoid };
        let walker = Walker { radius, height: self.height, moves: self.moves, closed_doors };
        let task = Task {
            facing_tolerance: goal.tolerance.unwrap_or_else(|| self.usual_tolerance()),
            usual: Usual { pace: self.pace, acceleration: self.quickness.acceleration },
            deceleration: self.quickness.deceleration,
            radius,
            float_height: self.nature.floats.then_some(self.float_height),
            ..Self::any_task(self.position, destination)
        };
        Errand {
            search: Search { request, walker },
            task,
            others: others::Errand { courtesy: self.courtesy(), pace: Some(self.pace) },
            turn: Vec3::ONE,
            turn_acceleration: self.quickness.turning,
            terms: Terms::MAY_WARP,
        }
    }

    /// The same at another pace, which a script gives. Nothing if that is not between standing at 0 and walking at 1.
    pub fn errand_at(&self, goal: &Goal, pace: f32) -> Option<Errand> {
        if !(0.0..=1.0).contains(&pace) {
            return None;
        }
        let mut errand = self.errand(goal, Vec::new());
        errand.task.usual.pace = pace;
        errand.others.pace = Some(pace);
        // They also turn as slowly.
        errand.turn = Vec3::splat(pace);
        Some(errand)
    }

    /// What they ask for to stand still. They brake so many times as hard as usual.
    pub fn halt(&self, braking: f32) -> Errand {
        /// Nothing is to hold them up while they stop.
        const PACE: f32 = 2.0;

        let start = Start { position: self.position, place: self.place, heading: None };
        let goal = Destination { radius: f32::MAX, ..Destination::new(self.position, self.place) };
        let walker = Walker { moves: self.moves, ..Walker::default() };
        let task = Task {
            usual: Usual { pace: PACE, acceleration: self.quickness.acceleration },
            deceleration: self.quickness.deceleration * braking,
            ..Self::any_task(self.position, goal)
        };
        Errand {
            search: Search { request: self.request(start, goal), walker },
            task,
            others: others::Errand { courtesy: Courtesy::None, pace: Some(PACE) },
            turn: Vec3::ONE,
            turn_acceleration: self.quickness.turning,
            terms: Terms::MAY_WARP | Terms::STAYS_AS_IT_IS | Terms::IS_HALT,
        }
    }

    /// A request that says nothing else about the way.
    pub(super) fn request(&self, start: Start, goal: Destination) -> Request {
        Request { tries: self.tries, ..Request::new(start, goal) }
    }

    /// The task of anybody, before anything is known about them.
    pub(super) fn any_task(start: Vec3, goal: Destination) -> Task {
        Task {
            start,
            goal,
            is_open: false,
            is_soft: false,
            facing_tolerance: f32::MAX,
            end_pace: 0.0,
            usual: Usual { pace: 0.0, acceleration: 0.0 },
            deceleration: 0.0,
            radius: Walker::default().radius,
            float_height: None,
            cuts_corners: false,
            manner: Manner { corrects_start: true, ..Manner::default() },
        }
    }

    fn usual_tolerance(&self) -> f32 {
        /// Nobody has to look anywhere more exactly than this, in degrees.
        const LEAST: f32 = 1.0;
        self.angle_tolerance.map_or(f32::MAX, |degrees| degrees.max(LEAST).to_radians())
    }

    /// For whom they make way.
    fn courtesy(&self) -> Courtesy<FormId> {
        let rider = if let Rider::Known(rider) = self.rider { Some(rider) } else { None };
        let ignored: Vec<_> = rider.into_iter().chain(self.ignored_player).collect();
        if ignored.is_empty() { Courtesy::Usual } else { Courtesy::Except(ignored) }
    }

    /// Whose keys count on the way.
    pub fn keys(&self) -> Keys {
        if self.follows_player { Keys::OfPlayer } else { Keys::Own }
    }
}

/// How somebody comes to a halt. In each case they also do not want to sprint any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopping {
    /// They [brake](Goer::halt), if they [have to](has_to_brake).
    Brakes,
    /// They are nowhere, and only forget their path.
    ForgetsPath,
    /// They fly, or whom they ride does, and go on.
    FliesOn,
}

impl Stopping {
    /// How somebody does who is in a cell or not, and may ride on somebody.
    pub fn of(is_somewhere: bool, flight: Flight, mount: Option<Flight>) -> Self {
        if !is_somewhere {
            Self::ForgetsPath
        } else if is_airborne(flight) || mount.is_some_and(is_airborne) {
            Self::FliesOn
        } else {
            Self::Brakes
        }
    }
}

/// Whether somebody has to ask for a halt: they are on a way or want to move, and are not already stopping.
pub fn has_to_brake(now: Option<&Errand>, is_on_way: bool, wants_to_move: bool) -> bool {
    let stops = now.is_some_and(|errand| errand.terms.contains(Terms::IS_HALT));
    ((now.is_some() && is_on_way) || wants_to_move) && !stops
}

/// Whether somebody chooses among the [exits](Goer::exits) of what they use, as they begin a way from it.
pub fn leaves_by_exit(has_furniture: bool, interacting: Interacting, flight: Flight, is_near: bool) -> bool {
    has_furniture && interacting != Interacting::No && flight != Flight::Perching && is_near
}

/// Brings a request up to date before the same way is searched for again: it begins where somebody is now, in the
/// direction in which they move.
pub fn renew(errand: &mut Errand, position: Vec3, place: Place, heading: f32) {
    errand.search.request.start = Start { position, place, heading: Some(heading) };
    errand.task.start = position;
}

/// The same way again from where somebody is now, as if they had just asked for it.
#[must_use]
pub fn anew(errand: &Errand, position: Vec3, place: Place) -> Errand {
    let mut errand = errand.clone();
    let start = &mut errand.search.request.start;
    (start.position, start.place) = (position, place);
    errand.task.start = position;
    errand
}

/// A look at how somebody would get back from a goal to where the way there began. It counts cells that are only
/// loaded, and avoids nobody.
pub(super) fn way_back(goer: &Goer, errand: &Errand) -> Errand {
    let asked = &errand.search.request;
    let mut back = goer.errand(&Goal::new(asked.start.position, asked.start.place), Vec::new());
    let request = &mut back.search.request;
    (request.start.position, request.start.place) = (asked.goal.position, asked.goal.place);
    request.allowance |= Allowance::LOADED;
    back.task.start = asked.goal.position;
    back.others.courtesy = Courtesy::None;
    back
}
