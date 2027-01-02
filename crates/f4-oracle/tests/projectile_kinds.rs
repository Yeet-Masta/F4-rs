//! What each kind of projectile of `f4_gameplay::projectile` does beyond its flight, against the game's own: what one
//! sees and hears of it, how it starts, and what a save says about it.

#[path = "projectile_kinds/flashes.rs"]
mod flashes;
#[path = "projectile_kinds/lives.rs"]
mod lives;
#[path = "projectile_kinds/looks.rs"]
mod looks;
#[path = "projectile_kinds/saves.rs"]
mod saves;
#[path = "projectile_kinds/trace.rs"]
mod trace;

#[path = "projectiles/ours.rs"]
#[expect(dead_code, reason = "the test `projectiles` uses all of it")]
mod ours;
#[path = "projectiles/stage.rs"]
#[expect(dead_code, reason = "the test `projectiles` uses all of it")]
mod stage;

use f4_oracle::game::Game;

/// Calls a function of the game that only gets one object.
fn call(game: &Game, address: usize, object: usize) {
    // SAFETY: all addresses here are those of such functions.
    unsafe { game.function::<unsafe extern "win64" fn(usize)>(address)(object) };
}

/// Fails if numbers differ by more than `tolerance`, as a part of the largest of them and of 1.
fn assert_near(what: &str, ours: &[f32], theirs: &[f32], tolerance: f32, case: &str) {
    let largest = ours.iter().chain(theirs).fold(1.0_f32, |largest, number| largest.max(number.abs()));
    let is_near = |(ours, theirs): (&f32, &f32)| ours == theirs || (ours - theirs).abs() <= tolerance * largest;
    let is_same = ours.len() == theirs.len() && ours.iter().zip(theirs).all(is_near);
    assert!(is_same, "{what}: ours {ours:?}, theirs {theirs:?}, {case}");
}

/// A rotation as the game has it, with an unused number behind each axis.
fn rows(rotation: &glam::Mat3) -> [[f32; 4]; 3] {
    rotation.to_cols_array_2d().map(|[x, y, z]| [x, y, z, 0.0])
}

fn rotation_of(rows: [[f32; 4]; 3]) -> glam::Mat3 {
    glam::Mat3::from_cols_array_2d(&rows.map(|[x, y, z, _]| [x, y, z]))
}
