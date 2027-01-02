//! `f4_gameplay::armed` against the game: made-up people with the owner's weapons draw, load, hold, aim and fire in both,
//! and ask the same of everybody else in the same order.

mod weapon_in_hand {
    mod drawing;
    #[path = "../combat_weapons/forms.rs"]
    #[expect(dead_code, reason = "a weapon in the hand needs less than the choice of one")]
    mod forms;
    mod held;
    mod holding;
    mod lights;
    mod loading;
    mod muzzles;
    mod scene;
    mod shots;
    mod sights;
    mod sounds;
    #[path = "../detection/stage.rs"]
    #[expect(dead_code, reason = "weapons need less of it than detection")]
    mod stage;

    /// How many rounds a test does: these, or twenty times as many if `F4_ALL_ROUNDS` is set.
    fn rounds(usual: u32) -> u32 {
        if std::env::var_os("F4_ALL_ROUNDS").is_some() { usual * 20 } else { usual }
    }
}
