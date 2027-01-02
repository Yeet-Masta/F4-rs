//! A contact as the solver works on it: prepared once for a step, and then solved in each round.

use glam::Vec3;

use super::{
    Pace,
    bounce::Bounce,
    friction::{Friction, Patch, Slide},
    movers::{End, Mover},
    rows::{Arms, arms_at, give, last_speed_apart, mass_of, push, speed_apart},
};
use crate::engine::{
    contact::{Contact, Grip, Mark, Point, PointMemory},
    packed::cut,
};

/// What the solver remembers of a contact from step to step, besides its [points](PointMemory).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    /// How far both have slid over each other.
    pub slide: Slide,
    bounce: Bounce,
    /// What was prepared for the last step.
    prepared: Option<Box<Prepared>>,
    /// Whether any point pushed in the last step.
    pub pushed: bool,
}

/// A contact with all that the rounds of a step need.
#[derive(Clone, Debug, PartialEq)]
pub struct Prepared {
    /// From the second body to the first.
    normal: Vec3,
    /// Points away from the plane of the points. It is about the normal.
    plane: Vec3,
    /// How far the first point is from the [center](Self::leading) along the normal.
    height: f32,
    points: [Row; 4],
    count: usize,
    friction: Option<Friction>,
    /// Whether a push may be taken back in a later round, and even more than that. Then both do not come apart in this
    /// step. That is not so if they have just bounced.
    sticks: bool,
    /// Whether only the last round of a step stops both.
    is_late: bool,
}

/// A point of a contact.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Row {
    arms: Arms,
    /// How hard to push to change the speed at the point by 1.
    mass: f32,
    /// How fast both have to go apart there in the end. It is below 0 as long as there is room between them.
    wanted: f32,
}

/// What the rounds of a step find out about a contact.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Solved {
    /// How hard each point was pushed in all rounds together.
    pub impulses: [f32; 4],
    /// See [`Slide::held`].
    pub held: f32,
}

/// A contact as it was found, and what a step has for all of them.
#[derive(Clone, Copy, Debug)]
pub struct Task<'a> {
    /// Where both touch.
    pub contact: &'a Contact,
    /// Which corner each point is.
    pub marks: [Option<Mark>; 4],
    /// How their surfaces act on each other.
    pub grip: Grip,
    /// What moves both bodies.
    pub ends: [End; 2],
    /// How strong gravity is.
    pub weight: f32,
    /// The rounds of the step.
    pub pace: &'a Pace,
}

/// How fast what is deep may come out, in meters a second.
const WAY_OUT: f32 = 1.0;
/// Which part of what is deep comes out in a step.
const PART_OUT: f32 = 0.05;
/// No room at all between two surfaces, but for rounding.
const NOTHING: f32 = f32::EPSILON;

impl Memory {
    /// Prepares a contact that was worked out in this step, or takes over what was prepared for the last one if nothing
    /// moved much. `points` is what is remembered of its points.
    pub fn prepare(&mut self, task: &Task, points: &mut [PointMemory], is_kept: bool) -> Box<Prepared> {
        let impulse = sum_of_impulses(points);
        match self.prepared.take() {
            Some(mut prepared) if is_kept && prepared.count == points.len() => {
                prepared.go_on(task, points, impulse, &mut self.slide);
                prepared
            }
            Some(mut old) => {
                // Its memory is used again.
                *old = Prepared::new(task, points, impulse, self);
                old
            }
            None => Box::new(Prepared::new(task, points, impulse, self)),
        }
    }

    /// Remembers what came out of a step.
    pub fn keep(&mut self, prepared: Box<Prepared>, solved: &Solved) {
        self.slide.held = cut(solved.held);
        self.pushed = solved.impulses.iter().any(|&impulse| impulse > 0.0);
        self.prepared = Some(prepared);
    }
}

impl Prepared {
    fn new(task: &Task, memory: &mut [PointMemory], impulse: f32, known: &mut Memory) -> Self {
        let Task { contact, grip, ends, pace, .. } = task;
        let normal = contact.normal;
        let points = contact.points();
        let mut rows = [Row::default(); 4];
        for ((row, point), memory) in rows.iter_mut().zip(points).zip(memory) {
            let arms = arms_at(ends, point.position, Vec3::ZERO, normal);
            let speed = last_speed_apart(ends, normal, &arms);
            let room = room_left(point.distance, speed, memory, contact.is_new_side, pace);
            *row = Row { arms, mass: mass_of(give(ends, &arms, &arms, 1.0)), wanted: -pace.push_back * room };
        }
        // Only what was pushed together in the last step can be held by friction.
        let friction = (grip.friction != 0.0 && impulse != 0.0 && !contact.is_ahead).then(|| {
            let patch = Patch { normal, points, impulse, friction: grip.friction };
            Friction::new(&patch, ends, &mut known.slide, pace)
        });
        let plane = match points {
            [first, second, third, ..] => {
                let plane = (second.position - first.position).cross(third.position - first.position);
                plane.try_normalize().unwrap_or(normal)
            }
            _ => normal,
        };
        let center = leading(ends).center;
        let height = points.first().map_or(0.0, |first| (first.position - center).dot(normal));
        let mut prepared = Self {
            normal,
            plane,
            height,
            points: rows,
            count: points.len(),
            friction,
            sticks: true,
            is_late: contact.is_ahead,
        };
        if grip.bounce != 0.0 && !contact.is_ahead {
            prepared.bounce(task, known);
        }
        prepared
    }

    /// Sends both back where they have been stopped.
    fn bounce(&mut self, task: &Task, known: &mut Memory) {
        let [first, second] = &task.ends;
        let speeds: [f32; 4] = std::array::from_fn(|place| {
            let arms = &self.points[place].arms;
            let turning = arms[1] * second.spin + arms[0] * first.spin;
            (turning + (first.velocity - second.velocity) * self.normal).element_sum()
        });
        let Some(returns) = known.bounce.update(task.marks, &speeds[..self.count], task.weight, task.pace) else {
            return;
        };
        let give = first.inverse_mass + second.inverse_mass;
        for (row, speed) in self.points.iter_mut().zip(returns) {
            if let Some(speed) = speed {
                // What is hit off its center goes back with less.
                row.wanted = task.grip.bounce * speed * (row.mass * give);
            }
        }
        self.sticks = false;
        if let Some(friction) = &mut self.friction {
            friction.let_go();
        }
        known.slide.held = 0.0;
    }

    /// Takes the contact of the last step as it was, after both have moved a little.
    fn go_on(&mut self, task: &Task, memory: &mut [PointMemory], impulse: f32, slide: &mut Slide) {
        let Task { grip, ends, pace, .. } = task;
        for (row, memory) in self.points.iter_mut().zip(memory.iter_mut()) {
            let way = last_speed_apart(ends, self.normal, &row.arms) * pace.seconds;
            let out = (memory.offset * -PART_OUT).min(WAY_OUT * pace.seconds);
            memory.offset += out;
            memory.last += way;
            row.wanted += out * pace.push_back - way * pace.push_back;
        }
        if grip.friction == 0.0 || impulse == 0.0 {
            self.friction = None;
        } else if let Some(friction) = &mut self.friction {
            friction.go_on(ends, impulse, grip.friction, slide, pace);
        } else {
            let (points, count) = self.points_now(ends, pace);
            let patch = Patch { normal: self.normal, points: &points[..count], impulse, friction: grip.friction };
            self.friction = Some(Friction::new(&patch, ends, slide, pace));
        }
    }

    /// Where its points are by now. They move and turn with the second body, or with the first one if the second never
    /// moves.
    pub fn points_now(&self, ends: &[End; 2], pace: &Pace) -> ([Point; 4], usize) {
        let end = leading(ends);
        let (side, sign) = if ends[1].is_fixed { (0, 1.0) } else { (1, -1.0) };
        let arm = |row: &Row| self.normal.cross(end.axes * row.arms[side]) * sign;
        let first = arm(&self.points[0]) + self.normal * self.height;
        let slope = self.normal.dot(self.plane);
        let slope = if slope.abs() <= f32::EPSILON { 1.0 } else { slope };
        let mut points = [Point::default(); 4];
        for (place, (point, row)) in points.iter_mut().zip(&self.points).enumerate().take(self.count) {
            let arm = arm(row);
            // The arm of a push does not say how far along the normal its point is, but all are on one plane.
            let from_center =
                if place == 0 { first } else { arm + self.normal * ((first - arm).dot(self.plane) / slope) };
            *point = Point { position: from_center + end.center, distance: -row.wanted * pace.room_of_speed };
        }
        (points, self.count)
    }

    /// From the second body to the first.
    pub fn normal(&self) -> Vec3 {
        self.normal
    }

    /// Pushes both apart where they come together, and then slows them down along the surface.
    pub fn solve(&self, movers: &mut [Mover; 2], is_last: bool, solved: &mut Solved) {
        if self.is_late && !is_last {
            return;
        }
        for (row, impulse) in self.points.iter().zip(&mut solved.impulses).take(self.count) {
            let missing = row.wanted - speed_apart(movers, self.normal, &row.arms);
            if impulse.max(missing) <= 0.0 {
                continue;
            }
            let least = if self.sticks { -*impulse } else { 0.0 };
            let more = (row.mass * missing).max(least);
            *impulse += more;
            push(movers, more, self.normal, &row.arms);
        }
        if let Some(friction) = &self.friction {
            friction.solve(movers, is_last, &mut solved.held);
        }
    }
}

/// The one whose center the places of a contact are measured from.
fn leading(ends: &[End; 2]) -> &End {
    if ends[1].is_fixed { &ends[0] } else { &ends[1] }
}

/// How much room there is for both to come together at a point in this step. It is below 0 if they have to go apart.
///
/// What is deep must not jump out. So some of its depth is not seen, which is the [offset](PointMemory::offset), and that
/// gets less with each step.
fn room_left(distance: f32, speed: f32, memory: &mut PointMemory, is_new_side: bool, pace: &Pace) -> f32 {
    let longest_way = WAY_OUT * pace.seconds;
    let expected = if is_new_side { memory.last } else { speed * pace.seconds + memory.last };
    if memory.offset >= -NOTHING && distance > expected - longest_way {
        memory.last = distance;
        return distance;
    }
    let out = if is_new_side {
        (distance * -PART_OUT).min(longest_way).max(0.0)
    } else {
        (memory.offset * -PART_OUT).min(longest_way)
    };
    let room = distance - memory.offset - out;
    // It is deeper than it could have become by moving, so that much is not seen either.
    let surprise = expected.min(0.0) - (distance - memory.offset);
    let surprise = if surprise > longest_way + out * 2.0 { surprise } else { 0.0 };
    memory.offset = (memory.offset + out - surprise).max(distance - out).min(-NOTHING);
    memory.last = room + surprise;
    memory.last
}

/// How hard all points were pushed together.
fn sum_of_impulses(points: &[PointMemory]) -> f32 {
    match points {
        // The original adds four in this order.
        [one, two, three, four] => (one.impulse + three.impulse) + (two.impulse + four.impulse),
        points => points.iter().map(|point| point.impulse).sum(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something at one point under a body, which pushes it up as hard as it has to.
    fn floor() -> Prepared {
        let row = Row { mass: 1.0, ..Row::default() };
        Prepared {
            normal: Vec3::Z,
            plane: Vec3::Z,
            height: 0.0,
            points: [row; 4],
            count: 1,
            friction: None,
            sticks: true,
            is_late: false,
        }
    }

    #[test]
    fn what_is_only_met_on_the_way_stops_in_the_last_round() {
        for is_late in [false, true] {
            let contact = Prepared { is_late, ..floor() };
            let falling = Mover { velocity: Vec3::NEG_Z, inverse_mass: 1.0, ..Mover::default() };
            let (mut movers, mut solved) = ([falling, Mover::default()], Solved::default());
            contact.solve(&mut movers, false, &mut solved);
            assert_eq!(movers[0].velocity.z, if is_late { -1.0 } else { 0.0 });
            contact.solve(&mut movers, true, &mut solved);
            assert_eq!(movers[0].velocity.z, 0.0);
        }
    }

    #[test]
    fn friction_is_remembered_with_few_digits() {
        let mut memory = Memory::default();
        memory.keep(Box::new(floor()), &Solved { impulses: [1.0, 0.0, 0.0, 0.0], held: 0.7 });
        // The original keeps the upper 16 of the 32 bits: 0.7 is 0x3f333333.
        assert_eq!((memory.slide.held, memory.pushed), (f32::from_bits(0x3f33_0000), true));
    }
}
