//! Questions about people, and about a few things around them.
//!
//! | Module | What is asked |
//! |---|---|
//! | [`combat`] | Whom they fight and how |
//! | [`crime`] | Crimes, bounties, and what guards do |
//! | [`detection`] | Who sees and hears whom |
//! | [`dialogue`] | Who talks with whom |
//! | [`equipment`] | What they hold and wear |
//! | [`factions`] | Factions and ranks |
//! | [`furniture`] | Sitting, sleeping, and the furniture for it |
//! | [`identity`] | Race, sex and class |
//! | [`idles`] | Idles and paired animations |
//! | [`life`] | Life and death, falling and staggering |
//! | [`magic`] | Spells and effects |
//! | [`movement`] | How they move, and mounts |
//! | [`packages`] | What they have to do |
//! | [`player`] | The player alone |
//! | [`relationships`] | Friends and family |
//! | [`things`] | Locks, owners, radios, electricity and quests |
//! | [`values`] | Actor values, levels and perks |
//! | [`vats`] | V.A.T.S. and its camera |

pub mod combat;
pub mod crime;
pub mod detection;
pub mod dialogue;
pub mod equipment;
pub mod factions;
pub mod furniture;
pub mod identity;
pub mod idles;
pub mod life;
pub mod magic;
pub mod movement;
pub mod packages;
pub mod player;
pub mod relationships;
pub mod things;
pub mod values;
pub mod vats;

use f4_ai::conditions::Surroundings;
use f4_world::ActorKey;

use super::{Function, actor, both, form, number, one, reference, subject, truth, two};

/// Who the player is. Many questions are about them.
pub trait Player: Surroundings {
    /// The player.
    fn player(&self) -> ActorKey;
}

/// Everything that the functions here have to know about the world.
pub trait People:
    combat::Combat
    + crime::Crime
    + detection::Detection
    + dialogue::Dialogue
    + equipment::Equipment
    + factions::Factions
    + furniture::FurnitureUse
    + identity::Identity
    + idles::Idles
    + life::Life
    + magic::Magic
    + movement::Movement
    + packages::Packages
    + player::PlayerState
    + relationships::Relationships
    + things::Things
    + values::Values
    + vats::Vats
{
}

impl<W> People for W where
    W: combat::Combat
        + crime::Crime
        + detection::Detection
        + dialogue::Dialogue
        + equipment::Equipment
        + factions::Factions
        + furniture::FurnitureUse
        + identity::Identity
        + idles::Idles
        + life::Life
        + magic::Magic
        + movement::Movement
        + packages::Packages
        + player::PlayerState
        + relationships::Relationships
        + things::Things
        + values::Values
        + vats::Vats
{
}

/// The function with this number, if it is one of those here.
pub fn function<W: People>(id: u16) -> Option<Function<W>> {
    values::function(id)
        .or_else(|| factions::function(id))
        .or_else(|| identity::function(id))
        .or_else(|| idles::function(id))
        .or_else(|| life::function(id))
        .or_else(|| combat::function(id))
        .or_else(|| crime::function(id))
        .or_else(|| detection::function(id))
        .or_else(|| dialogue::function(id))
        .or_else(|| equipment::function(id))
        .or_else(|| furniture::function(id))
        .or_else(|| magic::function(id))
        .or_else(|| movement::function(id))
        .or_else(|| packages::function(id))
        .or_else(|| player::function(id))
        .or_else(|| relationships::function(id))
        .or_else(|| things::function(id))
        .or_else(|| vats::function(id))
}
