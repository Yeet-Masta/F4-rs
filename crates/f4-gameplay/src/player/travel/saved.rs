//! What a save has of all this.

use f4_forms::{FormId, Link, world::World};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    Request, SafePlace, Space, Travel,
    markers::{PlayerMarker, TravelMarkers},
};
use crate::player::saved::{Destination, SavedPlayer};

/// Who knows what the numbers in a save stand for.
pub trait Finder {
    /// The world or room with a number.
    fn space(&self, id: FormId) -> Option<Space>;
    /// The reference with a number, if it is in the world.
    fn key(&self, id: FormId) -> Option<ReferenceKey>;
    /// The number of a reference.
    fn id(&self, key: ReferenceKey) -> Option<FormId>;
}

const NONE: FormId = FormId(0);

fn id_of(key: Option<ReferenceKey>, finder: &impl Finder) -> FormId {
    key.and_then(|key| finder.id(key)).unwrap_or(NONE)
}

impl Space {
    /// The number of the world or room.
    pub fn id(self) -> FormId {
        match self {
            Self::World(world) => world.id,
            Self::Room(room) => room.id,
        }
    }
}

impl Travel {
    /// Takes over where the player flies to, what they rode, and where they were outside.
    pub fn load(saved: &SavedPlayer, finder: &impl Finder) -> Self {
        Self {
            after_start: saved.flight.as_ref().map(|flight| request_of(flight, finder)),
            last_mount: finder.key(saved.last_mount),
            outside: saved.last_world_position.into(),
            ..Self::default()
        }
    }

    /// Writes that into a save.
    pub fn save(&self, saved: &mut SavedPlayer, finder: &impl Finder) {
        saved.flight = self.after_start.as_ref().map(|request| destination_of(request, finder));
        saved.last_mount = id_of(self.last_mount, finder);
        saved.last_world_position = self.outside.to_array();
    }
}

fn request_of(saved: &Destination, finder: &impl Finder) -> Request {
    Request {
        space: finder.space(saved.world),
        position: saved.position.into(),
        angle: saved.rotation.into(),
        marker: finder.key(saved.marker),
        furniture: finder.key(saved.furniture),
        resets_weather: saved.resets_weather,
        may_save: saved.allows_saving,
        is_seamless: saved.hides_loading,
        blends_sky: saved.blends_sky,
        ..Request::default()
    }
}

/// Nobody flies to a room, so a save only has worlds.
fn destination_of(request: &Request, finder: &impl Finder) -> Destination {
    let world = match request.space {
        Some(Space::World(world)) => world.id,
        Some(Space::Room(_)) | None => NONE,
    };
    Destination {
        world,
        position: request.position.to_array(),
        rotation: request.angle.to_array(),
        furniture: id_of(request.furniture, finder),
        marker: id_of(request.marker, finder),
        resets_weather: request.resets_weather,
        allows_saving: request.may_save,
        hides_loading: request.is_seamless,
        blends_sky: request.blends_sky,
    }
}

impl SafePlace {
    /// Takes over the last place on a navigation mesh. Where the player was last within the borders is not saved.
    pub fn load(saved: &SavedPlayer) -> Self {
        Self { last: None, on_mesh: saved.last_walkable_place.into() }
    }

    /// Writes that into a save.
    pub fn save(&self, saved: &mut SavedPlayer) {
        saved.last_walkable_place = self.on_mesh.to_array();
    }
}

impl TravelMarkers {
    /// Takes over whose markers the map shows. They are collected at the next chance.
    pub fn load(saved: &SavedPlayer, finder: &impl Finder) -> Self {
        let world: Option<Link<World>> = finder.space(saved.last_world).and_then(|space| match space {
            Space::World(world) => Some(world),
            Space::Room(_) => None,
        });
        Self::of(world)
    }

    /// Writes that into a save.
    pub fn save(&self, saved: &mut SavedPlayer) {
        saved.last_world = self.world().map_or(NONE, |world| world.id);
    }
}

impl PlayerMarker {
    /// Takes over the marker. The way there has to be looked for anew.
    pub fn load(saved: &SavedPlayer, finder: &impl Finder) -> Self {
        let mut marker = Self::default();
        if let Some(space) = finder.space(saved.marker_space) {
            marker.put(space, saved.marker.into(), Vec::new());
        }
        marker
    }

    /// Writes it into a save. Without one, its place is the middle of no world.
    pub fn save(&self, saved: &mut SavedPlayer) {
        let (space, position) = self.place().map_or((NONE, Vec3::ZERO), |(space, position)| (space.id(), position));
        (saved.marker_space, saved.marker) = (space, position.to_array());
    }
}
