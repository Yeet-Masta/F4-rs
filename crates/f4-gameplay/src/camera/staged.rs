//! The views that show [shots](super::shot): those of V.A.T.S. and of dialogues.
//!
//! In V.A.T.S., the camera also turns around what a shot is at, to where nothing is between the two. It finds that by
//! moving twenty balls from there towards itself and to its sides.

use f4_core::{
    maths::{AngleOrder, direction, rotation},
    settings::settings,
};
use glam::{Mat3, Quat, Vec2, Vec3};

use super::{Eye, Moment, looking_along, shot::Anchor, shot::Person, spring::Spring, walls::Walls};

settings! {
    /// How the camera moves out of walls in V.A.T.S.
    pub struct StagedSettings {
        /// How high above the feet of somebody the camera looks for walls, at least.
        min_height: f32 = Ini("fCameraCasterMinTargetHeight:Camera", 30.0),
        /// How fast the camera comes back out to where it was before a wall.
        spring: f32 = Game("fVATSCameraCasterSpringStrength", 10.0),
        /// How fast it turns to where nothing is in the way.
        turn_spring: f32 = Ini("fCameraCollisionRigSpring:Camera", 30.0),
        /// The radius of the balls that look for that.
        radius: f32 = Ini("fCameraCollisionRigSphereRadius:Camera", 12.0),
        /// How far they go at most.
        length: f32 = Ini("fCameraCollisionRigCastLength:Camera", 150.0),
    }
}

/// A shot as the camera shows it in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Staged {
    /// Where the camera is. Without, it stays where it was.
    pub position: Option<Vec3>,
    /// How wide one sees in such a place, in degrees. Without, it is as always.
    pub width: Option<f32>,
    /// What it looks at.
    pub target: Vec3,
    /// How it is turned from there, as pitch, roll and heading.
    pub angles: Vec3,
    /// What the shot is at, with where that is and whose it is.
    pub stands_at: Option<(Anchor, Vec3, Option<Person>)>,
    /// Where the thing that the shot looks at is.
    pub looks_at: Option<Vec3>,
    /// Whether the shot is one that a scene asks for, and not one for those who speak. Such a shot goes through walls.
    pub is_event: bool,
    /// Whether the player can turn the camera now.
    pub is_steered: bool,
}

/// Twenty balls in four rows, which look for a way where nothing is between the camera and somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Search {
    /// Which ways are free, if that was looked for since the last answer.
    free: Option<[[bool; 5]; 4]>,
    /// How far the camera is turned: to the side and down.
    turn: Spring<Vec2>,
}

impl Search {
    /// The angles of a ball, to the side and down.
    fn angles(row: usize, column: usize) -> Vec2 {
        const APART: Vec2 = Vec2::new(24.0, 15.0);
        let from_middle = Vec2::new(column as f32 - 2.0, row as f32 - 1.5);
        (from_middle * APART).map(f32::to_radians)
    }

    /// How far the camera is to be turned now. What was found counts only once.
    fn answer(&mut self, settings: &StagedSettings, seconds: f32) -> Vec2 {
        if let Some(free) = self.free.take() {
            let balls = free.iter().enumerate().flat_map(|(row, balls)| {
                balls
                    .iter()
                    .enumerate()
                    .filter(|(_, is_free)| **is_free)
                    .map(move |(column, _)| Self::angles(row, column))
            });
            let count = balls.clone().count();
            let goal = if count == 0 { Vec2::ZERO } else { balls.sum::<Vec2>() / count as f32 };
            self.turn.strength = settings.turn_spring;
            self.turn.follow(goal, seconds);
        }
        self.turn.position
    }

    /// Looks for free ways from `from` to `to` and beside that.
    fn look(&mut self, settings: &StagedSettings, walls: &dyn Walls, shot: &Staged, from: Vec3, to: Vec3) {
        let way = to - from;
        let length = way.length().min(settings.length);
        let middle = turned_along(way, Vec2::ZERO);
        let owner = shot.stands_at.and_then(|(anchor, _, person)| anchor.owner().filter(|_| person.is_some()));
        self.free = Some(std::array::from_fn(|row| {
            std::array::from_fn(|column| {
                let Vec2 { x, y } = Self::angles(row, column);
                let aside = rotation::from_angles(AngleOrder::Zxy, Vec3::new(y, 0.0, x));
                let goal = from + middle * (aside * Vec3::Y) * length;
                walls.is_way_free(from, goal, settings.radius, owner)
            })
        }));
    }
}

/// The view of a shot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Stage {
    /// Where the shot has the camera.
    pub position: Vec3,
    angles: Vec3,
    /// Whether the view was one of those from the player's own head before.
    pub follows_first_person: bool,
    search: Search,
    /// How far walls push the camera towards what it is at.
    pushed: Spring<f32>,
    last_at: Option<Anchor>,
}

impl Stage {
    /// Begins the view for V.A.T.S.
    pub fn begin(&mut self) {
        *self = Self { position: self.position, angles: self.angles, ..Self::default() };
    }

    fn take(&mut self, moment: &mut Moment<'_>) {
        let Some(shot) = moment.frame.shot else { return };
        self.angles = shot.angles;
        if let Some(position) = shot.position {
            self.position = position;
            moment.fov.world = shot.width.unwrap_or(moment.settings.widths.world);
        }
    }

    /// How the camera is turned.
    fn turn(&self, target: Vec3) -> Mat3 {
        looking_along(-direction(self.position - target)) * rotation::from_angles(AngleOrder::Zxy, self.angles)
    }

    /// Where the camera is without any walls.
    pub fn eye(&self, moment: &Moment<'_>) -> Eye {
        let target = moment.frame.shot.map_or(moment.frame.watched, |shot| shot.target);
        Eye { position: self.position, turn: Quat::from_mat3(&self.turn(target)) }
    }

    /// Lets a frame pass in V.A.T.S.
    pub fn update_vats(&mut self, moment: &mut Moment<'_>) -> Eye {
        self.take(moment);
        let settings = &moment.settings.staged;
        let seconds = moment.frame.real_seconds;
        let Eye { turn, .. } = self.eye(moment);
        let shot = moment.frame.shot.copied().unwrap_or_default();
        let start = shot.stands_at.map_or(self.position, |(_, place, person)| height_above(settings, place, person));
        let at = shot.stands_at.map(|(anchor, ..)| anchor);
        if at != self.last_at {
            self.search.turn = Spring::default();
        }
        self.last_at = at;

        let aside = self.search.answer(settings, seconds);
        self.search.look(settings, moment.walls, &shot, start, self.position);
        let way = self.position - start;
        let goal = start + turned_along(way, aside) * (Vec3::Y * way.length());
        let mut position = goal;
        let (_, person) = moment.keep_out_of_walls(start, &mut position, None);
        moment.fade_who_is_close(position, person, false);

        let pushed = (position - goal).length();
        self.pushed.strength = moment.settings.staged.spring;
        if pushed > self.pushed.position {
            self.pushed.position = pushed;
        } else {
            self.pushed.follow(pushed, seconds);
        }
        let position = goal + (start - goal).normalize_or_zero() * self.pushed.position;
        // The original does not turn the camera at all if the shot is about nothing.
        let Some(watched) = shot.looks_at.or(shot.stands_at.map(|(_, place, _)| place)) else {
            return Eye { position, turn: moment.last_eye.turn };
        };
        let (before, after) = (angles_of(watched - self.position), angles_of(watched - position));
        let Vec2 { x, y } = (after - before).map(within_half_turn);
        let change = rotation::from_angles(AngleOrder::Zxy, Vec3::new(-y, 0.0, x));
        Eye { position, turn: Quat::from_mat3(&(Mat3::from_quat(turn) * change)) }
    }

    /// Lets a frame pass in a dialogue. Without a shot, the camera does not move at all.
    pub fn update_dialogue(&mut self, moment: &mut Moment<'_>) -> Option<Eye> {
        let shot = moment.frame.shot?;
        if shot.is_steered {
            moment.update_looking(None);
        }
        self.take(moment);
        if !shot.is_event
            && let Some((_, place, Some(person))) = shot.stands_at
        {
            let start = person.eye_height.map_or(place, |height| person.position + Vec3::Z * height);
            let (_, close) = moment.keep_out_of_walls(start, &mut self.position, None);
            moment.fade_who_is_close(self.position, close, false);
        }
        let Eye { position, turn } = self.eye(moment);
        Some(Eye { position, turn: moment.shake() * turn })
    }
}

/// From where V.A.T.S. looks for walls: not below a height above the feet of whoever it is at.
fn height_above(settings: &StagedSettings, place: Vec3, person: Option<Person>) -> Vec3 {
    let Some(person) = person else { return place };
    match person.up {
        Some(up) => place + up * (settings.min_height - (place - person.position).dot(up)).max(0.0),
        None => place.with_z(place.z.max(person.position.z + settings.min_height)),
    }
}

/// The heading and the pitch of a direction.
pub(super) fn angles_of(way: Vec3) -> Vec2 {
    Vec2::new(way.x.atan2(way.y), way.z.atan2(way.truncate().length()))
}

/// A rotation that looks along a way, turned aside and down.
fn turned_along(way: Vec3, aside: Vec2) -> Mat3 {
    let Vec2 { x: heading, y: pitch } = angles_of(way);
    rotation::from_angles(AngleOrder::Zxy, Vec3::new(aside.y - pitch, 0.0, heading + aside.x))
}

pub(super) fn within_half_turn(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let angle = if angle < -PI { angle + TAU } else { angle };
    if angle > PI { angle - TAU } else { angle }
}
