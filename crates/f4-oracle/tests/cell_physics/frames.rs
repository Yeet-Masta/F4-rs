//! How many steps frames have.

use f4_oracle::game::game;
use glam::Vec3;

use crate::stage::Stage;

#[test]
#[ignore = "needs the game's executable and its archives"]
fn a_frame_has_as_many_steps_as_in_the_game() {
    let mut game = game();
    let stage = Stage::new(&mut game, false, Vec3::ZERO);
    for _ in 0..10 {
        stage.set_time(0.02, 1.0);
        stage.update();
        // SAFETY: numbers of `bhkWorld`.
        unsafe { println!("{:?}", (*stage.game.global::<u32>(0x1_4654_2c34), *stage.game.global::<f32>(0x1_4654_2c24))) };
    }
}
