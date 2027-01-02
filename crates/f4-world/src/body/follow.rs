//! Objects follow their bodies, and bodies their objects.

use f4_core::maths::Transform;
use f4_physics::{BodyKey, Change, Motion, Pose, Velocity};
use glam::Mat3;

use super::{Bodies, BodyWorld, Link, TieFlags, pose_of};

/// How time goes on in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Times {
    /// How long a step of physics is, in seconds. Without any, nothing gets a speed.
    pub step: f32,
    /// How much later than the last step the frame is shown, in seconds.
    pub ahead: f32,
}

/// Something that its body has moved since the last update, and that [tells](TieFlags::TELLS) of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moved {
    /// The object.
    pub part: usize,
    /// Whether it is somewhere else, by a hundredth of a unit at least.
    pub position: bool,
    /// Whether it is turned in another way.
    pub rotation: bool,
}

impl Bodies {
    /// Puts all objects to where they are now, from top to bottom, and returns those that their bodies have moved.
    ///
    /// What can fall takes its object along. Everything else is where its [place](Self::set_place) says, and the body
    /// gets the speed to come there with the next step. What nothing can move stays where it was when it came into the
    /// world, whatever it hangs on.
    pub fn update(&mut self, physics: &mut dyn BodyWorld, times: Times) -> Vec<Moved> {
        (0..self.parts.len()).filter_map(|part| self.update_part(physics, part, times)).collect()
    }

    pub(super) fn update_part(&mut self, physics: &mut dyn BodyWorld, part: usize, times: Times) -> Option<Moved> {
        match self.parts[part].link {
            Link::None => self.place_by_parent(part),
            Link::Along { part: leader, offset, .. } => {
                let is_led = !self.parts[leader].flags().contains(TieFlags::JUMPS)
                    && self.motion(physics, leader) == Some(Motion::Dynamic);
                let body = self.body(physics, leader).filter(|_| is_led);
                match body.and_then(|body| ahead(physics, body, times)) {
                    Some(place) => return self.moved_by_body(part, place * offset),
                    None => self.place_by_parent(part),
                }
            }
            Link::Body(tie) => {
                let Some(body) = self.body(physics, part).filter(|_| tie.flags.contains(TieFlags::FOLLOWS)) else {
                    self.place_by_parent(part);
                    return None;
                };
                let motion = physics.body(body).map(|state| state.motion)?;
                if tie.flags.contains(TieFlags::JUMPS) || !physics.is_there(body) {
                    self.place_by_parent(part);
                    self.come_along(physics, part, body, motion, times);
                    return None;
                }
                match motion {
                    Motion::Fixed => {}
                    Motion::Keyframed => {
                        self.place_by_parent(part);
                        if is_first(physics, body) {
                            drive(physics, body, pose_of(&self.parts[part].world), times.step);
                        }
                    }
                    Motion::Dynamic => return self.moved_by_body(part, ahead(physics, body, times)?),
                }
            }
        }
        None
    }

    /// Puts a body to its object at once. Of those that are held together, only the first one can do that.
    fn come_along(&mut self, physics: &mut dyn BodyWorld, part: usize, body: BodyKey, motion: Motion, times: Times) {
        if motion == Motion::Fixed || is_first(physics, body) {
            let pose = pose_of(&self.parts[part].world);
            let is_asked = self.parts[part].flags().contains(TieFlags::JUMPS);
            if motion == Motion::Dynamic && times.step > 0.0 && !is_asked {
                physics.change(body, Change::MoveTo { pose, seconds: times.step });
            }
            physics.change(body, Change::Pose(pose));
        }
        if let Some(flags) = self.parts[part].flags_mut() {
            flags.remove(TieFlags::JUMPS);
        }
    }

    /// Puts an object to where its body is. Its size stays as it is.
    fn moved_by_body(&mut self, part: usize, place: Transform) -> Option<Moved> {
        /// What moves or turns by less stays where it is.
        const SMALLEST: f32 = 0.01;

        let flags = self.parts[part].flags();
        if flags.contains(TieFlags::MOVES_PLACE) {
            let parent = self.parts[part].parent.map(|parent| self.parts[parent].world);
            let local = parent.map_or(place, |parent| parent.inverse() * place);
            let own = &mut self.parts[part].place;
            (own.rotation, own.translation) = (local.rotation, local.translation);
        }
        let world = &mut self.parts[part].world;
        let way = (world.translation - place.translation).abs();
        let moved = Moved {
            part,
            position: way.max_element() >= SMALLEST,
            rotation: largest_difference(&world.rotation, &place.rotation) >= SMALLEST,
        };
        if !moved.position && !moved.rotation {
            return None;
        }
        (world.rotation, world.translation) = (place.rotation, place.translation);
        flags.contains(TieFlags::TELLS).then_some(moved)
    }

    /// Gives all bodies that only the game moves the speed to come to where their objects are, from an object down. This
    /// looks at [places](Self::set_place) and not at the last update, so animations can change them directly before a
    /// step.
    pub fn lead(&self, physics: &mut dyn BodyWorld, part: usize, seconds: f32) {
        let below = self.below(part);
        let first = below.start;
        let mut places: Vec<Transform> = Vec::with_capacity(below.len());
        for part in below {
            let own = &self.parts[part];
            let parent = match own.parent.and_then(|parent| parent.checked_sub(first)) {
                Some(above) => places.get(above).copied(),
                None => own.parent.map(|parent| self.parts[parent].world),
            };
            let place = parent.map_or(own.place, |parent| parent * own.place);
            places.push(place);
            let Some(body) = self.body(physics, part) else { continue };
            let is_held = physics.body(body).is_some_and(|state| state.motion == Motion::Keyframed);
            if is_held && is_first(physics, body) {
                drive(physics, body, pose_of(&place), seconds);
            }
        }
    }
}

/// Gives a body the speed to be somewhere after a step. If that is too fast for it, it is there at once and stands still.
fn drive(physics: &mut dyn BodyWorld, body: BodyKey, pose: Pose, seconds: f32) {
    if seconds <= 0.0 {
        return;
    }
    physics.change(body, Change::MoveTo { pose, seconds });
    let Some((state, top)) = physics.body(body).zip(physics.top_speed(body)) else { return };
    let Velocity { linear, angular } = state.velocity;
    if linear.length() > top.linear || angular.length() > top.angular {
        physics.change(body, Change::Pose(pose));
        physics.change(body, Change::Velocity(Velocity::default()));
    }
}

/// Where a body will be when the frame is shown.
fn ahead(physics: &dyn BodyWorld, body: BodyKey, times: Times) -> Option<Transform> {
    let Pose { position, rotation } = physics.predicted(body, times.ahead)?;
    Some(Transform { rotation: Mat3::from_quat(rotation), translation: position, scale: 1.0 })
}

/// Whether a body is the first of those that are held together with it, which speaks for all of them.
pub(super) fn is_first(physics: &dyn BodyWorld, body: BodyKey) -> bool {
    physics.held_with(body).first() == Some(&body)
}

fn largest_difference(one: &Mat3, other: &Mat3) -> f32 {
    (*one - *other).to_cols_array().iter().fold(0.0, |largest, part| part.abs().max(largest))
}
