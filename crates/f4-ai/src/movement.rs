//! How people and creatures get where the AI wants them: what is beside the path that somebody follows.
//!
//! The path itself is found and walked in `f4_navigation`. Here are the helpers around it: [who and what to stay away
//! from](avoid), and [what changes a step or a plan](agents) for somebody who sprints, climbs stairs, is moved by hand
//! or cannot get through. [How fast they can go](speed), [how large they are and where](body) is what others ask about
//! them.

pub mod agents;
pub mod avoid;
pub mod body;
pub mod controller;
pub mod speed;
pub mod travel;
