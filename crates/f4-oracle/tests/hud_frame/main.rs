//! `f4_ui::hud` against the game's own HUD: values that are told, colors, what others tell the HUD, its parts in its
//! movie, and the instruments of power armor.

mod cockpit;
mod facts;
mod marks;
mod meters;
#[path = "../hud_messages/models.rs"]
mod models;
mod movie;
mod orders;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
#[path = "../hud_rollover/told.rs"]
mod told;
mod whole;
mod world;

use f4_oracle::game::game;
use f4_ui::{
    hud::colors::{Look, Palette},
    objects::color::{Color, GameColors},
};
use proptest::prelude::*;

use self::world::{Given, World, call, stand_ins};

fn cases(cases: u32) -> ProptestConfig {
    ProptestConfig { cases, failure_persistence: None, ..ProptestConfig::default() }
}

/// A color by one of the game's functions.
fn color(address: usize) -> Color {
    let mut color = [0.0_f32; 3];
    call!(address, (*mut Color) -> *mut Color, &mut color);
    color
}

/// All colors, as `GameUIModel` asks for them.
fn colors() -> GameColors {
    GameColors {
        hud: color(0x1_4127_85b0),
        chosen: color(0x1_4127_84c0),
        power_armor: color(0x1_4127_8520),
        warning: color(0x1_4127_86d0),
        other_warning: color(0x1_4127_8730),
        hud_background: color(0x1_4127_88f0),
        chosen_background: color(0x1_4127_8790),
        power_armor_background: color(0x1_4127_8820),
    }
}

proptest! {
    #![proptest_config(cases(3000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn colors_are_the_same(seed: u32, wears_power_armor: bool) {
        let mut game = game();
        let palette: Palette = game.settings(seed);
        let _: Look = game.settings(0);
        let _stand_ins = stand_ins(&mut game);
        let _world = World::new(Given { wears_power_armor, ..Given::default() });
        let ours = palette.colors(wears_power_armor);
        let bits = |colors: &GameColors| {
            [colors.hud, colors.chosen, colors.power_armor, colors.warning, colors.other_warning, colors.hud_background,
                colors.chosen_background, colors.power_armor_background].map(|color| color.map(f32::to_bits))
        };
        prop_assert_eq!(bits(&ours), bits(&colors()));
        let _: Palette = game.settings(0);
    }
}
