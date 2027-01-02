//! Where somebody is going: whether they come nearer, and where they will be.

use f4_core::{maths, settings::settings};
use f4_world::ReferenceKey;
use glam::{Vec2, Vec3, Vec3Swizzles};

use super::{
    directions::{aim_along, aim_from_body, turned_right, with_body, without_body},
    distances::{HeightSettings, Standing},
};
use crate::detection::cones;

/// Somebody or something that may move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moving {
    /// Where it is.
    pub place: Vec3,
    /// How far it gets in a second.
    pub velocity: Vec3,
}

impl Moving {
    /// The velocity on the level, if it is not nearly 0, and where a place is from there.
    fn on_level(&self, place: Vec3) -> Option<(Vec2, Vec2)> {
        /// Below this, the square of the speed counts as none.
        const STANDING: f32 = 1e-8;

        let velocity = self.velocity.xy();
        (velocity.length_squared() > STANDING).then(|| (velocity, (place - self.place).xy()))
    }

    /// Whether it moves away from a place, if only a little.
    pub fn goes_away_from(&self, place: Vec3) -> bool {
        self.on_level(place).is_some_and(|(velocity, way)| velocity.dot(way) < 0.0)
    }

    /// Whether it moves toward a place, if only a little.
    pub fn goes_toward(&self, place: Vec3) -> bool {
        self.on_level(place).is_some_and(|(velocity, way)| velocity.dot(way) > 0.0)
    }

    /// How fast it comes nearer to a place. Negative if it goes away, and 0 if it is there.
    pub fn speed_toward(&self, place: Vec3) -> f32 {
        self.on_level(place)
            .filter(|(_, way)| *way != Vec2::ZERO)
            .map_or(0.0, |(velocity, way)| velocity.dot(way) / way.length())
    }

    /// The angle between the way to a place and the one that it goes. Nothing if it stands still.
    pub fn angle_from(&self, place: Vec3) -> Option<f32> {
        let (_, way) = self.on_level(place)?;
        let going = maths::raw_heading(self.velocity).unwrap_or(0.0);
        let needed = maths::raw_heading(way.extend(0.0)).unwrap_or(going);
        Some(cones::turn(needed, going).abs())
    }
}

/// Where a way leads somebody, and in which direction they go there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Along {
    /// The place.
    pub place: Vec3,
    /// The direction.
    pub direction: Vec3,
}

/// How somebody stands and aims.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stand {
    /// Where they are.
    pub place: Vec3,
    /// How their body is turned about each axis.
    pub body: Vec3,
    /// How their arms aim beyond that.
    pub aim: Vec2,
}

/// How far somebody can aim without turning their feet, in radians. All four are positive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AimLimits {
    /// To the left and to the right.
    pub sides: [f32; 2],
    /// Up and down.
    pub heights: [f32; 2],
}

/// What is asked about those who move.
pub trait Movers {
    /// Where somebody or something is now, and how fast it moves.
    fn moving(&self, who: ReferenceKey) -> Moving;
    /// How fast somebody turns to the left while they move, in radians for each second. 0 for things.
    fn turning(&self, who: ReferenceKey) -> f32;
    /// Goes straight from a place to another for somebody, as far as the ground lets them. Nothing if that is no way.
    fn walk_straight(&self, who: ReferenceKey, way: [Vec3; 2]) -> Option<Vec3>;
    /// Whom somebody rides.
    fn mount(&self, who: ReferenceKey) -> Option<ReferenceKey>;
    /// Whether somebody can walk.
    fn is_mobile(&self, who: ReferenceKey) -> bool;
    /// Where somebody will be on the way that they follow. Nothing if they follow none.
    fn along_path(&self, who: ReferenceKey, seconds: f32) -> Option<Along>;
    /// What somebody looks at, if it is something in particular.
    fn looks_at(&self, who: ReferenceKey) -> Option<Vec3>;
    /// Whether the animations of somebody let them turn to what they look at.
    fn can_turn_to_look(&self, who: ReferenceKey) -> bool;
    /// How fast somebody can turn on the spot, in radians for each second.
    fn turning_speed(&self, who: ReferenceKey) -> f32;
    /// How somebody stands and aims now.
    fn stand(&self, who: ReferenceKey) -> Stand;
    /// Whether somebody's whole body leans up and down on its way, as that of those who fly.
    fn leans(&self, who: ReferenceKey) -> bool;
    /// How high the eyes of somebody are.
    fn eye_level(&self, who: ReferenceKey) -> f32;
    /// How far somebody can aim without turning their feet. Nothing if they cannot aim.
    fn aim_limits(&self, who: ReferenceKey) -> Option<AimLimits>;
    /// Whether somebody is on a way.
    fn is_walking(&self, who: ReferenceKey) -> bool;
}

settings! {
    /// How one guesses where somebody will be.
    pub struct Anticipation {
        /// For fewer seconds than this, everybody stays where they are.
        min_time: f32 = Game("fCombatAnticipatedLocationMinTime", 0.0167),
        /// Nobody looks for walls on shorter ways than this.
        min_way: f32 = Game("fCombatAnticipatedLocationCheckDistance", 32.0),
        /// Who looks farther away from where they go than by so many degrees walks backward.
        backward_angle: f32 = Ini("fBackPedalAngle:Pathfinding", 160.0),
    }
}

/// Turns a heading toward another one, but at most so far.
fn turned_toward(heading: f32, goal: f32, most: f32) -> f32 {
    let turn = cones::turn(heading, goal);
    let angle = if turn.abs() >= most { most } else { turn.abs() };
    angle * sign(turn) + heading
}

/// -1, 0 or 1.
fn sign(value: f32) -> f32 {
    if value == 0.0 { 0.0 } else { value.signum() }
}

impl Anticipation {
    /// Where somebody or something will be if it goes on as it does, also in a circle, until something is in the way.
    fn by_speed(&self, who: ReferenceKey, seconds: f32, movers: &impl Movers) -> Vec3 {
        /// Slower turns count as straight ahead, in radians for each second.
        const LEAST_TURN: f32 = std::f32::consts::PI / 180.0;
        /// Who is slower does not go in a circle.
        const LEAST_SPEED: f32 = 5.0;

        let Moving { place, velocity } = movers.moving(who);
        if seconds <= self.min_time {
            return place;
        }
        let turning = movers.turning(who);
        let speed_squared = velocity.length_squared();
        let way = if turning.abs() >= LEAST_TURN && speed_squared >= LEAST_SPEED * LEAST_SPEED {
            // From the middle of the circle to where they are now.
            let radius = Vec3::Z.cross(velocity).normalize_or_zero() * speed_squared.sqrt() / -turning;
            turned_right(radius, turning * seconds) - radius
        } else {
            velocity * seconds
        };
        let end = place + way;
        if way.length_squared() > self.min_way * self.min_way {
            movers.walk_straight(who, [place, end]).unwrap_or(place)
        } else {
            end
        }
    }

    /// Where the way leads somebody that they or their mount follow.
    fn by_path(&self, who: ReferenceKey, seconds: f32, movers: &impl Movers) -> Option<Along> {
        let walker = movers.mount(who).unwrap_or(who);
        let Along { mut place, mut direction } = movers.along_path(walker, seconds)?;
        if let Some(goal) = movers.looks_at(walker)
            && let Some(heading) = maths::heading(direction)
        {
            let look = maths::raw_heading(goal - place).unwrap_or(heading);
            if cones::turn(look, heading).abs() > self.backward_angle.to_radians() {
                direction *= -1.0;
            }
        }
        if walker != who {
            place += movers.moving(who).place - movers.moving(walker).place;
            direction = with_body(movers.stand(who).body, without_body(movers.stand(walker).body, direction));
        }
        Some(Along { place, direction })
    }

    /// Where somebody or something will be after so many seconds: on the way that they follow, or else where they get
    /// if they go on as they do.
    pub fn place(&self, who: ReferenceKey, seconds: f32, movers: &impl Movers) -> Vec3 {
        if seconds < self.min_time {
            return movers.moving(who).place;
        }
        let walker = movers.mount(who).unwrap_or(who);
        let along = if movers.is_mobile(walker) { self.by_path(who, seconds, movers) } else { None };
        along.map_or_else(|| self.by_speed(who, seconds, movers), |along| along.place)
    }

    /// The square of the distance between two after so many seconds.
    pub fn distance_squared(&self, [one, other]: [ReferenceKey; 2], seconds: f32, movers: &impl Movers) -> f32 {
        (self.place(one, seconds, movers) - self.place(other, seconds, movers)).length_squared()
    }

    /// The square of the distance that a blow has to reach after so many seconds. Both are given as they stand now.
    pub fn melee_distance_squared(
        &self,
        [attacker, target]: [(ReferenceKey, &Standing); 2],
        seconds: f32,
        movers: &impl Movers,
        heights: &HeightSettings,
    ) -> f32 {
        let later =
            |(who, now): (ReferenceKey, &Standing)| Standing { place: self.place(who, seconds, movers), ..*now };
        heights.melee_distance_squared(&later(attacker), &later(target))
    }

    /// Where somebody will be after so many seconds, and their compass heading there.
    pub fn place_and_heading(&self, who: ReferenceKey, seconds: f32, movers: &impl Movers) -> (Vec3, f32) {
        let heading = movers.stand(who).body.z;
        if seconds < self.min_time {
            return (movers.moving(who).place, heading);
        }
        if let Some(goal) = movers.looks_at(who).filter(|_| movers.can_turn_to_look(who)) {
            let place = self.place(who, seconds, movers);
            let to = maths::heading(goal - place).unwrap_or(heading);
            return (place, turned_toward(heading, to, movers.turning_speed(who) * seconds));
        }
        match self.by_path(who, seconds, movers) {
            Some(Along { place, direction }) => (place, maths::heading(direction).unwrap_or(heading)),
            None => (self.by_speed(who, seconds, movers), heading),
        }
    }

    /// How somebody will stand and aim after so many seconds.
    pub fn stand(&self, who: ReferenceKey, seconds: f32, movers: &impl Movers) -> Stand {
        let now = movers.stand(who);
        if seconds < self.min_time {
            return now;
        }
        let goal = movers.looks_at(who);
        let turns = goal.is_some() && movers.can_turn_to_look(who);
        let (place, mut body) = if turns {
            (self.place(who, seconds, movers), Vec3::ZERO)
        } else {
            match self.by_path(who, seconds, movers) {
                Some(Along { place, direction }) => {
                    let Vec2 { x: heading, y: down } = aim_along(direction);
                    (place, Vec3::new(if movers.leans(who) { down } else { 0.0 }, 0.0, heading))
                }
                None => (self.by_speed(who, seconds, movers), now.body),
            }
        };
        let Some(goal) = goal else { return Stand { place, body, aim: Vec2::ZERO } };

        let view = goal - place - Vec3::Z * movers.eye_level(who);
        let limits = movers.aim_limits(who);
        if turns {
            let heading = now.body.z;
            let turn = cones::turn(heading, maths::heading(view).unwrap_or(heading));
            let [left, right] = limits.map_or([0.0; 2], |limits| limits.sides);
            if !movers.is_walking(who) && turn.abs() <= if turn < 0.0 { left } else { right } {
                body = now.body;
            } else {
                let most = movers.turning_speed(who) * seconds;
                body.z = heading + sign(turn) * if turn.abs() < most { turn.abs() } else { most };
            }
        }
        let aim = limits.map_or(Vec2::ZERO, |AimLimits { sides: [left, right], heights: [up, down] }| {
            let aim = aim_from_body(body, view);
            Vec2::new(limited(aim.x, -left, right), limited(aim.y, -up, down))
        });
        Stand { place, body, aim }
    }
}

/// Like `clamp`, but limits that cross each other do no harm.
fn limited(value: f32, low: f32, high: f32) -> f32 {
    if value > high {
        high
    } else if value < low {
        low
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use f4_world::ReferenceKey;
    use glam::{Vec2, Vec3};
    use slotmap::KeyData;

    use super::{AimLimits, Along, Anticipation, Movers, Moving, Stand};

    #[test]
    fn who_comes_and_who_goes() {
        let moving = Moving { place: Vec3::ZERO, velocity: Vec3::new(0.0, 30.0, 500.0) };
        let (front, side) = (Vec3::new(40.0, 40.0, 0.0), Vec3::X * 10.0);
        assert!(moving.goes_toward(front) && moving.goes_away_from(-front));
        assert!(!moving.goes_toward(side) && !moving.goes_away_from(side));
        assert!((moving.speed_toward(front) - 30.0 * 0.5_f32.sqrt()).abs() < 1e-4);
        assert!((moving.angle_from(side).unwrap() - FRAC_PI_2).abs() < 1e-6);
        assert_eq!(Moving { velocity: Vec3::Z, ..moving }.angle_from(side), None);
    }

    /// Somebody who walks north, in front of a wall that stands there.
    struct Walker {
        turning: f32,
        wall: f32,
        goal: Option<Vec3>,
        path: Option<Along>,
    }

    const WALKER: Walker = Walker { turning: 0.0, wall: 1e6, goal: None, path: None };

    impl Movers for Walker {
        fn moving(&self, _: ReferenceKey) -> Moving {
            Moving { place: Vec3::ZERO, velocity: Vec3::Y * 100.0 }
        }
        fn turning(&self, _: ReferenceKey) -> f32 {
            self.turning
        }
        fn walk_straight(&self, _: ReferenceKey, [_, end]: [Vec3; 2]) -> Option<Vec3> {
            (self.wall > 0.0).then(|| end.with_y(end.y.min(self.wall)))
        }
        fn mount(&self, _: ReferenceKey) -> Option<ReferenceKey> {
            None
        }
        fn is_mobile(&self, _: ReferenceKey) -> bool {
            true
        }
        fn along_path(&self, _: ReferenceKey, _: f32) -> Option<Along> {
            self.path
        }
        fn looks_at(&self, _: ReferenceKey) -> Option<Vec3> {
            self.goal
        }
        fn can_turn_to_look(&self, _: ReferenceKey) -> bool {
            true
        }
        fn turning_speed(&self, _: ReferenceKey) -> f32 {
            1.0
        }
        fn stand(&self, _: ReferenceKey) -> Stand {
            Stand::default()
        }
        fn leans(&self, _: ReferenceKey) -> bool {
            false
        }
        fn eye_level(&self, _: ReferenceKey) -> f32 {
            0.0
        }
        fn aim_limits(&self, _: ReferenceKey) -> Option<AimLimits> {
            Some(AimLimits { sides: [0.2; 2], heights: [0.5; 2] })
        }
        fn is_walking(&self, _: ReferenceKey) -> bool {
            true
        }
    }

    fn who() -> ReferenceKey {
        KeyData::from_ffi(1 << 32 | 1).into()
    }

    #[test]
    fn people_go_on_until_something_is_in_the_way() {
        let place = |walker: &Walker, seconds| Anticipation::default().place(who(), seconds, walker);
        assert_eq!(place(&WALKER, 2.0), Vec3::Y * 200.0);
        assert_eq!(place(&WALKER, 0.01), Vec3::ZERO);
        assert_eq!(place(&Walker { wall: 50.0, ..WALKER }, 2.0), Vec3::Y * 50.0);
        // Short ways are not looked at, and where there is no way at all they stay.
        let stuck = Walker { wall: -1.0, ..WALKER };
        assert_eq!([place(&stuck, 0.25), place(&stuck, 2.0)], [Vec3::Y * 25.0, Vec3::ZERO]);
    }

    #[test]
    fn who_turns_goes_in_a_circle() {
        // Half a circle to the left, which is 100 * seconds long.
        let left = Walker { turning: PI / 2.0, ..WALKER };
        let place = Anticipation::default().place(who(), 2.0, &left);
        assert!(place.abs_diff_eq(Vec3::X * (-2.0 * 200.0 / PI), 0.01), "{place}");
    }

    #[test]
    fn who_looks_back_walks_backward() {
        let path = Some(Along { place: Vec3::Y * 80.0, direction: Vec3::Y });
        let behind = Walker { path, goal: Some(Vec3::Y * -500.0), ..WALKER };
        let along = Anticipation::default().by_path(who(), 1.0, &behind);
        assert_eq!(along, Some(Along { place: Vec3::Y * 80.0, direction: -Vec3::Y }));
    }

    #[test]
    fn people_turn_to_what_they_look_at() {
        let east = Walker { goal: Some(Vec3::X * 1000.0), path: None, ..WALKER };
        let (_, heading) = Anticipation::default().place_and_heading(who(), 0.5, &east);
        assert_eq!(heading, 0.5);
        // The arms do the rest, as far as they can.
        let stand = Anticipation::default().stand(who(), 0.5, &east);
        assert_eq!((stand.body.z, stand.aim), (0.5, Vec2::new(0.2, 0.0)));
    }
}
