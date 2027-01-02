//! What changes the plan or the step of somebody beside the path that they follow.
//!
//! In each frame, somebody has a [`Plan`](f4_navigation::walk::Plan), and [steering](f4_navigation::walk::steering)
//! makes a step out of it. These take the place of one of the two, or change it:
//!
//! - [`ordered::Ordered`] is a plan that a script or the AI gives directly, without a path.
//! - [`forced::Forced`] is a step that they give directly.
//! - [`stairs`] keeps people from getting stuck on stairs.
//! - [`sprint::Sprint`] says when to begin and when to stop sprinting.
//! - [`warp::Warp`] puts somebody elsewhere who cannot get through.
//! - [`attached`] moves somebody along with a part of something else.
//!
//! [`saved`] is how a save has the state of all of them, and the paths that they share.

pub mod attached;
pub mod forced;
pub mod ordered;
pub mod saved;
pub mod sprint;
pub mod stairs;
pub mod warp;
