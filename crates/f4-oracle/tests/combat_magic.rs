//! `f4_ai::combat::magic` against the game: what magic is worth, when to cast it and when to stop, and the trees that
//! cast spells and take potions.

mod combat_magic {
    #[path = "../combat_weapons/buffers.rs"]
    #[expect(dead_code, reason = "the game's lists of what was saved are replaced here")]
    mod buffers;
    mod fighter;
    pub mod made_up;
    mod original;
    mod ours;
    mod plans;
    mod rules;
    mod saves;
    mod scene;
    #[path = "../detection/stage.rs"]
    #[expect(dead_code, reason = "magic needs less of it than detection")]
    mod stage;
    mod trees;
    mod worth;
}
use combat_magic::made_up;
#[path = "magic/world.rs"]
#[expect(dead_code, reason = "this test needs no texts")]
mod world;
