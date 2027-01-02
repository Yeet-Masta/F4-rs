//! Where somebody can begin a path who gets up from furniture: where one of the animations for that ends.
//!
//! Most furniture can be left in several ways. The search for a path chooses among them, as it takes the start from
//! which the path is best. Some of these animations end with steps, so that somebody is already walking.

use f4_core::maths::rotation::{AngleOrder, from_angles, to_angles};
use f4_forms::navmesh::Place;
use f4_navigation::{Request, Start, follow::Manner};
use glam::{Mat3, Vec3, Vec3Swizzles};

use crate::movement::controller::Errand;

/// Where something is, and which way it looks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Post {
    /// The position.
    pub position: Vec3,
    /// The heading, in radians.
    pub heading: f32,
}

/// An animation for getting up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Exit {
    /// Where it ends, as seen from the place on the furniture.
    pub end: Vec3,
    /// How much it turns somebody around each axis, in radians.
    pub turn: Vec3,
    /// Whether it ends with steps.
    pub is_walking: bool,
}

/// Furniture that somebody uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat<'a> {
    /// Where the furniture is.
    pub furniture: Post,
    /// The cell around somebody.
    pub place: Place,
    /// The place on the furniture that they use, as seen from there.
    pub marker: Post,
    /// All animations for getting up from there that end somewhere.
    pub exits: &'a [Exit],
    /// Whether walls do not matter, as a keyword of the furniture says.
    pub leads_through_walls: bool,
}

/// A place where an animation ends, with the heading there.
#[derive(Clone, Copy, Debug)]
struct End {
    position: Vec3,
    heading: f32,
    is_walking: bool,
}

impl End {
    /// A start there. Who already walks goes on in the same direction.
    fn start(self, place: Place) -> Start {
        Start { position: self.position, place, heading: self.is_walking.then_some(self.heading) }
    }
}

impl Seat<'_> {
    /// Lets an errand begin where somebody can get up. `is_blocked` says whether something is between two positions for
    /// somebody as wide as they are. With `prefers_walking`, only animations with steps count if there is one that fits.
    ///
    /// If there is no way to get up, the goal only says in which direction they go.
    pub fn leave(&self, errand: &mut Errand, prefers_walking: bool, mut is_blocked: impl FnMut(Vec3, Vec3) -> bool) {
        let can_walk = self.exits.iter().any(|exit| exit.is_walking);
        let request = &mut errand.search.request;
        let tries: &[bool] = if prefers_walking && can_walk { &[true, false] } else { &[false] };
        let found = tries.iter().any(|&only_walking| self.find(request, only_walking, &mut is_blocked));
        if found {
            errand.task.start = request.start.position;
            errand.task.manner = Manner { needs_start: true, corrects_start: false, ..errand.task.manner };
        } else {
            errand.task.is_open = true;
        }
    }

    /// Puts all places where somebody can get up into a request. Says whether there is one.
    fn find(&self, request: &mut Request, only_walking: bool, is_blocked: &mut impl FnMut(Vec3, Vec3) -> bool) -> bool {
        let way = request.goal.position.xy() - request.start.position.xy();
        let (mut has_start, mut last_resort) = (false, None);
        for exit in self.exits {
            // Who would walk beyond the goal only does so if there is nothing else.
            let reach = exit.end.length() + request.goal.radius;
            let is_too_far = exit.is_walking && reach * reach >= way.length_squared();
            if is_too_far && has_start {
                continue;
            }
            let end = self.end(exit);
            let seat = self.furniture.apply(self.marker.position);
            let is_open = self.leads_through_walls || !is_blocked(seat, end.position);
            if !is_open || (only_walking && !exit.is_walking) {
                continue;
            }
            if is_too_far {
                last_resort = Some(end);
            } else if has_start {
                request.other_starts.push(end.start(self.place));
            } else {
                request.start = Start { heading: request.start.heading, ..end.start(self.place) };
                if exit.is_walking {
                    request.start.heading = Some(end.heading);
                }
                has_start = true;
            }
        }
        if let Some(end) = last_resort.filter(|_| !has_start) {
            let heading = if end.is_walking { Some(end.heading) } else { request.start.heading };
            request.start = Start { heading, ..end.start(self.place) };
            has_start = true;
        }
        has_start
    }

    /// Where an animation ends in the world.
    fn end(&self, exit: &Exit) -> End {
        let position = self.furniture.apply(self.marker.apply(exit.end));
        let rotation = self.furniture.rotation() * self.marker.rotation() * from_angles(AngleOrder::Xyz, exit.turn);
        End { position, heading: to_angles(AngleOrder::Zxy, &rotation).z, is_walking: exit.is_walking }
    }
}

impl Post {
    fn rotation(&self) -> Mat3 {
        Mat3::from_rotation_z(-self.heading)
    }

    /// The position in the world of something that is seen from here.
    fn apply(&self, position: Vec3) -> Vec3 {
        self.rotation() * position + self.position
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

    use f4_forms::{FormId, Link};
    use f4_navigation::{ClosedDoors, Destination, Moves};

    use super::*;
    use crate::{
        life::Flight,
        movement::{
            body::Nature,
            speed::pace::Quickness,
            travel::goer::{Goal, Goer, Rider},
        },
    };

    fn errand(goal: Vec3) -> Errand {
        let place = Place::Cell(Some(Link::new(FormId(0x900))));
        let goer = Goer {
            position: Vec3::new(1000.0, 0.0, 0.0),
            place,
            nature: Nature { walks: true, ..Nature::default() },
            moves: Moves::WALK,
            flight: Flight::default(),
            path_radius: 30.0,
            flight_radius: 30.0,
            height: 128.0,
            float_height: 0.0,
            angle_tolerance: None,
            opens_doors: true,
            pace: 1.0,
            quickness: Quickness { acceleration: 1.0, deceleration: 1.0, turning: 1.0 },
            rider: Rider::None,
            ignored_player: None,
            follows_player: false,
            exits: Vec::new(),
            tries: 3,
        };
        goer.errand(&Goal::new(goal, place), Vec::new())
    }

    /// A chair that looks to the east, with a seat 10 in front of its middle.
    fn leave(exits: &[Exit], goal: Vec3, prefers_walking: bool, wall: Option<f32>) -> Errand {
        let seat = Seat {
            furniture: Post { position: Vec3::new(1000.0, 0.0, 0.0), heading: FRAC_PI_2 },
            place: Place::Cell(None),
            marker: Post { position: Vec3::Y * 10.0, heading: 0.0 },
            exits,
            leads_through_walls: false,
        };
        let mut errand = errand(goal);
        seat.leave(&mut errand, prefers_walking, |from, to| {
            assert!((from - Vec3::new(1010.0, 0.0, 0.0)).length() < 0.01, "{from}");
            wall.is_some_and(|wall| to.x > wall)
        });
        errand
    }

    fn places(errand: &Errand) -> Vec<([f32; 2], Option<f32>)> {
        let request = &errand.search.request;
        let all = std::iter::once(&request.start).chain(&request.other_starts);
        let round = |number: f32| (number * 100.0).round() / 100.0 + 0.0;
        all.map(|start| ([round(start.position.x), round(start.position.y)], start.heading.map(round))).collect()
    }

    #[test]
    fn people_get_up_where_they_can() {
        assert_eq!(ClosedDoors::IfAllowed, errand(Vec3::ZERO).search.walker.closed_doors);
        let ahead = Exit { end: Vec3::Y * 50.0, turn: Vec3::ZERO, is_walking: false };
        let to_the_right = Exit { end: Vec3::X * 60.0, turn: Vec3::Z * FRAC_PI_4, is_walking: true };
        let exits = [ahead, to_the_right];
        let far = Vec3::new(5000.0, 0.0, 0.0);
        // To the right of who looks east is south, and there they look southeast.
        let south = ([1010.0, -60.0], Some(2.36));
        let east = ([1060.0, 0.0], None);
        let both = leave(&exits, far, false, None);
        assert_eq!(places(&both), [east, south]);
        assert_eq!(both.task.start, both.search.request.start.position);
        assert!(both.task.manner.needs_start && !both.task.manner.corrects_start && !both.task.is_open);
        assert_eq!(places(&leave(&exits, far, true, None)), [south]);
        // A wall in front leaves the other way.
        assert_eq!(places(&leave(&exits, far, false, Some(1030.0))), [south]);
        // Who only has steps, and not so far to go, takes them all the same.
        let close = Vec3::new(1040.0, 0.0, 0.0);
        assert_eq!(places(&leave(&exits, close, false, None)), [east]);
        assert_eq!(places(&leave(&exits[1..], close, false, None)), [south]);
        // There is no way at all.
        let stuck = leave(&exits, far, true, Some(0.0));
        assert_eq!(places(&stuck), [([1000.0, 0.0], None)]);
        assert!(stuck.task.is_open && !stuck.task.manner.needs_start);
        assert_eq!(Destination::new(far, Place::Cell(None)).radius, 35.0);
    }
}
