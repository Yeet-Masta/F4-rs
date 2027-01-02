//! What `f4_ui::hud` and `f4_ui::menus` find out about the compass, the crosshair, hits, explosives and the view through
//! a scope, against the game's own functions. What the movie shows of it is compared in `hud_frame`.

mod nearby;
mod places;
#[path = "../scaleform/objects/player.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod player;
mod scope;
mod things;
mod warnings;
#[path = "../hud_frame/world.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod world;
