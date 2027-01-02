//! Packages that the game makes while it runs, and what they remember.
//!
//! No plugin has these. The game gives them to somebody because something happens: there is an [`alarm`](Alarm), a
//! [fight to watch](Spectacle), somebody [to flee from](Escape), somebody [to send away](Eviction), or a place that has
//! to be [guarded](GuardDuty). What they say, as every package does, is in [`MadePackage`](super::choose::MadePackage).
//! What is here goes beyond that, and has to be saved with it:
//!
//! - [`Memory`] belongs to the package itself.
//! - [`Duty`] belongs to the person who does it.
//!
//! What the people then do in each frame is in [`old`](super::old).

mod alarm;
mod begin;
mod duties;
mod escape;
mod eviction;
mod join;
mod saves;
mod spectacle;
#[cfg(test)]
mod tests;

pub use self::{
    alarm::{Alarm, CrimeMark},
    begin::{Bystander, Door, Flight, Interest, TIME_BETWEEN_DOORS, can_flee},
    duties::{Duty, EscortDuty, GuardDuty, Watch},
    escape::{Escape, Hunted, Safety},
    eviction::Eviction,
    join::Occupation,
    saves::Archive,
    spectacle::{Arms, Caution, Danger, Fighters, Spectacle, Threat},
};
use crate::packages::rules::kind::Kind;

/// What a package remembers that the game made.
#[derive(Clone, Debug, PartialEq)]
pub enum Memory {
    /// Why somebody raises an alarm.
    Alarm(Alarm),
    /// From whom somebody flees, and where to.
    Escape(Escape),
    /// Whom somebody sends away, and how often they said so.
    Eviction(Eviction),
    /// Which fights somebody watches.
    Spectacle(Spectacle),
}

impl Memory {
    /// What a new package of a kind remembers. Most kinds remember nothing.
    pub fn new(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Alarm => Some(Self::Alarm(Alarm::default())),
            Kind::Flee => Some(Self::Escape(Escape::default())),
            Kind::Trespass => Some(Self::Eviction(Eviction::default())),
            Kind::Spectator => Some(Self::Spectacle(Spectacle::default())),
            _ => None,
        }
    }
}
