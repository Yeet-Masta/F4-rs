//! Commands that answer, in the made-up world of `conditions_people`: those that ask about people, and those that ask
//! what no condition asks.

#[expect(dead_code, reason = "only a part of them is asked about here")]
#[path = "conditions_people"]
mod conditions_people {
    pub mod facts;
    pub mod keys;
    pub mod stage;
    pub mod world;
}

#[path = "commands"]
mod commands {
    #[expect(dead_code, reason = "commands that do something are in other programs")]
    mod asking;
    mod keys;
    mod knowledge;
    mod own;
    mod people_answers;
}
