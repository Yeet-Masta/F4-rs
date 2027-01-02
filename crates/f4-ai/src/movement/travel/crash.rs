//! Falling out of the sky: who cannot fly any more glides straight down to the ground near the player.

use f4_navigation::{
    Destination, Footing, Outcome, Path, PathPoint, Request, Start, Stop, Walker,
    avoid::others::{self, Courtesy},
    follow::{Course, Task},
    walk::steering::Usual,
};
use f4_save::actor::Attention;
use glam::{Vec2, Vec3};

use super::{
    flight::{Journey, Maneuver},
    goer::Goer,
};
use crate::movement::{
    agents::warp::Search,
    controller::{Errand, Terms},
};

/// What comes of falling out of the sky. They also stop to fight and ignore fights from then on, and things that fly do
/// not touch their body differently from others any more.
#[derive(Clone, Debug, PartialEq)]
pub struct Crash {
    /// Whether they get a package for landing, as they belong to the sky.
    pub gets_package: bool,
    /// Whether they forget the path that they had, as it was for landing already.
    pub forgets_path: bool,
    /// What they go for.
    pub errand: Errand,
    /// The way down, which nobody has to search for.
    pub course: Course,
}

/// Where the player is, as far as it matters for who falls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    /// Where the player is.
    pub player: Vec3,
    /// The corner of the cell in which the player is.
    pub corner: Option<Vec2>,
}

/// Whether somebody can fall: if they are near, and do not land already.
pub fn can_fall(attention: Option<Attention>, lands_already: Option<bool>) -> bool {
    matches!(attention, Some(Attention::High | Attention::MiddleHigh)) && lands_already == Some(false)
}

/// Lets somebody fall. `radius` is half of how wide they are, `is_in_sky` says whether they belong to the sky, and `land`
/// how high the ground is at a position.
pub fn fall(
    goer: &Goer,
    radius: f32,
    is_in_sky: bool,
    now: Option<&Journey>,
    site: Site,
    land: impl Fn(Vec3) -> Option<f32>,
) -> Crash {
    let above = site.corner.map_or(site.player, |corner| corner.extend(site.player.z));
    let ground = above.with_z(land(above).unwrap_or(above.z));
    let lands = now.is_some_and(|now| matches!(now.maneuver, Some(Maneuver::Land { .. })));
    Crash {
        gets_package: is_in_sky,
        forgets_path: is_in_sky && lands,
        errand: errand(goer, radius, ground),
        course: straight(goer, ground),
    }
}

fn errand(goer: &Goer, radius: f32, ground: Vec3) -> Errand {
    /// As fast as they can fly without hurry, and that is also how fast they are at the ground.
    const PACE: f32 = 2.0;
    const END_PACE: f32 = 1.0;

    let start = Start { position: goer.position, place: goer.place, heading: None };
    let radius = if radius > 0.0 { radius } else { f32::MAX };
    let goal = Destination { radius, is_halt: false, ..Destination::new(ground, goer.place) };
    let walker = Walker { radius: goer.flight_radius, height: goer.height, ..Walker::default() };
    let task = Task {
        end_pace: END_PACE,
        usual: Usual { pace: PACE, acceleration: goer.quickness.acceleration },
        deceleration: goer.quickness.deceleration,
        radius: goer.flight_radius,
        ..Goer::any_task(goer.position, goal)
    };
    Errand {
        search: Search { request: Request::new(start, goal), walker },
        task,
        others: others::Errand { courtesy: Courtesy::Usual, pace: Some(PACE) },
        turn: Vec3::ONE,
        turn_acceleration: goer.quickness.turning,
        terms: Terms::MAY_WARP,
    }
}

/// A path that leads straight to a place.
fn straight(goer: &Goer, to: Vec3) -> Course {
    let ends = [goer.position, to];
    let stop = |position| Stop { position, place: goer.place, mesh: None, triangle: None, is_exact: true, door: None };
    let point = |position| PathPoint {
        footing: Footing::Unknown,
        position,
        tangent: Vec3::ZERO,
        is_in_water: false,
        action: None,
        is_not_loaded: false,
    };
    Course::from(Path {
        stops: ends.map(stop).into(),
        loaded: Some(0..=1),
        points: ends.map(point).into(),
        outcome: Outcome::Complete,
    })
}
