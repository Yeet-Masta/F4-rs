//! Leaving a path where a later point of it can be seen.

use glam::Vec3;

use super::{Around, Course, Sight, Task, track::Mark};
use crate::PathPoint;

/// The search for a point that somebody can go to directly. It begins with the last one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shortcut {
    /// When to look again, in seconds since the game runs.
    pub(super) next_look: f32,
    /// The point before somebody, from which on it looks.
    pub(super) from: Option<u32>,
    /// The point that it looks at.
    pub(super) to: Option<u32>,
    /// Whether the way there is free.
    pub(super) is_free: bool,
}

impl Default for Shortcut {
    fn default() -> Self {
        Self { next_look: f32::MIN, from: None, to: None, is_free: false }
    }
}

/// How high above the path to look and fly.
const HEIGHT: Vec3 = Vec3::new(0.0, 0.0, 128.0);

impl Shortcut {
    /// Begins to look at a place of a path.
    pub(super) fn new(mark: Mark, points: &[PathPoint], time: f32) -> Self {
        let last = (points.len() as u32).wrapping_sub(1);
        Self { next_look: time, from: Some(mark as u32), to: Some(last), is_free: false }
    }

    /// The point that it looks at.
    pub(super) fn point(self, points: &[PathPoint]) -> Option<&PathPoint> {
        points.get(self.to? as usize)
    }

    /// Goes on looking. Gives whether the way to the point is free.
    pub(super) fn look(
        &mut self,
        task: &Task,
        course: &Course,
        [mark, time]: [f32; 2],
        position: Vec3,
        around: &mut dyn Around,
    ) -> bool {
        /// How long to wait before looking at the next point, and at the same one again, in seconds.
        const NEXT: f32 = 0.5;
        const AGAIN: f32 = 1.0;
        /// How far somebody sees.
        const FARTHEST: f32 = 4096.0;
        let points = &course.path.points;
        if !task.cuts_corners || task.float_height.is_none() || points.len() <= 2 {
            return self.is_free;
        }
        let (from, last) = (mark as u32, points.len() as u32 - 1);
        if from + 1 > last {
            *self = Self { next_look: f32::MAX, ..Self::default() };
            return false;
        }
        if self.from != Some(from) {
            *self = Self { next_look: time, from: Some(from), to: Some(last), is_free: false };
        }
        let Some(to) = self.to.filter(|to| (from + 1..=last).contains(to)) else { return self.is_free };
        match around.sight() {
            Sight::Pending => return self.is_free,
            Sight::Blocked => {
                *self = Self { next_look: time + NEXT, to: to.checked_sub(1), is_free: false, ..*self };
                return false;
            }
            Sight::Free => (self.is_free, self.next_look) = (true, time + AGAIN),
            Sight::Unknown => {}
        }
        if time < self.next_look {
            return self.is_free;
        }
        let eyes = position + HEIGHT;
        let goal = points[to as usize].position + HEIGHT;
        if (goal - eyes).length_squared() > FARTHEST * FARTHEST {
            *self = Self { next_look: time + NEXT, to: to.checked_sub(1), is_free: false, ..*self };
        } else {
            around.look_along(eyes, goal, task.radius);
        }
        self.is_free
    }

    /// The way to the point, from a position.
    pub(super) fn way(self, points: &[PathPoint], position: Vec3) -> Option<Vec3> {
        Some(self.point(points)?.position + HEIGHT - (position + HEIGHT))
    }
}
