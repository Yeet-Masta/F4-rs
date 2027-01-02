//! Small pieces that fly off walls, fall, roll and come to rest, such as splinters and crumbs of concrete.
//!
//! A piece is a few [balls](Grains) that keep their places in it. All balls are moved first, and then pushed out of what
//! they ran into, which gives the piece its new place and with it its new speed. This is known as position based dynamics.
//!
//! Pieces touch each other and what the caller says is solid, but push nothing else in the game. Therefore they can have a
//! solver of their own beside [`Physics`](crate::Physics), which would be too careful for hundreds of crumbs.
//!
//! The same input gives the same result, however many threads there are.

mod contact;
mod grains;
mod obstacle;
mod piece;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use glam::Vec3;
use rayon::prelude::*;

pub use self::{
    grains::Grains,
    obstacle::{Form, Obstacle, Surface},
};
use self::{
    obstacle::Placed,
    piece::{Mover, Nearby, Other, Piece},
};
use crate::{
    body::{Pose, Velocity},
    shape::Bounds,
    tree::Tree,
};

/// How debris moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    /// How much faster everything falls each second.
    pub gravity: Vec3,
    /// The radius of each ball.
    pub radius: f32,
    /// How much pieces hold on to what they slide over, before they slide and while they do.
    pub friction: [f32; 2],
    /// The same between two pieces.
    pub friction_between: f32,
    /// How much of its speed a piece keeps that hits something, from 0 to 1.
    pub bounce: f32,
    /// Which part of its speed a piece loses each second by itself.
    pub damping: f32,
    /// The fastest that a piece can be.
    pub top_speed: f32,
    /// What is slower than this for a while stays where it is.
    pub rest_speed: f32,
}

/// Says which piece it is, as long as the [`Solver`] has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PieceKey(u64);

/// A push away from a point, as by an explosion. It wakes what rests.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    /// Where it comes from.
    pub center: Vec3,
    /// How far it reaches.
    pub radius: f32,
    /// How much faster it makes things at its border and at its center.
    pub speeds: [f32; 2],
    /// How much it also lifts them, compared with pushing them away.
    pub lift: f32,
}

/// Where a piece is and what it does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// Where its model is.
    pub pose: Pose,
    /// How it moves.
    pub velocity: Velocity,
    /// Whether it moves. What came to rest does not, until something wakes it.
    pub is_awake: bool,
}

/// All pieces of debris, and time for them.
#[derive(Clone, Debug)]
pub struct Solver {
    rules: Rules,
    /// In the order of their keys.
    pieces: Vec<Piece>,
    next_key: u64,
    /// The obstacles of the last step, sorted.
    known: Vec<u64>,
    /// Memory for the balls of a step, which is kept for the next one.
    balls: Balls,
}

/// The balls of all pieces that matter in a part of a step, each seen from where the center of its piece was.
#[derive(Clone, Debug, Default)]
struct Balls {
    start: Vec<Vec3>,
    now: Vec<Vec3>,
}

/// How often places are looked at in a step. More make fast pieces more exact.
const PARTS: u8 = 2;
/// How often balls are pushed apart in each part. More make piles firmer.
const ROUNDS: u8 = 6;
/// How many pieces a thread takes at once.
const AT_ONCE: usize = 16;

impl Solver {
    /// A world without debris.
    pub fn new(rules: Rules) -> Self {
        Self { rules, pieces: Vec::new(), next_key: 0, known: Vec::new(), balls: Balls::default() }
    }

    /// How debris moves here.
    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    /// Adds a piece. `pose` is where its model is.
    pub fn add(&mut self, grains: &Arc<Grains>, pose: Pose, velocity: Velocity) -> PieceKey {
        let key = PieceKey(self.next_key);
        self.next_key += 1;
        self.pieces.push(Piece::new(key, Arc::clone(grains), pose, velocity));
        key
    }

    /// Takes pieces away for which `stays` is false. What lay on them falls.
    pub fn retain(&mut self, mut stays: impl FnMut(PieceKey) -> bool) {
        self.pieces.retain(|piece| stays(piece.key));
    }

    /// Where a piece is.
    pub fn state(&self, key: PieceKey) -> Option<State> {
        self.find(key).map(|piece| self.pieces[piece].state())
    }

    /// Lets a piece rest where it is, until something wakes it.
    pub fn lay_to_rest(&mut self, key: PieceKey) {
        if let Some(piece) = self.find(key) {
            self.pieces[piece].fall_asleep();
        }
    }

    /// How many balls the pieces have that move now. This is what a step costs.
    pub fn moving_balls(&self) -> usize {
        self.pieces.iter().filter(|piece| piece.is_awake()).map(|piece| piece.grains.count()).sum()
    }

    /// The box that pieces which move can come into in some seconds, or an [empty](Bounds::is_empty) one.
    ///
    /// Obstacles outside of it make no difference.
    pub fn reach(&self, seconds: f32) -> Bounds {
        let awake = self.pieces.iter().filter(|piece| piece.is_awake());
        awake.fold(Bounds::EMPTY, |all, piece| all.with(piece.reach(&self.rules, seconds)))
    }

    /// Lets time pass.
    ///
    /// Each [`Obstacle::id`] may be there once. What rests on an obstacle that moves, or is not in the list any more,
    /// wakes up. So obstacles under what rests have to be in it, too.
    pub fn step(&mut self, seconds: f32, obstacles: &[Obstacle], pushes: &[Push]) {
        for piece in &mut self.pieces {
            pushes.iter().for_each(|push| piece.push(push));
        }
        self.wake(obstacles);
        if seconds.is_nan() || seconds <= 0.0 {
            return;
        }
        let mut movers = self.movers(seconds, obstacles);
        if movers.is_empty() {
            return;
        }
        for part in 0..PARTS {
            let times = [part, part + 1].map(|part| f32::from(part) / f32::from(PARTS));
            let placed: Vec<Placed> = obstacles.iter().map(|obstacle| obstacle.between(times[0], times[1])).collect();
            self.part_step(&mut movers, &placed, seconds / f32::from(PARTS));
        }
        for mover in &movers {
            let touched = mover.touched().map(|obstacle| obstacles[obstacle as usize].id);
            self.pieces[mover.piece].touch(touched);
        }
        self.rest(&movers, seconds);
    }

    fn find(&self, key: PieceKey) -> Option<usize> {
        self.pieces.binary_search_by_key(&key, |piece| piece.key).ok()
    }

    /// Wakes what something moves near to, and what lies on something that is gone.
    fn wake(&mut self, obstacles: &[Obstacle]) {
        let mut known: Vec<_> = obstacles.iter().map(|obstacle| obstacle.id).collect();
        known.sort_unstable();
        let moved: Vec<_> = obstacles.iter().filter(|it| it.has_moved()).map(Obstacle::swept_bounds).collect();
        if known != self.known || !moved.is_empty() {
            let is_there = |id: &u64| known.binary_search(id).is_ok();
            for piece in self.pieces.iter_mut().filter(|piece| !piece.is_awake()) {
                let bounds = piece.reach(&self.rules, 0.0);
                if !piece.lies_on.iter().all(is_there) || moved.iter().any(|moved| moved.touches(&bounds)) {
                    piece.wake();
                }
            }
            self.known = known;
        }
        // Pieces that lean on each other follow one another.
        let falls: Vec<_> = (0..self.pieces.len())
            .filter(|&index| {
                let piece = &self.pieces[index];
                let is_firm = |key: &PieceKey| self.find(*key).is_some_and(|other| !self.pieces[other].is_falling());
                !piece.is_awake() && !piece.leans_on.iter().all(is_firm)
            })
            .collect();
        for index in falls {
            self.pieces[index].wake();
        }
    }

    /// The pieces that move, with everything that they can come near to.
    fn movers(&self, seconds: f32, obstacles: &[Obstacle]) -> Vec<Mover> {
        let (rules, pieces) = (&self.rules, &self.pieces);
        let reaches: Vec<_> =
            pieces.par_iter().with_min_len(AT_ONCE).map(|piece| piece.reach(rules, seconds)).collect();
        let awake: Vec<_> = (0..pieces.len()).filter(|&piece| pieces[piece].is_awake()).collect();
        if awake.is_empty() {
            return Vec::new();
        }
        let around = awake.iter().fold(Bounds::EMPTY, |all, &piece| all.with(reaches[piece]));
        let in_reach = |bounds: &Bounds| bounds.touches(&around);
        let neighbors = Tree::of(reaches.iter().copied().zip(0..).filter(|(bounds, _)| in_reach(bounds)).collect());
        let boxes = obstacles.iter().map(Obstacle::swept_bounds).zip(0..).filter(|(bounds, _)| in_reach(bounds));
        let tree = Tree::of(boxes.collect());
        let find = |tree: &Tree<u32>, bounds: &Bounds| {
            let mut found = Vec::new();
            let distance = |own: &Bounds| if own.touches(bounds) { 0.0 } else { f32::INFINITY };
            tree.visit(0.0, distance, |index| {
                found.push(index);
                0.0
            });
            found.sort_unstable();
            found
        };
        let mover = |&piece: &usize| {
            let bounds = &reaches[piece];
            let mut near = Nearby::default();
            for index in find(&tree, bounds) {
                near.add(index, &obstacles[index as usize], bounds);
            }
            let others = find(&neighbors, bounds).into_iter().filter(|&other| other as usize != piece).collect();
            Mover::new(piece, near, others)
        };
        awake.par_iter().with_min_len(AT_ONCE).map(mover).collect()
    }

    /// Lets a part of a step pass.
    fn part_step(&mut self, movers: &mut [Mover], obstacles: &[Placed<'_>], seconds: f32) {
        let Self { rules, pieces, balls, .. } = self;
        let rules = &*rules;
        movers.par_iter_mut().with_min_len(AT_ONCE).for_each(|mover| {
            mover.predict(&pieces[mover.piece], rules, seconds);
        });
        let firsts = balls.lay_out(pieces, movers);
        {
            let (pieces, balls) = (&*pieces, &*balls);
            movers.par_iter_mut().with_min_len(AT_ONCE).for_each(|mover| {
                let own = &pieces[mover.piece];
                mover.meet_obstacles(own, obstacles, rules);
                let others = mover.others.iter().filter_map(|&other| {
                    let piece = &pieces[other as usize];
                    Some((other, piece, *firsts.get(other as usize)?.as_ref()?))
                });
                let others: Vec<_> = others.collect();
                mover.meet_pieces(own, &others, balls, rules);
            });
        }
        for _ in 0..ROUNDS {
            movers.par_iter_mut().with_min_len(AT_ONCE).for_each(|mover| {
                mover.round(&pieces[mover.piece], balls, rules);
            });
            for mover in &*movers {
                balls.now[mover.range()].copy_from_slice(mover.balls());
            }
        }
        movers.par_iter_mut().with_min_len(AT_ONCE).for_each(|mover| {
            mover.finish(&pieces[mover.piece], obstacles, rules, seconds);
        });
        lose_energy(movers, pieces, rules.gravity);
        let mut hit = Vec::new();
        for mover in movers {
            mover.add_hit(pieces, &mut hit);
            pieces[mover.piece].follow(mover);
        }
        for piece in hit {
            pieces[piece].wake();
        }
    }

    /// Puts to rest what has hardly moved for a while.
    fn rest(&mut self, movers: &[Mover], seconds: f32) {
        for mover in movers {
            let leans_on: Vec<_> = mover.touched_pieces().map(|other| self.pieces[other as usize].key).collect();
            let piece = &mut self.pieces[mover.piece];
            piece.leans_on = leans_on;
            piece.settle(&self.rules, seconds);
        }
    }
}

impl Balls {
    /// Gives all balls a place, and returns where those of each piece begin. Pieces that rest are only there if something
    /// moves near them.
    fn lay_out(&mut self, pieces: &[Piece], movers: &mut [Mover]) -> Vec<Option<Other>> {
        self.start.clear();
        self.now.clear();
        let mut firsts = vec![None; pieces.len()];
        for mover in movers.iter_mut() {
            let first = self.now.len();
            let piece = &pieces[mover.piece];
            self.start.extend(piece.balls());
            self.now.extend_from_slice(mover.balls());
            mover.first = first;
            firsts[mover.piece] = Some(Other { first, is_awake: true });
        }
        for &other in movers.iter().flat_map(|mover| &mover.others) {
            let place = &mut firsts[other as usize];
            if place.is_none() {
                let first = self.now.len();
                let piece = &pieces[other as usize];
                self.start.extend(piece.balls());
                self.now.extend(piece.balls());
                *place = Some(Other { first, is_awake: false });
            }
        }
        firsts
    }
}

/// Slows down pieces that came out of a part of a step with more energy than they had.
///
/// Being pushed out of something can do that. Pieces that touch may give each other energy, so they count together. What
/// an obstacle pushes may get as much as it wants.
fn lose_energy(movers: &mut [Mover], pieces: &[Piece], gravity: Vec3) {
    let mut groups: Vec<usize> = (0..movers.len()).collect();
    let mut mover_of = vec![None; pieces.len()];
    for (index, mover) in movers.iter().enumerate() {
        mover_of[mover.piece] = Some(index);
    }
    fn first_of(groups: &mut [usize], mut index: usize) -> usize {
        while groups[index] != index {
            groups[index] = groups[groups[index]];
            index = groups[index];
        }
        index
    }
    for (index, mover) in movers.iter().enumerate() {
        for other in mover.touched_pieces().filter_map(|other| mover_of[other as usize]) {
            let [one, other] = [index, other].map(|index| first_of(&mut groups, index));
            groups[one.max(other)] = one.min(other);
        }
    }
    #[derive(Clone, Copy, Default)]
    struct Energy {
        before: f32,
        /// What it took to lift them, or less than nothing if they fell.
        of_height: f32,
        of_motion: f32,
        is_pushed: bool,
    }
    let mut energies = vec![Energy::default(); movers.len()];
    for (index, mover) in movers.iter().enumerate() {
        let energy = &mut energies[first_of(&mut groups, index)];
        let piece = &pieces[mover.piece];
        energy.before += piece.energy();
        energy.of_height -= piece.mass() * gravity.dot(mover.shift());
        energy.of_motion += mover.energy(piece);
        energy.is_pushed |= mover.is_pushed();
    }
    for (index, mover) in movers.iter_mut().enumerate() {
        let Energy { before, of_height, of_motion, is_pushed } = energies[first_of(&mut groups, index)];
        if is_pushed || of_height + of_motion <= before {
            continue;
        }
        if of_height > before {
            // Pieces that were pressed into each other lift others only as far as their energy goes.
            mover.go_back(&pieces[mover.piece], before / of_height);
        } else {
            mover.slow_down(((before - of_height) / of_motion).sqrt());
        }
    }
}
