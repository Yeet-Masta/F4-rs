//! The game's formulas.
//!
//! Each formula is a method of the settings it depends on, and takes everything else as plain values.
//! Perks change some of these values before or after; that is up to the caller. Where they change a
//! value within a formula, the formula takes a function that does it.

pub mod activities;
pub mod archery;
pub mod body;
pub mod combat;
pub mod damage;
pub mod difficulty;
pub mod experience;
pub mod explosions;
pub mod following;
pub mod hits;
pub mod items;
pub mod locks;
pub mod magic;
pub mod movement;
pub mod perception;
pub mod persuasion;
pub mod stealing;
pub mod trade;

/// How big the members of a race are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodySize {
    /// The smallest.
    Small,
    /// The size of most races, people among them.
    Medium,
    /// Bigger than people.
    Large,
    /// The biggest.
    VeryLarge,
}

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

/// `value`, but at least 0, also if it is not a number.
pub(crate) fn not_negative(value: f32) -> f32 {
    if value >= 0.0 { value } else { 0.0 }
}

/// `value`, but 0 if it is not above it.
pub(crate) fn positive(value: f32) -> f32 {
    if value > 0.0 { value } else { 0.0 }
}

/// The nearest whole number, away from 0 for the halves of positive ones.
pub(crate) fn round(value: f32) -> i32 {
    let whole = value as i32;
    let up = value - whole as f32 >= 0.5;
    (whole as f32 + f32::from(u8::from(up))) as i32
}
