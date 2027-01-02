//! Places on the map, and the marker that the player puts there.

use f4_forms::{FormId, Forms, Link, world::World};
use f4_world::{ReferenceKey, References, world::Worldspace};
use glam::Vec3;

use super::Space;

/// The markers of the map for the world that the player is in, or was in last.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TravelMarkers {
    /// The markers, in the order of the map.
    markers: Vec<ReferenceKey>,
    /// Whose they are.
    world: Option<Link<World>>,
}

/// The map has other markers now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewMarkers {
    /// Whether the map itself is another one. Otherwise the player only went to another part of the world that is on
    /// the same map.
    pub are_others: bool,
}

/// The world that a world belongs to, and the one that belongs to, and so on, beginning with itself.
///
/// The original never ends if they belong to each other.
fn with_parents(world: Link<World>, forms: &Forms) -> Vec<Link<World>> {
    let mut all = vec![world];
    while let Some(parent) = all.last().and_then(|&last| forms.get(last)?.data.parent)
        && !all.contains(&parent)
    {
        all.push(parent);
    }
    all
}

impl TravelMarkers {
    /// None yet, for a world.
    pub fn of(world: Option<Link<World>>) -> Self {
        Self { markers: Vec::new(), world }
    }

    /// Whose markers they are.
    pub fn world(&self) -> Option<Link<World>> {
        self.world
    }

    /// The markers, in the order of the map.
    pub fn all(&self) -> &[ReferenceKey] {
        &self.markers
    }

    /// Forgets the markers, but not whose they were. They are collected again at the next chance.
    pub fn clear(&mut self) {
        self.markers.clear();
    }

    /// Collects the markers if the player is in another world than before. In a room, those of the last world stay.
    ///
    /// `always_there` are all things of a world that do not come and go with its squares.
    pub fn refresh<'a>(
        &mut self,
        world: Option<Link<World>>,
        references: &References,
        always_there: impl Fn(Link<World>) -> &'a [ReferenceKey],
        forms: &Forms,
    ) -> Option<NewMarkers> {
        let is_other = world.is_some() && world != self.world;
        let is_missing = self.world.is_some() && self.markers.is_empty();
        if !is_other && !is_missing {
            return None;
        }
        let parents = |world: Option<_>| world.map_or_else(Vec::new, |world| with_parents(world, forms));
        let (old, new) = (parents(self.world), parents(world));
        let are_others = !old.iter().any(|world| new.contains(world));
        let shown = world.or(self.world)?;
        self.world = Some(shown);
        let root = *with_parents(shown, forms).last()?;
        self.markers = markers_of(root, references, always_there, forms);
        Some(NewMarkers { are_others })
    }
}

/// The markers of all worlds that are on the same map as this one: those of the world whose map it is first, and of each
/// world from its last thing to its first.
pub fn markers_of<'a>(
    world: Link<World>,
    references: &References,
    always_there: impl Fn(Link<World>) -> &'a [ReferenceKey],
    forms: &Forms,
) -> Vec<ReferenceKey> {
    let Some(world) = Worldspace::new(world, forms) else { return Vec::new() };
    let things = world.on_same_map().into_iter().flat_map(|world| always_there(world).iter().rev().copied());
    things.filter(|&key| is_marker(key, references)).collect()
}

/// Whether something is a marker of the map.
fn is_marker(key: ReferenceKey, references: &References) -> bool {
    /// What all markers of the map are made of.
    const MAP_MARKER: FormId = FormId(0x10);
    let base = references.get(key).and_then(|reference| reference.base);
    base.is_some_and(|base| base.id == MAP_MARKER) && references.extra.map_markers.contains_key(key)
}

/// The marker that the player put on the map.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerMarker {
    /// Where it is.
    place: Option<(Space, Vec3)>,
    /// The doors on the way there from where the player was last, the first one first.
    doors: Vec<ReferenceKey>,
}

/// What the compass and the map point to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    /// The next door on the way.
    Door(ReferenceKey),
    /// The marker itself.
    Marker(Space, Vec3),
}

impl PlayerMarker {
    /// Puts it somewhere else. `doors` are those on the way there. The map and the compass have to be told.
    pub fn put(&mut self, space: Space, position: Vec3, doors: Vec<ReferenceKey>) {
        self.place = Some((space, position));
        self.doors = doors;
    }

    /// Takes it away. The map and the compass have to be told.
    pub fn remove(&mut self) {
        *self = Self::default();
    }

    /// Where it is.
    pub fn place(&self) -> Option<(Space, Vec3)> {
        self.place
    }

    /// What to point to, if there is a marker.
    pub fn aim(&self) -> Option<Aim> {
        let (space, position) = self.place?;
        Some(self.doors.first().map_or(Aim::Marker(space, position), |&door| Aim::Door(door)))
    }
}
