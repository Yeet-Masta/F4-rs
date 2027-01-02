//! The page with mods in the main menu: the game's own `ModManager` and ours, each in the real movies in the game's own Flash
//! player, and each with a folder of its own on the disk.
//!
//! Both get the same plugins and the same player. After each step the list in the movie has to be the same, and so have all
//! files in both folders, above all `Plugins.txt`.

#[path = "../menu_start/areas.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod areas;
#[path = "../menu_start/border.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod border;
mod disk;
#[path = "../menu_start/ours.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod ours;
mod page;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
mod plugins;
#[path = "../menu_start/theirs.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod theirs;
#[path = "../hud_frame/world.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod world;

/// The credits, which nobody opens here.
mod credits {
    pub fn text() -> Vec<u8> {
        Vec::new()
    }
}
