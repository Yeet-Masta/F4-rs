//! The game's own player of Flash movies answers questions about the owner's menus.

mod menus;
mod movies;
mod swf;
mod talking;

use f4_oracle::{
    player::{Call, Message, Shown},
    scaleform::{Files, MENUS, Menu, Movie, Request},
};

/// The archives of the game and of its add-ons that have movies.
const ARCHIVES: [&str; 4] =
    ["Fallout4 - Interface.ba2", "DLCRobot - Main.ba2", "DLCCoast - Main.ba2", "DLCNukaWorld - Main.ba2"];

/// How long a movie runs in most tests, in frames of the game.
const FRAMES: u32 = 30;

/// Time from one frame of the game to the next.
const FRAME: f32 = 1.0 / 30.0;

/// Everything that a movie can be asked without doing anything to it.
#[derive(Debug, PartialEq)]
struct Answers {
    shown: Option<Shown>,
    calls: Vec<Call>,
    messages: Vec<Message>,
    requests: Vec<Request>,
}

fn files() -> std::sync::Arc<Files> {
    Files::open(&ARCHIVES)
}

fn menu(name: &str) -> &'static Menu {
    MENUS.iter().find(|menu| menu.name == name).unwrap_or_else(|| panic!("no menu {name}"))
}

fn run(movie: &mut Movie, frames: u32) {
    for _ in 0..frames {
        movie.advance(FRAME);
    }
}

/// Runs a movie for a second and asks it everything.
fn answers(movie: &mut Movie) -> Answers {
    run(movie, FRAMES);
    Answers {
        calls: movie.take_calls(),
        messages: movie.take_messages(),
        requests: movie.take_requests(),
        shown: movie.shown(),
    }
}
