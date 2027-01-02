//! Hacking, the pages of terminals, and picking locks, against the game's own `HackingGame`, `TerminalMenu` and
//! `LockpickingMenu`.
//!
//! What the game does in a movie and with the rest of the world ends in [`border`], which writes it down. Ours has to
//! write the same.

#[path = "hacking/border.rs"]
mod border;
#[path = "hacking/lock.rs"]
mod lock;
#[path = "hacking/terminal.rs"]
mod terminal;
#[path = "hacking/words.rs"]
mod words;
