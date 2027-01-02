//! The menu that stops the game, the main menu, and the credits: the game's own `PauseMenu`, `MainMenu` and `CreditsMenu`
//! and ours, each in the real movie in the game's own Flash player.
//!
//! Both get the same keys, messages and time. After each step the movies have to show the same, and have to have called the
//! same functions with the same answers. What either does to the rest of the game ends in [`border`], which writes it down.

mod areas;
mod border;
mod credits;
mod kinds;
mod main_menu;
mod ours;
mod pause;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
mod theirs;
mod view;
#[path = "../hud_frame/world.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod world;
