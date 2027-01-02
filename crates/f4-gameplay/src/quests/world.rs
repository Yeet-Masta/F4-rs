//! What quests have to know about the rest of the game.

use bitflags::bitflags;
use f4_core::random::Random;
use f4_forms::{FormId, Forms, condition::Conditions, message::Message};

use super::{State, event::Event};

/// The player, who is the same reference in every game.
pub const PLAYER: FormId = FormId(0x14);

/// The person that the player is.
pub const PLAYER_PERSON: FormId = FormId(7);

/// What everything about quests works with.
pub struct Surroundings<'a> {
    /// What the plugins say.
    pub forms: &'a Forms,
    /// Everything else.
    pub world: &'a mut dyn World,
    /// Dice.
    pub random: &'a mut Random,
}

/// What quests ask the rest of the game. References, people and places go by their numbers, as most of those that quests
/// look for are not loaded.
pub trait World {
    /// Whether all of these conditions hold.
    fn holds(&self, conditions: &Conditions, asked: &Asked<'_>) -> bool;

    /// How many days have passed in the game, with parts of a day.
    fn days_passed(&self) -> f32;

    /// The value of a global variable now.
    fn global(&self, variable: FormId) -> f32;

    /// How a reference is, also one that is not loaded. Nothing if there is none with this number.
    fn status(&self, reference: FormId) -> Option<Status>;

    /// References to choose from, in the order in which the game keeps them. Some may be there twice.
    fn search(&self, among: Search) -> Vec<FormId>;

    /// The reference of somebody who is there only once, if it is loaded.
    fn loaded_person(&self, person: FormId) -> Option<FormId>;

    /// All who are there only once and whom places know although they are not loaded, as the person and the reference, in
    /// the order of the places.
    fn unloaded_people(&self) -> Vec<(FormId, FormId)>;

    /// The references that have a certain meaning for a place, such as its boss.
    fn special_references(&self, place: FormId, meaning: FormId) -> Vec<FormId>;

    /// What a reference is linked to.
    fn links(&self, reference: FormId) -> Vec<FormId>;

    /// What is linked to a reference.
    fn linked_to(&self, reference: FormId) -> Vec<FormId>;

    /// The square of the distance between two references, or [`f32::MAX`] if there is no way from one to the other.
    fn distance_squared(&self, from: FormId, to: FormId) -> f32;

    /// The place where a reference is.
    fn place_of(&self, reference: FormId) -> Option<FormId>;

    /// All places that were not taken out of the game, in the order of the plugins.
    fn places(&self) -> Vec<FormId>;

    /// Whether a place has a label. The places around it do not count.
    fn has_keyword(&self, place: FormId, keyword: FormId) -> bool;

    /// The place around this one.
    fn place_around(&self, place: FormId) -> Option<FormId>;

    /// Whether all who should be dead there are. The answer may make the place count as cleared from now on.
    fn is_cleared(&self, place: FormId) -> bool;

    /// The reference that stands for a place.
    fn marker(&self, place: FormId) -> Option<FormId>;

    /// Makes something for an alias. Nothing if a leveled list gives nothing.
    fn create(&mut self, creation: &Creation) -> Option<FormId>;

    /// Takes back what [`create`](Self::create) made, as the quest does not begin after all.
    fn discard(&mut self, reference: FormId);

    /// Whether somebody is saying a line of this quest, or one of its scenes goes on.
    fn is_talked_about(&self, quest: FormId) -> bool;

    /// The form whose name stands for a reference. For somebody from a list, this is who was chosen.
    fn named_form(&self, reference: FormId) -> Option<FormId>;

    /// What a form says about itself: its name, or for a tag such as `Pronoun`, `Race` or `ShortName` something else.
    fn text_of(&self, form: FormId, tag: &str) -> Option<String>;

    /// The name of a reference as the player sees it now.
    fn name_now(&self, reference: FormId) -> Option<String>;

    /// A name for a form from a message, in which `<BaseName>` stands for the form's own name.
    fn name_from(&self, message: &Message, form: Option<FormId>) -> String;

    /// What a number of days is as a date or time, for a tag such as `Month` or `Hour12`. Nothing for any other tag.
    fn date(&self, tag: &str, days: f32) -> Option<String>;

    /// What the second person is to the first, such as "Father".
    fn relationship(&self, first: FormId, second: FormId) -> Option<String>;
}

/// Whom conditions are about.
#[derive(Clone, Copy, Debug, Default)]
pub struct Asked<'a> {
    /// Who or what is asked about first.
    pub subject: Option<FormId>,
    /// A place to ask about. Then the subject is not in the world: it stands in for somebody at the marker of this place.
    pub place: Option<FormId>,
    /// Somebody who is not loaded to ask about, by their person. The subject is the number of their reference.
    pub person: Option<FormId>,
    /// The other one that is asked about.
    pub target: Option<FormId>,
    /// The quest, whose aliases conditions can name.
    pub quest: Option<(FormId, &'a State)>,
    /// What happened, or what the quest began with.
    pub event: Option<&'a Event>,
}

impl Asked<'_> {
    /// Questions about the player, and nothing else.
    pub(super) const PLAYER: Self =
        Self { subject: Some(PLAYER), place: None, person: None, target: None, quest: None, event: None };
}

/// Among which references to look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Search {
    /// Everything in cells that are loaded and shown.
    Loaded,
    /// The actors that are loaded.
    LoadedActors,
    /// What is always in memory, loaded or not.
    Persistent,
    /// All actors in memory.
    Actors,
}

bitflags! {
    /// How a reference is.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Status: u8 {
        /// It is taken out of the game.
        const DELETED = 1;
        /// They are dead. For somebody who is not loaded: one of their kind died.
        const DEAD = 1 << 1;
        /// It is switched off.
        const DISABLED = 1 << 2;
        /// It is destroyed.
        const DESTROYED = 1 << 3;
        /// They are dead or gone, but so long that they come back when they are loaded.
        const COMES_BACK = 1 << 4;
        /// It is an actor.
        const ACTOR = 1 << 5;
    }
}

/// Something to be made for an alias.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Creation {
    /// What is made. From a leveled list, something for the player's level is chosen.
    pub object: FormId,
    /// Where it is put.
    pub at: FormId,
    /// Whether it is put into it.
    pub is_inside: bool,
    /// How strong it is.
    pub level: u32,
    /// Whether it is switched off at first.
    pub is_disabled: bool,
    /// Whether it vanishes once nobody needs it.
    pub is_transient: bool,
}
