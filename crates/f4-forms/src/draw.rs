//! Taking things from leveled lists by chance.

use std::fmt;

use f4_core::{random::Random, settings::settings};
use f4_formats::plugin::Tag;

use crate::{
    Any, FormId, FormType, Forms, Link,
    added::AddedEntries,
    cast::{lowest_bytes, whole},
    global::Global,
    item::Ownership,
    keyword::Keyword,
    leveled::{Leveled, LeveledCharacter, LeveledEntry, LeveledItem, LeveledSpell},
    person::Person,
};

settings! {
    /// Numbers for what is taken from leveled lists.
    pub struct DrawSettings {
        /// By how many levels people may be below the wanted one. 0 if all of them may be taken.
        character_level_range: i32 = Game("iLevCharLevelDifferenceMax", 0),
        /// By how many levels items may be below the wanted one. 0 if all of them may be taken.
        item_level_range: i32 = Game("iLevItemLevelDifferenceMax", 0),
        /// The least level of special loot.
        special_min: f32 = Game("fEpicLootMinPCLevelBase", 0.0),
        /// What each level of the player adds to the least level of special loot.
        special_min_per_player_level: f32 = Game("fEpicLootMinPCLevelMult", 0.5),
        /// What is added to the least level of special loot for the place.
        special_min_of_place: f32 = Game("fEpicLootMinZoneLevelBase", 0.0),
        /// What each wanted level adds to the least level of special loot.
        special_min_per_level: f32 = Game("fEpicLootMinZoneLevelMult", 0.5),
        /// The highest level of special loot.
        special_max: f32 = Game("fEpicLootMaxPCLevelBase", 0.0),
        /// What each level of the player adds to the highest level of special loot.
        special_max_per_player_level: f32 = Game("fEpicLootMaxPCLevelMult", 1.0),
        /// What is added to the highest level of special loot for the place.
        special_max_of_place: f32 = Game("fEpicLootMaxZoneLevelBase", 0.0),
        /// What each wanted level adds to the highest level of special loot.
        special_max_per_level: f32 = Game("fEpicLootMaxZoneLevelMult", 1.5),
        /// How rare the higher levels of special loot are. With 1, all are as likely.
        special_rarity: f32 = Game("fEpicLootWeighting", 4.0),
        /// How likely special loot gets the keyword for it, in percent.
        special_keyword_chance: i32 = Game("iEpicLootEpicKeywordChance", 20),
        /// How likely a part is that needs a keyword that no list says anything about, in percent.
        keyword_chance: i32 = Game("iDefaultLLKeywordChance", 50),
    }
}

/// Which entries of a leveled list can be taken, by their levels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Levels {
    /// What the list itself says: [`Leveled::FROM_ALL_LEVELS`].
    #[default]
    OfList,
    /// All up to the wanted level.
    AllBelow,
    /// Only those of the highest level up to the wanted one.
    Highest,
    /// Those of the next level above the wanted one, or of the highest one if there is none above.
    NextAbove,
}

settings! {
    /// What the level of a place is multiplied by for people who were placed as easier or harder ones.
    pub struct ChallengeSettings {
        /// For easy ones.
        easy: f32 = Game("fLeveledActorMultEasy", 0.25),
        /// For medium ones.
        medium: f32 = Game("fLeveledActorMultMedium", 0.5),
        /// For hard ones.
        hard: f32 = Game("fLeveledActorMultHard", 0.75),
        /// For very hard ones.
        very_hard: f32 = Game("fLeveledActorMultVeryHard", 1.0),
    }
}

/// How strong people from leveled lists are where they were placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Challenge {
    /// The level that is wanted.
    pub level: u16,
    /// Which entries can be taken.
    pub levels: Levels,
}

impl Challenge {
    /// Takes the level of the place, and
    /// [how hard somebody was placed](crate::placed::PlacedPerson::level_choice): 0 easy, 1 medium, 2 hard, 3 very
    /// hard. For legendary people, that does not count.
    pub fn new(place_level: u16, difficulty: Option<u32>, settings: &ChallengeSettings) -> Self {
        let (factor, levels) = match difficulty {
            Some(0) => (settings.easy, Levels::AllBelow),
            Some(1) => (settings.medium, Levels::Highest),
            Some(2) => (settings.hard, Levels::Highest),
            Some(3) => (settings.very_hard, Levels::NextAbove),
            None | Some(4) => (1.0, Levels::OfList),
            Some(_) => (1.0, Levels::Highest),
        };
        // The original only keeps the lowest bytes.
        let level = lowest_bytes((f32::from(place_level) * factor).floor()) as u16;
        Self { level: level.max(1), levels }
    }
}

/// What is known about the parts that something from a leveled list will have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Conditions {
    /// The level that the parts are for. 0 if nothing was said.
    pub level: u32,
    /// Whether it is special loot.
    pub is_special: bool,
    /// How likely parts are that need a keyword, in percent. What was said first counts.
    pub keywords: Vec<(Link<Keyword>, u32)>,
}

/// Something that was taken from a leveled list.
#[derive(Clone, Debug, PartialEq)]
pub struct Taken<'a> {
    /// What it is.
    pub form: FormId,
    /// What it is called, if not as usual.
    pub title: Option<&'a str>,
    /// How many there are.
    pub count: i32,
    /// Whose it is and how whole.
    pub ownership: Ownership,
    /// What its parts depend on.
    pub conditions: Conditions,
}

/// What the results of leveled lists depend on, besides the dice.
#[derive(Clone, Copy)]
pub struct Draw<'a> {
    /// All forms.
    pub forms: &'a Forms,
    /// What scripts added to the lists.
    pub added: &'a AddedEntries,
    /// Gives the value that a global has now.
    pub globals: &'a dyn Fn(Link<Global>) -> Option<f32>,
    /// The settings.
    pub settings: DrawSettings,
    /// The keyword for parts that only special loot has (the default object `EpicLootEpicKeyword`).
    pub special_keyword: Option<Link<Keyword>>,
    /// The level of the player.
    pub player_level: u16,
    /// Whether entries above the level of the player are left out, except in special loot.
    pub is_limited_to_player: bool,
    /// Which entries can be taken.
    pub levels: Levels,
}

// A function cannot be shown, so this cannot be derived.
impl fmt::Debug for Draw<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            forms: _,
            added: _,
            globals: _,
            settings,
            special_keyword,
            player_level,
            is_limited_to_player,
            levels,
        } = self;
        f.debug_struct("Draw")
            .field("settings", settings)
            .field("special_keyword", special_keyword)
            .field("player_level", player_level)
            .field("is_limited_to_player", is_limited_to_player)
            .field("levels", levels)
            .finish_non_exhaustive()
    }
}

impl DrawSettings {
    /// The level of special loot, where the wanted one is `level`.
    fn special_level(&self, player_level: u16, level: i32, random: &mut Random) -> i32 {
        let (player, level) = (f32::from(player_level), level as f32);
        // The order of the sums is that of the original, as others round differently.
        let min = self.special_min_per_player_level * player
            + self.special_min
            + self.special_min_of_place
            + self.special_min_per_level * level;
        let max = self.special_max_per_player_level * player
            + self.special_max
            + self.special_max_of_place
            + self.special_max_per_level * level;
        let level = random.unit().powf(self.special_rarity) * (max - min) + min;
        // Odd settings can make it infinite. In the original, that is the lowest level, so that there is nothing.
        whole(level)
    }
}

impl Conditions {
    /// How likely a part is that needs this keyword, in percent.
    pub fn chance_of(&self, keyword: Link<Keyword>, forms: &Forms, settings: &DrawSettings) -> u32 {
        /// The flag of the record of a keyword without which parts are never taken unless a list names it.
        const IS_RESTRICTED: u32 = 1 << 15;

        if let Some((_, chance)) = self.keywords.iter().find(|(other, _)| *other == keyword) {
            return *chance;
        }
        let is_free = forms.get(keyword).is_some_and(|keyword| keyword.flags & IS_RESTRICTED == 0);
        if is_free { settings.keyword_chance.cast_unsigned() } else { 0 }
    }

    fn add(&mut self, keyword: Link<Keyword>, chance: u32) {
        if self.keywords.iter().all(|(other, _)| *other != keyword) {
            self.keywords.push((keyword, chance));
        }
    }
}

/// Belongs to nobody and is whole.
const NOBODYS: Ownership = Ownership { owner: None, condition: 0, health: 1.0 };

impl Taken<'_> {
    /// Whether another one that is taken is of the same kind, so that only the number changes.
    ///
    /// Without an `ownership`, an item that belongs to nobody is the same, whatever it says about others. Without a
    /// title, one with any is.
    fn is_same(
        &self,
        form: FormId,
        title: Option<&str>,
        ownership: Option<Ownership>,
        conditions: &Conditions,
    ) -> bool {
        self.form == form
            && match ownership {
                Some(ownership) => self.ownership == ownership,
                None => self.ownership.owner.is_none() && self.ownership.health == NOBODYS.health,
            }
            && (title.is_none() || self.title == title)
            && self.conditions == *conditions
    }
}

/// A leveled list of any type.
#[derive(Clone, Copy, Debug)]
struct List<'a> {
    id: FormId,
    leveled: &'a Leveled,
    /// What is taken is called like this. Lists of items always have one, which is empty if it means nothing. That
    /// counts when things are compared.
    title: Option<&'a str>,
    /// By how many levels entries may be below the wanted one, or 0.
    level_range: i32,
}

/// An entry that the dice chose.
#[derive(Debug)]
struct Pick {
    form: FormId,
    count: u16,
    ownership: Option<Ownership>,
    conditions: Conditions,
}

impl<'a> Draw<'a> {
    /// Takes something from a leveled list `count` times, for somebody or something of a level.
    ///
    /// Nothing is taken if there is no such list. A list that leads back to itself gives nothing there, where the
    /// original would never end.
    pub fn take(&self, list: FormId, level: u16, count: u16, random: &mut Random) -> Vec<Taken<'a>> {
        let mut taken = Vec::new();
        if let Some(list) = self.list(list) {
            let mut drawing = Drawing { draw: self, random, open: Vec::new() };
            drawing.take(list, Wanted { level, count, title: None }, Conditions::default(), &mut taken);
        }
        for taken in &mut taken {
            taken.title = taken.title.filter(|title| !title.is_empty());
        }
        taken
    }

    fn list(&self, id: FormId) -> Option<List<'a>> {
        let forms = self.forms;
        match forms.type_of(id)? {
            LeveledItem::TAG => {
                let LeveledItem { list, title } = &forms.leveled_items.get(id)?.data;
                let level_range = self.settings.item_level_range;
                Some(List { id, leveled: list, title: Some(title.as_deref().unwrap_or_default()), level_range })
            }
            LeveledCharacter::TAG => {
                let leveled = &forms.leveled_characters.get(id)?.data.list;
                Some(List { id, leveled, title: None, level_range: self.settings.character_level_range })
            }
            LeveledSpell::TAG => {
                let leveled = &forms.leveled_spells.get(id)?.data.list;
                Some(List { id, leveled, title: None, level_range: 0 })
            }
            _ => None,
        }
    }

    fn entries(&self, list: List<'a>) -> impl Iterator<Item = (FormId, &'a LeveledEntry)> + use<'a> {
        entries(self.forms, self.added, list.id, list.leveled)
    }

    /// How likely nothing is taken, in percent.
    fn chance_of_none(&self, list: &Leveled) -> u32 {
        let of_global = list.global_chance_of_none.and_then(self.globals);
        // The original only keeps the lowest byte.
        of_global.map_or(list.chance_of_none, |chance| lowest_bytes(chance) as u8).into()
    }

    /// Whose an entry is, without links to what does not exist.
    fn ownership(&self, entry: &LeveledEntry) -> Option<Ownership> {
        let mut ownership = entry.ownership?;
        match ownership.owner.and_then(|owner| self.forms.type_of(owner.id)) {
            None => (ownership.owner, ownership.condition) = (None, 0),
            Some(Person::TAG) if ownership.global().is_none_or(|global| self.forms.get(global).is_none()) => {
                ownership.condition = 0;
            }
            Some(_) => {}
        }
        Some(ownership)
    }

    /// The list with the ammunition that comes with a weapon.
    fn ammo_with(&self, form: FormId) -> Option<List<'a>> {
        let list: Link<Any> = self.forms.weapons.get(form)?.data.ammo_for_others?;
        self.list(list.id).filter(|list| self.forms.type_of(list.id) == Some(LeveledItem::TAG))
    }
}

/// What is wanted of a list.
#[derive(Clone, Copy, Debug)]
struct Wanted<'a> {
    level: u16,
    count: u16,
    /// What the lists above call it.
    title: Option<&'a str>,
}

/// The state while something is taken from a list and from those in it.
#[derive(Debug)]
struct Drawing<'d, 'a> {
    draw: &'d Draw<'a>,
    random: &'d mut Random,
    /// The lists that it is in the middle of.
    open: Vec<FormId>,
}

impl<'a> Drawing<'_, 'a> {
    /// Takes something from a list and adds it to `taken`.
    fn take(&mut self, list: List<'a>, wanted: Wanted<'a>, conditions: Conditions, taken: &mut Vec<Taken<'a>>) {
        if wanted.count == 0 || self.open.contains(&list.id) {
            return;
        }
        self.open.push(list.id);
        let title = wanted.title.filter(|title| !title.is_empty()).or(list.title);
        let wanted = Wanted { level: wanted.level.max(1), title, ..wanted };
        let mut new = Vec::new();
        // How often all of `new` is taken.
        let mut times = wanted.count;
        if list.leveled.flags & Leveled::FOR_EACH != 0 {
            times = 1;
            for _ in 0..wanted.count {
                self.take_one(list, wanted, conditions.clone(), &mut new);
            }
        } else if list.leveled.flags & Leveled::ALL != 0 {
            self.take_all(list, wanted, conditions, &mut new);
        } else {
            self.take_one(list, wanted, conditions, &mut new);
        }
        for Taken { form, title, count, ownership, conditions } in new {
            add(taken, form, title, count.wrapping_mul(times.into()), Some(ownership), conditions);
        }
        self.open.pop();
    }

    /// Takes one of the entries.
    fn take_one(&mut self, list: List<'a>, wanted: Wanted<'a>, conditions: Conditions, taken: &mut Vec<Taken<'a>>) {
        if let Some(pick) = self.pick(list, wanted.level, conditions) {
            self.follow(pick, wanted, taken);
        }
    }

    /// Takes all entries up to the wanted level, as far as the dice and the limit of the list allow.
    fn take_all(
        &mut self,
        list: List<'a>,
        mut wanted: Wanted<'a>,
        mut conditions: Conditions,
        taken: &mut Vec<Taken<'a>>,
    ) {
        let leveled = list.leveled;
        if self.random.below(100) < self.draw.chance_of_none(leveled) {
            return;
        }
        self.add_keywords(leveled, &mut conditions);
        // Unlike for a single entry, no die is thrown if nothing can be special.
        if leveled.special_global.and_then(self.draw.globals).is_some()
            && let Some(level) = self.special_level(leveled, wanted.level.into(), &mut conditions)
        {
            // The original only keeps the lowest bytes.
            wanted.level = level as u16;
        }
        for (form, entry) in self.draw.entries(list) {
            if wanted.level < entry.level || self.is_missing(entry) {
                continue;
            }
            let (count, ownership) = (entry.count, self.draw.ownership(entry));
            let old = taken.len();
            if self.draw.list(form).is_none() {
                conditions.level = wanted.level.into();
            }
            self.follow(Pick { form, count, ownership, conditions: conditions.clone() }, wanted, taken);
            let most = usize::from(leveled.most);
            if most != 0 && taken.len() > old && taken.len() >= most {
                taken.truncate(most);
                break;
            }
        }
    }

    /// Adds what an entry has, which may be another list.
    fn follow(&mut self, pick: Pick, wanted: Wanted<'a>, taken: &mut Vec<Taken<'a>>) {
        let Pick { form, count, ownership, conditions } = pick;
        if count == 0 {
            return;
        }
        if let Some(list) = self.draw.list(form) {
            self.take(list, Wanted { count, ..wanted }, conditions, taken);
        } else if self.draw.forms.type_of(form).is_some_and(is_object) {
            let ammo = self.draw.ammo_with(form).map(|ammo| (ammo, conditions.clone()));
            if add(taken, form, wanted.title, count.into(), ownership, conditions)
                && let Some((ammo, conditions)) = ammo
            {
                self.take(ammo, Wanted { count, title: None, ..wanted }, conditions, taken);
            }
        }
    }

    /// Lets the dice choose an entry.
    fn pick(&mut self, list: List<'a>, level: u16, mut conditions: Conditions) -> Option<Pick> {
        let leveled = list.leveled;
        let chance_of_none = self.draw.chance_of_none(leveled);
        if chance_of_none > 0 && self.random.below(100) < chance_of_none {
            return None;
        }
        let special_level = self.special_level(leveled, level.into(), &mut conditions);
        let highest = match special_level {
            Some(special) => special,
            None if self.draw.is_limited_to_player => level.min(self.draw.player_level).into(),
            None => level.into(),
        };
        let all_below = match self.draw.levels {
            Levels::OfList => leveled.flags & Leveled::FROM_ALL_LEVELS != 0,
            Levels::AllBelow => true,
            Levels::Highest | Levels::NextAbove => false,
        };
        let lowest = match (all_below, list.level_range) {
            (false, _) => highest,
            (true, 0) => -1,
            (true, range) => i32::from(level).wrapping_sub(range),
        };
        let levels = self.draw.entries(list).map(|(_, entry)| entry.level.into());
        let choices = Choices::find(levels, lowest, highest, self.draw.levels == Levels::NextAbove)?;
        // For a single choice, a die is thrown too.
        let place = choices.first + self.random.index_between(0, choices.count) as usize;
        let (form, entry) = self.draw.entries(list).nth(place)?;
        if self.is_missing(entry) {
            return None;
        }
        self.add_keywords(leveled, &mut conditions);
        conditions.level = choices.highest.cast_unsigned();
        Some(Pick { form, count: entry.count, ownership: self.draw.ownership(entry), conditions })
    }

    /// The level for special loot, if the dice say that it is special. Notes that in `conditions`.
    fn special_level(&mut self, list: &Leveled, level: i32, conditions: &mut Conditions) -> Option<i32> {
        let draw = self.draw;
        let roll = self.random.below(100);
        let chance = list.special_global.and_then(draw.globals)?;
        // A negative chance is a very large one in the original.
        if roll >= lowest_bytes(chance) {
            return None;
        }
        let special = draw.settings.special_level(draw.player_level, level, self.random);
        if let Some(keyword) = draw.special_keyword
            && self.random.below(100).cast_signed() < draw.settings.special_keyword_chance
        {
            conditions.add(keyword, 100);
        }
        conditions.is_special = true;
        Some(special)
    }

    /// Whether the dice leave an entry out. In the original, it is one percent more likely than the entry says.
    fn is_missing(&mut self, entry: &LeveledEntry) -> bool {
        entry.chance_of_none != 0 && self.random.below(100) <= entry.chance_of_none.into()
    }

    fn add_keywords(&self, list: &Leveled, conditions: &mut Conditions) {
        for &(keyword, chance) in &list.keywords {
            if self.draw.forms.get(keyword).is_some() {
                conditions.add(keyword, chance);
            }
        }
    }
}

/// The entries that the dice choose from, which are next to each other.
#[derive(Debug, PartialEq, Eq)]
struct Choices {
    /// The place of the first one.
    first: usize,
    /// How many there are.
    count: u32,
    /// The highest level that they may have.
    highest: i32,
}

impl Choices {
    /// Finds them by the levels of all entries, which are in order.
    ///
    /// They are those from `lowest` to `highest`, or those of the highest level below if there are none. If there are
    /// entries above `highest` and `or_above` is set, it is those of the next level instead. Entries of level 0 are
    /// never chosen: those in front of the others are left out.
    fn find(levels: impl Iterator<Item = i32>, mut lowest: i32, mut highest: i32, mut or_above: bool) -> Option<Self> {
        let mut first = None;
        let mut count = 1;
        let mut last = 0;
        let mut is_in_range = false;
        for (place, level) in levels.enumerate() {
            if level > highest {
                if !or_above {
                    break;
                }
                or_above = false;
                [lowest, highest] = [level; 2];
                last = 0;
            }
            if level > last && (last == 0 || !is_in_range) {
                is_in_range |= level >= lowest;
                first = Some(place);
                count = 1;
                last = level;
            } else {
                count += 1;
            }
        }
        first.map(|first| Self { first, count, highest })
    }
}

/// Adds something to what was taken before, and says whether it is the first of its kind.
fn add<'a>(
    taken: &mut Vec<Taken<'a>>,
    form: FormId,
    title: Option<&'a str>,
    count: i32,
    ownership: Option<Ownership>,
    conditions: Conditions,
) -> bool {
    if let Some(old) = taken.iter_mut().find(|old| old.is_same(form, title, ownership, &conditions)) {
        old.count = old.count.wrapping_add(count);
        return false;
    }
    taken.push(Taken { form, title, count, ownership: ownership.unwrap_or(NOBODYS), conditions });
    true
}

/// The entries of a list whose forms exist, also those that scripts added, in the order of their levels.
///
/// For the same level, those that scripts added come last. The original throws the ones without a form away before the
/// game starts.
pub(crate) fn entries<'a>(
    forms: &'a Forms,
    added: &'a AddedEntries,
    list: FormId,
    leveled: &'a Leveled,
) -> impl Iterator<Item = (FormId, &'a LeveledEntry)> + use<'a> {
    let (mut own, mut added) = (leveled.entries.iter().peekable(), added.of(list).iter().peekable());
    let in_order = std::iter::from_fn(move || match own.peek() {
        Some(next) => added.next_if(|added| added.level < next.level).or_else(|| own.next()),
        None => added.next(),
    });
    in_order.filter_map(|entry| {
        let id = entry.form?.id;
        forms.type_of(id).is_some().then_some((id, entry))
    })
}

/// Whether forms of a type can stand in the world or be carried. Leveled lists give nothing else.
fn is_object(tag: Tag) -> bool {
    matches!(
        &tag.0,
        b"ACTI"
            | b"ADDN"
            | b"ALCH"
            | b"AMMO"
            | b"ARMO"
            | b"ARTO"
            | b"ASPC"
            | b"BNDS"
            | b"BOOK"
            | b"CMPO"
            | b"CONT"
            | b"DOOR"
            | b"ENCH"
            | b"EXPL"
            | b"FLOR"
            | b"FURN"
            | b"GRAS"
            | b"HAZD"
            | b"IDLM"
            | b"INGR"
            | b"KEYM"
            | b"LIGH"
            | b"LVLI"
            | b"LVLN"
            | b"LVSP"
            | b"MISC"
            | b"MSTT"
            | b"NOTE"
            | b"NPC_"
            | b"PROJ"
            | b"SCOL"
            | b"SOUN"
            | b"SPEL"
            | b"STAT"
            | b"TACT"
            | b"TERM"
            | b"TREE"
            | b"TXST"
            | b"WEAP"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        equipment::Weapon,
        item::MiscItem,
        made_up::{forms, numbers, record},
    };

    const LIST: u32 = 0x800;
    const OTHER: u32 = 0x801;
    const SCREW: u32 = 0x900;
    const GEAR: u32 = 0x901;
    const PISTOL: u32 = 0x902;
    const GLOBAL: u32 = 0x903;
    const KEYWORD: u32 = 0x904;
    const MISSING: u32 = 0x999;

    /// A list with a flag and the most that it gives, whose entries have a level, a form and a number.
    fn list(id: u32, flags: u8, most: u8, entries: &[(u32, u32, u32)]) -> Vec<u8> {
        let mut fields = vec![(b"LVLF", vec![flags]), (b"LVLM", vec![most])];
        fields.extend(entries.iter().map(|&(level, form, count)| (b"LVLO", numbers(&[level, form, count]))));
        record(LeveledItem::TAG, id, &fields)
    }

    fn with_items(lists: &[Vec<u8>]) -> Forms {
        let items = [
            record(MiscItem::TAG, SCREW, &[]),
            record(MiscItem::TAG, GEAR, &[]),
            record(Weapon::TAG, PISTOL, &[(b"LNAM", numbers(&[OTHER]))]),
            record(Global::TAG, GLOBAL, &[]),
            record(Keyword::TAG, KEYWORD, &[]),
        ];
        forms(&[items.concat(), lists.concat()])
    }

    static NOTHING_ADDED: AddedEntries = AddedEntries::new();

    fn draw<'a>(forms: &'a Forms, levels: Levels) -> Draw<'a> {
        Draw {
            forms,
            added: &NOTHING_ADDED,
            globals: &|_| Some(100.0),
            settings: DrawSettings::default(),
            special_keyword: None,
            player_level: 50,
            is_limited_to_player: true,
            levels,
        }
    }

    /// What one of 50 seeds or more gives, as forms and their numbers.
    fn results(forms: &Forms, levels: Levels, level: u16, count: u16) -> Vec<Vec<(u32, i32)>> {
        let mut all: Vec<_> = (1..=50)
            .map(|seed| {
                let taken = draw(forms, levels).take(FormId(LIST), level, count, &mut Random::new(seed));
                taken.iter().map(|taken| (taken.form.0, taken.count)).collect::<Vec<_>>()
            })
            .collect();
        all.sort();
        all.dedup();
        all
    }

    #[test]
    fn levels_decide_what_can_be_taken() {
        let entries = [(1, SCREW, 1), (5, GEAR, 1), (5, GEAR, 2), (10, PISTOL, 1)];
        let forms = with_items(&[list(LIST, 0, 0, &entries)]);
        let [low, middle, high] = [vec![(SCREW, 1)], vec![(GEAR, 1)], vec![(PISTOL, 1)]];
        let middle = [middle, vec![(GEAR, 2)]];
        assert_eq!(results(&forms, Levels::OfList, 4, 1), std::slice::from_ref(&low));
        assert_eq!(results(&forms, Levels::OfList, 9, 1), middle);
        assert_eq!(results(&forms, Levels::AllBelow, 9, 1), [&[low][..], &middle].concat());
        assert_eq!(results(&forms, Levels::NextAbove, 2, 1), middle);
        assert_eq!(results(&forms, Levels::NextAbove, 9, 1), std::slice::from_ref(&high));
        // There is none above.
        assert_eq!(results(&forms, Levels::NextAbove, 11, 1), [high]);
    }

    #[test]
    fn the_level_of_the_player_is_a_limit() {
        let forms = with_items(&[list(LIST, 0, 0, &[(50, SCREW, 1), (51, GEAR, 1)])]);
        assert_eq!(results(&forms, Levels::OfList, 99, 1), [[(SCREW, 1)]]);
        let unlimited = Draw { is_limited_to_player: false, ..draw(&forms, Levels::OfList) };
        let taken = unlimited.take(FormId(LIST), 99, 1, &mut Random::new(1));
        assert_eq!((taken[0].form, taken[0].conditions.level), (FormId(GEAR), 99));
    }

    #[test]
    fn counts_multiply() {
        let inner = list(OTHER, 0, 0, &[(1, SCREW, 2)]);
        for flags in [0, Leveled::FOR_EACH, Leveled::ALL] {
            let forms = with_items(&[inner.clone(), list(LIST, flags, 0, &[(1, OTHER, 3)])]);
            assert_eq!(results(&forms, Levels::OfList, 1, 4), [[(SCREW, 24)]]);
            assert_eq!(results(&forms, Levels::OfList, 1, 0), [[]]);
        }
    }

    #[test]
    fn a_limit_ends_a_list_that_gives_all() {
        let entries = [(1, SCREW, 1), (1, SCREW, 5), (1, MISSING, 1), (2, KEYWORD, 1), (3, GEAR, 1), (4, PISTOL, 1)];
        for (most, count) in [(0, 3), (1, 1), (2, 2), (3, 3), (4, 3)] {
            let forms = with_items(&[list(LIST, Leveled::ALL, most, &entries)]);
            // The same form twice is one thing. Without a limit, all of it is there.
            let expected = [(SCREW, if most == 1 { 1 } else { 6 }), (GEAR, 1), (PISTOL, 1)];
            assert_eq!(results(&forms, Levels::OfList, 9, 1), [&expected[..count]]);
        }
    }

    #[test]
    fn weapons_come_with_ammunition() {
        let ammo = list(OTHER, 0, 0, &[(1, SCREW, 7)]);
        let forms = with_items(&[ammo, list(LIST, 0, 0, &[(1, PISTOL, 2)])]);
        assert_eq!(results(&forms, Levels::OfList, 1, 1), [[(PISTOL, 2), (SCREW, 14)]]);
    }

    #[test]
    fn scripts_can_add_entries() {
        let forms = with_items(&[list(LIST, Leveled::ALL, 0, &[(1, SCREW, 1), (5, SCREW, 2)])]);
        let mut added = AddedEntries::new();
        for (level, form) in [(9, PISTOL), (1, GEAR)] {
            added.add(&forms, FormId(LIST), FormId(form), level, 3).unwrap();
        }
        let forms_at = |added: &AddedEntries, level| {
            let draw = Draw { added, ..draw(&forms, Levels::OfList) };
            let taken = draw.take(FormId(LIST), level, 1, &mut Random::new(1));
            taken.iter().map(|taken| (taken.form.0, taken.count)).collect::<Vec<_>>()
        };
        assert_eq!(forms_at(&added, 1), [(SCREW, 1), (GEAR, 3)]);
        assert_eq!(forms_at(&added, 9), [(SCREW, 3), (GEAR, 3), (PISTOL, 3)]);
        added.clear(FormId(LIST));
        assert_eq!(forms_at(&added, 9), [(SCREW, 3)]);
    }

    #[test]
    fn lists_in_a_circle_end() {
        let lists = [(LIST, OTHER), (OTHER, LIST)];
        let lists = lists.map(|(id, other)| list(id, Leveled::ALL, 0, &[(1, SCREW, 1), (1, other, 1)]));
        assert_eq!(results(&with_items(&lists), Levels::OfList, 1, 1), [[(SCREW, 2)]]);
    }

    #[test]
    fn a_full_list_with_a_limit_ends() {
        let entries = vec![(1, SCREW, 1); 255];
        let forms = with_items(&[list(LIST, Leveled::ALL, 1, &entries)]);
        assert_eq!(results(&forms, Levels::OfList, 1, 1), [[(SCREW, 1)]]);
    }

    #[test]
    fn special_loot_has_another_level() {
        let fields = [
            (b"LVSG", numbers(&[GLOBAL])),
            (b"LLKC", numbers(&[KEYWORD, 30])),
            (b"LVLO", numbers(&[1, SCREW, 1])),
            (b"ONAM", b"Loot\0".to_vec()),
        ];
        let forms = with_items(&[record(LeveledItem::TAG, LIST, &fields)]);
        let level_at = |rarity| {
            let settings = DrawSettings { special_rarity: rarity, special_keyword_chance: 0, ..Default::default() };
            let draw = Draw { settings, ..draw(&forms, Levels::OfList) };
            let [taken] = &draw.take(FormId(LIST), 20, 1, &mut Random::new(1))[..] else { panic!("one thing") };
            assert!(taken.conditions.is_special);
            assert_eq!(
                (taken.title, &*taken.conditions.keywords),
                (Some("Loot"), &[(Link::new(FormId(KEYWORD)), 30)][..])
            );
            taken.conditions.level
        };
        // The player has level 50: from 50 / 2 + 20 / 2 to 50 + 20 * 1.5.
        assert_eq!((level_at(1e9), level_at(0.0)), (35, 80));
    }

    #[test]
    fn keywords_have_a_chance_without_a_list() {
        let (forms, settings) = (with_items(&[]), DrawSettings::default());
        let [keyword, missing] = [KEYWORD, MISSING].map(|id| Link::new(FormId(id)));
        let mut conditions = Conditions::default();
        assert_eq!(conditions.chance_of(keyword, &forms, &settings), 50);
        assert_eq!(conditions.chance_of(missing, &forms, &settings), 0);
        conditions.add(keyword, 7);
        conditions.add(keyword, 8);
        assert_eq!(conditions.chance_of(keyword, &forms, &settings), 7);
    }

    #[test]
    fn harder_people_have_higher_levels() {
        let challenge = |level, difficulty| {
            let Challenge { level, levels } = Challenge::new(level, difficulty, &ChallengeSettings::default());
            (level, levels)
        };
        assert_eq!(challenge(30, None), (30, Levels::OfList));
        assert_eq!(challenge(30, Some(0)), (7, Levels::AllBelow));
        assert_eq!(challenge(30, Some(1)), (15, Levels::Highest));
        assert_eq!(challenge(30, Some(2)), (22, Levels::Highest));
        assert_eq!(challenge(30, Some(3)), (30, Levels::NextAbove));
        assert_eq!(challenge(1, Some(0)), (1, Levels::AllBelow));
    }

    #[test]
    fn choices_are_next_to_each_other() {
        let find = |levels: &[i32], lowest, highest| {
            Choices::find(levels.iter().copied(), lowest, highest, false).map(|found| (found.first, found.count))
        };
        assert_eq!(find(&[1, 2, 2, 3], 2, 2), Some((1, 2)));
        assert_eq!(find(&[1, 2, 2, 3], -1, 3), Some((0, 4)));
        // Nothing is in the range, so the next ones below count.
        assert_eq!(find(&[1, 2, 2, 9], 5, 8), Some((1, 2)));
        assert_eq!(find(&[0, 0, 4], -1, 9), Some((2, 1)));
        assert_eq!(find(&[0, 0], -1, 9), None);
        assert_eq!(find(&[5], 1, 1), None);
    }
}
