//! The game's formulas.
//!
//! Each formula is a method of the settings it depends on, and takes everything else as plain values.
//! Perks change some of these values before or after; that is up to the caller.

pub mod archery;
pub mod combat;
pub mod damage;
pub mod explosions;
pub mod hits;

/// Limits `value` to the range from `min` to `max`. Unlike `f32::clamp` it accepts any numbers: `min`
/// comes out if `value` is not a number, and when the limits are swapped `max` counts first.
pub(crate) fn limit(value: f32, min: f32, max: f32) -> f32 {
    let value = if value >= max { max } else { value };
    if value > min { value } else { min }
}

/// The value that is `part` of the way from `start` to `end`.
pub(crate) fn between(start: f32, end: f32, part: f32) -> f32 {
    (end - start) * part + start
}
