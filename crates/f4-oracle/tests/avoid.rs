//! Lets made-up people keep out of each other's way, in the game and here.

#[path = "avoid/ahead.rs"]
mod ahead;
#[path = "avoid/bounds.rs"]
mod bounds;
#[path = "avoid/choice.rs"]
mod choice;
#[path = "avoid/clearance.rs"]
mod clearance;
#[path = "avoid/cubes.rs"]
mod cubes;
#[path = "avoid/doors.rs"]
mod doors;
#[path = "avoid/edges.rs"]
mod edges;
#[path = "avoid/follower.rs"]
mod follower;
#[path = "avoid/memory.rs"]
mod memory;
#[expect(dead_code, unused_imports, unused_macros, reason = "another test needs more of it")]
#[path = "movement_agents/original.rs"]
mod original;
#[path = "avoid/others.rs"]
mod others;
#[path = "avoid/people.rs"]
mod people;
#[path = "avoid/progress.rs"]
mod progress;
#[path = "avoid/shapes.rs"]
mod shapes;
#[path = "avoid/tape.rs"]
mod tape;
#[path = "avoid/walks.rs"]
mod walks;
