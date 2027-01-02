//! What somebody looks at.

use f4_core::{maths::heading, settings::settings};
use glam::Vec3;

use crate::walk::{Body, angles::wrapped};

settings! {
    /// How somebody looks at things.
    pub struct FacingSettings {
        /// A thing is too close to aim at it with what one has in front, if it is closer than this many times that.
        reach: f32 = Ini("fPathingFaceTargetLenToSourcePadScale:Pathfinding", 1.25),
    }
}

/// Something that somebody has to look at, and how exactly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceTarget {
    /// What it is.
    pub at: LookAt,
    /// How far to the left of it they can look, in radians.
    pub left: f32,
    /// How far to the right.
    pub right: f32,
}

/// What one can look at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LookAt {
    /// A direction.
    Heading(f32),
    /// A point.
    Point(Vec3),
    /// A point, but without looking up or down.
    Level(Vec3),
}

/// From where somebody looks. What aims can be something else than the head, such as a weapon.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewer {
    /// Where that is.
    pub position: Vec3,
    /// How it points.
    pub angles: Vec3,
    /// How high the eyes are above the feet.
    pub height: f32,
    /// Whether the body leans if what aims points to the side.
    pub leans: bool,
}

impl FaceTarget {
    /// A heading, and how far one can be off to both sides.
    pub fn heading(heading: f32, tolerance: f32) -> Self {
        Self { at: LookAt::Heading(heading), left: tolerance, right: tolerance }
    }

    /// The angles that somebody has to have to look at it.
    pub fn angles(&self, body: &Body, viewer: &Viewer, settings: &FacingSettings) -> Vec3 {
        let eyes = body.position + Vec3::Z * viewer.height;
        self.angles_from([viewer.position, viewer.angles], [eyes, body.angles], viewer.leans, settings)
    }

    /// The heading that somebody has to have at a place, if nothing but the eyes looks.
    pub(super) fn heading_at(&self, position: Vec3, angles: Vec3, settings: &FacingSettings) -> f32 {
        self.angles_from([position, angles], [position, angles], false, settings).z
    }

    /// Whether somebody looks at it already.
    pub fn is_met(&self, body: &Body, viewer: &Viewer, settings: &FacingSettings) -> bool {
        let off = wrapped(self.angles(body, viewer, settings).z - body.angles.z);
        -self.left <= off && off <= self.right
    }

    /// What aims has a position and angles, and so do the eyes.
    fn angles_from(&self, aim: [Vec3; 2], [eyes, angles]: [Vec3; 2], leans: bool, settings: &FacingSettings) -> Vec3 {
        /// What is closer has no direction.
        const CLOSEST: f32 = 0.1;
        let (point, is_level) = match self.at {
            LookAt::Heading(heading) => return Vec3::new(0.0, 0.0, heading),
            LookAt::Point(point) => (point, false),
            LookAt::Level(point) => (point, true),
        };
        let too_close = (aim[0] - eyes).truncate().length() * settings.reach;
        let [position, orientation] = if (point - eyes).truncate().length() > too_close { aim } else { [eyes, angles] };
        let ahead = Vec3::new(0.0, 0.0, angles.z);
        let way = point - position;
        let length = way.length();
        if length < CLOSEST {
            return ahead;
        }
        let beside = angles.z - orientation.z;
        let heading = heading(way).map_or(angles.z, |heading| wrapped(beside + heading));
        if is_level {
            return Vec3::new(0.0, 0.0, heading);
        }
        let down = -(way.z / length).clamp(-1.0, 1.0).asin();
        if leans {
            Vec3::new(wrapped(beside.cos().abs() * down), wrapped(beside.sin().abs() * down), heading)
        } else {
            Vec3::new(wrapped(down), 0.0, heading)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

    use super::*;

    #[test]
    fn points_are_looked_at() {
        let body = Body { position: Vec3::new(100.0, 0.0, 0.0), ..Body::default() };
        let viewer = Viewer { position: Vec3::new(100.0, 0.0, 50.0), height: 50.0, ..Viewer::default() };
        let settings = FacingSettings::default();
        let mut target = FaceTarget { at: LookAt::Point(Vec3::new(200.0, 0.0, 150.0)), left: 0.1, right: 0.1 };
        let angles = target.angles(&body, &viewer, &settings);
        // To the east, and up, which is negative.
        assert!(angles.abs_diff_eq(Vec3::new(-FRAC_PI_4, 0.0, FRAC_PI_2), 1e-6), "{angles}");
        assert!(!target.is_met(&body, &viewer, &settings));
        target.at = LookAt::Heading(-0.05);
        assert!(target.is_met(&body, &viewer, &settings));
        target.left = 0.0;
        assert!(!target.is_met(&body, &viewer, &settings));
    }
}
