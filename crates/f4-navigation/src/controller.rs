//! How the parts of somebody who walks work together, whoever they are.
//!
//! In each frame, four things happen one after the other:
//!
//! 1. A [`Trip`](trip::Trip) has the path that somebody asked for. Some parts look after it, and the one with the gravest
//!    [`Verdict`](crate::avoid::Verdict) decides what becomes of it.
//! 2. Other parts [propose](planning::Proposal) where to go and where to look. [`Planner`](planning::Planner) makes one
//!    [`Plan`](crate::walk::Plan) out of that, around whoever is in the way.
//! 3. [Steering](crate::walk::steering) and its helpers make a [`Step`](crate::walk::Step) out of the plan.
//! 4. [`Drift`](drift::Drift) adds up what moves somebody besides, such as the correction of an animation.
//!
//! [`LastStep`](last::LastStep) remembers the step for the next frame. Which parts somebody has at a time is up to who
//! runs them: `f4_ai::movement::controller` does it for actors.

pub mod drift;
pub mod gaze;
pub mod last;
pub mod planning;
pub mod trip;

#[cfg(test)]
mod tests;
