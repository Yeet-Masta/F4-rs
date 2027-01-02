//! `f4_ai::combat` against the game: the state of a fight, what fighters keep in mind, events, and the frame.

mod combat_frame {
    mod boards;
    mod fighter;
    mod fights;
    mod hearing;
    mod lines;
    mod objects;
    mod questions;
    mod saves;
    #[path = "../detection/stage.rs"]
    #[expect(dead_code, reason = "fights need less of it than detection")]
    mod stage;
    mod styles;
}
