//! `f4_ai::combat::group` against the game: whole fights of several groups, what is asked of them, and their saves.

mod combat_groups {
    mod buffers;
    mod fights;
    mod original;
    mod parts;
    #[path = "../detection/stage.rs"]
    #[expect(dead_code, reason = "groups need less of it than detection")]
    mod stage;
    mod world;
}
