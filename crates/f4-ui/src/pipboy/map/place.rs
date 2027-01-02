//! Where things are on the maps.

use f4_forms::{
    Forms, Link,
    cell::Cell,
    world::{World, WorldMap},
};
use f4_world::world::Worldspace;
use glam::{Vec2, Vec3};

use super::{Corners, Guide, Scope, way::Stand};

/// Where a place in a world is on a map. Small worlds can have their own scale and place on the map of a larger one.
///
/// A world of a [fixed size](has_fixed_size) has a local map of its own, on which nothing is moved.
pub fn on_map(place: Vec3, world: Option<Link<World>>, scope: Scope, forms: &Forms) -> Vec3 {
    let world = world.and_then(|world| Worldspace::new(world, forms));
    let is_moved = |world: &Worldspace<'_>| scope == Scope::World || !has_fixed_size(&world.form().data);
    world.filter(is_moved).map_or(place, |world| world.to_map(place))
}

/// Whether a world has a fixed size ("Fixed Dimensions" in the editor).
pub(super) fn has_fixed_size(world: &World) -> bool {
    const FIXED_SIZE: u8 = 1 << 6;
    world.flags & FIXED_SIZE != 0
}

/// Where what a marker stands at is on a map. `player` is where the map of the world shows the player.
pub(super) fn of_stand(stand: Stand, scope: Scope, player: Vec3, guide: &impl Guide) -> Option<Vec3> {
    let Stand::At(key) = stand else { return Some(player) };
    let known = guide.known();
    let position = known.references.get(key)?.position;
    Some(on_map(position, known.world_of(key), scope, known.forms))
}

/// Where the player is on the map of a world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sighting {
    /// The place.
    pub place: Vec3,
    /// Whether that is known. Otherwise it is the middle of the map.
    pub is_known: bool,
}

/// Where the map of the world shows the player, or the camera if it flies around on its own.
///
/// Somebody in a room is at the marker of its location, or else where they left the world, or else at the last door on
/// the way from the room to `world`.
pub fn of_player(world: Option<Link<World>>, camera: Option<Vec3>, guide: &impl Guide) -> Sighting {
    let (known, player) = (guide.known(), guide.player());
    let reference = known.references.get(player.key);
    let place = if known.is_in_room(player.key) {
        let marker = known.location_marker(player.key).and_then(|marker| known.references.get(marker));
        let at_door = || {
            let world = world?;
            let way = guide.way_out(world)?;
            let mut arrivals = way.spaces.iter().skip(1).zip(&way.doors);
            arrivals.rfind(|(space, _)| **space == Some(world)).map(|(_, door)| door.exit)
        };
        marker.map(|marker| marker.position).or(player.last_outside).or_else(at_door)
    } else {
        let world = known.world_of(player.key);
        let hides_player =
            world.and_then(|world| Worldspace::new(world, known.forms)).is_some_and(|world| !world.is_on_map());
        let place = camera.or_else(|| reference.map(|player| player.position)).filter(|_| !hides_player);
        place.map(|place| on_map(place, world, Scope::World, known.forms))
    };
    match place {
        Some(place) => Sighting { place, is_known: true },
        None => Sighting { place: middle(world, known.forms), is_known: false },
    }
}

/// The middle of the map of a world, on top of what is there.
fn middle(world: Option<Link<World>>, forms: &Forms) -> Vec3 {
    let Some(world) = world.and_then(|world| Worldspace::new(world, forms)) else { return Vec3::ZERO };
    let [first, last] = outer_squares(world.map());
    let middle = (last + first) * 0.5;
    middle.extend(world.highest_at(middle).unwrap_or(0.0))
}

/// The places of the squares in the north-west and the south-east corner of a map.
fn outer_squares(map: &WorldMap) -> [Vec2; 2] {
    [map.north_west, map.south_east].map(|square| Vec2::from(square.map(f32::from)) * Cell::SIZE)
}

/// The corners of the map of a world.
pub fn world_corners(world: Link<World>, forms: &Forms) -> Option<Corners> {
    let [north_west, south_east] = outer_squares(Worldspace::new(world, forms)?.map());
    Some(Corners {
        north_west,
        north_east: Vec2::new(south_east.x, north_west.y),
        south_west: Vec2::new(north_west.x, south_east.y),
    })
}
