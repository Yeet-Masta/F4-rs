//! Ways through doors, and what on a map stands for a thing that is behind them.

use std::iter;

use f4_forms::{Forms, Link, world::World};
use f4_world::{ReferenceKey, places::Spot};
use glam::Vec3;

use super::{Guide, Known, Scope};

/// A way from the player to something, through rooms and worlds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    /// What the way leads through, the first one where the player is: a world, or `None` for a room.
    pub spaces: Vec<Option<Link<World>>>,
    /// The doors between them. Each belongs to the space with the same place in the list, and leads to the next one.
    pub doors: Vec<WayDoor>,
    /// Whether it is only good for the map of the world.
    pub is_only_for_world: bool,
}

/// A door on a [`Way`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WayDoor {
    /// Which one.
    pub door: ReferenceKey,
    /// Where one comes out.
    pub exit: Vec3,
}

/// Something that a marker leads to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Goal {
    /// What it is. A target of a quest may not be there.
    pub target: Option<ReferenceKey>,
    /// The way there, if the game found one.
    pub way: Option<Way>,
}

/// What a marker stands at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stand {
    /// Something in the world.
    At(ReferenceKey),
    /// The place where the map shows the player.
    Player,
}

impl Way {
    fn is_empty(&self) -> bool {
        self.spaces.is_empty() && self.doors.is_empty()
    }

    /// The doors out of worlds, the last one first.
    pub(super) fn doors_outside(&self) -> impl Iterator<Item = ReferenceKey> {
        let spaces = self.spaces.iter().zip(&self.doors).rev();
        spaces.filter(|(space, _)| space.is_some()).map(|(_, door)| door.door)
    }
}

impl Goal {
    /// What on a map leads to the goal: itself, or a door on the way. Without a way, nothing does if the goal
    /// `needs_way`.
    ///
    /// The map of the world shows things in rooms by the marker of their location, or else by the last door on the way
    /// that is on the map, or else where the player is.
    pub fn stand(&self, scope: Scope, needs_way: bool, guide: &impl Guide) -> Option<Stand> {
        let known = guide.known();
        let target = self.target.filter(|&target| known.references.get(target).is_some());
        let found = match scope {
            Scope::World => self.stand_in_world(target, guide),
            Scope::Local => self.stand_nearby(target),
        };
        if found.is_some() || needs_way && self.way.as_ref().is_none_or(Way::is_empty) {
            return found;
        }
        let target = target?;
        let is_shown = match scope {
            Scope::World => shares_map(target, guide),
            Scope::Local => {
                let cell = |key| known.references.get(key).and_then(|reference| reference.cell);
                cell(target) == cell(guide.player().key)
            }
        };
        is_shown.then_some(Stand::At(target))
    }

    fn stand_in_world(&self, target: Option<ReferenceKey>, guide: &impl Guide) -> Option<Stand> {
        let way = self.way.as_ref().filter(|way| !way.is_empty())?;
        let known = guide.known();
        let is_shown = |key: &ReferenceKey| shares_map(*key, guide);
        if let Some(target) = target.filter(|&target| known.is_in_room(target)) {
            let marker = known.location_marker(target).filter(|&marker| !known.is_in_room(marker)).filter(is_shown);
            let door = || way.doors_outside().find(is_shown);
            return Some(marker.or_else(door).map_or(Stand::Player, Stand::At));
        }
        if let Some(target) = target.filter(is_shown) {
            return Some(Stand::At(target));
        }
        // Once a door is on the map, those before it count as being there too.
        way.doors_outside().skip_while(|door| !is_shown(door)).last().map(Stand::At)
    }

    fn stand_nearby(&self, target: Option<ReferenceKey>) -> Option<Stand> {
        let way = self.way.as_ref().filter(|way| !way.is_only_for_world)?;
        let door = way.doors.first().map(|door| door.door);
        door.or_else(|| target.filter(|_| way.spaces.len() == 1)).map(Stand::At)
    }
}

impl Known<'_> {
    /// The world that something is in. What is in a room is in none.
    pub(super) fn world_of(&self, key: ReferenceKey) -> Option<Link<World>> {
        Spot::of(self.references.get(key)?, self.forms)?.world(self.forms)
    }

    pub(super) fn is_in_room(&self, key: ReferenceKey) -> bool {
        let cell = self.references.get(key).and_then(|reference| self.forms.get(reference.cell?));
        cell.is_some_and(|cell| cell.data.is_room())
    }

    /// The marker of the location that the cell of something belongs to, while a cell of that location is loaded.
    pub(super) fn location_marker(&self, key: ReferenceKey) -> Option<ReferenceKey> {
        let location = self.atlas.location_of_cell(self.references.get(key)?.cell?, self.forms)?;
        let is_loaded = self.locations.get(location).is_some_and(|state| state.is_loaded());
        let location = self.forms.get(location).filter(|_| is_loaded)?;
        self.references.key(location.data.marker?.id)
    }
}

/// Whether something is in the world of the player, or in one that has to do with it through its parents.
fn shares_map(key: ReferenceKey, guide: &impl Guide) -> bool {
    let (known, player) = (guide.known(), guide.player());
    let around_player = known.world_of(player.key).or(player.last_world);
    are_related(known.world_of(key), around_player, known.forms)
}

/// Whether two worlds are the same, or one of the worlds around them is.
pub(super) fn are_related(one: Option<Link<World>>, other: Option<Link<World>>, forms: &Forms) -> bool {
    outwards(one, forms).any(|one| outwards(other, forms).any(|other| one == other))
}

/// A world and its parents, from the inside out.
fn outwards(world: Option<Link<World>>, forms: &Forms) -> impl Iterator<Item = Link<World>> {
    // The original never comes back from worlds that are parents of each other.
    iter::successors(world, |world| forms.get(*world)?.data.parent).take(forms.worlds.len())
}
