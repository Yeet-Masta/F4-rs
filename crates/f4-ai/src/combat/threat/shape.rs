//! The space that a threat covers.

use f4_core::maths::{AngleOrder, Sphere, rotation};
use f4_world::time::Clock;
use glam::Vec3;

use super::{Threat, ThreatSettings};
use crate::combat::shapes::{Capsule, Cone, Segment, Shape, Solid};

impl Threat {
    /// What it covers between so many seconds from now.
    ///
    /// Something that moves begins a little farther on its way, as it reaches that far to the front anyway.
    pub fn shape(&self, [from, to]: [f32; 2], settings: &ThreatSettings, clock: Clock) -> Shape {
        /// Slower than this counts as standing still.
        const STANDING: f32 = 0.0001;

        let ends_in = self.ends_in(clock);
        let from = from.max(self.begins_in(clock)).min(ends_in);
        // The original compares a length of time with a moment here.
        let seconds = (to - from).min(ends_in);
        let speed_squared = self.velocity.length_squared();
        let lead = if speed_squared > STANDING {
            (self.radius / speed_squared.sqrt()).min(seconds).min(settings.max_move_time)
        } else {
            0.0
        };
        let start = self.velocity * (lead + from) + self.place;
        let path = self.velocity * (seconds - lead);

        if self.length > 0.0 || self.height > 0.0 {
            let forward = rotation::from_angles(AngleOrder::Zyx, self.rotation) * (Vec3::Y * self.length);
            let solid = self.widening(Segment::between(start, forward + self.place), self.length);
            let upward = (self.height > 0.0).then_some(Vec3::Z * self.height);
            return Shape::in_motion(solid, upward, path);
        }
        let length_squared = path.length_squared();
        if length_squared > STANDING && self.spread > 0.0 {
            self.widening(Segment::between(start, start + path), length_squared.sqrt()).into()
        } else {
            Shape::in_motion(Solid::Ball(Sphere { center: start, radius: self.radius }), None, path)
        }
    }

    /// What is around a line, which gets wider if the threat spreads enough.
    fn widening(&self, segment: Segment, length: f32) -> Solid {
        /// Below this angle, in degrees, it does not get wider.
        const LEAST_SPREAD: f32 = 10.0;

        if self.spread > LEAST_SPREAD.to_radians() {
            let end_radius = self.spread.sin() * length + self.radius;
            Solid::Cone(Cone { segment, start_radius: self.radius, end_radius })
        } else {
            Solid::Capsule(Capsule { segment, radius: self.radius })
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Sphere;
    use f4_world::time::Clock;
    use glam::Vec3;

    use super::super::{Kind, ThreatFlags, tests::threat};
    use crate::combat::{
        shapes::{Shape, Solid, Sweep},
        threat::{Threat, ThreatSettings},
    };

    fn reaches(threat: &Threat, seconds: [f32; 2], place: Vec3) -> bool {
        let ball = Solid::Ball(Sphere { center: place, radius: 1.0 });
        threat.shape(seconds, &ThreatSettings::default(), Clock::default()).overlaps(&Shape::from(ball))
    }

    #[test]
    fn what_flies_is_dangerous_where_it_will_be() {
        // It flies 100 units to the north in each second.
        let arrow = Threat { velocity: Vec3::Y * 100.0, radius: 5.0, ..threat(Kind::Projectile) };
        assert!(reaches(&arrow, [0.0, 1.0], Vec3::Y * 90.0));
        assert!(!reaches(&arrow, [0.0, 0.5], Vec3::Y * 90.0));
        assert!(!reaches(&arrow, [0.5, 1.0], Vec3::Y * 20.0));
    }

    #[test]
    fn blows_reach_to_the_front_and_up() {
        let blow = Threat { length: 100.0, height: 120.0, radius: 1.0, spread: 0.5, ..threat(Kind::Melee) };
        assert!(reaches(&blow, [0.0, 1.0], Vec3::new(20.0, 90.0, 110.0)));
        assert!(!reaches(&blow, [0.0, 1.0], Vec3::new(20.0, 10.0, 110.0)));
        assert!(!reaches(&blow, [0.0, 1.0], Vec3::new(0.0, -20.0, 0.0)));
    }

    #[test]
    fn what_stands_still_is_a_ball() {
        let mine = Threat { radius: 50.0, flags: ThreatFlags::SHOT, ..threat(Kind::Explosion) };
        let shape = mine.shape([0.0, 1.0], &ThreatSettings::default(), Clock::default());
        assert_eq!(shape.sweep, Sweep::None);
        assert_eq!(shape.solid, Solid::Ball(Sphere { center: Vec3::ZERO, radius: 50.0 }));
    }
}
