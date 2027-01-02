//! Bodies that move: a world of the game's own Havok and one of ours get the same commands, and know the same then.

mod commands;
#[expect(dead_code, reason = "other tests need more of it")]
mod original;
mod tables;
