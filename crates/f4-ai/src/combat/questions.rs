//! What all of combat asks: where somebody is as seen from another, how far away, where they are going, what they can
//! reach, and what is in the way.
//!
//! Most answers follow from a few places and numbers. What they need from the rest of the program comes in through small
//! traits, each for one topic.

pub mod alternatives;
pub mod covering;
pub mod directions;
pub mod distances;
pub mod flight;
pub mod ground;
pub mod motion;
pub mod partners;
pub mod people;
pub mod reach;
pub mod sight;
pub mod straight;
pub mod strikes;
