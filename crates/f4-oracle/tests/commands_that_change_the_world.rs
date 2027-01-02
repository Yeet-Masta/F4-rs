//! Commands that change things, places, weather and time: the game's own code of each and ours do the same to the same
//! made-up world, and print the same.

#[path = "commands"]
mod commands {
    #[expect(dead_code, reason = "the rest is for commands that answer")]
    mod asking;
    mod changing;
}
