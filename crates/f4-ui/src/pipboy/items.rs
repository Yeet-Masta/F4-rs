//! The player's things: what each page of them lists, their cards, and what the player does with them.
//!
//! - [`source`] keeps the list in the [tree](super::data): a [`line`](self::line) for all stacks that look the same.
//! - [`card`] writes the card of a line, and compares it with what the player wears.
//! - [`components`] says what all junk together is made of.
//! - [`order`] sorts the lines.
//! - [`page`] hands the list to the movie, and does what the player wants there.
//! - [`view`] is how the movie gets lines and cards.
//!
//! Cards come from [`crate::items::card`], which other menus use as they are. The Pip-Boy writes some of it in another
//! way, and compares later: when the player wears something else, only the differences change.

pub mod body;
pub mod card;
pub mod components;
pub mod icon;
pub mod line;
pub mod order;
pub mod page;
pub mod source;
pub mod view;

use f4_forms::{FormId, Forms, Link, actor_value::ActorValue, component::Component};

use crate::items::{Judge, Object, Thing, order::SortBy, shown::Pages};

/// What the list has to know of the game.
pub trait Stock {
    /// All forms.
    fn forms(&self) -> &Forms;

    /// The player, whose values and perks decide about the numbers on cards.
    fn judge(&self) -> &dyn Judge;

    /// What the player has. Stacks of one kind are beside each other.
    fn things(&self) -> Vec<Thing<'_>>;

    /// What happened since the last frame, in its order.
    fn changes(&self) -> &[Change];

    /// Whether two stacks of one kind look the same to the player. Where they are worn does not matter.
    fn looks_same(&self, one: &Thing<'_>, other: &Thing<'_>) -> bool;

    /// Whether the player looks for a thing, or for something that it is made of.
    fn is_tagged(&self, object: FormId) -> bool;

    /// How much health the player would have without any wound.
    fn unhurt_health(&self) -> f32;

    /// Whether the player is in jail, where nobody sees what quests need.
    fn is_in_jail(&self) -> bool;

    /// Whether the game is in survival mode.
    fn is_survival(&self) -> bool;

    /// Whether the player listens to a holotape, which is not a pause in what somebody says.
    fn plays_holotape(&self) -> bool;
}

/// Something that happened to the player's things, or that changes what their cards say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// There are more or fewer of a thing, or one of them is different now: its name, its parts, or its key for
    /// favorites.
    Thing(FormId),
    /// The player has nothing at all any more.
    NothingLeft,
    /// The player wears or holds a thing now, or does not any more.
    Worn(FormId),
    /// An actor value of the player is different.
    Value(Link<ActorValue>),
    /// Perks change a number in another way than before. Abilities and quests that perks give do not count.
    Perks,
    /// The difficulty is another one.
    Difficulty,
    /// The player looks for a component now, or does not any more.
    Tagged(Link<Component>),
}

/// The tabs of the page, as the lines say on which of them they are.
pub const TABS: [Pages; 7] =
    [Pages::WEAPONS, Pages::APPAREL, Pages::AID, Pages::MISC, Pages::JUNK, Pages::MODS, Pages::AMMO];

/// What the player chose on each of the [`TABS`]. It stays so while the Pip-Boy is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choices {
    /// The place in the whole list of the line that was chosen last. The movie says -1 if there is none.
    pub lines: [i32; TABS.len()],
    /// How each tab is sorted. This stays the same when another game is loaded.
    pub sorting: [SortBy; TABS.len()],
}

impl Default for Choices {
    fn default() -> Self {
        Self { lines: [-1; _], sorting: [SortBy::Name; _] }
    }
}

impl Choices {
    /// Forgets which lines were chosen, as another game begins.
    pub(super) fn begin_game(&mut self) {
        self.lines = Self::default().lines;
    }
}

/// The kinds of things, each of which has a list of its own in the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Armor,
    Book,
    Ingredient,
    Light,
    Misc,
    Weapon,
    Ammo,
    Key,
    Ingestible,
    Holotape,
}

impl Section {
    fn of(object: Object<'_>) -> Self {
        match object {
            Object::Ammo(_) => Self::Ammo,
            Object::Armor(_) => Self::Armor,
            Object::Book(_) => Self::Book,
            Object::Holotape(_) => Self::Holotape,
            Object::Ingestible(_) => Self::Ingestible,
            Object::Ingredient(_) => Self::Ingredient,
            Object::Key(_) => Self::Key,
            Object::Light(_) => Self::Light,
            Object::Misc(_) => Self::Misc,
            Object::Weapon(_) => Self::Weapon,
        }
    }

    /// What its list is called in the tree: the number that the game has for the type of form.
    fn name(self) -> &'static str {
        match self {
            Self::Armor => "29",
            Self::Book => "30",
            Self::Ingredient => "31",
            Self::Light => "32",
            Self::Misc => "35",
            Self::Weapon => "43",
            Self::Ammo => "44",
            Self::Key => "47",
            Self::Ingestible => "48",
            Self::Holotape => "50",
        }
    }
}

/// What a line has in place of a key if it is no favorite. -1 is a favorite without a key.
const NO_FAVORITE: i32 = -2;

/// The stacks of one kind among others.
fn stacks_of<'a, 'b>(object: FormId, things: &'b [Thing<'a>]) -> &'b [Thing<'a>] {
    let is_other = |thing: &Thing<'_>| thing.object.id() != object;
    let start = things.iter().position(|thing| !is_other(thing)).unwrap_or(things.len());
    let rest = &things[start..];
    &rest[..rest.iter().position(is_other).unwrap_or(rest.len())]
}

/// The names of all values in the tree. The app for the phone knew them as well.
mod names {
    use std::sync::LazyLock;

    use f4_core::name::Name;

    macro_rules! names {
        ($($constant:ident = $name:literal;)*) => {
            $(pub static $constant: LazyLock<Name> = LazyLock::new(|| Name::new($name));)*
        };
    }
    names! {
        // Of the whole group.
        COMPONENTS_OF_ALL = "InvComponents";
        UNDERWEAR = "UnderwearType";
        PLAYS_HOLOTAPE = "HolotapePlaying";
        ORDER = "sortedIDS";
        SORT_BY = "sortMode";
        VERSION = "version";
        STIMPAK = "stimpakObjectID";
        RADAWAY = "radawayObjectID";
        HAS_STIMPAK = "stimpakObjectIDIsValid";
        HAS_RADAWAY = "radawayObjectIDIsValid";

        // Of a line.
        FORM = "formID";
        TEXT = "text";
        COUNT = "count";
        WEARING = "equipState";
        PAGES = "filterFlag";
        HANDLE = "HandleID";
        ICON = "favIconType";
        CAN_BE_FAVORITE = "canFavorite";
        IS_LEGENDARY = "isLegendary";
        IS_POWER_ARMOR = "isPowerArmorItem";
        FAVORITE_KEY = "favorite";
        IS_TAGGED = "taggedForSearch";
        STACKS = "StackID";
        CARD = "itemCardInfoList";
        COMPONENTS = "components";
        BODY_PARTS = "PaperdollSection";
        HEALTH_GAIN = "CurrentHPGain";

        // Of a row of a card, besides its text.
        VALUE = "value";
        VALUE_KIND = "ValueType";
        DIFFERENCE = "difference";
        RATING = "diffRating";
        DAMAGE_KIND = "damageType";
        DURATION = "duration";
        PRECISION = "precision";
        IS_IN_PERCENT = "showAsPercent";
        IS_EACH_SECOND = "scaleWithDuration";
        IS_SENTENCE = "showAsDescription";

        // Of a component, besides its text, count and whether it is tagged.
        COMPONENT = "componentFormID";
        OWNERS = "componentOwners";
    }
}

#[cfg(test)]
mod tests {
    use super::{Choices, SortBy};
    use crate::pipboy::Pipboy;

    #[test]
    fn another_game_has_other_lines_but_the_same_sorting() {
        let mut pipboy = Pipboy::default();
        pipboy.items.lines[2] = 5;
        pipboy.items.sorting[1] = SortBy::Weight;
        pipboy.begin_game(&mut [], &(), false);
        assert_eq!((pipboy.items.lines, pipboy.items.sorting[1]), (Choices::default().lines, SortBy::Weight));
    }
}
