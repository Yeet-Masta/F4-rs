//! `f4_ai`'s procedures for spending time against the game's: to sit, sleep, eat, use idle markers, and choose in a
//! sandbox.
//!
//! The game's own functions run on objects that it makes itself, from frame to frame. What they ask of people, things
//! and the world is answered from a made-up [`World`](world::World), and ours get the same answers from a copy of it.
//! After each frame, both must have done the same in the same order, and remember the same.

mod eating;
mod loading;
mod original;
mod resting;
mod sandbox;
mod saving;
mod world;

/// How many of something are tried: many more if `F4_ALL_PROCEDURES` is set.
fn tries(usual: u32) -> u32 {
    if std::env::var_os("F4_ALL_PROCEDURES").is_some() { usual * 50 } else { usual }
}
