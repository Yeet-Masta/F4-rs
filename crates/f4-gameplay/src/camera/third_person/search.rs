//! Keeping the view from behind out of walls.
//!
//! Besides what is straight in the way, the camera looks for walls beside it: a few rays in random directions, in each
//! frame in which it moved. So it comes closer before a corner gets between it and the player.

use std::f32::consts::PI;

use f4_core::maths::{AngleOrder, direction, rotation};
use glam::Vec3;

use super::ThirdPerson;
use crate::camera::{Moment, View, wrapped};

/// What is known about walls beside the camera.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Search {
    /// The direction from the one followed to the camera, when it last looked around.
    way: Vec3,
    /// The point of a wall that mattered most.
    hit: Vec3,
    /// The direction to it.
    hit_direction: Vec3,
    /// How far away the camera was after the last frame.
    distance: f32,
    /// The heading at that time.
    yaw: f32,
}

impl Search {
    /// Forgets the walls of another place.
    pub fn forget(&mut self) {
        self.hit = Vec3::ZERO;
        self.hit_direction = Vec3::X;
    }
}

/// How far the camera can be for a point of a wall: nearer if the point is close to its way.
fn distance_for(hit: Vec3, from: Vec3, camera: Vec3, way: Vec3, distance: f32) -> f32 {
    /// How far the camera stays from walls.
    const MARGIN: f32 = 15.0;
    /// How much less a wall matters for each unit that it is beside the way.
    const BESIDE: f32 = 1.7;

    let line = camera - from;
    let part = ((hit - from).dot(line) / line.length_squared()).clamp(0.0, 1.0);
    let nearest = from + line * part;
    let beside = (hit - nearest).length();
    let ahead = direction(hit - from).dot(way).max(0.0);
    let past_margin = if beside >= MARGIN { beside - MARGIN } else { 0.0 };
    ((nearest - from).length() - MARGIN) * ahead + (1.0 - ahead) * distance + past_margin * BESIDE
}

impl ThirdPerson {
    /// Looks for walls around the way from `from` to the camera, and gives how far along it the camera can go and
    /// that place. There is none if nothing is in its way.
    fn search_walls(&mut self, moment: &mut Moment<'_>, from: Vec3) -> Option<(f32, Vec3)> {
        const RAYS: usize = 3;
        /// How much farther than the camera the rays go.
        const BEYOND: f32 = 8.0;
        /// How much nearer or farther the camera may come in a second while it does not turn.
        const SLOW: f32 = 120.0;
        /// The same while it turns fast.
        const FAST: f32 = 400.0;
        /// A turn by one divided by this, in radians and in one frame, is fast.
        const FAST_TURN: f32 = 30.0;

        let camera = self.eye.position;
        let distance = (camera - from).length();
        let way = direction(camera - from);
        let mut hits = Vec::with_capacity(RAYS);
        let mut directions = [self.search.hit_direction; RAYS];
        if (self.search.way - way).length() > 0.01 {
            self.search.way = way;
            for direction in &mut directions[1..] {
                // The range for the heading is not centered in the original either.
                let yaw = moment.random.between(moment.followed.body_heading - 0.3, moment.followed.body_heading + 3.7);
                let pitch = moment.random.between(moment.followed.pitch - 0.2, moment.followed.pitch + 0.2);
                *direction = Vec3::new(yaw.sin() * pitch.cos(), yaw.cos() * pitch.cos(), pitch.sin());
            }
            hits.extend(directions.iter().filter_map(|&way| moment.walls.ray(from, from + way * (distance + BEYOND))));
        }
        let allowed = |hit| distance_for(hit, from, camera, way, distance);
        let mut closest = allowed(self.search.hit);
        // If a ray hits nothing, the original takes the directions of the wrong rays for the hits of those after it.
        for (hit, direction) in hits.into_iter().zip(directions) {
            let allowed = allowed(hit);
            if allowed < closest {
                closest = allowed;
                (self.search.hit, self.search.hit_direction) = (hit, direction);
            }
        }

        let turned = wrapped(self.yaw - self.search.yaw, -PI, PI);
        let turning = (turned.abs() * FAST_TURN).min(1.0);
        let step = ((1.0 - turning) * SLOW + turning * FAST) * moment.frame.seconds;
        closest = if closest < self.search.distance {
            closest.max(self.search.distance - step)
        } else {
            closest.min(self.search.distance + step)
        };
        self.search.yaw = self.yaw;
        (closest < distance).then(|| (closest, from + way * closest))
    }

    /// Where to look for walls from if the camera looks at a target beside the one followed: a part of the way to
    /// it. Gives also how far a wall moved that place.
    fn start_beside(moment: &Moment<'_>, head: Vec3, target: Vec3) -> (Vec3, Vec3) {
        const RADIUS: f32 = 16.0;

        let part = if moment.followed.is_in_power_armor { 0.3 } else { 0.5 };
        let wanted = (head - target) * part + target;
        let Some(stop) = moment.walls.sweep(head, wanted, RADIUS).stop else { return (wanted, Vec3::ZERO) };
        (stop, if moment.followed.is_screen_space { Vec3::ZERO } else { stop - wanted })
    }

    /// Whether the body of the one followed can move that way: nothing is there at two heights.
    fn has_room(moment: &Moment<'_>, way: Vec3, distance: f32) -> bool {
        const STEP_UP: Vec3 = Vec3::new(0.0, 0.0, 30.0);
        const MARGIN: f32 = 15.0;

        let low = moment.followed.position + STEP_UP;
        let beyond = way * (distance + MARGIN);
        [low, low + STEP_UP].into_iter().all(|from| moment.walls.ray(from, from + beyond).is_none())
    }

    /// Moves the camera out of walls, and the body of the one followed out of its way.
    pub(super) fn come_out_of_walls(&mut self, moment: &mut Moment<'_>, target: Option<Vec3>) {
        /// The way to the camera has a bend at this distance from the head, where it comes close to the line between
        /// the camera and its target.
        const BEND: f32 = 30.0;

        let followed = &*moment.followed;
        let mut head = followed.position;
        head.z += followed.eye_height - self.height;
        if followed.is_in_power_armor {
            head.z += moment.settings.third_person.power_armor_height;
        }
        let wanted_distance = (self.eye.position - head).length();
        let mut side = Vec3::ZERO;
        let mut searched = None;
        let mut allowed = wanted_distance;
        if let Some(target) = target {
            (head, side) = Self::start_beside(moment, head, target);
            searched = self.search_walls(moment, head);
            allowed = searched.map_or(f32::MAX, |(distance, _)| distance);
        }

        let mut goal = self.eye.position;
        if self.free_way < 1.0 {
            let recovery = moment.settings.third_person.recovery;
            self.free_way = (1.0 - recovery) + recovery * self.free_way;
            goal += (head - self.eye.position) * (1.0 - self.free_way);
        }
        let distance = (goal - head).length();
        let forward = direction(target.unwrap_or(head) - self.eye.position);
        let near = distance.min(BEND);
        let bend = head - forward * near;
        let back = direction(self.eye.position - bend);
        let mut camera = bend + back * (distance - near);
        let (is_blocked, person) = moment.keep_out_of_walls(head, &mut camera, (distance > BEND).then_some(bend));

        let shift = if is_blocked {
            self.free_way *= moment.obstruction.free_part;
            self.side_shift += (side - self.side_shift) * 0.1;
            self.step_aside(moment, head, camera) + self.side_shift
        } else {
            let part = (wanted_distance - allowed) / wanted_distance;
            self.side_shift = if part > 0.0 { side * part } else { Vec3::ZERO };
            self.side_shift
        };
        self.shift_body(moment, shift, is_blocked);

        self.eye.position += (head - self.eye.position) * (1.0 - self.free_way);
        self.search.distance = (self.eye.position - head).length();
        if let Some((_, place)) = searched.filter(|(distance, _)| *distance < self.search.distance) {
            self.eye.position = place;
            self.search.distance = (place - head).length();
        }
        moment.fade_who_is_close(camera, person, self.kind != View::Animated);
    }

    /// How far the body has to go away from a camera that a wall has brought too close to it, if it can.
    fn step_aside(&self, moment: &Moment<'_>, head: Vec3, camera: Vec3) -> Vec3 {
        let least = if moment.followed.is_in_power_armor { 60.0 } else { 40.0 };
        let way = camera - head;
        // One can be closer to a camera that is above or below.
        let found = direction(way).z.abs() * least + way.length();
        if moment.followed.is_screen_space || found >= least {
            return Vec3::ZERO;
        }
        let missing = least - found;
        let away = direction(Vec3 { z: 0.0, ..head - self.eye.position });
        if Self::has_room(moment, away, missing) { away * missing } else { Vec3::ZERO }
    }

    /// Moves the body of the one followed a part of the way to where it is out of the camera's way.
    fn shift_body(&mut self, moment: &mut Moment<'_>, shift: Vec3, is_blocked: bool) {
        let goal = if self.free_way > 0.99 {
            Vec3::ZERO
        } else {
            let heading = -moment.followed.body_heading;
            rotation::from_angles(AngleOrder::Zxy, Vec3::new(0.0, 0.0, heading)) * shift
        };
        let speed = if !is_blocked && self.free_way < 0.4 {
            0.1
        } else if goal == Vec3::ZERO || self.free_way > 0.95 {
            0.2
        } else {
            1.0 - self.free_way
        };
        self.body_shift += (goal - self.body_shift) * speed;
        if self.kind == View::ThirdPerson {
            moment.body_shift = self.body_shift;
        }
    }
}
