//! Where the player was last when all was well, and the borders of the world.

use f4_core::settings::settings;
use f4_forms::{Link, cell::Cell, world::World};
use f4_world::cells::Place;
use glam::{Vec2, Vec3};

use super::{Request, square};

/// A world, or a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Space {
    /// A world.
    World(Link<World>),
    /// A room.
    Room(Link<Cell>),
}

impl From<Place> for Space {
    fn from(place: Place) -> Self {
        match place {
            Place::Square(world, _) => Self::World(world),
            Place::Room(room) => Self::Room(room),
        }
    }
}

impl Space {
    /// The cell of a position.
    pub fn cell_at(self, position: Vec3) -> Place {
        match self {
            Self::World(world) => square(world, position),
            Self::Room(room) => Place::Room(room),
        }
    }
}

settings! {
    /// How the borders of a world keep the player in.
    pub struct BorderSettings {
        /// Whether there are borders.
        are_on: bool = Ini("bBorderRegionsEnabled:General", true),
        /// How far ahead the player is told of one, in game units.
        warning_distance: f32 = Ini("fTooCloseToBorderDistance:General", 1024.0),
    }
}

/// Where the player stands at the borders of a world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    /// Whether they are within.
    pub is_within: bool,
    /// Whether they look at a border that is near, or are outside. Then they read `sPlayerLeavingBorderRegion`.
    pub is_near: bool,
}

impl Edge {
    /// Looks where the player is, whose world has borders. `is_inside` says whether a point is inside of a region with
    /// borders.
    ///
    /// Who flies can be anywhere. `position` is that of the mount, for who has one.
    pub fn find(
        position: Vec3,
        is_flying: bool,
        camera: Vec3,
        ahead: Vec3,
        settings: &BorderSettings,
        mut is_inside: impl FnMut(Vec2) -> bool,
    ) -> Self {
        if !settings.are_on || is_flying {
            return Self { is_within: true, is_near: false };
        }
        let is_within = is_inside(position.truncate());
        let soon = camera.truncate() + ahead.truncate().normalize_or_zero() * settings.warning_distance;
        Self { is_within, is_near: !(is_inside(soon) && is_within) }
    }
}

/// Where the player can go back to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SafePlace {
    /// Where they were last within the borders, and in which world or room.
    pub last: Option<(Space, Vec3)>,
    /// Where they were last on a navigation mesh. Who looks for them goes there if they are where nobody can walk.
    pub on_mesh: Vec3,
}

/// Where the player, or what they ride, is put back to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepBack {
    /// Where to.
    pub position: Vec3,
    /// The cell of it.
    pub place: Place,
}

impl SafePlace {
    /// Remembers where the player is, or what they ride. Nowhere is not worth it.
    pub fn remember(&mut self, place: Option<Place>, position: Vec3) {
        self.last = place.map(|place| (place.into(), position));
    }

    /// Puts the player back, who went over a border. Nothing happens if they were never within.
    ///
    /// Their height stays as it is as long as nothing holds them up, so that nobody hangs in the air or is caught while
    /// they jump.
    pub fn step_back(&mut self, height: f32, is_held_up: bool) -> Option<StepBack> {
        let (space, position) = self.last.as_mut()?;
        if !is_held_up {
            position.z = height;
        }
        Some(StepBack { position: *position, place: space.cell_at(*position) })
    }

    /// A request to go back there with a loading screen, for who fell out of the world.
    pub fn request(&self, angle: Vec3) -> Option<Request> {
        let (space, position) = self.last?;
        Some(Request { may_save: true, ..Request::to(space, position, angle) })
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link};
    use f4_world::cells::Place;
    use glam::{Vec2, Vec3};

    use super::{BorderSettings, Edge, SafePlace, Space};

    #[test]
    fn borders_warn_who_looks_at_them() {
        let settings = BorderSettings { are_on: true, warning_distance: 100.0 };
        let is_inside = |point: Vec2| point.x < 1000.0;
        let edge = |x: f32, ahead| Edge::find(Vec3::X * x, false, Vec3::X * x, ahead, &settings, is_inside);
        assert_eq!(edge(950.0, Vec3::X), Edge { is_within: true, is_near: true });
        assert_eq!(edge(950.0, Vec3::NEG_X), Edge { is_within: true, is_near: false });
        // Looking up counts as looking ahead.
        assert_eq!(edge(950.0, Vec3::new(0.1, 0.0, 5.0)), Edge { is_within: true, is_near: true });
        assert_eq!(edge(1001.0, Vec3::NEG_X), Edge { is_within: false, is_near: true });
    }

    #[test]
    fn the_player_steps_back() {
        let world = Link::new(FormId(0x3c));
        let mut safe = SafePlace::default();
        assert_eq!(safe.step_back(5.0, true), None);
        safe.remember(Some(Place::Square(world, [1, -1])), Vec3::new(5000.0, -10.0, 70.0));
        let back = safe.step_back(90.0, false).unwrap();
        assert_eq!((back.position.z, back.place), (90.0, Place::Square(world, [1, -1])));
        assert_eq!(safe.request(Vec3::ZERO).unwrap().space, Some(Space::World(world)));
    }
}
