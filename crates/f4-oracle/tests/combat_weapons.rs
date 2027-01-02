//! `f4_ai::combat::weapons` against the game: what somebody can use in a fight, how good it is, and when they change it.

mod combat_weapons {
    mod buffers;
    mod forms;
    mod original;
    mod ratings;
    mod saved;
    mod scene;
    #[path = "../detection/stage.rs"]
    #[expect(dead_code, reason = "weapons need less of it than detection")]
    mod stage;
    mod whole;
    mod wielder;
}
