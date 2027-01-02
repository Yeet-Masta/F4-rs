//! Whom somebody looks at, with the head and with the eyes.
//!
//! - [`Attention`] has the targets, up to one for each [`Reason`], and says which of them counts.
//! - [`Candidate`] and [`HeadTracking`] choose somebody to look at for people who have no reason for it.
//! - [`Parts`] has the point of somebody at which others look.
//! - [`Eyes`] moves the eyes to the target, and lets them dart around it.
//! - [`Tracking`] puts all of it together for somebody, frame by frame.

mod attention;
mod candidates;
mod eyes;
mod place;
pub mod tracking;

pub use attention::{Attention, HeadDelay, LookSettings, Reason, Viewer};
pub use candidates::{Candidate, HeadTracking, Interest, Observer, Person, Sight, best_target};
pub use eyes::{EyeSettings, EyeStep, EyeView, Eyes};
pub use place::{FirstPersonPlace, Parts};
pub use tracking::Tracking;
