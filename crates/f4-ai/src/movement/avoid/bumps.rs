//! People who run into each other.

use f4_world::ActorKey;

/// Somebody who is part of a collision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Who it is.
    pub actor: ActorKey,
    /// Whether the AI moves them at the moment, as they are near enough.
    pub is_moved_by_ai: bool,
}

/// Somebody is told that another one has run into them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bump {
    /// Who is told.
    pub who: ActorKey,
    /// Who it was.
    pub by: ActorKey,
}

/// What comes out of a collision of two characters, each of which is nobody if it is no actor. Physics tells of it once
/// from each side, and only the second one learns of it.
pub fn bump(first: Option<Hit>, second: Option<Hit>) -> Option<Bump> {
    let (first, second) = (first?, second?);
    second.is_moved_by_ai.then_some(Bump { who: second.actor, by: first.actor })
}
