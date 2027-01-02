//! Feet that stand on the ground, and hands that hold on to something.
//!
//! A graph only says [how](Controls) this is done. After it has played, [`Feet`] and [`Hands`] of the character do it, which
//! remember where they were.

mod controls;
mod ground;
mod hands;

pub(super) use self::{
    controls::{Controls, FootControls, Gain, Grip, HandControls, HandSetting, Part},
    ground::FeetInfo,
    hands::HandsInfo,
};
pub use self::{
    ground::{Feet, Stand},
    hands::Hands,
};
