//! Containers whose things can be used for building: the one of the settlement, those of all settlements that caravans
//! go to from there, and the player.
//!
//! The original copies everything in them to a container that nobody sees. Here,
//! [`Bench`](crate::crafting::bench::Bench) counts what is in all of them.

use f4_forms::{FormId, Link, keyword::Keyword, world_location::WorldLocation};
use f4_world::places::linked::LocationLinks;

/// A settlement, as far as its container goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settlement {
    /// The location that has the keyword `WorkshopLocationLink`: the one where the workbench is, or the next one around
    /// it that has it.
    pub location: Option<Link<WorldLocation>>,
    /// Where its things are: the workbench itself if it is a container, or what it is linked to by the keyword
    /// `WorkshopContainerLink`.
    pub container: Option<FormId>,
}

/// All containers for building, in the order in which they are emptied.
///
/// `current` is the settlement where the player builds, and `all` has every settlement in the order of the original:
/// that in which their workbenches came into the game. `label` is the default object
/// `WorkshopLocationShareResourcesKeyword`, with which scripts link the locations of settlements. Caravans lead on to
/// others: if the second settlement shares with a third one, the first one does too.
pub fn containers(
    current: Option<Settlement>,
    all: &[Settlement],
    links: &LocationLinks,
    label: Link<Keyword>,
    player: Option<FormId>,
) -> Vec<FormId> {
    let own = current.and_then(|current| current.container);
    let location = current.and_then(|current| current.location);
    let shared = location.map(|location| links.reachable(location, label)).unwrap_or_default();
    let is_shared = |other: &&Settlement| other.location.is_some_and(|location| shared.contains(&location));
    let others = all.iter().filter(is_shared).filter_map(|other| other.container);
    own.into_iter().chain(others).chain(player).collect()
}
