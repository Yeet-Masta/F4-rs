//! `f4_ai::combat::threat` and `questions` against the game: what fighters keep away from, and what all of combat asks.

mod combat_threats {
    mod dangers;
    mod flying;
    mod ground;
    mod hands;
    mod meshes;
    mod motion;
    mod people;
    mod places;
    mod saving;
    mod sight;
    #[path = "../detection/stage.rs"]
    #[expect(dead_code, reason = "threats need less of it than detection")]
    mod stage;
    mod tactics;
    mod world;
}
