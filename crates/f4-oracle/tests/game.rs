//! The loaded game itself.

use f4_oracle::game::game;

#[test]
#[ignore = "needs the game's executable"]
fn constructs_its_globals() {
    let game = game();
    // SAFETY: `fCombatDistanceMin`, a float that its initializer sets.
    let distance = unsafe { *game.global::<f32>(0x143728b08) };
    assert_eq!(distance, 400.0);
}
