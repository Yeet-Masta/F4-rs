//! Which cells are there, and which of them one can see and touch.
//!
//! Around the player is a [grid](LoadedCells) of squares of land. All of them are loaded and *attached*: they are drawn,
//! have collision, and people in them are fully alive. In a room, only that room is attached. Cells that one left are
//! kept for a while, in case one comes back, and then forgotten.
//!
//! - **Crossing a border** only asks for the next row of cells, which are then read in the background.
//! - **Half a cell behind the border**, the grid moves. So nothing happens if one goes back and forth over a border.
//! - **After that**, one cell in each frame is attached, then one in each frame is detached, and then one of those that
//!   are kept too long is forgotten.
//!
//! This only knows the places of cells. What is in them is added by [`Cells`](super::Cells).

use std::collections::{HashMap, VecDeque};

use f4_core::settings::settings;
use f4_forms::{Form, Link, cell::Cell, world::World};
use glam::Vec2;

use super::grid::{Grid, LoadedCells, Place, square_at};

settings! {
    /// How many cells are there.
    pub struct CellSettings {
        /// How many cells the sides of the grid around the player are long. At least 5, and odd.
        grid_size: u32 = Preferences("uGridsToLoad:General", 5),
        /// How many rooms are kept, with the one that the player is in.
        kept_rooms: u32 = Ini("uInterior Cell Buffer:General", 3),
        /// How many squares of land are kept, with those of the grid. There is always room for some more than these.
        kept_squares: u32 = Ini("uExterior Cell Buffer:General", 47),
        /// Attach and detach one cell in each frame, and not all at once.
        is_one_at_a_time: bool = Ini("bQueueCellAttachDetach:General", true),
        /// Read the next row of cells before they are needed.
        reads_ahead: bool = Ini("bBackgroundCellLoads:BackgroundLoad", true),
        /// Forget one square of land in each frame while there are more than needed.
        forgets_squares: bool = Ini("bAllowClearOldestBufferedExterior:General", true),
        /// Forget squares of land as soon as they are not in the grid any more.
        forgets_squares_at_once: bool = Ini("bMinimizeCachedExteriors:General", false),
        /// Forget what is kept as soon as one goes on to other cells.
        forgets_on_the_way: bool = Ini("bPreemptivelyUnloadCells:General", false),
    }
}

/// What happened to a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// It will be needed soon, so it can be read.
    Asked(Place),
    /// It is there from now on, with what is in it.
    Loaded(Place),
    /// One can see it and touch what is in it.
    Attached(Place),
    /// It is still there, but too far away to see or touch.
    Detached(Place),
    /// It is not there any more.
    Unloaded(Place),
}

/// How far a cell is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// It was asked for, and nobody needed it yet.
    Asked,
    /// It is there.
    Loaded,
    /// It is there and waits for being attached.
    Waiting,
    /// It is being attached together with others.
    Attaching,
    /// It is attached.
    Attached,
}

impl State {
    /// It is attached or will be.
    fn is_in_use(self) -> bool {
        matches!(self, Self::Waiting | Self::Attaching | Self::Attached)
    }
}

/// The world that one is in, also while one is in a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Outside {
    world: Link<World>,
    /// The middle of the grid if it never moves, as in small worlds.
    fixed_center: Option<[i32; 2]>,
}

/// Which cells are there now.
#[derive(Clone, Debug)]
pub struct Nearby {
    settings: CellSettings,
    size: usize,
    room: Option<Place>,
    outside: Option<Outside>,
    /// The square that the grid is around. While one is in a room, the one that it will be around again.
    center: Option<[i32; 2]>,
    /// The square for which cells were asked for.
    asked_center: Option<[i32; 2]>,
    grid: Grid,
    states: HashMap<Place, State>,
    to_attach: VecDeque<Place>,
    to_detach: VecDeque<Place>,
    /// Squares that were asked for in the last frame.
    coming: Vec<Place>,
    /// Loaded squares. Those that were used last come first.
    squares: Vec<Option<Place>>,
    /// The same for rooms.
    rooms: Vec<Option<Place>>,
    steps: Vec<Step>,
}

impl Default for Nearby {
    fn default() -> Self {
        Self::new(CellSettings::default())
    }
}

impl Nearby {
    /// No cells yet.
    pub fn new(settings: CellSettings) -> Self {
        /// Grids that are larger than this need more memory than there is.
        const LARGEST: u32 = 101;
        let size = settings.grid_size.clamp(5, LARGEST) as usize | 1;
        // One row in each direction, and some more.
        let least = (size + 4) * size + 2;
        let squares = (settings.kept_squares as usize).clamp(least, LARGEST.pow(2) as usize * 2);
        let rooms = settings.kept_rooms.clamp(1, LARGEST) as usize;
        Self {
            settings,
            size,
            room: None,
            outside: None,
            center: None,
            asked_center: None,
            grid: Grid::new(size),
            states: HashMap::new(),
            to_attach: VecDeque::new(),
            to_detach: VecDeque::new(),
            coming: Vec::new(),
            squares: vec![None; squares],
            rooms: vec![None; rooms],
            steps: Vec::new(),
        }
    }

    /// The room that the player is in, if they are in one.
    pub fn room(&self) -> Option<Link<Cell>> {
        match self.room? {
            Place::Room(room) => Some(room),
            Place::Square(..) => None,
        }
    }

    /// The world that the player is in, or was in before they went into a room.
    pub fn world(&self) -> Option<Link<World>> {
        self.outside.map(|outside| outside.world)
    }

    /// The squares of the grid, if the player is outside.
    pub fn loaded(&self) -> Option<LoadedCells> {
        self.center.filter(|_| self.room.is_none()).map(|center| self.around(center))
    }

    /// Whether a cell is there, with what is in it.
    pub fn is_loaded(&self, place: Place) -> bool {
        self.states.get(&place).is_some_and(|&state| state != State::Asked)
    }

    /// Whether one can see a cell and touch what is in it.
    pub fn is_attached(&self, place: Place) -> bool {
        self.state(place) == Some(State::Attached)
    }

    /// Goes on by a frame, in which the player is at this place of their world or room. Gives what happened, in its
    /// order.
    pub fn update(&mut self, position: Vec2) -> Vec<Step> {
        for place in std::mem::take(&mut self.coming) {
            self.keep(place);
            if let Place::Square(_, at) = place {
                self.grid.fill(at.map(i32::from), place);
            }
        }
        let goes_on = self.room.is_none() && self.look_ahead(position);
        self.go_on(goes_on.then_some(position), self.settings.is_one_at_a_time);
        std::mem::take(&mut self.steps)
    }

    /// Goes into a room, and gives what happened.
    pub fn enter_room(&mut self, room: Link<Cell>) -> Vec<Step> {
        let place = Place::Room(room);
        if self.room == Some(place) {
            return Vec::new();
        }
        self.attach_and_detach_waiting();
        if self.settings.forgets_on_the_way {
            if self.room.is_some() {
                self.clear_grid();
            }
            self.forget_squares();
        }
        let old = self.room.take();
        if let Some(old) = old {
            self.detach(old);
        }
        if !self.rooms.contains(&Some(place))
            && let Some(oldest) = self.rooms.last_mut().and_then(Option::take)
        {
            self.unload(oldest);
        }
        self.room = Some(place);
        if old.is_none() {
            for square in self.grid.cells().collect::<Vec<_>>() {
                if self.state(square) == Some(State::Attached) {
                    self.detach(square);
                }
            }
        }
        self.load(place);
        self.attach(place);
        self.keep_room(place);
        std::mem::take(&mut self.steps)
    }

    /// Goes to a place in a world, from another one or from a room, and gives what happened.
    pub fn enter_world(&mut self, world: &Form<World>, position: Vec2) -> Vec<Step> {
        let link = Link::new(world.id);
        let fixed_center = fixed_center(&world.data);
        let here = wide(square_at(position));
        let goal = fixed_center.filter(|&center| !self.around(center).contains(here)).unwrap_or(here);
        if !self.is_ready_at(link, goal) {
            self.forget_all();
        }
        self.change_world(Outside { world: link, fixed_center });
        self.attach_and_detach_waiting();
        if let Some(room) = self.room.take() {
            self.detach(room);
            self.come_out();
        }
        if self.center.is_none() || fixed_center.is_none() {
            self.go_on(Some(position), false);
        }
        std::mem::take(&mut self.steps)
    }

    fn state(&self, place: Place) -> Option<State> {
        self.states.get(&place).copied()
    }

    fn around(&self, center: [i32; 2]) -> LoadedCells {
        LoadedCells::around(center, self.size as i32)
    }

    /// Attaches the squares around the player again that were there before they went into a room.
    fn come_out(&mut self) {
        if self.grid.places().iter().all(|cell| cell.is_some_and(|cell| self.state(cell) == Some(State::Loaded))) {
            for square in self.grid.cells().collect::<Vec<_>>() {
                self.attach(square);
            }
        } else {
            (self.center, self.asked_center) = (None, None);
        }
    }

    /// Asks for the next cells if the player came to another one. Gives whether they are far enough from the middle for
    /// the grid to move.
    fn look_ahead(&mut self, position: Vec2) -> bool {
        const SIZE: i32 = Cell::SIZE as i32;
        let (Some(outside), Some(center)) = (self.outside, self.center) else { return self.outside.is_some() };
        if outside.fixed_center.is_some() {
            return false;
        }
        let place = position.to_array().map(|place| place.floor() as i32);
        let is_near = place
            .iter()
            .zip(center)
            .all(|(&place, center)| (i64::from(place) - i64::from(center * SIZE + SIZE / 2)).abs() < i64::from(SIZE));
        if !is_near {
            return true;
        }
        let here = wide(square_at(position));
        if self.settings.reads_ahead && self.asked_center != Some(here) {
            self.ask_around(outside.world, self.asked_center.unwrap_or(center), here);
            self.asked_center = Some(here);
        }
        false
    }

    /// Asks for the cells that come into the grid if its middle goes from one cell to another one beside it.
    fn ask_around(&mut self, world: Link<World>, [x, y]: [i32; 2], to: [i32; 2]) {
        if self.settings.forgets_on_the_way {
            self.forget_rooms();
        }
        let half = self.size as i32 / 2;
        let [east, north] = [to[0] - x, to[1] - y];
        let [column, row] = [x + (half + 1) * east, y + (half + 1) * north];
        if east != 0 {
            (-half..=half).for_each(|along| self.ask(world, [column, y + along]));
        }
        if north != 0 {
            (-half..=half).for_each(|along| self.ask(world, [x + along, row]));
        }
        if east != 0 && north != 0 {
            self.ask(world, [column, row]);
        }
    }

    fn ask(&mut self, world: Link<World>, at: [i32; 2]) {
        let place = square(world, at);
        if self.squares.contains(&Some(place)) {
            self.keep(place);
            self.grid.fill(at, place);
        } else if !self.coming.contains(&place) {
            self.states.insert(place, State::Asked);
            self.steps.push(Step::Asked(place));
            self.coming.push(place);
        }
    }

    /// Does the work of one frame, and moves the grid if the player is at a new place. What is missing there is attached
    /// one cell in each frame if they `wait`.
    fn go_on(&mut self, position: Option<Vec2>, wait: bool) {
        if let Some(place) = self.to_attach.pop_front() {
            self.attach(place);
        } else if let Some(place) = self.to_detach.pop_front() {
            self.detach(place);
        } else if self.settings.forgets_squares {
            self.forget_oldest_square();
        }
        if let Some(position) = position {
            self.attach_and_detach_waiting();
            if self.center.is_none() {
                self.start_at(position);
            } else {
                self.move_grid(wide(square_at(position)), wait);
            }
        }
        if self.settings.forgets_squares_at_once {
            self.forget_square_outside();
        }
    }

    /// Lets the grid begin somewhere, with all cells at once.
    fn start_at(&mut self, position: Vec2) {
        let Some(outside) = self.outside.filter(|_| self.room.is_none()) else { return };
        let center = outside.fixed_center.unwrap_or_else(|| wide(square_at(position)));
        (self.center, self.asked_center) = (Some(center), Some(center));
        self.attach_and_detach_waiting();
        self.fill_grid(outside.world, center, false);
    }

    /// Moves the middle of the grid, and attaches what is missing: one cell in each frame if they `wait`.
    fn move_grid(&mut self, center: [i32; 2], wait: bool) {
        let Some(outside) = self.outside else { return };
        (self.center, self.asked_center) = (Some(center), Some(center));
        if self.settings.forgets_on_the_way {
            self.forget_rooms();
        }
        let asked = std::mem::take(&mut self.coming);
        self.fill_grid(outside.world, center, wait);
        for place in asked {
            if self.state(place) == Some(State::Asked) {
                self.unload(place);
            }
        }
    }

    fn fill_grid(&mut self, world: Link<World>, center: [i32; 2], wait: bool) {
        for place in self.grid.move_to(center) {
            if !wait {
                self.detach(place);
            } else if self.state(place) == Some(State::Attached) {
                self.to_detach.push_back(place);
            } else {
                self.to_attach.retain(|&other| other != place);
            }
        }
        let places: Vec<Place> = self.around(center).iter().map(|at| square(world, at)).collect();
        for (slot, &place) in places.iter().enumerate() {
            self.load(place);
            if self.state(place) != Some(State::Attached) {
                self.grid.set(slot, place);
                if wait {
                    self.to_attach.push_back(place);
                    self.states.insert(place, State::Waiting);
                } else {
                    self.steps.push(Step::Attached(place));
                    self.states.insert(place, State::Attaching);
                }
            }
            if self.squares.contains(&Some(place)) {
                self.keep(place);
            }
        }
        for place in places {
            if let Some(state @ State::Attaching) = self.states.get_mut(&place) {
                *state = State::Attached;
            }
            self.keep(place);
        }
    }

    /// Attaches and detaches now whatever waits for a frame of its own.
    fn attach_and_detach_waiting(&mut self) {
        while let Some(place) = self.to_detach.pop_front() {
            self.detach(place);
        }
        while let Some(place) = self.to_attach.pop_front() {
            self.attach(place);
        }
    }

    fn load(&mut self, place: Place) {
        if !self.is_loaded(place) {
            self.states.insert(place, State::Loaded);
            self.steps.push(Step::Loaded(place));
        }
    }

    fn attach(&mut self, place: Place) {
        self.states.insert(place, State::Attached);
        self.steps.push(Step::Attached(place));
    }

    fn detach(&mut self, place: Place) {
        if !matches!(self.state(place), Some(State::Attaching | State::Attached)) {
            return;
        }
        match place {
            Place::Room(_) => self.keep_room(place),
            Place::Square(..) => self.move_behind_attached(place),
        }
        self.states.insert(place, State::Loaded);
        self.steps.push(Step::Detached(place));
    }

    /// Whether the cells around a square are there already, or a full grid of others.
    ///
    /// That others are as good is a mistake of the original. All it does is that less is forgotten when one travels.
    fn is_ready_at(&self, world: Link<World>, at: [i32; 2]) -> bool {
        let needed = self.around(at).iter().zip(self.grid.places());
        self.states.contains_key(&square(world, at))
            && needed
                .into_iter()
                .all(|(at, &there)| self.squares.contains(&Some(there.unwrap_or_else(|| square(world, at)))))
    }

    /// Goes to another world. The grid is nowhere then.
    fn change_world(&mut self, outside: Outside) {
        if self.outside.map(|old| old.world) == Some(outside.world) {
            return;
        }
        if self.settings.forgets_on_the_way {
            if self.room.is_some() {
                self.clear_grid();
            }
            self.forget_squares();
            if self.room.is_none() {
                self.forget_rooms();
            }
        }
        for place in std::mem::take(&mut self.coming) {
            self.unload(place);
        }
        self.clear_grid();
        self.outside = Some(outside);
        (self.center, self.asked_center) = (None, None);
    }

    /// Detaches all squares of the grid.
    fn clear_grid(&mut self) {
        self.attach_and_detach_waiting();
        for place in self.grid.clear() {
            self.detach(place);
        }
    }

    /// Forgets everything that is only kept.
    fn forget_all(&mut self) {
        if self.room.is_some() {
            self.clear_grid();
        }
        self.forget_squares();
        self.forget_rooms();
    }

    /// Forgets all squares that are only kept. If there are no others, one is in no world any more.
    fn forget_squares(&mut self) {
        for slot in 0..self.squares.len() {
            if let Some(place) = self.squares[slot].filter(|&place| !self.is_in_use(place)) {
                self.unload(place);
                self.squares[slot] = None;
            }
        }
        if self.squares.iter().all(Option::is_none) {
            self.outside = None;
        }
    }

    /// Forgets all rooms but the one that the player is in.
    fn forget_rooms(&mut self) {
        for slot in 0..self.rooms.len() {
            if let Some(place) = self.rooms[slot].filter(|&place| self.room != Some(place)) {
                self.unload(place);
                self.rooms[slot] = None;
            }
        }
    }

    /// Forgets the square that was not used for the longest time, if more are kept than the grid needs and could need
    /// next.
    fn forget_oldest_square(&mut self) {
        let needed = self.size * self.size + 2 * self.size + 1;
        let oldest = (needed..self.squares.len())
            .rev()
            .find_map(|slot| Some((slot, self.squares[slot].filter(|&place| !self.is_in_use(place))?)));
        if let Some((slot, place)) = oldest {
            self.squares[slot] = None;
            self.unload(place);
        }
    }

    /// Forgets a square that is neither in the grid nor will be next.
    fn forget_square_outside(&mut self) {
        let is_outside = |place: Place| {
            let around = |center: Option<[i32; 2]>| center.map(|center| self.around(center));
            let at = self.world().filter(|_| self.room.is_none()).and_then(|world| place.square_in(world));
            let is_around = at.is_some_and(|at| {
                let areas = [self.center, self.asked_center].into_iter().filter_map(around);
                areas.into_iter().any(|area| area.contains(wide(at)))
            });
            !is_around && self.state(place) != Some(State::Attached)
        };
        if let Some(slot) = self.squares.iter().position(|place| place.is_some_and(is_outside))
            && let Some(place) = self.squares.remove(slot)
        {
            self.squares.push(None);
            self.unload(place);
        }
    }

    fn is_in_use(&self, place: Place) -> bool {
        self.state(place).is_some_and(State::is_in_use)
    }

    /// Notes that a square was used now. Without space, the one is forgotten that was not used for the longest time.
    fn keep(&mut self, place: Place) {
        self.bring_needed_forward();
        let grid_cells = self.size * self.size;
        let in_grid = self.room.is_some()
            || self
                .world()
                .and_then(|world| place.square_in(world))
                .is_some_and(|at| self.center.is_some_and(|center| self.around(center).contains(wide(at))));
        // What is not in the grid comes behind what is.
        let first = if in_grid { 0 } else { grid_cells };
        let old = self.squares.iter().skip(first).position(|&other| other == Some(place));
        let last = old.map_or(self.squares.len() - 1, |old| first + old);
        let pushed_out = self.squares[last].filter(|_| old.is_none());
        self.squares[first..=last].rotate_right(1);
        self.squares[first] = Some(place);
        if let Some(oldest) = pushed_out {
            self.unload(oldest);
        }
    }

    /// Moves squares that will be in the grid next before those that will not, as far as the original does: each by a
    /// few places, and only between two frames in which one goes on.
    fn bring_needed_forward(&mut self) {
        let (Some(center), Some(asked)) = (self.center, self.asked_center) else { return };
        if center == asked {
            return;
        }
        let needed = self.around(asked);
        let mut before = None;
        let mut slot = self.size * self.size;
        while slot + 1 < self.squares.len() {
            let Some(Place::Square(_, at)) = self.squares[slot] else { break };
            match before {
                Some(target) if needed.contains(wide(at)) => {
                    self.squares[target..=slot].rotate_right(1);
                    slot = target + 1;
                    before = None;
                }
                _ => before = Some(slot),
            }
            slot += 1;
        }
    }

    /// Moves a square that is not attached any more behind those that are.
    fn move_behind_attached(&mut self, place: Place) {
        let filled = self.squares.iter().take_while(|square| square.is_some());
        let Some(mut slot) = filled.take(self.squares.len() - 1).position(|&square| square == Some(place)) else {
            return;
        };
        while slot + 1 < self.squares.len() && self.squares[slot + 1].is_some_and(|next| self.is_attached(next)) {
            self.squares.swap(slot, slot + 1);
            slot += 1;
        }
    }

    /// Notes that a room was used now. Without space, the one is forgotten that was not used for the longest time.
    fn keep_room(&mut self, place: Place) {
        if let Some(slot) = self.rooms.iter().position(|&room| room == Some(place)) {
            self.rooms[..=slot].rotate_right(1);
            return;
        }
        if let Some(oldest) = self.rooms.last_mut().and_then(Option::take) {
            self.unload(oldest);
        }
        let attached = self.rooms.iter().rposition(|room| room.is_some_and(|room| self.is_in_use(room)));
        let first = attached.map_or(0, |attached| attached + 1).min(self.rooms.len() - 1);
        self.rooms[first..].rotate_right(1);
        self.rooms[first] = Some(place);
    }

    /// Forgets a cell, wherever it is.
    fn unload(&mut self, place: Place) {
        self.to_attach.retain(|&other| other != place);
        self.to_detach.retain(|&other| other != place);
        self.grid.forget(place);
        self.detach(place);
        self.states.remove(&place);
        self.steps.push(Step::Unloaded(place));
    }
}

/// The square of land there.
fn square(world: Link<World>, at: [i32; 2]) -> Place {
    // Squares behind the last one are those at the other end, as in the original. Nobody gets there.
    Place::Square(world, at.map(|place| place as i16))
}

fn wide(at: [i16; 2]) -> [i32; 2] {
    at.map(i32::from)
}

/// The middle of the grid in a world where it never moves.
fn fixed_center(world: &World) -> Option<[i32; 2]> {
    const NEVER_MOVES: u8 = 1 << 6;
    (world.flags & NEVER_MOVES != 0).then(|| wide(world.center))
}
