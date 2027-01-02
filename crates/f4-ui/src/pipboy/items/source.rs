//! Fills the group of things, and keeps it as the player's things are.

use std::collections::HashMap;

use f4_core::name::Name;
use f4_forms::{
    FormId, Forms, Link, actor_value::ActorValue, component::Component, keyword::Keyword, list::FormList,
    magic::Ingestible,
};

use super::{
    Change, Section, Stock,
    body::{self, Underwear},
    card::{self, Rules},
    components,
    icon::{self, Icons},
    line::Line,
    names, order, stacks_of,
};
use crate::{
    items::{
        KnownForms, Object, Thing,
        card::worn_like,
        list::is_listed,
        shown::{Pages, Wearing},
    },
    pipboy::data::{Entry, Group, New, Source, Tree, Value},
};

/// The player's things in the tree.
#[derive(Clone, Debug)]
pub struct Items {
    rules: Rules,
    known: KnownForms,
    special: Special,
    icons: Icons,
    /// The lines of each kind of thing.
    lines: HashMap<FormId, Vec<Entry>>,
}

/// Forms that only the Pip-Boy treats in a way of their own.
#[derive(Clone, Debug, Default)]
struct Special {
    power_armor_frame: Option<Link<Keyword>>,
    vault_suit: Option<Link<Keyword>>,
    stimpak: Option<Link<Ingestible>>,
    radaway: Option<Link<Ingestible>>,
    /// Actor values that decide about food and drugs in survival mode.
    survival_values: Vec<FormId>,
}

impl Special {
    fn find(forms: &Forms) -> Self {
        let survival_values = icon::known::<FormList>("HC_ActorValueCausesAlchemyItemRepopulateList", forms);
        let survival_values = survival_values.and_then(|list| forms.get(list));
        let survival_values = survival_values.map_or(&[][..], |list| &list.data.forms);
        Self {
            power_armor_frame: icon::known("PowerArmorFrameKeyword_DO", forms),
            vault_suit: icon::known("VaultSuit_DO", forms),
            stimpak: icon::known("StimpackObject_DO", forms),
            radaway: icon::known("RadAwayObject_DO", forms),
            survival_values: survival_values.iter().flatten().map(|value| value.id).collect(),
        }
    }
}

/// Sections whose cards have to be written again at the end of a frame.
#[derive(Clone, Copy, Debug, Default)]
struct Outdated {
    weapons: bool,
    armor: bool,
    aid: bool,
    ammo: bool,
}

/// What one works with for a moment.
struct Desk<'a> {
    tree: &'a mut Tree,
    stock: &'a dyn Stock,
    things: &'a [Thing<'a>],
}

impl Items {
    /// A list that is empty until it is filled.
    pub fn new(rules: Rules, forms: &Forms) -> Self {
        Self {
            rules,
            known: KnownForms::find(forms),
            special: Special::find(forms),
            icons: Icons::find(forms),
            lines: HashMap::new(),
        }
    }

    fn is_shown(&self, thing: &Thing<'_>, stock: &dyn Stock) -> bool {
        !thing.is_temporary && thing.count > 0 && is_listed(thing, stock.is_in_jail(), &self.known, stock.forms())
    }

    /// The line of a stack, if there is one of things that look the same.
    fn line_of(&self, thing: &Thing<'_>, desk: &Desk<'_>) -> Option<Entry> {
        let looks_same = |line: &&Entry| {
            let first = Line::new(desk.tree, **line).first(desk.things);
            first.is_some_and(|first| desk.stock.looks_same(first, thing))
        };
        self.lines.get(&thing.object.id())?.iter().find(looks_same).copied()
    }

    /// Adds lines for all stacks of a kind, which has none yet.
    fn add(&mut self, object: FormId, desk: &mut Desk<'_>) {
        let things = desk.things;
        for thing in stacks_of(object, things) {
            if !self.is_shown(thing, desk.stock) {
                continue;
            }
            match self.line_of(thing, desk) {
                Some(line) => join(line, thing, desk.tree),
                None => self.create(thing, desk),
            }
        }
    }

    fn create(&mut self, thing: &Thing<'_>, desk: &mut Desk<'_>) {
        let (stock, forms) = (desk.stock, desk.stock.forms());
        let tree = &mut *desk.tree;
        let group = tree.group(Group::Inventory);
        let section = Name::new(Section::of(thing.object).name());
        let list = tree.member(group, section).unwrap_or_else(|| tree.insert(group, section, New::List));
        let line = tree.push(list, New::Object);
        components::add(tree, thing.object.components(), thing.count, &thing.name, stock.judge(), forms);
        self.describe(line, thing, stock, tree);
        card::write(tree, line, thing, stock, &self.rules, &self.known);
        order::insert(tree, line, desk.things, forms);
        if let Some([number, is_there]) = self.quick_use(thing.object.id()) {
            set(tree, group, number, line.number());
            set(tree, group, is_there, true);
        }
        self.lines.entry(thing.object.id()).or_default().push(line);
    }

    /// Writes all but the card.
    fn describe(&self, line: Entry, thing: &Thing<'_>, stock: &dyn Stock, tree: &mut Tree) {
        /// What a line has in place of a key if it is no favorite. -1 is a favorite without a key.
        const NO_FAVORITE: i32 = -2;

        /// How clothes are worn that were taken off only for now. Other menus show them as worn.
        const WORN_AGAIN: u32 = 5;

        let (object, forms) = (thing.object, stock.forms());
        let id = object.id();
        let wearing = if thing.is_worn_again { WORN_AGAIN } else { Wearing::of(thing, forms) as u32 };
        let key = thing.item.favorite_key.map_or(NO_FAVORITE, i32::from);
        let members: [(_, Value); 12] = [
            (&names::FORM, id.0.cast_signed().into()),
            (&names::TEXT, (&*thing.name).into()),
            (&names::COUNT, thing.count.into()),
            (&names::WEARING, wearing.into()),
            (&names::PAGES, Pages::of(thing).bits().into()),
            (&names::HANDLE, id.0.into()),
            (&names::ICON, self.icons.of(thing, forms).into()),
            (&names::CAN_BE_FAVORITE, can_be_favorite(object, &self.known).into()),
            (&names::IS_LEGENDARY, thing.legendary_part(forms).is_some().into()),
            (&names::IS_POWER_ARMOR, thing.has_label(self.known.power_armor, forms).into()),
            (&names::FAVORITE_KEY, key.into()),
            (&names::IS_TAGGED, stock.is_tagged(id).into()),
        ];
        for (name, value) in members {
            tree.insert(line, **name, value);
        }
        let stacks = tree.insert(line, *names::STACKS, New::List);
        tree.push(stacks, u32::from(thing.stack));
        if matches!(object, Object::Armor(_)) {
            let figure = tree.insert(line, *names::BODY_PARTS, New::List);
            for is_worn_there in body::figure(object, self.special.power_armor_frame) {
                tree.push(figure, is_worn_there);
            }
        }
    }

    /// Where the page about the player's health finds the line of a stimpak or of RadAway: its number, and whether there
    /// is one.
    fn quick_use(&self, object: FormId) -> Option<[Name; 2]> {
        let is = |drug: Option<Link<Ingestible>>| drug.is_some_and(|drug| drug.id == object);
        if is(self.special.stimpak) {
            Some([*names::STIMPAK, *names::HAS_STIMPAK])
        } else if is(self.special.radaway) {
            Some([*names::RADAWAY, *names::HAS_RADAWAY])
        } else {
            None
        }
    }

    /// Removes all lines of a kind.
    fn remove(&mut self, object: FormId, desk: &mut Desk<'_>) {
        let Some(lines) = self.lines.remove(&object) else { return };
        let tree = &mut *desk.tree;
        let group = tree.group(Group::Inventory);
        let thing = Object::find(desk.stock.forms(), object);
        for line in lines {
            order::remove(tree, line);
            let Some(thing) = thing else { continue };
            let (count, name) =
                (Line::new(tree, line).unsigned(*names::COUNT), Line::new(tree, line).text().to_owned());
            components::remove(tree, thing.components(), count, &name);
            if let Some(list) = tree.member(group, Name::new(Section::of(thing).name()))
                && let Some(place) = tree.items(list).iter().position(|other| *other == line)
            {
                tree.remove_at(list, place);
            }
        }
        if let Some([_, is_there]) = self.quick_use(object) {
            set(tree, group, is_there, false);
        }
    }

    /// Makes the lines of a kind anew, as there are more, fewer or different ones.
    fn renew(&mut self, object: FormId, desk: &mut Desk<'_>) {
        let had_some = self.lines.contains_key(&object);
        self.remove(object, desk);
        self.add(object, desk);
        if let Some(object) = Object::find(desk.stock.forms(), object) {
            self.compare(object, desk, |other| other == object.id());
            self.write_shots(object, desk);
        }
        if had_some || self.lines.contains_key(&object) {
            next_version(desk.tree);
        }
    }

    /// Writes how much of some ammunition there is now on the cards of weapons.
    fn write_shots(&self, ammo: Object<'_>, desk: &mut Desk<'_>) {
        let Some(title) = card::ammo_title(ammo) else { return };
        let is_loaded = card::is_loaded_thing(ammo, &self.known) && desk.stock.judge().has_loaded_things();
        let stacks = stacks_of(ammo.id(), desk.things).iter();
        let shots = (!is_loaded).then(|| stacks.fold(0, |sum: u32, stack| sum.wrapping_add(stack.count)));
        for weapon in section(desk.tree, Section::Weapon) {
            card::write_shots(desk.tree, weapon, title, shots);
        }
    }

    /// Compares cards of the same type as `object` with what the player wears.
    fn compare(&self, object: Object<'_>, desk: &mut Desk<'_>, is_wanted: impl Fn(FormId) -> bool) {
        if !matches!(object, Object::Weapon(_) | Object::Armor(_)) {
            return;
        }
        let worn = worn_like(object, desk.things).filter_map(|thing| Some((thing.object, self.line_of(thing, desk)?)));
        let worn: Vec<_> = worn.collect();
        for line in section(desk.tree, Section::of(object)) {
            let id = Line::new(desk.tree, line).object();
            if is_wanted(id)
                && let Some(object) = Object::find(desk.stock.forms(), id)
            {
                card::compare(desk.tree, line, object, &worn, &self.rules.ratings);
            }
        }
    }

    fn compare_section(&self, wanted: Section, desk: &mut Desk<'_>) {
        let first = section(desk.tree, wanted).first().map(|line| Line::new(desk.tree, *line).object());
        if let Some(object) = first.and_then(|first| Object::find(desk.stock.forms(), first)) {
            self.compare(object, desk, |_| true);
        }
    }

    /// Writes all cards of a section anew. The order of the lines stays, also if they are sorted by something that is
    /// different now.
    fn rewrite(&self, wanted: Section, desk: &mut Desk<'_>) {
        for line in section(desk.tree, wanted) {
            if let Some(thing) = Line::new(desk.tree, line).first(desk.things) {
                card::write(desk.tree, line, thing, desk.stock, &self.rules, &self.known);
            }
        }
        self.compare_section(wanted, desk);
    }

    fn take(&mut self, change: Change, desk: &mut Desk<'_>, outdated: &mut Outdated) {
        match change {
            Change::Thing(object) => self.renew(object, desk),
            Change::NothingLeft => {
                self.lines.clear();
                empty(desk.tree);
                next_version(desk.tree);
            }
            Change::Worn(object) => {
                let Some(object) = Object::find(desk.stock.forms(), object) else { return };
                if matches!(object, Object::Armor(_)) {
                    self.write_underwear(desk);
                    // Some armor makes its wearer hit harder.
                    outdated.weapons = true;
                }
                if matches!(object, Object::Armor(_) | Object::Weapon(_)) {
                    self.renew(object.id(), desk);
                    self.compare_section(Section::of(object), desk);
                }
            }
            Change::Value(value) => self.note_value(value, desk.stock, outdated),
            Change::Perks => {
                *outdated = Outdated { weapons: true, armor: true, aid: true, ..*outdated };
            }
            Change::Difficulty => *outdated = Outdated { weapons: true, armor: true, aid: true, ammo: true },
            Change::Tagged(component) => tag(component, desk),
        }
    }

    fn note_value(&self, value: Link<ActorValue>, stock: &dyn Stock, outdated: &mut Outdated) {
        /// The actor values for strength and for how hard one hits.
        const FOR_WEAPONS: [FormId; 2] = [FormId(0x2c2), FormId(0x357)];
        /// The actor value that protects from radiation in food.
        const FOR_FOOD: FormId = FormId(0x2e9);

        if FOR_WEAPONS.contains(&value.id) {
            outdated.weapons = true;
        } else if value.id == FOR_FOOD || stock.is_survival() && self.special.survival_values.contains(&value.id) {
            outdated.aid = true;
        }
    }

    fn write_underwear(&self, desk: &mut Desk<'_>) {
        let underwear = Underwear::of(desk.things, self.special.vault_suit);
        let group = desk.tree.group(Group::Inventory);
        set(desk.tree, group, *names::UNDERWEAR, underwear as u32);
    }
}

impl<E: Stock> Source<E> for Items {
    fn group(&self) -> Group {
        Group::Inventory
    }

    fn fill(&mut self, tree: &mut Tree, engine: &E, _: bool) {
        let things = engine.things();
        let group = tree.group(Group::Inventory);
        tree.insert(group, *names::COMPONENTS_OF_ALL, New::List);
        tree.insert(group, *names::UNDERWEAR, Underwear::of(&things, self.special.vault_suit) as u32);
        tree.insert(group, *names::PLAYS_HOLOTAPE, false);
        tree.insert(group, *names::ORDER, New::List);
        tree.insert(group, *names::SORT_BY, 0);
        for name in [*names::VERSION, *names::STIMPAK, *names::RADAWAY] {
            tree.insert(group, name, 0_u32);
        }
        for name in [*names::HAS_STIMPAK, *names::HAS_RADAWAY] {
            tree.insert(group, name, false);
        }
        let mut desk = Desk { tree, stock: engine, things: &things };
        for stacks in things.chunk_by(|one, next| one.object.id() == next.object.id()) {
            self.add(stacks[0].object.id(), &mut desk);
        }
        self.compare_section(Section::Weapon, &mut desk);
        self.compare_section(Section::Armor, &mut desk);
    }

    fn update(&mut self, tree: &mut Tree, engine: &E) {
        let group = tree.group(Group::Inventory);
        set(tree, group, *names::PLAYS_HOLOTAPE, engine.plays_holotape());
        if engine.changes().is_empty() {
            return;
        }
        let things = engine.things();
        let mut desk = Desk { tree, stock: engine, things: &things };
        let mut outdated = Outdated::default();
        for change in engine.changes() {
            self.take(*change, &mut desk, &mut outdated);
        }
        let Outdated { weapons, armor, aid, ammo } = outdated;
        let sections =
            [(weapons, Section::Weapon), (armor, Section::Armor), (aid, Section::Ingestible), (ammo, Section::Ammo)];
        for (_, section) in sections.into_iter().filter(|(is_outdated, _)| *is_outdated) {
            self.rewrite(section, &mut desk);
        }
    }

    fn clear(&mut self) {
        self.lines.clear();
    }
}

/// The lines of a section.
fn section(tree: &Tree, section: Section) -> Vec<Entry> {
    let list = tree.member(tree.group(Group::Inventory), Name::new(section.name()));
    list.map_or_else(Vec::new, |list| tree.items(list).to_vec())
}

/// Changes a value of an object that has one with this name.
fn set(tree: &mut Tree, object: Entry, name: Name, value: impl Into<Value>) {
    if let Some(entry) = tree.member(object, name) {
        tree.set(entry, value);
    }
}

/// Puts one more stack into a line.
fn join(line: Entry, thing: &Thing<'_>, tree: &mut Tree) {
    if let Some(stacks) = tree.member(line, *names::STACKS) {
        tree.push(stacks, u32::from(thing.stack));
    }
    let count = Line::new(tree, line).unsigned(*names::COUNT).wrapping_add(thing.count);
    set(tree, line, *names::COUNT, count);
    components::add_more(tree, thing.object.components(), thing.count);
    if let Some(key) = thing.item.favorite_key.filter(|key| *key >= 0) {
        set(tree, line, *names::FAVORITE_KEY, i32::from(key));
    }
}

/// Removes all lines.
fn empty(tree: &mut Tree) {
    let group = tree.group(Group::Inventory);
    let members: Vec<_> = tree.members(group).iter().map(|(_, member)| *member).collect();
    // Single values have nothing that could be cleared: only the lines by section, their order, and the components.
    members.into_iter().for_each(|member| tree.clear(member));
    for name in [*names::HAS_STIMPAK, *names::HAS_RADAWAY] {
        set(tree, group, name, false);
    }
}

/// Counts that the list is another one. The app for the phone asked for this.
fn next_version(tree: &mut Tree) {
    let group = tree.group(Group::Inventory);
    let version = Line::new(tree, group).unsigned(*names::VERSION).wrapping_add(1);
    set(tree, group, *names::VERSION, version);
}

/// Shows that the player looks for a component now, or does not any more.
fn tag(component: Link<Component>, desk: &mut Desk<'_>) {
    let (stock, tree) = (desk.stock, &mut *desk.tree);
    let is_tagged = stock.judge().is_tagged(component);
    components::tag(tree, component, is_tagged);
    let title = components::title(component, stock.forms());
    let lines = [Section::Misc, Section::Ingestible].map(|wanted| section(tree, wanted)).concat();
    for line in lines {
        let parts = Line::new(tree, line).parts(*names::COMPONENTS).filter(|part| part.text() == title);
        let parts: Vec<_> = parts.map(|part| part.entry).collect();
        for part in parts {
            set(tree, part, *names::IS_TAGGED, is_tagged);
        }
        let object = Line::new(tree, line).object();
        set(tree, line, *names::IS_TAGGED, stock.is_tagged(object));
    }
}

/// Whether there can be a key for a kind of thing. Fusion cores are no food, although some count as it.
fn can_be_favorite(object: Object<'_>, known: &KnownForms) -> bool {
    match object {
        Object::Weapon(_) | Object::Armor(_) => true,
        Object::Ingestible(_) => !known.battery.is_some_and(|label| object.labels().contains(&label)),
        Object::Ammo(_)
        | Object::Book(_)
        | Object::Holotape(_)
        | Object::Ingredient(_)
        | Object::Key(_)
        | Object::Light(_)
        | Object::Misc(_) => false,
    }
}
