//! Who is around the player, or around a place.

use f4_world::ActorKey;
use glam::Vec3;

/// Those around the player at whom the game looks most closely, the nearest first. Who is as far as another one comes
/// after them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nearby {
    /// With the squares of their distances.
    actors: Vec<(ActorKey, f32)>,
}

impl Nearby {
    /// How many there can be.
    ///
    /// Once there are so many, nobody else is taken, even if they are nearer.
    pub const MOST: usize = 64;

    /// Sorts people, without the player, by the squares of their distances.
    pub fn new(people: impl IntoIterator<Item = (ActorKey, f32)>) -> Self {
        let mut actors: Vec<(ActorKey, f32)> = Vec::new();
        for (actor, distance_squared) in people.into_iter().take(Self::MOST) {
            let place = actors.iter().position(|(_, other)| distance_squared < *other);
            actors.insert(place.unwrap_or(actors.len()), (actor, distance_squared));
        }
        Self { actors }
    }

    /// Who is there, with the squares of their distances.
    pub fn actors(&self) -> &[(ActorKey, f32)] {
        &self.actors
    }
}

/// Who is nearer to a place than `radius`, in the order in which they come, with the squares of their distances.
///
/// The game asks this of those at whom it looks most closely, and then of the player.
pub fn within(
    people: impl IntoIterator<Item = (ActorKey, Vec3)>,
    center: Vec3,
    radius: f32,
) -> impl Iterator<Item = (ActorKey, f32)> {
    people
        .into_iter()
        .map(move |(actor, position)| (actor, position.distance_squared(center)))
        .filter(move |(_, distance_squared)| *distance_squared < radius * radius)
}

/// The nearest of them. Of several who are as near, it is the first.
pub fn closest(people: impl IntoIterator<Item = (ActorKey, Vec3)>, center: Vec3, radius: f32) -> Option<ActorKey> {
    let nearer = |best: (ActorKey, f32), other: (ActorKey, f32)| if other.1 < best.1 { other } else { best };
    within(people, center, radius).reduce(nearer).map(|(actor, _)| actor)
}
