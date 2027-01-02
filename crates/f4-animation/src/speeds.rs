//! How fast an animation walks, so that feet do not slide.
//!
//! Somebody wants to go at a speed in a direction. The behavior graph that moves the legs has a variable for the speed, but
//! what it makes of it depends on its animations: some are only there for certain speeds and directions, some can be
//! played faster, and for some the editor tried out what comes of which number. Files in
//! `AnimTextData\AnimationSpeedInfo` say that for each state machine of a graph with its folders, as a [`Contour`]. Ask it
//! with [`Contour::answer`] what to tell the graph.
//!
//! Directions are in radians, where 0 is forward and a quarter turn to the right is positive. Speeds are in units per second.
//!
//! [`stances`] says where the head and the weapon are, for which the same graphs have files.

pub mod stances;

mod contour;
mod directions;

use std::collections::HashMap;

use f4_core::{name::Name, settings::settings};
use f4_formats::{Result, reader::Reader};

pub use self::contour::{Answer, Change, Contour, Reached};
use crate::library::name;

settings! {
    /// How freely animations are played at another speed than their own.
    pub struct SpeedLimits {
        /// By which part of its own speed an animation can be made faster or slower.
        adjustment: f32 = Ini("fMaxSpeedAdjustmentPercent:Animation", 2.0),
        /// How much nearer a state seems that somebody is in already, so that they do not change it all the time.
        same_state: f32 = Ini("fSameBinAdjustment:Animation", 0.03),
    }
}

/// The speeds of a graph with its folders.
#[derive(Clone, Debug, PartialEq)]
pub struct Speeds {
    contours: HashMap<Name, Contour>,
}

impl Speeds {
    /// Reads a file in `AnimationSpeedInfo`.
    ///
    /// # Errors
    ///
    /// If it is damaged, or has a kind of contour that is not known.
    pub fn read(data: &[u8], limits: &SpeedLimits) -> Result<Self> {
        let mut reader = Reader::new(data);
        let version = reader.read()?;
        let mut contours = HashMap::new();
        for _ in 0..reader.read::<u32>()? {
            let machine = name(&mut reader)?;
            if !machine.is_empty() {
                contours.insert(machine, Contour::read(&mut reader, version, limits)?);
            }
        }
        reader.finish()?;
        Ok(Self { contours })
    }

    /// The speeds of a state machine, by its name after the name of its behavior file, such as `MTBehavior.hkb/Walk_SM`.
    pub fn contour(&self, machine: Name) -> Option<&Contour> {
        self.contours.get(&machine)
    }

    /// The state machines that have speeds, in no order.
    pub fn machines(&self) -> impl Iterator<Item = Name> {
        self.contours.keys().copied()
    }
}
