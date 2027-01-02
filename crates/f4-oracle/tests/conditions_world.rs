//! `f4_gameplay::conditions::world` against the game: each of the game's functions for conditions, and ours, asked the
//! same questions about the same made-up world.
//!
//! The people of that world, and how both sides look things up in it, are those of `conditions_people`.

#[expect(dead_code, reason = "only a part of them is asked about here")]
#[path = "conditions_people"]
mod conditions_people {
    pub mod facts;
    pub mod keys;
    pub mod stage;
    pub mod world;
}

#[path = "conditions_world"]
mod conditions_world {
    mod asking;
    mod keys;
    mod kinds;
    mod people;
    mod place;
    mod plugins;
    mod scripts;
    mod stage;
}
