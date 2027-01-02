//! Lists from which the game takes things by chance and by the level of the player.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Forms, Link, global::Global, item::Ownership, keyword::Keyword, model::SwappedModel, record::Field,
};

/// What all leveled lists have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Leveled {
    /// What can be taken, from the lowest level on. Some places can be empty, which are those without a form.
    pub entries: Vec<LeveledEntry>,
    /// Whether there is an array for `entries` already, whose length the original only sets once.
    has_places: bool,
    /// The place of the last entry that was read.
    last: Option<usize>,
    /// How likely nothing is taken, in percent. A global can say it instead.
    pub chance_of_none: u8,
    /// The global that says how likely nothing is taken.
    pub global_chance_of_none: Option<Link<Global>>,
    /// See the constants.
    pub flags: u8,
    /// The most entries that are taken if all are.
    pub most: u8,
    /// Labels for what is taken, and how likely each is, in percent.
    pub keywords: Vec<(Link<Keyword>, u32)>,
    /// The global that says how likely what is taken is special loot, in percent.
    pub special_global: Option<Link<Global>>,
}

/// Something in a leveled list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LeveledEntry {
    /// What it is, or another list.
    pub form: Option<Link<Any>>,
    /// The least level at which it is taken.
    pub level: u16,
    /// How many there are.
    pub count: u16,
    /// How likely it is missing, in percent.
    pub chance_of_none: u8,
    /// Whose it is.
    pub ownership: Option<Ownership>,
}

impl Leveled {
    /// Puts right what only shows when all plugins are read.
    pub(crate) fn link(&mut self, forms: &Forms) {
        self.keywords.retain(|&(label, _)| forms.exists(label));
        self.entries.retain(|entry| entry.form.is_some_and(|form| forms.type_of(form.id).is_some()));
    }

    /// The flag of a list from which entries of all levels up to that of the player are taken.
    ///
    /// Without it, only those of the highest one are.
    pub const FROM_ALL_LEVELS: u8 = 1;
    /// The flag of a list from which something is taken anew for each of several.
    pub const FOR_EACH: u8 = 2;
    /// The flag of a list from which all is taken.
    pub const ALL: u8 = 4;

    /// The first version of the editor's format in which entries have a chance of their own.
    const HAS_CHANCES: u16 = 69;

    /// Takes what a field says if it is about what all leveled lists have.
    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"LVLD" => field.set(&mut self.chance_of_none),
            b"LVLG" => self.global_chance_of_none = field.link(),
            b"LVLF" => field.set(&mut self.flags),
            b"LVLM" => field.set(&mut self.most),
            b"LLKC" => self.keywords = field.links_with_numbers(),
            b"LVSG" => self.special_global = field.link(),
            b"LLCT" => {
                let count: u8 = field.number().unwrap_or(0);
                if !self.has_places {
                    self.entries = vec![LeveledEntry::default(); count.into()];
                    self.has_places = true;
                }
            }
            b"LVLO" => {
                let level = field.number().unwrap_or(0);
                // Not used.
                field.number::<u16>();
                let form = field.link();
                let count = field.number().unwrap_or(0);
                let chance = field.number().unwrap_or(0);
                // Not used.
                field.number::<u8>();
                let chance_of_none = if field.version < Self::HAS_CHANCES { 0 } else { chance };
                self.add(LeveledEntry { form, level, count, chance_of_none, ownership: None });
            }
            b"COED" => match self.last {
                Some(place) => self.entries[place].ownership = Some(Ownership::read(field)),
                None => field.skip(),
            },
            _ => {}
        }
    }

    /// Puts an entry behind those of its level and of lower ones, in an empty place if there is one before it.
    fn add(&mut self, entry: LeveledEntry) {
        self.has_places = true;
        let is_place = |other: &LeveledEntry| other.level > entry.level || other.form.is_none();
        let place = self.entries.iter().position(is_place).unwrap_or(self.entries.len());
        self.last = Some(place);
        match self.entries.get_mut(place) {
            Some(empty) if empty.level <= entry.level => *empty = entry,
            _ => self.entries.insert(place, entry),
        }
    }
}

/// Items of which some are taken.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LeveledItem {
    /// The items.
    pub list: Leveled,
    /// What all items that are taken are called.
    pub title: Option<String>,
}

impl FormType for LeveledItem {
    const TAG: Tag = Tag(*b"LVLI");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"ONAM" => {
                if let Some(title) = Some(field.translated()).filter(|title| !title.is_empty()) {
                    self.title = Some(title);
                }
            }
            _ => self.list.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.list.link(forms);
    }
}

/// People or creatures of which one appears.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LeveledCharacter {
    /// The people or creatures.
    pub list: Leveled,
    /// What the editor shows.
    pub model: SwappedModel,
}

impl FormType for LeveledCharacter {
    const TAG: Tag = Tag(*b"LVLN");

    fn read(&mut self, field: &mut Field<'_>) {
        self.list.read(field);
        if !field.is_used() {
            self.model.read(field);
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.list.link(forms);
    }
}

/// Spells of which some are taken. The game has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LeveledSpell {
    /// The spells.
    pub list: Leveled,
}

impl FormType for LeveledSpell {
    const TAG: Tag = Tag(*b"LVSP");

    fn read(&mut self, field: &mut Field<'_>) {
        self.list.read(field);
    }

    fn link(&mut self, forms: &Forms) {
        self.list.link(forms);
    }
}
