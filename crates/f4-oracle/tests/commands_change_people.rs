//! Commands that change people. The game's own code of each command runs in a made-up world, and what it does there is
//! noted as the deeds that ours does.

#[path = "commands"]
mod commands {
    #[expect(dead_code, reason = "the tests of commands that answer use the rest")]
    mod asking;
    mod changes;
}
#[expect(dead_code, reason = "this world has fewer kinds of forms")]
#[path = "conditions_people/facts.rs"]
mod facts;
