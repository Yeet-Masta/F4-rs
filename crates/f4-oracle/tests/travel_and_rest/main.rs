//! `f4_gameplay::player::travel`, `region` and `resting::passing` against the game: where the player goes, what they
//! hear there, and how time goes by.

mod borders;
mod carrier;
mod doors;
mod journeys;
mod listeners;
mod markers;
#[expect(dead_code, unused_macros, unused_imports, reason = "the tests of helpers use more of it")]
#[path = "../movement_agents/original.rs"]
mod original;
mod passing;
mod plugins;
mod regions;
mod requests;
mod saves;
mod scene;
mod sounds;
mod stand_ins;
