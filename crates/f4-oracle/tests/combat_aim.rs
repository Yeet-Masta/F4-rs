//! `f4_ai::combat::aim` against the game: where fighters aim and look, how shots spread, and how animations move them.

mod combat_aim {
    mod aims;
    mod buffers;
    mod motions;
    mod spreading;
    #[path = "../detection/stage.rs"]
    #[expect(dead_code, reason = "aims need less of it than detection")]
    mod stage;
    mod views;
    mod world;
}
