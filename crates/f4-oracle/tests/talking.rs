//! Compares who says what with the game, for the topics, quests and scenes of the owner.
//!
//! The game reads the records itself and links them with its own functions. Conditions get their answers from a table
//! that both sides share, so what they ask about does not have to exist.

#[path = "talking/choices.rs"]
mod choices;
#[path = "talking/lines.rs"]
mod lines;
#[path = "talking/scenes.rs"]
mod scenes;
#[path = "talking/stage.rs"]
mod stage;
