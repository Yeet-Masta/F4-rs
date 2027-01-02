//! Questions about lamps that nothing in the game asks, but plugins may.

use f4_core::maths::Sphere;

use super::Lamp;

/// Whether the last of some lamps is nearer to a thing than the one before it, in relation to how far each shines. So the
/// original asks whether they are sorted, which it does not find out. A lamp alone is not, unless it is far inside.
pub fn is_last_nearer<'a>(lamps: impl DoubleEndedIterator<Item = &'a Lamp>, thing: Sphere) -> bool {
    /// What a first lamp is compared with.
    const START: f32 = -1000.0;
    let mut distances = lamps.rev().map(|lamp| lamp.relative_distance(thing));
    let Some(last) = distances.next() else { return true };
    distances.next().unwrap_or(START) > last
}
