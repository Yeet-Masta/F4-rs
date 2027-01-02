//! Pushes bodies apart where they touch, and moves everything on.
//!
//! [`Engine::solve`] is the second half of a step, after [contacts](super::contact) were found:
//!
//! 1. Each contact is prepared: how hard both have to be pushed at each point to change their speed there, and which
//!    speed they should have.
//! 2. In each round, [joints](super::joint) and what else [holds](Hold) bodies come first. Then contacts are solved one
//!    after the other: first its points, each by itself, and then its friction. So what one contact does is undone in part
//!    by the next, and gets better from round to round. At the end of a round, everything goes on a little, and falls.
//! 3. Each motion goes as far as all rounds together let it, its speed gets less by its damping, and its bodies follow.
//! 4. What was pushed how hard is remembered for the next step, and [told](Push).
//! 5. What has stood still for long enough comes to [rest](super::sleep).
//!
//! # Order
//!
//! Each contact changes what the next one sees, so the order is as in the original, and it has to stay so:
//!
//! 1. Joints, by the [rounds](super::cells::rounds) of the links between cells.
//! 2. Contacts between two motions, by the same rounds, and in each link as [`contact`](super::contact) has them.
//! 3. Contacts with what never moves, by the cell of the other one. Those of two cells have nothing in common.
//!
//! The original has a second solver for contacts, which solves four at once. None of its worlds uses it.
//!
//! # Speeds
//!
//! A contact does not see how fast two bodies move in a round, but how far they have come in all rounds so far and will
//! come in this one. That is why a [`Mover`] has more speed than its motion after the first round.

mod bounce;
mod contact;
pub(super) mod friction;
pub(super) mod movers;
pub(super) mod rows;

use std::{ops::Range, sync::LazyLock};

use glam::Vec3;

pub use self::{
    contact::Memory,
    movers::{End, Mover, Movers, Speed},
};

use self::contact::{Prepared, Solved, Task};
use super::{
    Engine, MotionKey,
    cells::{self, Cells, Link},
    contact::PieceKey,
    rules::Exceeded,
};
use crate::{BodyKey, METER, event::Impact};

/// How the rounds of a step are divided.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// How long the step is, in seconds.
    pub seconds: f32,
    /// How many rounds it has.
    pub rounds: usize,
    /// How many such steps a second has.
    pub steps_a_second: f32,
    /// Which part of the step a round is.
    share_of_round: f32,
    /// How long a round is, in seconds.
    pub round: f32,
    /// Which part of the speed of a round counts as gone when the next one begins.
    pub part: f32,
    /// By what the sum of all rounds has to be multiplied to be the speed of the step.
    pub share: f32,
    /// How fast two bodies have to go apart for each meter that they are in each other.
    pub push_back: f32,
    /// How fast they have to slide for each meter that they slid before. It is below 0, as they have to go back.
    pub pull_back: f32,
    /// How much room there is for each meter a second that two may come together.
    pub room_of_speed: f32,
}

impl Pace {
    /// How much of a push is used. With less than 1, things would sink into each other, and with more they would tremble.
    pub const DAMPING: f32 = 1.0;
    /// How much of what is wrong with a place is made up for in a round, if a step is a [usual](Self::USUAL) one.
    const STIFFNESS: f32 = 0.6;
    /// The same for friction, as a part of that.
    const OF_FRICTION: f32 = 0.5;
    /// The length of most steps, in seconds.
    const USUAL: f32 = 1.0 / 60.0;
    /// How many rounds such a step has, and at least each.
    const ROUNDS: f32 = 4.0;

    /// The rounds of a step. Longer steps have more of them.
    pub fn new(seconds: f32) -> Self {
        /// So much of a round counts as a whole one.
        const ALMOST: f32 = 0.999;

        let length = Self::USUAL / seconds;
        let rounds = (Self::ROUNDS / length + ALMOST).max(Self::ROUNDS).floor();
        let stiffness = Self::STIFFNESS / (rounds * length * Self::ROUNDS.recip());

        let steps_a_second = seconds.recip();
        let rounds_a_second = rounds * steps_a_second;
        let share_of_round = rounds.recip();
        let round = seconds * share_of_round;
        let part = stiffness / Self::DAMPING;
        Self {
            seconds,
            rounds: rounds as usize,
            steps_a_second,
            share_of_round,
            round,
            part,
            share: Self::DAMPING / stiffness * share_of_round,
            push_back: rounds_a_second * part,
            pull_back: -(stiffness * Self::OF_FRICTION / Self::DAMPING * rounds_a_second),
            room_of_speed: Self::DAMPING / stiffness * round,
        }
    }

    /// What a push of a whole step is in each round.
    fn a_round(&self, impulse: f32) -> f32 {
        impulse * self.share_of_round
    }
}

/// Something else than joints and contacts that holds bodies together or apart.
pub trait Hold {
    /// Changes the speeds of motions in a round of a step, after joints and before contacts do. Rounds count from 0.
    fn hold(&mut self, round: usize, pace: &Pace, movers: &mut Movers);

    /// The bodies that it holds together, which therefore [rest](super::sleep) together.
    fn joined(&self) -> &[[BodyKey; 2]] {
        &[]
    }
}

/// Nothing is held.
impl Hold for () {
    fn hold(&mut self, _: usize, _: &Pace, _: &mut Movers) {}
}

/// A contact at which two bodies were pushed apart in a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    /// The bodies.
    pub bodies: [BodyKey; 2],
    /// Which of their pieces touch.
    pub pieces: [PieceKey; 2],
    /// The places of both materials in the lists of their bodies.
    pub materials: [u16; 2],
    /// Where, in meters. What was pushed harder counts more.
    pub point: Vec3,
    /// The direction from the second body to the first.
    pub normal: Vec3,
    /// How hard, as kilograms times meters a second.
    pub impulse: f32,
    /// Which part of its push friction could give, from 0 to 1. With 1, nothing slid. It is 0 when the push begins, as
    /// friction holds from the next step on.
    pub held: f32,
    /// Whether it did not push in the step before. Only then does the original tell the game, as long as the game does not
    /// ask for more.
    pub begins: bool,
}

/// A contact in the rounds of a step.
#[derive(Debug)]
struct Job {
    prepared: Box<Prepared>,
    /// The places of both motions among the [`Movers`].
    movers: [usize; 2],
    solved: Solved,
}

impl Engine {
    /// Pushes apart what touches, and lets everything go on for the step that [has begun](Self::begin_step). What then
    /// pushes is in [`pushes`](Self::pushes). A step without time changes nothing.
    pub fn solve(&mut self, held: &mut impl Hold) {
        self.pushes.clear();
        self.broken.clear();
        self.exceeded.clear();
        self.rested.clear();
        if self.seconds.is_nan() || self.seconds <= 0.0 {
            return;
        }
        let pace = Pace::new(self.seconds);
        let mut movers = Movers::new(&self.moving, &self.motions, self.gravity, &pace);
        let mut joints = self.prepare_joints(&movers, &Movers::ends(&self.moving, &self.motions), &pace);
        let mut jobs = self.prepare_contacts(&movers, &pace);
        let links: Vec<_> = self.contacts.found().iter().map(|found| (found.is_fixed, found.link)).collect();
        let order = order(&links);
        for round in 0..pace.rounds {
            joints.hold(round, &pace, &mut movers);
            held.hold(round, &pace, &mut movers);
            for job in order.iter().flat_map(|part| part.clone()) {
                let Some(Job { prepared, movers: places, solved }) = jobs.get_mut(job) else { continue };
                let mut pair = movers.pair(*places);
                prepared.solve(&mut pair, round, &pace, solved);
                movers.set_pair(*places, pair);
            }
            if round + 1 < pace.rounds {
                movers.go_on(&pace);
            }
        }
        self.remember_joints(joints, &movers, &pace);
        self.go(|motion| {
            let before = motion.last_velocity;
            movers.finish(motion, &pace);
            motion.watch(before);
        });
        self.remember_contacts(jobs, &pace);
        let cells = self.nearest_cells();
        let joined: Vec<_> = self.joined().chain(held.joined().iter().copied()).collect();
        self.lay_to_rest(&joined);
        self.change_cells(&cells);
    }

    /// The contacts that pushed in the last step, in the order of [`Contacts::found`](super::contact::Contacts::found).
    pub fn pushes(&self) -> &[Push] {
        &self.pushes
    }

    /// What the game hears of the last step: the pushes that began in it, as far as one of both bodies
    /// [reports](crate::Body::reports_hits) them.
    pub(super) fn impacts(&self) -> impl Iterator<Item = Impact> + use<'_> {
        let reports = |body: &BodyKey| self.bodies.get(*body).is_some_and(|body| body.reports_hits);
        let told = self.pushes.iter().filter(move |push| push.begins && push.bodies.iter().any(reports));
        told.map(|&Push { bodies, materials, point, normal, impulse, .. }| {
            let surface = |side: usize| {
                let material = self.world.materials(bodies[side]).get(usize::from(materials[side]));
                material.map_or(0, |material| material.surface)
            };
            Impact {
                bodies,
                point: point * METER,
                normal,
                impulse: impulse * METER,
                surfaces: [surface(0), surface(1)],
            }
        })
    }

    /// Prepares all contacts of a step, in the order in which they were found.
    fn prepare_contacts(&mut self, movers: &Movers, pace: &Pace) -> Vec<Job> {
        /// What the original takes where nothing falls, in meters a second in a second.
        const USUAL_WEIGHT: f32 = 9.81;

        let weight = match self.gravity.length() {
            0.0 => USUAL_WEIGHT,
            weight => weight,
        };
        let ends = Movers::ends(&self.moving, &self.motions);
        let found = std::mem::take(&mut self.contacts.found);
        let jobs = found.iter().map(|found| {
            let motions = found.bodies.map(|body| self.motions.get(self.bodies.get(body)?.motion?));
            let places = motions.map(|motion| movers.place_of(motion));
            let ends = places.map(|place| ends[place]);
            let count = found.contact.points().len();
            let pact = self.pact(found);
            let surface = self.contacts.surface_mut(found)?;
            let marks = surface.point_marks();
            let task =
                Task { contact: &found.contact, marks, grip: found.grip, pact: pact.as_ref(), ends, weight, pace };
            let prepared = surface.memory.prepare(&task, &mut surface.points[..count], found.is_kept);
            Some(Job { prepared, movers: places, solved: Solved::default() })
        });
        // Each contact that was found is remembered by its pair, so that none is missing here.
        let jobs = jobs.collect::<Option<Vec<_>>>().unwrap_or_default();
        debug_assert_eq!(jobs.len(), found.len(), "a contact is not remembered");
        self.contacts.found = found;
        jobs
    }

    /// Writes down what each contact did, and what there is to tell of it.
    fn remember_contacts(&mut self, jobs: Vec<Job>, pace: &Pace) {
        let ends = Movers::ends(&self.moving, &self.motions);
        let found = std::mem::take(&mut self.contacts.found);
        for (found, Job { prepared, movers, solved }) in found.iter().zip(jobs) {
            let Some(surface) = self.contacts.surface_mut(found) else { continue };
            for (point, impulse) in surface.points.iter_mut().zip(solved.impulses) {
                point.impulse = impulse;
            }
            let pushed_before = surface.memory.pushed;
            let impulse = solved.impulses.iter().copied().filter(|&impulse| impulse > 0.0).sum::<f32>();
            if impulse > 0.0 {
                let (points, _) = prepared.points_now(&movers.map(|place| ends[place]), pace);
                let weighed = points.iter().zip(solved.impulses).filter(|(_, impulse)| *impulse > 0.0);
                let point = weighed.map(|(point, impulse)| point.position * impulse).sum::<Vec3>() / impulse;
                self.pushes.push(Push {
                    bodies: found.bodies,
                    pieces: found.pieces,
                    materials: found.materials,
                    point,
                    normal: prepared.normal(),
                    impulse,
                    held: solved.held,
                    begins: !pushed_before,
                });
            }
            if let Some(impulse) = solved.exceeded {
                self.exceeded.push(Exceeded { bodies: found.bodies, impulse });
            }
            // On a belt, everything goes on although nothing slides.
            let has_belt = prepared.has_belt();
            surface.memory.keep(prepared, &solved);
            surface.sticks = surface.memory.slide.held == 1.0 && !has_belt;
        }
        self.contacts.found = found;
    }

    /// The cells that are nearest to all motions that are awake, and the centers of these.
    fn nearest_cells(&self) -> Vec<(MotionKey, u8, Vec3)> {
        let awake = self.moving.iter().flatten().filter_map(|&key| Some((key, self.motions.get(key)?.center)));
        awake.map(|(key, center)| (key, self.cells.nearest(center), center)).collect()
    }

    /// Puts motions into other cells that came nearer to them, and moves the cells along. What has just come to rest is
    /// still among them, as in the original.
    fn change_cells(&mut self, places: &[(MotionKey, u8, Vec3)]) {
        for &(key, cell, _) in places {
            self.move_to_cell(key, cell);
        }
        self.cells.recount(places.iter().map(|&(_, cell, center)| (cell, center)));
    }
}

/// All links, round after round.
static LINKS: LazyLock<Vec<Link>> = LazyLock::new(|| cells::rounds(Cells::COUNT as u8).into_iter().flatten().collect());

/// When something is solved that is between two cells. What never moves has none, and counts as being in the other one.
pub(super) fn turn_of(cells: [Option<u8>; 2]) -> usize {
    let [one, other] = cells;
    let [one, other] = [one.or(other), other.or(one)].map(Option::unwrap_or_default);
    let link = (one.min(other), one.max(other));
    LINKS.iter().position(|other| *other == link).unwrap_or(LINKS.len())
}

/// The order in which contacts are solved, as places in the list of those that were found. Of each, it takes whether one of
/// both never moves, and its link.
///
/// The list goes by link, and what never moves comes last.
fn order(links: &[(bool, Link)]) -> Vec<Range<usize>> {
    let moving = links.partition_point(|(is_fixed, _)| !is_fixed);
    let of_link = |link: &Link| {
        let start = links.partition_point(|other| *other < (false, *link));
        start..links.partition_point(|other| *other <= (false, *link))
    };
    let mut order: Vec<_> = LINKS.iter().map(of_link).collect();
    order.retain(|part| !part.is_empty());
    order.push(moving..links.len());
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contacts_are_solved_link_by_link() {
        let moving = [(0, 0), (0, 0), (0, 1), (1, 1), (2, 2)].map(|link| (false, link));
        let links = [&moving[..], &[(true, (0, 0)), (true, (1, 1))]].concat();
        // Each cell is in the first round with itself, so what is between two comes later, and what never moves last.
        assert_eq!(order(&links), [0..2, 3..4, 4..5, 2..3, 5..7]);
        assert!(order(&[]).iter().all(Range::is_empty));
    }

    #[test]
    fn joints_take_their_turn_with_their_cells() {
        // What never moves is where the other one is. Two cells come after each of them alone.
        assert_eq!(turn_of([None, Some(3)]), turn_of([Some(3), Some(3)]));
        assert_eq!(turn_of([Some(4), Some(1)]), turn_of([Some(1), Some(4)]));
        assert!(turn_of([Some(0), Some(1)]) > turn_of([Some(15), None]).min(turn_of([Some(1), None])));
        assert_eq!(turn_of([Some(0), None]), 0);
    }

    #[test]
    fn longer_steps_have_more_rounds() {
        let [short, usual, long] = [1.0 / 120.0, 1.0 / 60.0, 1.0 / 30.0].map(Pace::new);
        assert_eq!([short.rounds, usual.rounds, long.rounds], [4, 4, 8]);
        // A round of a short step makes up for less.
        assert_eq!([short.part, usual.part, long.part], [0.3, 0.6, 0.6]);
        assert_eq!([usual.push_back, usual.pull_back], [144.0, -72.0]);
        assert!((long.round - 1.0 / 240.0).abs() < 1e-9 && (long.share - 1.0 / 4.8).abs() < 1e-6);
    }
}
