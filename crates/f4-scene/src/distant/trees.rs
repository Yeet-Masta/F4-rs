//! Which blocks of trees there are.

use super::{Block, FileState, Kind, ShownBlock, Squares, Surroundings};

/// All blocks of trees. They are only in the smallest squares, as each block is small.
#[derive(Clone, Debug)]
pub(super) struct Trees {
    states: Vec<State>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Empty,
    /// There is no file.
    Missing,
    /// It is wanted, but not loaded yet.
    Coming,
    Shown,
}

impl Trees {
    /// How many cells the sides of a block are long.
    const SIZE: u16 = 4;

    pub(super) fn new(count: usize) -> Self {
        Self { states: vec![State::Empty; count] }
    }

    pub(super) fn blocks(&self, squares: &Squares) -> impl Iterator<Item = ShownBlock> {
        self.numbers(|state| state == State::Shown).map(|square| ShownBlock {
            block: block(square, squares),
            is_seen: true,
            amount: 1.0,
            is_appearing: false,
        })
    }

    pub(super) fn wanted(&self, squares: &Squares) -> impl Iterator<Item = Block> {
        self.numbers(|state| matches!(state, State::Coming | State::Shown)).map(|square| block(square, squares))
    }

    fn numbers(&self, is_right: impl Fn(State) -> bool) -> impl Iterator<Item = usize> {
        self.states.iter().enumerate().filter(move |(_, state)| is_right(**state)).map(|(square, _)| square)
    }

    pub(super) fn update(&mut self, square: usize, surroundings: &Surroundings<'_>) {
        let &Surroundings { squares, view, distances, files, .. } = surroundings;
        let place = squares.get(square);
        let is_near = place.distance_squared(view.position) < distances.trees * distances.trees;
        if place.size > Self::SIZE {
            if is_near {
                for child in squares.children(square) {
                    self.update(child, surroundings);
                }
            } else {
                self.states[square..squares.inside(square).end].fill(State::Empty);
            }
            return;
        }
        let file = files(block(square, squares));
        let state = &mut self.states[square];
        if !view.sight.is_seen_around(square) {
            if *state != State::Missing {
                *state = State::Empty;
            }
        } else if is_near {
            *state = match (*state, file) {
                (State::Missing, _) | (State::Empty, FileState::Missing) => State::Missing,
                (State::Empty, _) => State::Coming,
                (State::Coming, FileState::Ready) => State::Shown,
                (state @ (State::Coming | State::Shown), _) => state,
            };
        } else if matches!(state, State::Coming | State::Shown)
            && file == FileState::Ready
            && !view.loaded.is_some_and(|cells| cells.touch(place.first(), place.size.into()))
        {
            *state = State::Empty;
        }
    }
}

fn block(square: usize, squares: &Squares) -> Block {
    Block { kind: Kind::Trees, square: squares.get(square) }
}
