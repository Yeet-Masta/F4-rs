//! Commands that ask about the world, in the made-up world of `conditions_world`.

#[expect(dead_code, reason = "only a part of them is asked about here")]
#[path = "conditions_people"]
mod conditions_people {
    pub mod facts;
    pub mod keys;
    pub mod stage;
    pub mod world;
}

#[expect(dead_code, reason = "only a part of them is asked about here")]
#[path = "conditions_world"]
mod conditions_world {
    pub mod keys;
    pub mod kinds;
    pub mod people;
    pub mod place;
    pub mod scripts;
    pub mod stage;
}

#[path = "commands"]
mod commands {
    #[expect(dead_code, reason = "commands that do something are in other programs")]
    mod asking;
    #[expect(dead_code, reason = "no command here asks for more than conditions do")]
    mod keys;
    #[expect(dead_code, reason = "as above")]
    mod knowledge;
    mod world_answers;
}
