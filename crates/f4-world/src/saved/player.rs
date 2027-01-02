//! Where the player is.

use f4_forms::{FormId, Forms, Link, cell::Cell, world::World};
use f4_save::cell;
use glam::{Vec2, Vec3};

use crate::cells::{Cells, Change, Game, Place, square_at};

/// Where the player is, and the next number for forms that the game makes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerPlace {
    /// The number of the next form that the game makes.
    pub next_form: u32,
    /// The world that they are in, or were in before they went into a room.
    pub world: Option<Link<World>>,
    /// The cell in the middle of the grid around them, or of the one that was there before they went into a room.
    pub middle: [i32; 2],
    /// The room or the square of land that they are in.
    pub place: Place,
    /// Where they stand.
    pub position: Vec3,
}

impl PlayerPlace {
    /// Takes the place out of a save. Gives nothing if its world or room is gone with a plugin. The original puts the
    /// player at the marker that the setting `sSaveGameSafeMarkerID` names then.
    pub fn load(saved: &cell::PlayerPlace, forms: &Forms) -> Option<Self> {
        let position = Vec3::from(saved.position);
        Some(Self {
            next_form: saved.next_form,
            world: saved.world.link(),
            middle: saved.middle,
            place: place_at(saved.location, position, forms)?,
            position,
        })
    }

    /// Goes there, and gives what happened to cells.
    ///
    /// The cells around the saved middle are loaded, which can be one beside the player: the grid only moves once they
    /// are half a cell behind a border.
    pub fn enter(&self, cells: &mut Cells, game: &mut Game<'_>) -> Vec<Change> {
        match self.place {
            Place::Room(room) => cells.enter_room(room, game),
            Place::Square(world, square) => match game.forms.get(world) {
                Some(world) => cells.enter_world(world, self.entrance(square), game),
                None => Vec::new(),
            },
        }
    }

    /// The place around which cells are loaded. In small worlds the grid never moves, and the saved middle means nothing.
    fn entrance(&self, square: [i16; 2]) -> Vec2 {
        let is_beside = |(middle, here): (&i32, i16)| middle.abs_diff(here.into()) <= 1;
        if self.middle.iter().zip(square).all(is_beside) {
            Vec2::from(self.middle.map(|middle| middle as f32 + 0.5)) * Cell::SIZE
        } else {
            self.position.truncate()
        }
    }

    /// Notes where the player is now.
    pub fn update(&mut self, cells: &Cells, position: Vec3) {
        let nearby = cells.nearby();
        self.position = position;
        self.world = nearby.world().or(self.world);
        if let Some(loaded) = nearby.loaded() {
            self.middle = loaded.first.map(|first| first + loaded.size / 2);
        }
        let outside = || Some(Place::Square(nearby.world()?, square_at(position.truncate())));
        self.place = nearby.room().map(Place::Room).or_else(outside).unwrap_or(self.place);
    }

    /// The place for a save.
    pub fn saved(&self) -> cell::PlayerPlace {
        cell::PlayerPlace {
            next_form: self.next_form,
            world: self.world.map_or(FormId(0), |world| world.id),
            middle: self.middle,
            location: location_of(self.place),
            position: self.position.into(),
        }
    }
}

/// The cell at a place of a save, whose location is a world or a room. Nothing if that is gone.
pub(super) fn place_at(location: FormId, position: Vec3, forms: &Forms) -> Option<Place> {
    let world = Link::new(location);
    if forms.get(world).is_some() {
        return Some(Place::Square(world, square_at(position.truncate())));
    }
    let cell = forms.cells.get(location)?;
    match cell.data.world.filter(|_| !cell.data.is_room()) {
        Some(world) => Some(Place::Square(world, square_at(position.truncate()))),
        None => Some(Place::Room(Link::new(location))),
    }
}

/// What a save calls the location of a cell: its world, or itself if it is a room.
pub(super) fn location_of(place: Place) -> FormId {
    match place {
        Place::Room(room) => room.id,
        Place::Square(world, _) => world.id,
    }
}
