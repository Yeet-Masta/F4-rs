//! How somebody glides along the surfaces around them.
//!
//! Each surface is a plane that nothing may go through, and that can move. [`glide`] follows a wish until it meets a plane,
//! slides on along it until it meets the next one, and so on. Between two planes, only the line is left that both have in
//! common, and between three only a point. Up to three are kept at a time, and those that do not hold any more are let go.
//!
//! The order of the surfaces decides what happens where several are met at once, as in the original.

use glam::Vec3;

/// A plane that nothing may go through.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Surface {
    /// The direction away from it.
    pub normal: Vec3,
    /// How much room there is before it, in meters.
    pub room: f32,
    /// How it moves, in meters a second.
    pub velocity: Vec3,
    /// How hard it is to slide along it.
    pub friction: Friction,
    /// What moves it. If not all surfaces can have their way, this decides which has.
    pub firmness: Firmness,
}

/// How hard it is to slide along a [`Surface`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Friction {
    /// How much faster than towards the surface one has to go along it. Otherwise one sticks.
    pub sticking: f32,
    /// What is added to that on the way up.
    pub up: f32,
    /// What is added to it on the way down.
    pub down: f32,
    /// With 1, the speed towards the surface is lost. With 0, one slides along it as fast as one came.
    pub sliding: f32,
}

/// What can move a [`Surface`]. The firmer one counts more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Firmness {
    /// Everything that touches it.
    #[default]
    Loose,
    /// Only the game.
    Moved,
    /// Nothing.
    Fixed,
}

/// Where somebody wants to go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    /// How they want to move, in meters a second.
    pub velocity: Vec3,
    /// The direction up.
    pub up: Vec3,
    /// How fast surfaces can push somebody along any axis, in meters a second.
    pub top_speed: f32,
    /// How much time there is.
    pub seconds: f32,
    /// After which time it is enough, although there is more. It goes on until the next surface is met.
    pub least_seconds: f32,
}

/// How far a [`Wish`] came true.
#[derive(Clone, Debug, PartialEq)]
pub struct Glide {
    /// The way that was gone, in meters.
    pub way: Vec3,
    /// How they move in the end.
    pub velocity: Vec3,
    /// How long that took.
    pub seconds: f32,
    /// Which of the surfaces were slid along.
    pub touched: Vec<bool>,
}

/// What is known of a surface while somebody glides.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Meeting {
    is_touched: bool,
    /// It is seen so much farther away than it is, and the more the more often it was met. So nobody is stuck for ever
    /// between surfaces that send them from one to the other.
    penalty: f32,
    fault: Fault,
}

/// Whether a surface could have its way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Fault {
    #[default]
    None,
    /// Three surfaces left no place that would not move too fast. From then on it is not met any more.
    Corner,
    /// The same for the line between two.
    Edge,
}

/// Surfaces that are looked at together, and what came out.
struct Glider<'a> {
    surfaces: &'a [Surface],
    wish: &'a Wish,
    meetings: Vec<Meeting>,
    /// The surfaces that hold them now, by their places. The last one came last.
    support: Vec<usize>,
}

impl Surface {
    /// The same one, but it points somewhere else. The room before it is divided by the length of `direction`, which is the way
    /// until there if `direction` is what is left of its normal without its height. Without a length, nothing is changed.
    #[must_use]
    pub fn turned_to(self, direction: Vec3) -> Self {
        match direction.try_normalize() {
            Some(normal) => Self { normal, room: self.room / direction.length(), ..self },
            None => Self { normal: direction, ..self },
        }
    }
}

/// Lengths and squares below this are nothing.
const NOTHING: f32 = f32::EPSILON;

/// Follows a wish along some surfaces.
pub fn glide(surfaces: &[Surface], wish: &Wish) -> Glide {
    /// Less time than this is no step at all.
    const SHORTEST: f32 = 1e-4;

    let mut glider = Glider { surfaces, wish, meetings: vec![Meeting::default(); surfaces.len()], support: Vec::new() };
    let (mut way, mut velocity) = (Vec3::ZERO, wish.velocity);
    let mut gone = 0.0;
    let mut seconds = 0.0;
    let mut left = wish.seconds;
    while left >= 0.0 {
        let (time, met) = glider.next(way, velocity, gone, left);
        if time > SHORTEST {
            gone += time;
            left -= time;
            way += velocity * time;
            for &surface in &glider.support {
                glider.meetings[surface].is_touched = true;
            }
            seconds = gone;
            if gone > wish.least_seconds {
                break;
            }
        }
        let Some(met) = met else {
            seconds = wish.seconds;
            break;
        };
        glider.support.push(met);
        let penalty = &mut glider.meetings[met].penalty;
        *penalty = (*penalty + f32::EPSILON) * 2.0;
        velocity = glider.settle(velocity);
    }
    let touched = glider.meetings.iter().map(|meeting| meeting.is_touched).collect();
    Glide { way, velocity, seconds, touched }
}

impl Glider<'_> {
    /// The surface that is met next and when, or nothing and the time that is left.
    fn next(&self, way: Vec3, velocity: Vec3, gone: f32, left: f32) -> (f32, Option<usize>) {
        let (mut time, mut met) = (left, None);
        for (place, (surface, meeting)) in self.surfaces.iter().zip(&self.meetings).enumerate() {
            if self.support.contains(&place) || meeting.fault != Fault::None {
                continue;
            }
            let closing = -(velocity - surface.velocity).dot(surface.normal);
            if closing <= 0.0 {
                continue;
            }
            let distance = surface.normal.dot(way - surface.velocity * gone) + surface.room;
            let room = if distance <= NOTHING { 0.0 } else { distance } + meeting.penalty;
            if room < time * closing {
                (time, met) = (room / closing, Some(place));
            }
        }
        (time, met)
    }

    /// Finds the speed that all surfaces allow which hold them now, and lets go of those that do not any more.
    fn settle(&mut self, velocity: Vec3) -> Vec3 {
        let wanted = self.wish.velocity;
        loop {
            match *self.support.as_slice() {
                [only] => return self.along(only, wanted),
                [first, last] => {
                    let free = self.along(last, wanted);
                    if self.allows(first, free) {
                        self.support = vec![last];
                        return free;
                    }
                    return self.between(first, last, wanted);
                }
                [first, second, last] => {
                    let free = self.along(last, wanted);
                    if self.allows(first, free) && self.allows(second, free) {
                        self.support = vec![last];
                        continue;
                    }
                    let free = self.between(first, last, wanted);
                    if self.allows(second, free) {
                        self.support = vec![first, last];
                        continue;
                    }
                    let free = self.between(second, last, wanted);
                    if self.allows(first, free) {
                        self.support = vec![second, last];
                        continue;
                    }
                    return self.corner([first, second, last], Resort::ByFirmness, wanted);
                }
                [_, _, _, _] => self.leave_one(wanted),
                _ => return velocity,
            }
        }
    }

    /// Lets go of one of four surfaces that hold them.
    fn leave_one(&mut self, wanted: Vec3) {
        self.sort();
        let [a, b, c, d] = self.support[..] else { return };
        for (left_out, [one, other]) in [[b, c], [c, a], [a, b]].into_iter().enumerate() {
            let velocity = self.corner([one, other, d], Resort::No, wanted);
            if self.allows(self.support[left_out], velocity) {
                self.support.remove(left_out);
                if left_out == 0 {
                    // The original puts the third into the free place.
                    self.support.swap(0, 1);
                }
                return;
            }
        }
        // No three of them are enough. The one that gives the most trouble goes.
        let mut velocity = wanted;
        for corner in [[a, b, c], [a, b, d], [a, c, d], [b, c, d]] {
            velocity = self.corner(corner, Resort::No, velocity);
        }
        let fault = |surface: &usize| self.meetings[*surface].fault;
        let worst = self.support.iter().map(fault).max().unwrap_or_default();
        if let Some(place) = self.support.iter().position(|surface| fault(surface) == worst) {
            self.support.swap_remove(place);
        }
        for &surface in &self.support {
            self.meetings[surface].fault = Fault::None;
        }
    }

    /// Whether a surface is not gone through with a velocity.
    fn allows(&self, surface: usize, velocity: Vec3) -> bool {
        /// So fast one may go into it, in meters a second.
        const TOLERANCE: f32 = -0.001;
        let surface = &self.surfaces[surface];
        (velocity - surface.velocity).dot(surface.normal) >= TOLERANCE
    }

    /// The velocity along one surface.
    fn along(&self, surface: usize, velocity: Vec3) -> Vec3 {
        /// The square of which part of the speed has to go along the surface, for it to be worth sliding.
        const LEAST_SHARE: f32 = 1e-3;

        let Surface { normal, velocity: carried, friction, .. } = self.surfaces[surface];
        let relative = velocity - carried;
        let towards = relative.dot(normal);
        let speed_squared = relative.length_squared();
        let towards_squared = towards * towards;
        let mut sliding = relative - normal * towards;
        let more = if self.wish.up.dot(sliding) > 0.0 { friction.up } else { friction.down };
        if more > 0.0 {
            // One can stick to a slope and still go sideways on it.
            let side = self.wish.up.cross(normal);
            let side = if side.length_squared() > NOTHING { side.normalize() } else { Vec3::ZERO };
            let mut sideways = side.dot(sliding);
            if friction.sticking * friction.sticking * towards_squared >= sideways * sideways {
                sliding -= side * sideways;
                sideways = 0.0;
            }
            let sticking = friction.sticking + more;
            if sticking * sticking * towards_squared >= speed_squared - sideways * sideways - towards_squared {
                if sideways == 0.0 {
                    return carried;
                }
                sliding = side * sideways;
            }
        } else if (friction.sticking * friction.sticking + 1.0) * towards_squared >= speed_squared {
            return carried;
        }
        let sliding_squared = sliding.length_squared();
        if friction.sliding < 1.0 && sliding_squared >= NOTHING && sliding_squared > LEAST_SHARE * speed_squared {
            let faster = (speed_squared / sliding_squared).sqrt();
            sliding *= (1.0 - friction.sliding) * faster + friction.sliding;
            sliding -= normal * sliding.dot(normal);
        }
        sliding + carried
    }

    /// The velocity along the line between two surfaces.
    fn between(&mut self, first: usize, second: usize, velocity: Vec3) -> Vec3 {
        /// As in [`along`](Self::along).
        const LEAST_SHARE: f32 = 1e-3;

        let [one, other] = [first, second].map(|place| self.surfaces[place]);
        let across = one.normal.cross(other.normal);
        if across.length_squared() > NOTHING {
            let length = across.length();
            let line = across / length;
            // Where the line goes as both surfaces move.
            let carried = (across * (line.dot(one.velocity + other.velocity) * 0.5)
                + other.normal.cross(line) * one.normal.dot(one.velocity)
                + line.cross(one.normal) * other.normal.dot(other.velocity))
                / length;
            if !self.is_too_fast(carried) {
                let relative = velocity - carried;
                let speed_squared = relative.length_squared();
                let rise = self.wish.up.dot(line);
                let mut sliding = relative.dot(line);
                let more = if sliding * rise > 0.0 {
                    one.friction.up + other.friction.up
                } else {
                    one.friction.down + other.friction.down
                };
                let sticking = (one.friction.sticking + other.friction.sticking + more * rise) * 0.5;
                let friction = (one.friction.sliding + other.friction.sliding) * 0.5;
                let sliding_squared = sliding * sliding;
                if sticking * sticking * (speed_squared - sliding_squared) >= sliding_squared {
                    return carried;
                }
                if friction < 1.0 && sliding_squared > LEAST_SHARE * speed_squared {
                    sliding *= speed_squared.sqrt() / sliding.abs() * (1.0 - friction) + friction;
                }
                return carried + line * sliding;
            }
        }
        self.meetings[first].fault = Fault::Edge;
        self.meetings[second].fault = Fault::Edge;
        let order = if one.firmness > other.firmness { [second, first] } else { [first, second] };
        // The last one has its way.
        order.into_iter().fold(velocity, |velocity, surface| self.along(surface, velocity))
    }

    /// The velocity of the point where three surfaces meet.
    fn corner(&mut self, corner: [usize; 3], resort: Resort, velocity: Vec3) -> Vec3 {
        let [one, two, three] = corner.map(|place| self.surfaces[place]);
        let across = two.normal.cross(three.normal);
        let volume = one.normal.dot(across);
        if volume.abs() >= NOTHING {
            let carried = (across * one.velocity.dot(one.normal)
                + three.normal.cross(one.normal) * two.velocity.dot(two.normal)
                + one.normal.cross(two.normal) * three.velocity.dot(three.normal))
                / volume;
            if !self.is_too_fast(carried) {
                return carried;
            }
        }
        let corner = match resort {
            Resort::No => corner,
            Resort::ByFirmness => {
                self.sort();
                [self.support[0], self.support[1], self.support[2]]
            }
        };
        for surface in corner {
            self.meetings[surface].fault = Fault::Corner;
        }
        let [a, b, c] = corner;
        [[a, b], [a, c], [b, c]]
            .into_iter()
            .fold(velocity, |velocity, [first, second]| self.between(first, second, velocity))
    }

    fn is_too_fast(&self, velocity: Vec3) -> bool {
        velocity.abs().max_element() > self.wish.top_speed
    }

    /// Puts what is firm last, and then what is fast. What comes last has its way.
    fn sort(&mut self) {
        let rank = |surface: usize| {
            let Surface { firmness, velocity, .. } = self.surfaces[surface];
            (firmness, velocity.length_squared())
        };
        // Equal ones change places too, so no other way to sort gives the same order.
        for first in 0..self.support.len() {
            for second in first + 1..self.support.len() {
                if rank(self.support[first]) >= rank(self.support[second]) {
                    self.support.swap(first, second);
                }
            }
        }
    }
}

/// Whether three surfaces that cannot all have their way are sorted first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Resort {
    No,
    ByFirmness,
}

#[cfg(test)]
mod tests {
    use super::*;

    const WALK: Wish =
        Wish { velocity: Vec3::new(2.0, 1.0, 0.0), up: Vec3::Z, top_speed: 10.0, seconds: 0.5, least_seconds: 1.0 };

    /// A wall, floor or slope that stands still and takes the speed towards it.
    fn still(normal: Vec3, room: f32) -> Surface {
        let friction = Friction { sliding: 1.0, ..Friction::default() };
        Surface { normal, room, friction, firmness: Firmness::Fixed, ..Surface::default() }
    }

    fn is_close(one: Vec3, other: Vec3) -> bool {
        one.abs_diff_eq(other, 1e-4)
    }

    #[test]
    fn nothing_is_in_the_way() {
        let glide = glide(&[still(Vec3::X, 0.0)], &WALK);
        assert_eq!((glide.way, glide.velocity, glide.seconds), (Vec3::new(1.0, 0.5, 0.0), WALK.velocity, 0.5));
        assert_eq!(glide.touched, [false]);
    }

    #[test]
    fn a_wall_leaves_the_way_along_it() {
        // The wall is met after 0.1 seconds. Without friction, nothing of the speed is lost there.
        let glide_at = |sliding| {
            let wall = still(Vec3::NEG_X, 0.2);
            glide(&[Surface { friction: Friction { sliding, ..wall.friction }, ..wall }], &WALK)
        };
        let slowed = glide_at(1.0);
        assert!(is_close(slowed.way, Vec3::new(0.2, 0.5, 0.0)) && slowed.velocity == Vec3::Y, "{slowed:?}");
        assert_eq!(slowed.touched, [true]);
        let fast = glide_at(0.0);
        assert!((fast.velocity.y - 5.0_f32.sqrt()).abs() < 1e-5, "{fast:?}");
    }

    #[test]
    fn one_sticks_where_friction_is_high_enough() {
        // For each meter towards the wall, there is half a meter along it.
        let glide_at = |sticking| {
            let wall = still(Vec3::NEG_X, 0.0);
            glide(&[Surface { friction: Friction { sticking, ..wall.friction }, ..wall }], &WALK).velocity
        };
        assert_eq!([glide_at(0.49), glide_at(0.51)], [Vec3::Y, Vec3::ZERO]);
    }

    #[test]
    fn corners_hold_and_their_edges_lead() {
        let [wall, side, floor] = [Vec3::NEG_X, Vec3::NEG_Y, Vec3::Z].map(|normal| still(normal, 0.0));
        let down = Wish { velocity: Vec3::new(2.0, 1.0, -3.0), ..WALK };
        assert!(is_close(glide(&[wall, side], &down).velocity, Vec3::NEG_Z * 3.0));
        assert!(is_close(glide(&[wall, side, floor], &down).velocity, Vec3::ZERO));
    }

    #[test]
    fn what_moves_takes_others_along() {
        let platform = Surface { velocity: Vec3::new(1.0, 0.0, 2.0), ..still(Vec3::Z, 0.0) };
        let platform = Surface { friction: Friction { sticking: 1.0, ..platform.friction }, ..platform };
        let fall = Wish { velocity: Vec3::NEG_Z, ..WALK };
        assert_eq!(glide(&[platform], &fall).velocity, platform.velocity);
    }

    #[test]
    fn the_firmer_of_two_has_its_way() {
        // A door closes against a wall with somebody between them.
        let wall = still(Vec3::X, 0.0);
        let door = Surface { velocity: Vec3::NEG_X, firmness: Firmness::Moved, ..still(Vec3::NEG_X, 0.0) };
        let stand = Wish { velocity: Vec3::ZERO, ..WALK };
        for surfaces in [[wall, door], [door, wall]] {
            assert!(is_close(glide(&surfaces, &stand).velocity, Vec3::ZERO), "{surfaces:?}");
        }
    }

    #[test]
    fn it_ends_as_soon_as_it_is_enough() {
        let wish = Wish { least_seconds: 0.05, ..WALK };
        let glide = glide(&[still(Vec3::NEG_X, 0.2)], &wish);
        assert!((glide.seconds - 0.1).abs() < 1e-6 && is_close(glide.way, Vec3::new(0.2, 0.1, 0.0)), "{glide:?}");
        assert_eq!(glide.velocity, WALK.velocity);
    }
}
