//! Which blocks of land or buildings there are, and how others take their place.

use std::mem;

use super::{Block, Crossfade, FileState, Kind, ShownBlock, Square, Squares, Surroundings};

/// All blocks of one kind.
#[derive(Clone, Debug)]
pub(super) struct Layer {
    kind: Kind,
    states: Vec<State>,
    /// How many steps each square fades in a frame. The original adds one whenever a block starts to fade, also if it
    /// does so already.
    steps: Vec<u32>,
    /// What happens when its files are loaded.
    changes: Vec<Change>,
}

/// What a square shows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// Nothing.
    Empty,
    /// Nothing, as there is no file.
    Missing,
    /// What the squares inside of it show.
    Divided,
    /// Its own block.
    Shown(Shown),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    is_seen: bool,
    amount: f32,
    fading: Option<Fading>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fading {
    Appearing,
    /// It makes room for a larger block, or is too far away.
    Leaving,
    /// It makes room for smaller ones.
    Dividing,
}

/// Blocks that take the place of others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Change {
    kind: ChangeKind,
    square: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChangeKind {
    /// A block appears where nothing is.
    First,
    /// Four smaller ones take the place of a block.
    Divide,
    /// A block takes the place of those inside of it.
    Join,
}

impl Layer {
    pub(super) fn new(kind: Kind, count: usize) -> Self {
        Self { kind, states: vec![State::Empty; count], steps: vec![0; count], changes: Vec::new() }
    }

    pub(super) fn blocks(&self, squares: &Squares) -> impl Iterator<Item = ShownBlock> {
        self.states.iter().enumerate().filter_map(|(square, state)| {
            let State::Shown(Shown { is_seen, amount, fading }) = *state else { return None };
            let is_appearing = fading == Some(Fading::Appearing);
            Some(ShownBlock { block: self.block(square, squares), is_seen, amount, is_appearing })
        })
    }

    pub(super) fn wanted(&self, squares: &Squares) -> impl Iterator<Item = Block> {
        let coming = self.changes.iter().flat_map(|change| self.new_squares(*change, squares));
        self.blocks(squares).map(|shown| shown.block).chain(coming.map(|square| self.block(square, squares)))
    }

    /// Looks at a square and those inside of it, and asks for the blocks that should be there.
    pub(super) fn update(&mut self, square: usize, surroundings: &Surroundings<'_>) {
        let &Surroundings { squares, view, .. } = surroundings;
        if self.states[square] == State::Missing {
            return;
        }
        if !view.sight.is_seen_around(square) || self.is_too_far(squares.get(square), surroundings) {
            if matches!(self.states[square], State::Divided | State::Shown(_)) {
                self.leave(square, surroundings);
            }
            return;
        }
        let is_divided = !squares.has_blocks(square) || self.should_divide(square, surroundings);
        if !is_divided && !matches!(self.states[square], State::Shown(_)) {
            self.ask_for(square, surroundings);
        }
        if let State::Shown(shown) = &mut self.states[square] {
            shown.is_seen = view.sight.is_seen_here(square);
        }
        if is_divided {
            for child in squares.children(square) {
                self.update(child, surroundings);
            }
        }
    }

    /// Makes the changes whose files are loaded, and forgets those that do not fit any more.
    pub(super) fn finish(&mut self, surroundings: &Surroundings<'_>) {
        for change in mem::take(&mut self.changes) {
            if !self.fits(change, surroundings.squares) {
                continue;
            }
            if self.is_ready(change, surroundings) {
                self.make(change, surroundings);
            } else {
                self.changes.push(change);
            }
        }
    }

    /// Lets blocks appear and disappear for some time.
    pub(super) fn fade(&mut self, seconds: f32, crossfade: &Crossfade) {
        /// So that one sees something of it in slow frames as well.
        const MOST: f32 = 0.1;

        let step = (seconds / crossfade.duration).min(MOST);
        for (state, steps) in self.states.iter_mut().zip(&mut self.steps) {
            for _ in 0..mem::take(steps) {
                state.fade(step);
                *steps += u32::from(state.is_fading());
            }
        }
    }

    fn block(&self, square: usize, squares: &Squares) -> Block {
        Block { kind: self.kind, square: squares.get(square) }
    }

    fn is_too_far(&self, square: Square, surroundings: &Surroundings<'_>) -> bool {
        let Surroundings { view, distances, .. } = surroundings;
        let most = distances.all_blocks;
        self.kind != Kind::Land && square.distance_squared(view.position) >= most * most
    }

    /// Whether one is so near to a square that it needs smaller blocks.
    fn should_divide(&self, number: usize, surroundings: &Surroundings<'_>) -> bool {
        let &Surroundings { squares, view, distances, .. } = surroundings;
        let square = squares.get(number);
        if squares.is_smallest(number) {
            return false;
        }
        if view.loaded.is_some_and(|cells| cells.touch(square)) {
            return true;
        }
        let most = match self.kind {
            Kind::Land => {
                let half = square.side() * 0.5;
                let to_corner = (half * half + half * half).sqrt();
                let most = to_corner * distances.land_factor;
                most * most
            }
            Kind::Objects | Kind::Trees => {
                let most = match square.size {
                    8 => distances.small_blocks,
                    16 => distances.medium_blocks,
                    32 => distances.large_blocks,
                    _ => return false,
                };
                most * most * view.distance_change
            }
        };
        square.distance_squared(view.position) < most
    }

    /// Plans the change that brings the block of a square, unless it is already coming.
    fn ask_for(&mut self, square: usize, surroundings: &Surroundings<'_>) {
        let &Surroundings { squares, .. } = surroundings;
        let parent = squares.parent(square);
        let is_coming = |change: &Change| {
            change.square == square || (change.kind == ChangeKind::Divide && Some(change.square) == parent)
        };
        if self.changes.iter().any(is_coming) {
            return;
        }
        let shown = squares.parents(square).find(|&parent| matches!(self.states[parent], State::Shown(_)));
        match (self.states[square], shown) {
            (State::Divided, _) => self.plan(ChangeKind::Join, square),
            (State::Empty, Some(parent)) => self.divide(parent, surroundings),
            (State::Empty, None) => {
                let change = Change { kind: ChangeKind::First, square };
                let is_there = (surroundings.files)(self.block(square, squares)) != FileState::Missing;
                if is_there && self.fits(change, squares) {
                    self.changes.push(change);
                }
            }
            (State::Missing | State::Shown(_), _) => {}
        }
    }

    /// Plans to divide a square. Buildings need not be everywhere, but land does: if one of the four files is missing,
    /// the larger block stays.
    fn divide(&mut self, square: usize, surroundings: &Surroundings<'_>) {
        let &Surroundings { squares, files, .. } = surroundings;
        if self.kind != Kind::Land {
            for child in squares.children(square) {
                if files(self.block(child, squares)) == FileState::Missing {
                    self.states[child] = State::Missing;
                }
            }
            if squares.children(square).all(|child| self.states[child] == State::Missing) {
                return;
            }
        }
        self.plan(ChangeKind::Divide, square);
    }

    fn plan(&mut self, kind: ChangeKind, square: usize) {
        let change = Change { kind, square };
        if !self.changes.contains(&change) {
            self.changes.push(change);
        }
    }

    /// The squares whose blocks a change brings.
    fn new_squares(&self, change: Change, squares: &Squares) -> impl Iterator<Item = usize> {
        let (own, children) = match change.kind {
            ChangeKind::First | ChangeKind::Join => (Some(change.square), None),
            ChangeKind::Divide => (None, Some(squares.children(change.square))),
        };
        let children = children.into_iter().flatten().filter(|&child| self.states[child] != State::Missing);
        own.into_iter().chain(children)
    }

    /// Whether the squares still are what they were when the change was planned.
    fn fits(&self, change: Change, squares: &Squares) -> bool {
        let is_empty_inside =
            || squares.children(change.square).all(|child| matches!(self.states[child], State::Empty | State::Missing));
        match change.kind {
            ChangeKind::First => {
                let parent = squares.parent(change.square);
                let is_covered = parent.is_some_and(|parent| matches!(self.states[parent], State::Shown(_)));
                !is_covered && is_empty_inside()
            }
            ChangeKind::Divide => matches!(self.states[change.square], State::Shown(_)) && is_empty_inside(),
            ChangeKind::Join => self.states[change.square] == State::Divided,
        }
    }

    fn is_ready(&self, change: Change, surroundings: &Surroundings<'_>) -> bool {
        let &Surroundings { squares, files, .. } = surroundings;
        self.new_squares(change, squares).all(|square| files(self.block(square, squares)) == FileState::Ready)
    }

    fn make(&mut self, change: Change, surroundings: &Surroundings<'_>) {
        let &Surroundings { squares, fades, .. } = surroundings;
        let fades = fades && self.kind != Kind::Land;
        let new: Vec<_> = self.new_squares(change, squares).collect();
        for square in new {
            self.states[square].show(fades);
            self.steps[square] += u32::from(fades);
        }
        match change.kind {
            ChangeKind::First => {
                for parent in squares.parents(change.square) {
                    if self.states[parent] != State::Empty {
                        break;
                    }
                    self.states[parent] = State::Divided;
                }
            }
            ChangeKind::Divide => self.end(change.square, Fading::Dividing, fades),
            ChangeKind::Join => {
                for child in squares.children(change.square) {
                    self.leave(child, surroundings);
                }
            }
        }
    }

    /// Removes the block of a square and all those inside of it.
    fn leave(&mut self, square: usize, surroundings: &Surroundings<'_>) {
        for square in square..surroundings.squares.inside(square).end {
            if self.kind == Kind::Land {
                self.states[square] = State::Empty;
            } else {
                self.end(square, Fading::Leaving, surroundings.fades);
            }
        }
    }

    /// Lets the block of a square disappear, if there is one.
    fn end(&mut self, square: usize, fading: Fading, fades: bool) {
        let state = &mut self.states[square];
        let State::Shown(shown) = state else { return };
        if fades {
            (shown.amount, shown.fading) = (1.0, Some(fading));
            self.steps[square] += 1;
        } else {
            *state = State::after(fading);
        }
    }
}

impl State {
    fn fade(&mut self, step: f32) {
        let Self::Shown(shown) = self else { return };
        match shown.fading {
            None => {}
            Some(Fading::Appearing) => {
                shown.amount += step;
                if shown.amount > 1.0 {
                    *shown = Shown { is_seen: shown.is_seen, ..Shown::new(false) };
                }
            }
            Some(fading @ (Fading::Leaving | Fading::Dividing)) => {
                shown.amount -= step;
                if shown.amount < 0.0 {
                    *self = Self::after(fading);
                }
            }
        }
    }

    /// Lets a block appear, also if it is there already.
    fn show(&mut self, fades: bool) {
        let is_seen = if let Self::Shown(shown) = self { shown.is_seen } else { true };
        *self = Self::Shown(Shown { is_seen, ..Shown::new(fades) });
    }

    fn is_fading(self) -> bool {
        matches!(self, Self::Shown(Shown { fading: Some(_), .. }))
    }

    /// What a square shows when its block is gone.
    fn after(fading: Fading) -> Self {
        if fading == Fading::Dividing { Self::Divided } else { Self::Empty }
    }
}

impl Shown {
    fn new(fades: bool) -> Self {
        let (amount, fading) = if fades { (0.0, Some(Fading::Appearing)) } else { (1.0, None) };
        Self { is_seen: true, amount, fading }
    }
}
