//! Commands that change people, and the quests and talk that they are in.

use f4_script::console::Call;

use super::Running;

/// Carries out a command, and gives back the value that it has in an expression, or nothing if it fails.
pub fn carry_out(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    game.not_there_yet(call)
}
