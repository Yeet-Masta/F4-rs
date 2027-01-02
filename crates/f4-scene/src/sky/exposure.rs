//! Which places have a sky.

use f4_forms::{cell::Cell, world::World};

/// How much of the sky a place has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exposure {
    /// None. Everything has the light of the place itself.
    Hidden,
    /// One sees it with clouds, stars and moons, but without the sun. Light and fog are those of the place.
    Seen,
    /// All of it, and the light comes from there.
    Open,
}

impl Exposure {
    /// That of a cell. `world` is the one that it is in, if it is outside.
    pub fn of(cell: &Cell, world: Option<&World>) -> Self {
        /// One sees the sky from this room.
        const SHOWS_SKY: u16 = 1 << 7;
        /// The sky also lights it.
        const HAS_LIGHT_OF_SKY: u16 = 1 << 8;
        if cell.is_room() {
            return match (cell.flags & SHOWS_SKY != 0, cell.flags & HAS_LIGHT_OF_SKY != 0) {
                (false, _) => Self::Hidden,
                (true, false) => Self::Seen,
                (true, true) => Self::Open,
            };
        }
        match world {
            Some(world) if world.lighting.is_none() => Self::Open,
            Some(world) if world.flags & World::HAS_NO_SKY != 0 => Self::Hidden,
            Some(_) => Self::Seen,
            None => Self::Open,
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::form::{FormId, Link};

    use super::*;

    #[test]
    fn rooms_can_have_a_sky() {
        let of = |flags| {
            let mut cell = Cell::default();
            cell.flags = Cell::IS_ROOM | flags;
            Exposure::of(&cell, None)
        };
        assert_eq!(
            [0, 0x80, 0x100, 0x180].map(of),
            [Exposure::Hidden, Exposure::Seen, Exposure::Hidden, Exposure::Open]
        );
    }

    #[test]
    fn worlds_with_their_own_light_are_like_rooms() {
        let of = |has_light: bool, flags| {
            let mut world = World::default();
            world.lighting = has_light.then(|| Link::new(FormId(0x800)));
            world.flags = flags;
            Exposure::of(&Cell::default(), Some(&world))
        };
        assert_eq!([of(false, World::HAS_NO_SKY), of(true, 0)], [Exposure::Open, Exposure::Seen]);
        assert_eq!(of(true, World::HAS_NO_SKY), Exposure::Hidden);
    }
}
