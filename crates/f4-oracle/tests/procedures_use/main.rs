//! `f4_ai`'s procedures about objects, against the game's.
//!
//! The game's own functions run on objects that only have what these functions read. What they ask of the world and
//! tell it goes to a [`Stage`], with made-up facts and a list of all that was done. The same kind of stage answers the
//! procedures here, so that after each frame both lists, the states and the results have to be the same.

mod activation;
mod aiming;
mod attention;
mod doors;
mod idles;
mod magic;
mod search;
mod stage;
mod taking;
mod weapon;
