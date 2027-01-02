//! How the player gets better: experience, levels, perks, books and the difficulty.
//!
//! [`Deed`] says what an action is worth, and [`Progress`] what becomes of it. [`PerkChart`] holds the perks that the
//! player can choose from, and [`consequences`] says what a new rank does.
//!
//! Experience, attributes and ranks of perks are kept with the values of actors, and not here. They come in as numbers
//! and through [`Player`]. What others have to hear of is added to a list of [`News`].

mod attribute;
mod book;
mod chain;
mod chart;
mod difficulty;
mod experience;
mod featured;
mod level;
mod rank;
mod reminder;
mod requirements;

pub use attribute::{Attribute, StartingPoints};
pub use book::{BookRead, Lesson, Reading};
pub use chain::Chain;
pub use chart::{Choice, PerkChart};
pub use difficulty::{DifficultyChange, LoadedDifficulty, chosen_difficulty, survival_flag};
pub use experience::{Bench, Crafting, Deed, Discovery, Earnings, WorkshopBuilding};
pub use featured::{FeaturedItem, GotFrom, Presentation};
pub use level::{CorrectedExperience, ExperienceChange, LevelSpan, News, Progress};
pub use rank::{Consequence, consequences, consequences_of_loading, consequences_of_losing};
pub use reminder::{Reminder, ReminderPause};
pub use requirements::{NeededValue, Requirements, Words};

use f4_forms::{Link, actor_value::ActorValue, condition::Condition, perk::Perk};

/// What the rules for perks ask about the player, as others keep it.
pub trait Player {
    /// The rank that the player has of this perk, or 0.
    fn rank(&self, perk: Link<Perk>) -> u8;

    /// An actor value without what effects and damage change about it.
    fn base_value(&self, value: Link<ActorValue>) -> f32;

    /// An actor value without damage and temporary effects.
    fn permanent_value(&self, value: Link<ActorValue>) -> f32;

    /// Whether the player is a woman.
    fn is_female(&self) -> bool;

    /// Whether this condition is true for the player.
    fn meets(&self, condition: &Condition) -> bool;

    /// What the answer to this condition is compared with: its number, or its global variable now.
    fn compared_with(&self, condition: &Condition) -> f32;
}

/// Numbers of the functions in conditions that the rules for perks look for.
mod function {
    /// Asks for the sex.
    pub const IS_SEX: u16 = 70;
    /// Asks for a [base value](super::Player::base_value).
    pub const BASE_VALUE: u16 = 277;
    /// Asks for a [permanent value](super::Player::permanent_value).
    pub const PERMANENT_VALUE: u16 = 494;
}

/// The actor value that a condition asks for.
fn asked_value(condition: &Condition) -> Option<Link<ActorValue>> {
    let parameter = &condition.parameters[0];
    if condition.has_old_actor_values { ActorValue::from_old_number(parameter.number) } else { parameter.form.link() }
}

/// `value` without what comes after the point. What does not fit, and no number at all, becomes the lowest number, as
/// processors do it.
fn truncated(value: f32) -> i32 {
    /// The lowest number that is too high, which is exact here.
    const TOO_HIGH: f32 = 2_147_483_648.0;
    if value.abs() < TOO_HIGH { value as i32 } else { i32::MIN }
}
