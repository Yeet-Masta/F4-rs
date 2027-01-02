//! Somebody goes from one marker to the next, and stays at each for a while.
//!
//! Who does not stop at a marker does not slow down there either. For that, the way behind it has to be ready in time, and
//! it has to begin in the direction in which the one before ends. Both are looked for while they are still on the way.

mod ahead;
mod far;
mod near;
mod point;

use f4_core::settings::settings;
use f4_navigation::Path;
use f4_world::ReferenceKey;

pub use self::{
    ahead::{Ahead, Sought},
    point::Post,
};
use super::{
    follow::SearchKey,
    order::{Order, Walker, WayKey, Where},
    route::{Posts, Route, Stage},
};
use crate::{
    life::{Flight, Movement},
    packages::{
        places::{Kind, Nearness, Surroundings},
        tree::{Outcome, Turn},
    },
};

settings! {
    /// How people patrol.
    pub struct PatrolSettings {
        /// How much further away from a point somebody can be and still count as being there.
        slack: f32 = Game("fAIPatrolHysteresisWidth", 25.0),
        /// For how many seconds somebody stays at furniture, if neither it nor the package says it.
        seconds_at_furniture: f32 = Game("fAIPatrolMinSecondsAtNormalFurniture", 0.0),
        /// How exactly somebody looks where an idle marker does, in degrees.
        marker_angle: f32 = Game("fIdleMarkerAngleTolerance", 1.0),
    }
}

/// What a package says about a patrol.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inputs {
    /// How close to a point is close enough, in game units.
    pub radius: Option<f32>,
    /// Whether the patrol goes on forever.
    pub repeats: bool,
    /// Whether it begins at the nearest point, and not at the first.
    pub starts_near: bool,
    /// Whether they ride.
    pub rides: bool,
    /// Whether they go straight from point to point, without looking for a way.
    pub goes_straight: bool,
    /// For how many seconds they stay at points that do not say it themselves.
    pub seconds_at_points: Option<f32>,
}

/// What somebody remembers who is on patrol.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Patrol {
    /// How close to a point is close enough, in game units. Some points need more.
    pub radius: f32,
    /// The points.
    pub route: Route,
    /// The way that they have asked for.
    pub way: Option<WayKey>,
    /// The way behind the next point.
    pub ahead: Ahead,
    /// Whether they do not stop at the next point.
    pub passes: bool,
    /// Whether they are at the end.
    pub is_done: bool,
    /// Whether they are to take off as soon as they can.
    pub takes_off: bool,
    /// Whether they do something at an idle marker.
    pub uses_marker: bool,
    /// Whether they are about to use the furniture at a point.
    pub sits_down: bool,
}

/// Somebody on patrol.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sentry {
    /// Where they are.
    pub place: Where,
    /// In which direction they move, or look if they stand.
    pub heading: f32,
    /// Whether anything keeps them from moving.
    pub can_move: bool,
    /// Whether they are on furniture, or on the way to it.
    pub is_on_furniture: bool,
    /// Whether they are on it, or about to be: they approach it, they use it or they get up.
    pub is_busy_with_furniture: bool,
    /// Whether they sit or lie on it, or wait for the animation that begins it.
    pub is_seated: bool,
    /// The furniture that they are on.
    pub furniture: Option<ReferenceKey>,
    /// The furniture that they use or go to.
    pub chosen_furniture: Option<ReferenceKey>,
    /// Whether and how they fly.
    pub flight: Flight,
    /// Whether their race flies.
    pub is_flier: bool,
    /// Whether they could take off now.
    pub can_take_off: bool,
    /// Whether they can be seen, as their model is loaded.
    pub has_model: bool,
    /// Whether they are deleted.
    pub is_deleted: bool,
    /// Whether they float in the water or the air.
    pub floats: bool,
    /// Whether they look at anything special.
    pub looks_at_something: bool,
    /// Whether their package has animations for when they stand.
    pub has_idles: bool,
    /// Whether their package says how fast they are.
    pub package_has_speed: bool,
}

impl Sentry {
    /// Whether they are in the air.
    fn is_flying(&self) -> bool {
        !matches!(self.flight, Flight::None | Flight::Perching)
    }

    /// Whether they are in the air, and not just flying along.
    fn is_taking_off_or_landing(&self) -> bool {
        self.is_flying() && self.flight != Flight::Cruising
    }
}

/// Somebody who can be on patrol.
pub trait Patroller: Walker + Posts {
    /// The person themselves.
    fn sentry(&self) -> Sentry;

    /// A point of the patrol, if it is still in the world.
    fn post(&self, point: ReferenceKey) -> Option<Post>;

    /// What was asked for a way.
    fn order(&self, way: WayKey) -> Option<Order>;

    /// Asks for a way like [`Walker::go`]. If that cannot be, there is also a key, but for a way on which they never are.
    fn ask(&mut self, order: &Order) -> WayKey;

    /// Notes what the package is about.
    fn set_target(&mut self, target: ReferenceKey);

    /// Whether there may be another search for a way in this frame, or the player sleeps.
    fn may_set_out(&mut self) -> bool;

    /// Counts a search for a way.
    fn count_search(&mut self);

    /// Changes how fast they are at the end of a way.
    fn set_end_pace(&mut self, way: WayKey, pace: f32);

    /// The pace that belongs to how they move now, where 1 is walking and 2 is running.
    fn pace(&self) -> f32;

    /// How they move at such a distance from the goal. `radius` is how close is close enough.
    fn movement_for(&self, distance_squared: f32, radius: f32) -> Movement;

    /// Whether the way that they are on is still good.
    fn is_way_valid(&self) -> bool;

    /// Begins to look for a way, while they are still on another one.
    fn prepare(&mut self, order: &Order) -> SearchKey;

    /// The next answer to such a search, with the way, if one was found.
    fn answer(&mut self) -> Option<(SearchKey, Option<Path>)>;

    /// Gives up all such searches. Their answers do not matter any more.
    fn cancel_searches(&mut self);

    /// Goes another way from now on.
    fn change_to(&mut self, order: Order, path: Option<Path>) -> WayKey;

    /// Does not look at anything special any more.
    fn look_ahead(&mut self);

    /// Lets them do something as soon as they stand, without a pause before.
    fn forget_pause(&mut self);

    /// Does not look for another animation while they stand.
    fn keep_idle(&mut self);

    /// Chooses an idle marker. [`Self::use_marker`] is about this one until they leave it.
    fn begin_marker(&mut self, marker: ReferenceKey);

    /// Does for a frame what the idle marker says.
    fn use_marker(&mut self);

    /// Ends what they do at an idle marker.
    fn leave_marker(&mut self);

    /// Begins to use furniture. [`Self::go_on_sitting_down`] has to follow in each frame until they are on it.
    fn sit_down(&mut self, furniture: ReferenceKey);

    /// Goes on to use furniture after loading. What was saved of it is there already.
    fn sit_down_again(&mut self, furniture: ReferenceKey);

    /// Goes on with that for a frame.
    fn go_on_sitting_down(&mut self);

    /// Takes off.
    fn take_off(&mut self);

    /// Lands at a point, with an animation.
    fn land_at(&mut self, point: ReferenceKey);

    /// Is on the ground at once.
    fn stop_flying(&mut self);

    /// How fast they are, in game units for each second.
    fn speed(&self) -> f32;

    /// How long the way to a point is through doors, if there is one.
    fn distance_through_doors(&self, point: ReferenceKey) -> Option<f32>;

    /// Puts them at a point, with everybody who follows them. Says whether they are still there then.
    fn warp_to(&mut self, point: ReferenceKey) -> bool;

    /// Goes straight from point to point, and leaves out those that are gone. Nothing if that cannot be.
    fn go_straight(&mut self, points: &[ReferenceKey]) -> Option<WayKey>;
}

/// What surrounds somebody on patrol, for a frame.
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
    /// How long it is since the game has last looked after them, in seconds. This matters far away from the player.
    pub seconds_since: f32,
    /// For how many seconds of the game the player sleeps or waits. Zero if they do not.
    pub player_sleeps: u32,
    /// Whether they are so close to the player that it matters how they go.
    pub is_near_player: bool,
    /// How near is near.
    pub nearness: &'a Nearness,
    /// The settings.
    pub settings: &'a PatrolSettings,
}

/// A frame of somebody on patrol.
pub(super) struct Visit<'a, W, P> {
    pub scene: &'a Scene<'a, W>,
    pub patroller: &'a mut P,
    pub outcome: Outcome,
}

impl Patrol {
    /// Patrols for a frame. `first` is the first point, and is asked for when somebody begins.
    pub fn go_on<W: Surroundings, P: Patroller>(
        &mut self,
        scene: &Scene<'_, W>,
        first: impl FnOnce() -> Option<ReferenceKey>,
        turn: &mut Turn,
        patroller: &mut P,
    ) -> Outcome {
        let mut visit = Visit { scene, patroller, outcome: Outcome::Continues };
        if scene.inputs.goes_straight {
            if !self.is_done {
                self.go_on_straight(&mut visit, first);
            }
        } else if scene.is_near_player {
            self.go_on_near(&mut visit, first, turn);
        } else if !self.is_done {
            self.go_on_far(&mut visit, first);
        }
        visit.outcome
    }

    /// Ends it, whether it was finished or not. Their point is still theirs then, until [`Route::give_back`].
    pub fn stop(&mut self, patroller: &mut impl Patroller) {
        let sentry = patroller.sentry();
        if sentry.is_flier && self.takes_off && sentry.has_model {
            self.takes_off = false;
            patroller.take_off();
            self.way = None;
        }
    }

    /// Goes on with a patrol from a save, once everything is loaded.
    pub fn after_loading(&mut self, patroller: &mut impl Patroller) {
        self.route.after_loading(patroller);
        self.ahead.after_loading(patroller);
        if self.sits_down {
            let post = self.route.current().and_then(|point| Some((point, patroller.post(point)?)));
            match post.filter(|(_, post)| post.kind == Kind::Furniture) {
                Some((point, _)) => patroller.sit_down_again(point),
                None => self.sits_down = false,
            }
        }
    }

    /// Finds the points, and begins with the first one. If there are none, it fails.
    pub(super) fn begin<W: Surroundings, P: Patroller>(
        &mut self,
        visit: &mut Visit<'_, W, P>,
        first: impl FnOnce() -> Option<ReferenceKey>,
    ) {
        if self.route.has_points() {
            return;
        }
        let Visit { scene, patroller, outcome } = visit;
        let pace = patroller.way().and_then(|way| patroller.order(way)).map_or(0.0, |order| order.end_pace);
        self.passes = pace > 0.0;
        if let Some(first) = first().filter(|&first| patroller.is_there(first)) {
            let near = scene.inputs.starts_near.then(|| patroller.sentry().place.space);
            self.route.begin(first, scene.inputs.repeats, near, *patroller);
        }
        if self.route.has_points() {
            self.radius = scene.inputs.radius.unwrap_or(0.0);
        } else {
            *outcome = Outcome::Failed;
        }
    }

    /// Goes straight from point to point, until the end is reached. Then it begins again, if the patrol goes on forever.
    fn go_on_straight<W: Surroundings, P: Patroller>(
        &mut self,
        visit: &mut Visit<'_, W, P>,
        first: impl FnOnce() -> Option<ReferenceKey>,
    ) {
        let is_own_way = self.way.is_some() && visit.patroller.way() == self.way;
        if !is_own_way || visit.patroller.on_way().is_done {
            if is_own_way && !visit.scene.inputs.repeats {
                self.is_done = true;
                visit.outcome = Outcome::Succeeded;
            } else {
                if is_own_way {
                    self.route.stage = Stage::Begins;
                }
                self.begin_straight(visit, first);
            }
        }
        visit.patroller.set_movement(Movement::WALKS, true);
    }

    fn begin_straight<W: Surroundings, P: Patroller>(
        &mut self,
        visit: &mut Visit<'_, W, P>,
        first: impl FnOnce() -> Option<ReferenceKey>,
    ) {
        if self.route.stage != Stage::Begins {
            return;
        }
        self.begin(visit, first);
        let Some(start) = self.route.points().first().and_then(|&start| visit.patroller.post(start)) else { return };
        if start.place.space == visit.patroller.sentry().place.space {
            self.route.stage = Stage::Travels;
            self.way = visit.patroller.go_straight(self.route.points()).or(self.way);
        }
    }
}
