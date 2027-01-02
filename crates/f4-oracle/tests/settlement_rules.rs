//! The rules of a settlement beside power and resources: what the player may do with things, what that gives, and what
//! else changes with it. The game's own functions say the same, for the recipes of the owner and made-up settlements.
//!
//! The references are the game's own. Stand-ins answer what is not part of a settlement, as in `settlements.rs`.

#[path = "settlement_rules/beds.rs"]
mod beds;
#[path = "settlement_rules/changes.rs"]
mod changes;
#[path = "settlement_rules/handling.rs"]
mod handling;
#[path = "settlement_rules/loaded.rs"]
mod loaded;
#[path = "settlement_rules/menu.rs"]
mod menu;
#[path = "settlements/original.rs"]
#[expect(dead_code, reason = "the tests of power and resources need more of it")]
mod original;
#[path = "settlement_rules/questions.rs"]
mod questions;
#[path = "settlement_rules/removal.rs"]
mod removal;
#[path = "settlement_rules/repairs.rs"]
mod repairs;
#[path = "settlement_rules/requests.rs"]
mod requests;
#[path = "settlement_rules/saved.rs"]
mod saved;
#[path = "settlement_rules/session.rs"]
mod session;
#[path = "settlement_rules/sharing.rs"]
mod sharing;
#[path = "settlement_rules/stage.rs"]
mod stage;
#[path = "settlement_rules/terminals.rs"]
mod terminals;
#[path = "settlement_rules/wires.rs"]
mod wires;
