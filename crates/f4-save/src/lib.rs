//! Saves: what each part of the running game gives to a file, and takes back from it.
//!
//! A save never has whole forms. It has the [parts](Part) of the game that belong to no form, and what
//! [changed](Changed) about forms since the plugins were read. So everything that can be saved keeps what it
//! changed apart from what the records say, and can [go back](Changed::revert) to that without reading them again.
//!
//! This crate is below everything that is saved, so that each crate can say itself how its things are written.
//! Whoever owns all of them, which is the game, calls them in this order. It is the original's, and later steps
//! count on what earlier ones did:
//!
//! 1. Every [`Saved`] reverts, also those that the file says nothing about.
//! 2. The parts of [`Group::First`] load: among them the numbers of forms that the game itself made.
//! 3. Every form that is changed now, or is changed in the file, reverts.
//! 4. The parts of [`Group::Second`] load.
//! 5. The changed forms load. What belongs to a form that is not there is kept as bytes and saved again.
//! 6. What needs several things at once is put right, such as who is in which cell.
//! 7. The parts of [`Group::Third`] load: scripts, and what goes on at this moment.
//!
//! Nothing holds on to another thing while it loads, only to its number, so no step has to wait for pointers.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod actor;
pub mod base_actor;
pub mod buffer;
pub mod cell;
pub mod change;
pub mod extra;
pub mod faction;
mod fields;
pub mod files;
pub mod form;
pub mod inventory;
pub mod item;
pub mod list;
pub mod location;
pub mod part;
pub mod people;
pub mod player;
pub mod plugins;
pub mod projectile;
pub mod quest;
pub mod reference;
pub mod scene;
pub mod scripts;
pub mod sky;
pub mod state;

pub use self::{
    actor::ChangedActor,
    buffer::{FormNumbers, Reader, Writer},
    change::{ActorChanges, BaseActorChanges, Changed, ObjectChanges, ReferenceChanges},
    extra::Extra,
    fields::{LongList, Measured, Shared, Text},
    form::ChangedForm,
    part::{Group, Part, Saved},
    plugins::SavedPlugins,
    reference::{ChangedObject, ChangedReference},
    state::PartContents,
};
