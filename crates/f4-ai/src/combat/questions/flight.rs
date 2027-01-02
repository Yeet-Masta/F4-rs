//! How shots and grenades fly: how fast and how far, where to aim so that they hit, and where they come by.
//!
//! How fast something falls is always the speed in game units that it gains downward in each second. For a projectile
//! that is the gravity of the world with a factor of its own.

use std::f32::consts::FRAC_PI_4;

use f4_core::{formulas::archery::Bow, settings::settings};
use f4_forms::projectile::Projectile;
use glam::{Vec2, Vec3, Vec3Swizzles};

use super::directions::{aim_at, along_aim, along_heading};
use crate::combat::shapes::{HalfSpace, Line, Segment};

/// Which of the two ways to take on which something that falls reaches a goal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Throw {
    /// The flat one.
    #[default]
    Low,
    /// The steep one.
    High,
}

/// How something flies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    /// How fast it is.
    pub speed: f32,
    /// How fast it falls. 0 if it goes straight.
    pub fall: f32,
    /// Which way it takes.
    pub throw: Throw,
}

impl Flight {
    /// How far up one has to aim, in radians, to hit something that is so far away as seen from above, and so much
    /// higher. What is out of reach is aimed at half-way up, which goes farthest.
    pub fn angle(&self, distance: f32, rise: f32) -> f32 {
        let square = self.speed * self.speed;
        let pull = distance * self.fall;
        let left_over = square * square - (rise * 2.0 * square + pull * distance) * self.fall;
        if left_over <= 0.0 {
            return FRAC_PI_4;
        }
        let root = left_over.sqrt();
        let scale = 1.0 / pull;
        let (one, other) = ((square - root) * scale, (root + square) * scale);
        match self.throw {
            Throw::Low => one.min(other),
            Throw::High => one.max(other),
        }
        .atan()
    }

    /// How far up one has to aim to hit something in the direction and distance of a vector.
    pub fn angle_along(&self, way: Vec3) -> f32 {
        self.angle(way.xy().length(), way.z)
    }

    /// Seconds until something is so far away as seen from above that was aimed so far up.
    pub fn time(&self, distance: f32, angle: f32) -> f32 {
        distance / (angle.cos() * self.speed)
    }
}

settings! {
    /// How well one aims at something that moves.
    pub struct LeadSettings {
        /// How often the guess is improved where it will be.
        steps: i32 = Game("iAimingNumIterations", 10),
    }
}

impl LeadSettings {
    /// Where to aim from a place so that a shot hits something at a goal that moves with a velocity.
    ///
    /// For something that falls, this is a point above the goal, in the direction in which it has to start. What is too
    /// near or too far away is aimed at as well as the last guess says.
    pub fn aim_point(&self, start: Vec3, goal: Vec3, velocity: Vec3, flight: &Flight) -> Vec3 {
        /// Nearer things are aimed at directly.
        const NEAREST: f32 = 1.0;
        /// So are those that are farther away or higher.
        const FARTHEST: f32 = 8192.0;

        let steps = if velocity == Vec3::ZERO { 1 } else { self.steps };
        let is_in_reach = |distance: f32| (NEAREST..=FARTHEST).contains(&distance);
        let mut point = goal;
        if flight.fall == 0.0 {
            for _ in 0..steps {
                let distance = (point - start).length();
                if !is_in_reach(distance) {
                    break;
                }
                point = goal + velocity * (distance / flight.speed);
            }
            return point;
        }
        let mut angle = 0.0_f32;
        for _ in 0..steps {
            let way = point - start;
            let distance = way.xy().length();
            if way.z > FARTHEST || !is_in_reach(distance) {
                break;
            }
            angle = flight.angle(distance, way.z);
            point = goal + velocity * flight.time(distance, angle);
        }
        let distance = (point - start).xy().length();
        point.with_z(distance * angle.tan() + start.z)
    }

    /// How one has to aim from a place so that a shot hits something at a goal that moves with a velocity.
    pub fn aim(&self, start: Vec3, goal: Vec3, velocity: Vec3, flight: &Flight) -> Vec2 {
        aim_at(start, self.aim_point(start, goal, velocity, flight))
    }
}

/// The bow that something is shot with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Archer {
    /// How fast the weapon is.
    pub weapon_speed: f32,
    /// The actor value that makes projectiles faster. If it is not above 0, it counts as 1.
    pub skill: f32,
}

/// How a projectile moves, by its record.
fn is_motion(record: &Projectile, motion: u32) -> bool {
    record.flags & Projectile::MOTION == motion
}

/// How fast a projectile falls, as a factor for how fast things do. Grenades are things.
pub(super) fn gravity(record: &Projectile) -> f32 {
    if is_motion(record, Projectile::GRENADE) { 1.0 } else { record.gravity }
}

/// How fast a projectile is. Beams and flames are there at once.
pub fn speed(record: &Projectile, archer: Option<Archer>, bow: &Bow) -> f32 {
    if is_motion(record, Projectile::BEAM) || is_motion(record, Projectile::FLAMES) {
        return f32::MAX;
    }
    let factor = archer.map_or(1.0, |Archer { weapon_speed, skill }| {
        bow.speed_from_bow(weapon_speed * if skill > 0.0 { skill } else { 1.0 })
    });
    record.speed * factor
}

/// How far a projectile gets at most, on the level. `speed` is that with which it is shot, or 0 for that of its record,
/// and `world_fall` is how fast things fall.
pub fn farthest(record: &Projectile, speed: f32, world_fall: f32) -> f32 {
    let goes_straight = record.flags & Projectile::HITS_AT_ONCE != 0 || is_motion(record, Projectile::FLAMES);
    let gravity = gravity(record);
    if goes_straight || gravity <= 0.0 {
        return record.range;
    }
    let speed = if speed == 0.0 { record.speed } else { speed };
    speed * speed / (gravity * world_fall)
}

/// Where something that flies passes somebody: the place where its way crosses the level line through them, from their
/// left to their right.
///
/// The way goes on in both directions. Without one, or if it never comes there, there is no such place.
pub fn passes(start: Vec3, velocity: Vec3, fall: f32, place: Vec3, heading: f32) -> Option<Vec3> {
    let plane = HalfSpace::new(along_heading(heading), place);
    let part = Line(Segment::between(start, start + velocity)).through_half_space(&plane)?;
    let seconds = if part.to >= f32::MAX { part.from } else { part.to };
    let crossing = start + velocity * seconds;
    let drop = if fall > 0.0 {
        0.5 * fall * (start - crossing).xy().length_squared() / velocity.xy().length_squared()
    } else {
        0.0
    };
    Some(crossing - Vec3::Z * drop)
}

/// How something has moved, or covers a line at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trail {
    /// It flew with a velocity for so many seconds.
    Flown {
        /// The velocity.
        velocity: Vec3,
        /// The seconds.
        seconds: f32,
    },
    /// A beam or flames in a direction.
    Beam {
        /// The direction.
        aim: Vec2,
        /// How long it is.
        length: f32,
    },
}

impl Trail {
    /// The nearest that it came to a goal in the last seconds. `place` is where it is now.
    pub fn nearest(&self, place: Vec3, goal: Vec3, last_seconds: f32) -> Vec3 {
        let way = match *self {
            Self::Flown { velocity, seconds } => velocity * -seconds.min(last_seconds),
            Self::Beam { aim, length } => along_aim(aim) * length,
        };
        Segment::between(place, place + way).nearest_to(goal)
    }
}

#[cfg(test)]
mod tests {
    use f4_core::formulas::archery::Bow;
    use f4_forms::projectile::Projectile;
    use glam::{Vec2, Vec3};

    use super::{Archer, Flight, LeadSettings, Throw, Trail, farthest, passes, speed};

    const FLIGHT: Flight = Flight { speed: 1500.0, fall: 600.0, throw: Throw::Low };

    #[test]
    fn both_ways_lead_to_the_goal() {
        let (distance, rise) = (800.0, 120.0);
        for throw in [Throw::Low, Throw::High] {
            let flight = Flight { throw, ..FLIGHT };
            let angle = flight.angle(distance, rise);
            let seconds = flight.time(distance, angle);
            let height = flight.speed * angle.sin() * seconds - 0.5 * flight.fall * seconds * seconds;
            assert!((height - rise).abs() < 0.1, "{height}");
            assert_eq!(angle > 1.0, throw == Throw::High);
        }
        assert_eq!(FLIGHT.angle(10_000.0, 0.0), std::f32::consts::FRAC_PI_4);
    }

    #[test]
    fn one_aims_ahead_of_what_moves() {
        let (goal, velocity) = (Vec3::Y * 1000.0, Vec3::X * 100.0);
        let settings = LeadSettings::default();
        let straight = Flight { fall: 0.0, ..FLIGHT };
        let point = settings.aim_point(Vec3::ZERO, goal, velocity, &straight);
        // The shot and the target need the same time to get there.
        assert!((point.x / 100.0 - point.length() / 1500.0).abs() < 1e-5 && point.y == 1000.0);
        assert!(settings.aim_point(Vec3::ZERO, goal, velocity, &FLIGHT).z > 100.0);
        // Nobody aims at the stars.
        let far = Vec3::Y * 9000.0;
        assert_eq!(settings.aim_point(Vec3::ZERO, far, velocity, &straight), far);
    }

    #[test]
    fn speeds_and_distances_follow_from_the_record() {
        let record = Projectile { speed: 1200.0, range: 5000.0, gravity: 0.5, ..Projectile::default() };
        assert_eq!(farthest(&record, 0.0, 600.0), 4800.0);
        assert_eq!(farthest(&record, 600.0, 600.0), 1200.0);
        assert_eq!(farthest(&Projectile { gravity: 0.0, ..record.clone() }, 0.0, 600.0), 5000.0);
        let grenade = Projectile { flags: Projectile::GRENADE, ..record.clone() };
        assert_eq!(farthest(&grenade, 0.0, 600.0), 2400.0);

        let bow = Bow::default();
        let archer = Archer { weapon_speed: 0.5, skill: 0.0 };
        assert_eq!([speed(&record, None, &bow), speed(&record, Some(archer), &bow)], [1200.0; 2]);
        assert!(speed(&record, Some(Archer { weapon_speed: 1.0, ..archer }), &bow) < 1200.0);
        assert_eq!(speed(&Projectile { flags: Projectile::BEAM, ..record }, None, &bow), f32::MAX);
    }

    #[test]
    fn where_a_shot_comes_by() {
        // It flies east, and somebody 100 to the east looks at it from there.
        let west = 1.5 * std::f32::consts::PI;
        let place = Vec3::new(100.0, 30.0, 0.0);
        let passing = passes(Vec3::ZERO, Vec3::X * 50.0, 10.0, place, west).unwrap();
        // After two seconds it has fallen by 20.
        assert!(passing.abs_diff_eq(Vec3::new(100.0, 0.0, -20.0), 1e-3), "{passing}");
    }

    #[test]
    fn how_near_something_came() {
        let arrow = Trail::Flown { velocity: Vec3::Y * 1000.0, seconds: 0.5 };
        let nearest = |goal, seconds| arrow.nearest(Vec3::ZERO, goal, seconds);
        assert_eq!(nearest(Vec3::new(30.0, -200.0, 0.0), 1.0), Vec3::Y * -200.0);
        assert_eq!(nearest(Vec3::new(30.0, -800.0, 0.0), 1.0), Vec3::Y * -500.0);
        assert_eq!(nearest(Vec3::new(30.0, -200.0, 0.0), 0.1), Vec3::Y * -100.0);
        let beam = Trail::Beam { aim: Vec2::ZERO, length: 300.0 };
        assert_eq!(beam.nearest(Vec3::ZERO, Vec3::new(5.0, 100.0, 0.0), 0.0), Vec3::Y * 100.0);
    }
}
