//! `f4_ai::movement::controller` and `f4_navigation::controller` against the game: the parts of somebody who walks, and
//! how they work together.

#[path = "walker_parts/bodies.rs"]
mod bodies;
#[path = "walker_parts/ends.rs"]
mod ends;
#[path = "walker_parts/gazes.rs"]
mod gazes;
#[path = "walker_parts/modes.rs"]
mod modes;
#[expect(dead_code, reason = "another test needs more of it")]
#[path = "movement_agents/original.rs"]
mod original;
#[expect(dead_code, reason = "another test needs more of it")]
#[path = "avoid/people.rs"]
mod people;
#[path = "walker_parts/plans.rs"]
mod plans;
#[path = "walker_parts/saves.rs"]
mod saves;
#[path = "movement_agents/saves.rs"]
mod streams;
#[path = "walker_parts/theirs.rs"]
mod theirs;
#[path = "walker_parts/town.rs"]
mod town;
#[path = "walker_parts/trips.rs"]
mod trips;
#[path = "walker_parts/walks.rs"]
mod walks;
