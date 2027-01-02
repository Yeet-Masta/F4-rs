//! Commands about quests: the game's own ones with its own quests, and ours with the port's. The world is that of `quests`.

#[path = "quests/facts.rs"]
#[expect(dead_code, reason = "the tests of quests use more of it")]
mod facts;
#[path = "quests/made_up.rs"]
#[expect(dead_code, reason = "as above")]
mod made_up;
#[path = "quests/original.rs"]
#[expect(dead_code, reason = "as above")]
mod original;

#[path = "commands"]
mod commands {
    #[expect(dead_code, reason = "no command here answers anything")]
    mod asking;
    mod printed;
    mod quest_commands;
}
