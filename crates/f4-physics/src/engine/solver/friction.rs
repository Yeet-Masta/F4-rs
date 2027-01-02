//! What keeps two bodies from sliding over each other, and from twisting.

use glam::Vec3;

use super::{
    Pace,
    movers::{End, Mover},
    rows::{Arms, arms_around, arms_at, give, last_speed_apart, mass_of, push, speed_apart},
};
use crate::engine::{contact::Point, rules::Drag};

/// Friction of a contact, at the middle of its points: in two directions along the surface, and around the normal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Friction {
    directions: [Vec3; 2],
    arms: [Arms; 2],
    /// How hard to push in each direction to change the speed there by 1, and how much a push for one of them changes
    /// that for the other.
    masses: [f32; 2],
    shared_mass: f32,
    /// How fast both should go in each direction, to make up for how far they have slid.
    wanted: [f32; 2],
    twist: Twist,
    /// How fast belts want them to go in each direction, and to turn.
    drag: [f32; 3],
    /// How hard it can push in a round at most.
    limit: f32,
}

/// Friction around the normal.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Twist {
    arms: Arms,
    mass: f32,
    wanted: f32,
    /// How far the points are from their middle.
    radius: f32,
}

/// How far two bodies have slid over each other while they held on to each other, for which friction makes up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Slide {
    /// Along the surface, in meters.
    pub way: Vec3,
    /// Around the normal, in radians.
    pub angle: f32,
    /// Which part of its push friction could give in the last round: 1 if nothing slid, and less the faster it slid. Only
    /// this part of the way counts in the next step.
    pub held: f32,
}

/// What friction depends on.
#[derive(Clone, Copy, Debug)]
pub struct Patch<'a> {
    /// From the second body to the first.
    pub normal: Vec3,
    /// Where they touch.
    pub points: &'a [Point],
    /// How hard all points together were pushed apart in the last step.
    pub impulse: f32,
    /// How much they hold on to each other.
    pub friction: f32,
}

impl Friction {
    /// Prepares the friction of a contact, and takes what slid in the last step into `slide`.
    pub fn new(patch: &Patch, ends: &[End; 2], slide: &mut Slide, pace: &Pace) -> Self {
        let Patch { normal, points, .. } = *patch;
        let middle = points.iter().map(|point| point.position).sum::<Vec3>() * (points.len() as f32).recip();
        let away = points.first().map_or(Vec3::ZERO, |first| middle - first.position);
        let radius = (away.length_squared() + f32::EPSILON * f32::EPSILON).sqrt();
        let nearest = points.iter().map(|point| point.distance).fold(f32::MAX, f32::min);

        let directions = across(normal);
        let twist_arms = arms_around(ends, normal);
        slide.go_on(ends, normal, middle, pace);
        let wanted = directions.map(|direction| slide.way.dot(direction) * pace.pull_back);

        // The first body touches where its own surface is.
        let arms = directions.map(|direction| arms_at(ends, middle, normal * nearest, direction));
        let gives = arms.each_ref().map(|arms| give(ends, arms, arms, 1.0));
        let shared = give(ends, &arms[0], &arms[1], directions[0].dot(directions[1]));
        // The inverse of how both directions give way together.
        let scale = Pace::DAMPING / (gives[0] * gives[1] - shared * shared);
        Self {
            directions,
            arms,
            masses: [gives[1] * scale, gives[0] * scale],
            shared_mass: -shared * scale,
            wanted,
            twist: Twist {
                arms: twist_arms,
                mass: mass_of(give(ends, &twist_arms, &twist_arms, 0.0)) / radius,
                wanted: slide.angle * pace.pull_back,
                radius,
            },
            drag: [0.0; 3],
            limit: pace.a_round(patch.impulse) * patch.friction,
        }
    }

    /// Lets the first body slide over the second one as belts want it. `held` is [`Slide::held`].
    pub fn pull(&mut self, drag: &Drag, normal: Vec3, held: f32, pace: &Pace) {
        let [along, across] = self.directions.map(|direction| direction.dot(drag.velocity));
        let around = normal.dot(drag.spin);
        self.drag = [-along, -across, -around];
        let part = pace.pull_back * pace.seconds * held;
        self.wanted[0] += along * part;
        self.wanted[1] += across * part;
        self.twist.wanted += around * part;
    }

    /// Lets nothing pull any more.
    pub fn stop_pulling(&mut self) {
        self.drag = [0.0; 3];
    }

    /// Takes over what was prepared for the last step, after both have gone on. `impulse` is how hard the points were
    /// pushed apart there.
    pub fn go_on(&mut self, ends: &[End; 2], impulse: f32, friction: f32, slide: &mut Slide, pace: &Pace) {
        self.limit = pace.a_round(impulse) * friction;
        let speed = |place: usize| last_speed_apart(ends, self.directions[place], &self.arms[place]);
        let speeds = [speed(0), speed(1)];
        let turning = last_speed_apart(ends, Vec3::ZERO, &self.twist.arms);

        let part = pace.pull_back * pace.seconds;
        for (wanted, speed) in self.wanted.iter_mut().zip(speeds) {
            *wanted = (*wanted + speed * part) * slide.held;
        }
        self.twist.wanted = (self.twist.wanted + turning * part) * slide.held;
        let speed = self.directions[0] * speeds[0] + self.directions[1] * speeds[1];
        slide.way = (slide.way + speed * pace.seconds) * slide.held;
        slide.angle = (slide.angle + turning * pace.seconds) * slide.held;
    }

    /// Lets go of both after they have bounced: what slid before does not count any more, and they twist more easily.
    pub fn let_go(&mut self) {
        const LEFT: f32 = 0.25;
        self.wanted = [0.0; 2];
        self.twist.wanted = 0.0;
        self.twist.mass *= LEFT;
    }

    /// Slows both down along the surface, as far as the limit lets it. `held` becomes the part of the push that it could
    /// give.
    pub fn solve(&self, movers: &mut [Mover; 2], round: usize, pace: &Pace, held: &mut f32) {
        // Speeds are those of all rounds so far together, and so is what belts add to them.
        let drag = self.drag.map(|speed| speed * (1.0 + pace.part * round as f32));
        let missing = |place: usize| {
            self.wanted[place] + drag[place] - speed_apart(movers, self.directions[place], &self.arms[place])
        };
        let [first, second] = [missing(0), missing(1)];
        let turning = self.twist.wanted + drag[2] - speed_apart(movers, Vec3::ZERO, &self.twist.arms);
        let mut pushes =
            [self.masses[0] * first + self.shared_mass * second, self.masses[1] * second + self.shared_mass * first];
        let mut twist = self.twist.mass * turning;

        let along = pushes[0] * pushes[0] + pushes[1] * pushes[1];
        if along + twist * twist > self.limit * self.limit {
            if self.limit == 0.0 {
                *held = 0.0;
                return;
            }
            let share = share_of_sliding(first * first + second * second, self.twist.radius * turning);
            let slides = (self.limit * share / along.sqrt()).min(1.0);
            let twists = (self.limit * (1.0 - share).max(LEAST_SHARE) / twist.abs()).min(1.0);
            pushes = pushes.map(|push| push * slides);
            twist *= twists;
            if round + 1 == pace.rounds {
                // The larger one counts, unless the other one is very small.
                *held = (slides.min(twists) * LEAST_SHARE.recip()).min(slides.max(twists));
            }
        } else {
            *held = 1.0;
        }
        for (place, impulse) in pushes.into_iter().enumerate() {
            push(movers, impulse, self.directions[place], &self.arms[place]);
        }
        push(movers, twist * self.twist.radius, Vec3::ZERO, &self.twist.arms);
    }
}

/// The least part of the limit that is left for sliding, and for twisting.
const LEAST_SHARE: f32 = 1.0 / 15.0;

/// Which part of the limit is there for sliding. The faster both twist, the less.
fn share_of_sliding(speed_squared: f32, twisting: f32) -> f32 {
    let twisting = twisting * twisting;
    if twisting == 0.0 { 1.0 } else { (speed_squared * 0.5 / twisting).clamp(LEAST_SHARE, 1.0) }
}

impl Slide {
    /// Adds how far belts moved under both, as far as they held on to each other.
    pub fn pull(&mut self, drag: &Drag, normal: Vec3, pace: &Pace) {
        self.way += drag.velocity * (self.held * pace.seconds);
        self.angle += normal.dot(drag.spin) * (self.held * pace.seconds);
    }

    /// Adds how both moved over each other at a point in the last step, and keeps the part of all that was held.
    fn go_on(&mut self, ends: &[End; 2], normal: Vec3, point: Vec3, pace: &Pace) {
        let [first, second] = ends;
        let turning = first.last_speed_by_turning(point) - second.last_speed_by_turning(point);
        let velocity = first.last_velocity - second.last_velocity + turning;
        let way = (self.way + velocity * pace.seconds) * self.held;
        self.way = way - normal * normal.dot(way);
        let spin = first.axes * first.last_spin - second.axes * second.last_spin;
        self.angle = (self.angle + normal.dot(spin) * pace.seconds) * self.held;
    }
}

/// Two directions along a surface.
fn across(normal: Vec3) -> [Vec3; 2] {
    let Vec3 { x, y, z } = normal;
    let (flat, steep) = (x * x + y * y, z * z + x * x);
    let direction = if flat < steep { Vec3::new(-z, 0.0, x) } else { Vec3::new(-y, x, 0.0) };
    [direction, normal.cross(direction)].map(|direction| direction * flat.max(steep).sqrt().recip())
}
