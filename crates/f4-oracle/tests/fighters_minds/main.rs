//! The mind of a whole fighter, `f4_ai::combat::fighter::mind`, against the game: the fights of the test
//! `combat_attacks` once more, with the trees and the mind that fighters really have.

#[path = "../combat_aim/buffers.rs"]
#[expect(dead_code, reason = "fights need less of it than aims")]
mod buffers;
#[path = "../combat_attacks/original.rs"]
mod original;
mod ours;
#[path = "../combat_attacks/ours.rs"]
#[expect(dead_code, reason = "only the person is the same here, and not the mind")]
mod person;
#[path = "../combat_attacks/scene.rs"]
mod scene;
#[path = "../detection/stage.rs"]
#[expect(dead_code, reason = "fights need less of it than detection")]
mod stage;
#[path = "../combat_attacks/stand_ins.rs"]
mod stand_ins;
#[path = "../combat_attacks/walk.rs"]
mod walk;
