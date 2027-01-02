//! Who flies lands for [`Land`](super::steps::Step::Land), while the player can see it. Creatures with wings do, and so do
//! vertibirds.

use f4_core::settings;
use f4_navigation::Facing;
use glam::Vec3;

use super::{
    deeds::Deed,
    going::{Goer, HeightOffset, Landing, Move, Pace, Search, Way},
    travel::{Goal, GoalKind},
};
use crate::{
    life::{Flight, Movement},
    packages::tree::walk::order::{Aim, Order, Where},
};

settings! {
    /// How people look for a place to land.
    pub struct LandingSettings {
        /// So near to the goal they begin to look for a place around it, in game units.
        near: f32 = Ini("fFlightLandingSearchStartDist:Pathfinding", 4096.0),
        /// How large the circle is in which they look at first, in game units.
        radius: f32 = Ini("fFlightLandingSearchRadiusBaseDefault:Pathfinding", 550.0),
        /// How often they try.
        attempts: i32 = Ini("iFlightLandingSearchMaxAttempts:Pathfinding", 5),
    }
}

impl LandingSettings {
    fn search(&self) -> Search {
        Search { radius: self.radius, attempts: self.attempts as u16 }
    }
}

/// How somebody is to land. The package says it, and remembers what was done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LandingPlan {
    /// Whether they land right below, wherever there is room. It is over once they have looked.
    pub searches_here: bool,
    /// Whether they look for room around the goal as soon as they are near. This is over then too.
    pub searches_near_goal: bool,
    /// Whether they may fly higher or lower on the way.
    pub offsets_height: bool,
    /// Whether they fall rather than land.
    pub crashes: bool,
}

/// Somebody who lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flyer {
    /// Where they are.
    pub place: Where,
    /// Whether and how they fly.
    pub flight: Flight,
    /// Whether the end of their way is where cells are loaded. Nothing if they have no way.
    pub end_is_loaded: Option<bool>,
    /// Whether they are on a way that ends with landing.
    pub is_landing: bool,
    /// Whether they were told already not to hover any more.
    pub stops_hovering: bool,
}

/// Where a package has somebody land.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LandingGoal {
    /// The place.
    pub place: Where,
    /// What is there, if it is not just a place.
    pub reference: Option<Goal>,
    /// Whether the room or world around that is loaded.
    pub is_loaded: bool,
    /// Which way to look there, if the place says so itself.
    pub heading: Option<f32>,
}

/// What somebody knows of the ground below.
pub trait Ground {
    /// The closest place on any navigation mesh, however high it is. With `walkable`, only where one can walk.
    fn closest(&self, place: Vec3, walkable: bool) -> Option<Vec3>;
    /// The height of the landscape, if there is any.
    fn height(&self, place: Vec3) -> Option<f32>;
}

/// Ways of who lands end as close to the goal as is usual.
const USUAL_RADIUS: f32 = -1.0;

impl Flyer {
    /// Goes on for a frame.
    pub fn land(&self, plan: &mut LandingPlan, goal: Option<&LandingGoal>, ground: &impl Ground, them: &mut impl Goer) {
        match self.flight {
            _ if plan.crashes => {
                if self.end_is_loaded == Some(false) {
                    them.go(Move::Die);
                }
            }
            Flight::Cruising => self.approach(plan, goal, ground, them),
            Flight::Hovering if !self.stops_hovering => them.go(Move::StopHovering),
            _ => {}
        }
        if matches!(self.flight, Flight::None | Flight::Perching) {
            them.act(Deed::GoOn(1));
        }
    }

    /// Looks for a way down.
    fn approach(&self, plan: &mut LandingPlan, goal: Option<&LandingGoal>, ground: &impl Ground, them: &mut impl Goer) {
        let settings = LandingSettings::default();
        let search = settings.search();
        let here = |position| Where { position, ..self.place };
        if plan.searches_near_goal
            && self.is_landing
            && let Some(LandingGoal { reference: Some(goal), is_loaded: true, .. }) = goal
        {
            let way = self.place.position - goal.place.position;
            if way.truncate().length() < settings.near {
                let position = ground.closest(goal.place.position, false).unwrap_or(goal.place.position);
                them.go(Move::LandAround { goal: here(position), search });
                glide(them);
                plan.searches_near_goal = false;
            }
        }
        if self.is_landing && !plan.searches_here {
            return;
        }
        let own = self.place.position;
        let mut landing = Landing::default();
        landing.height = Some(HeightOffset { is_used: plan.offsets_height, ..HeightOffset::USUAL });
        let mut aim = None;
        let place = if plan.searches_here {
            landing.search = Some(search);
            plan.searches_here = false;
            here(ground.closest(own, false).unwrap_or(own))
        } else if let Some(goal) = goal {
            let heading = match goal.reference {
                Some(reference) => {
                    landing.at = Some(reference.key);
                    landing.crashes = reference.kind == GoalKind::CrashMarker;
                    (reference.kind != GoalKind::Marker).then_some(reference.heading)
                }
                None => goal.heading,
            };
            aim = heading.map(|heading| Aim { at: Facing::Heading(heading), tolerance: Some(0.0) });
            goal.place
        } else {
            let closest = ground.closest(own, true).or_else(|| ground.closest(own, false));
            here(closest.unwrap_or_else(|| Vec3 { z: ground.height(own).unwrap_or(own.z), ..own }))
        };
        let order = Order { aim, flies: true, ..Order::new(place, USUAL_RADIUS) };
        them.go(Move::Go(Way { landing: Some(landing), ..Way::new(order) }));
        glide(them);
    }
}

/// Moves without hurry.
fn glide(them: &mut impl Goer) {
    /// How somebody walks. The lowest bit goes with each way to go.
    const WALK: Movement = Movement::WALKS.union(Movement::from_bits_retain(1));

    them.go(Move::Move { pace: Pace::As(WALK), may_always_run: true });
}
