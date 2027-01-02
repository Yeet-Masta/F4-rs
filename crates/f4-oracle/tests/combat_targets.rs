//! `f4_ai::combat::target` and `f4_ai::combat::area` against the game: whom somebody fights, from which side, where they
//! stay, and which places are taken.

mod combat_targets {
    mod areas;
    #[path = "../combat_groups/buffers.rs"]
    mod buffers;
    mod fight;
    mod fighters;
    mod names;
    #[path = "../combat_groups/original.rs"]
    #[expect(dead_code, reason = "this needs less of it than groups")]
    mod original;
    mod places;
    mod rings;
    mod search;
    mod selectors;
    #[path = "../detection/stage.rs"]
    #[expect(dead_code, reason = "this needs less of it than detection")]
    mod stage;
    #[path = "../combat_groups/world.rs"]
    #[expect(dead_code, reason = "as above")]
    mod world;
}
