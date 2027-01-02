//! `f4_ai::combat::attacks` against the game: what people in a fight do with their hands.

#[path = "../combat_aim/buffers.rs"]
#[expect(dead_code, reason = "attacks need less of it than aims")]
mod buffers;
mod original;
mod ours;
mod scene;
#[path = "../detection/stage.rs"]
#[expect(dead_code, reason = "attacks need less of it than detection")]
mod stage;
mod stand_ins;
mod walk;
