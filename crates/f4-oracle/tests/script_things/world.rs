//! The port's side: a part of the game that has only what the functions ask for.

use std::collections::HashMap;

use f4_core::name::Name;
use f4_formats::script::Script;
use f4_forms::{
    FormId, Forms, Link, actor_value::ActorValue, body::BodyParts, cell::Cell, keyword::Keyword, list::FormList,
};
use f4_gameplay::{
    furnishings::opening::Opening,
    inventory::{Inventory, Particulars, Stack, stack::UniqueNumber},
    scripts::reference::{
        Marks, Parts, Things,
        activity::{Activity, PlaceUse},
        keywords::{KeywordChanges, Labels},
        links::Links,
        usage::Usage,
        values::{Blow, Values},
    },
};
use f4_script::{Carried, Handle, NoScript, Surroundings};
use f4_world::{
    ActorKey, ReferenceKey, References,
    cells::{Cells, Clock, Game},
    events::Event,
    lock::LockLevels,
    places::locations::Locations,
};
use glam::Vec2;

use super::{
    plugin::{self, BODY, SCENE, VOICES},
    stage::Side,
};

/// An item that somebody carries.
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub base: FormId,
    pub particulars: Particulars,
    pub keywords: KeywordChanges,
}

#[derive(Debug)]
pub struct World {
    pub forms: Forms,
    pub references: References,
    pub cells: Cells,
    pub locations: Locations,
    pub marks: Marks,
    pub side: Side,
    pub items: HashMap<Carried, Item>,
    pub inventories: HashMap<FormId, Inventory>,
    /// What scripts forbid, with bits as in the game: using it, and the text for it.
    pub limits: HashMap<ReferenceKey, u32>,
    /// Who is at which place of which furniture.
    pub places: HashMap<(ReferenceKey, u32), PlaceUse>,
    /// What is used together with what.
    pub used_with: HashMap<ReferenceKey, Vec<FormId>>,
    /// What scripts added to lists.
    pub added: HashMap<FormId, Vec<FormId>>,
    pub lock_levels: LockLevels,
}

impl World {
    pub fn new(seed: u32) -> Self {
        let (forms, records) = plugin::read();
        let (mut cells, mut references) = (Cells::default(), References::default());
        cells.start(records, &mut references, &forms);
        Self {
            forms,
            references,
            cells,
            locations: Locations::default(),
            marks: Marks::default(),
            side: Side::new(seed),
            items: HashMap::new(),
            inventories: HashMap::new(),
            limits: HashMap::new(),
            places: HashMap::new(),
            used_with: HashMap::new(),
            added: HashMap::new(),
            lock_levels: LockLevels::default(),
        }
    }

    /// Lets the player go into a room, or else to a place outside.
    pub fn enter(&mut self, room: Option<FormId>, position: Vec2) {
        let clock = Clock { hours: 1, is_cleared: &|_| false, factors: None };
        let mut game = Game { references: &mut self.references, forms: &self.forms, clock };
        match room {
            Some(room) => self.cells.enter_room(Link::new(room), &mut game),
            None => {
                let world = self.forms.worlds.iter().next().unwrap();
                self.cells.enter_world(world, position, &mut game)
            }
        };
    }

    /// Gives somebody a stack with a single item, which scripts know by this number.
    pub fn carry(&mut self, item: Carried, base: FormId) {
        let unique = Some(UniqueNumber { number: item.item, container: item.owner });
        let stack = Stack::new(1, Particulars { unique, ..Particulars::default() });
        self.inventories.entry(item.owner).or_default().add(base, stack, &self.forms);
        self.items.insert(item, Item { base, ..Item::default() });
    }

    pub fn id(&self, key: impl Into<ReferenceKey>) -> FormId {
        self.references.get(key.into()).unwrap().id()
    }

    pub fn key(&self, id: FormId) -> ReferenceKey {
        self.references.key(id).unwrap()
    }

    fn value_of(&mut self, what: &str, whose: FormId, value: Link<ActorValue>) -> f32 {
        self.side.value(format!("{what} {whose} {}", value.id))
    }

    fn change(&mut self, what: &str, whose: FormId, value: Link<ActorValue>, by: f32) {
        self.side.does(format!("{what} {whose} {} by {}", value.id, Side::number(by)));
    }
}

impl Surroundings for World {
    fn script(&mut self, _: Name) -> Result<Script, NoScript> {
        Err(NoScript::Missing)
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        match handle {
            Some(Handle::Form(form)) => form.to_string(),
            _ => "?".to_owned(),
        }
    }

    fn is_kind(&self, _: Handle, _: Name) -> Option<bool> {
        Some(true)
    }
}

impl Things for World {
    fn forms(&self) -> &Forms {
        &self.forms
    }

    fn references(&self) -> &References {
        &self.references
    }

    fn cells(&self) -> &Cells {
        &self.cells
    }

    fn marks(&self) -> &Marks {
        &self.marks
    }

    fn parts(&mut self) -> Parts<'_> {
        let Self { forms, references, cells, locations, marks, .. } = self;
        Parts { forms, references, cells, locations, marks }
    }
}

impl Labels for World {
    fn has_own_keyword(&self, thing: ReferenceKey, keyword: Link<Keyword>) -> bool {
        self.side.ask(format!("has {} {}", self.id(thing), keyword.id)) % 2 == 0
    }

    fn item_has_own_keyword(&self, item: Carried, keyword: Link<Keyword>) -> bool {
        self.items[&item].base == plugin::BASES[0].1 && keyword.id == plugin::KEYWORDS[0]
    }

    fn chosen_base(&self, thing: ReferenceKey) -> Option<FormId> {
        let chosen = self.side.ask(format!("chosen {}", self.id(thing))) % 3 == 0;
        chosen.then_some(plugin::BASES[10].1)
    }

    fn inventory(&self, owner: FormId) -> Option<&Inventory> {
        self.inventories.get(&owner)
    }

    fn item_keywords(&self, item: Carried) -> Option<&KeywordChanges> {
        self.items.get(&item).map(|item| &item.keywords)
    }

    fn change_item(&mut self, item: Carried, change: impl FnOnce(&mut Particulars, &mut KeywordChanges)) {
        if let Some(Item { particulars, keywords, .. }) = self.items.get_mut(&item) {
            change(particulars, keywords);
        }
    }

    fn forms_in(&self, list: Link<FormList>) -> Vec<FormId> {
        let record = self.forms.get(list).unwrap().data.forms.iter().flatten().map(|form| form.id);
        record.chain(self.added.get(&list.id).into_iter().flatten().copied()).collect()
    }

    fn choose_animations_again(&mut self, thing: ReferenceKey) {
        self.side.does(format!("animations {}", self.id(thing)));
    }
}

impl Links for World {
    fn linked_by_alias(&self, thing: ReferenceKey, keyword: Option<Link<Keyword>>) -> Option<FormId> {
        alias_link(&self.side, self.id(thing), keyword.map(|keyword| keyword.id))
    }

    fn used_with(&self, thing: ReferenceKey) -> Vec<FormId> {
        self.used_with.get(&thing).cloned().unwrap_or_default()
    }

    fn is_dead(&self, who: ActorKey) -> bool {
        self.side.ask(format!("dead {}", self.id(who))) % 3 == 0
    }
}

/// What an alias links something to. Few things are in aliases.
pub fn alias_link(side: &Side, thing: FormId, keyword: Option<FormId>) -> Option<FormId> {
    let question = format!("alias {thing} {}", keyword.unwrap_or_default());
    let all: Vec<FormId> = plugin::things().map(|(id, _)| id).collect();
    side.ask(&question).is_multiple_of(8).then(|| all[side.ask(format!("{question} to")) as usize % all.len()])
}

impl Usage for World {
    fn activate(&mut self, thing: ReferenceKey, by: Option<ReferenceKey>, only_usual: bool) -> bool {
        let (thing, by) = (self.id(thing), by.map(|by| self.id(by)).unwrap_or_default());
        self.side.does(format!("activate {thing} by {by} {only_usual}"));
        self.side.ask(format!("activates {thing}")) % 2 == 0
    }

    fn forbid_use(&mut self, thing: ReferenceKey, is_forbidden: bool, is_hidden: bool) {
        self.limits.insert(thing, u32::from(is_forbidden) | u32::from(is_hidden) << 3);
        self.side.does("look again");
    }

    fn is_use_forbidden(&self, thing: ReferenceKey) -> bool {
        self.limits.get(&thing).is_some_and(|limits| limits & 1 != 0)
    }

    fn open_state(&self, thing: ReferenceKey) -> Option<Opening> {
        const STATES: [Option<Opening>; 5] =
            [None, Some(Opening::Open), Some(Opening::Opening), Some(Opening::Closed), Some(Opening::Closing)];
        STATES[self.side.ask(format!("open {}", self.id(thing))) as usize % 5]
    }

    fn close_at_once(&mut self, thing: ReferenceKey) {
        self.side.does(format!("close {}", self.id(thing)));
    }

    fn set_last_animation(&mut self, thing: ReferenceKey, is_opening: bool) {
        let name = if is_opening { "Open" } else { "Close" };
        let thing = self.id(thing);
        self.side.does(format!("last animation {thing} {name}"));
        self.side.does(format!("forget animations {thing}"));
    }

    fn level(&self, thing: ReferenceKey) -> u16 {
        (self.side.ask(format!("level {}", self.id(thing))) % 90) as u16
    }

    fn lock_levels(&self) -> LockLevels {
        self.lock_levels
    }

    fn forgives_broken_locks(&self) -> bool {
        self.side.ask("forgives") % 2 == 0
    }

    fn has_owner(&self, cell: Link<Cell>) -> bool {
        self.side.ask(format!("owned {}", cell.id)) % 3 > 0
    }

    fn tell(&mut self, event: Event) {
        let Event::LockChanged { thing } = event else { panic!("{event:?}") };
        self.side.does(format!("lock changed {thing}"));
    }
}

impl Activity for World {
    fn place(&self, furniture: ReferenceKey, place: u32) -> PlaceUse {
        self.places.get(&(furniture, place)).copied().unwrap_or_default()
    }

    fn is_in_dialogue(&self, who: ActorKey) -> bool {
        self.side.ask(format!("talks {}", self.id(who))) % 2 == 0
    }

    fn speaker(&self) -> Option<ReferenceKey> {
        Some(self.key(speaker(&self.side)))
    }

    fn scene(&self, thing: ReferenceKey) -> Option<FormId> {
        self.side.one_of(&[SCENE], format!("scene {}", self.id(thing)))
    }

    fn own_voice(&self, thing: ReferenceKey) -> Option<FormId> {
        let voice = |from| self.side.one_of(&VOICES[1..], format!("voice {from} {}", self.id(thing)));
        voice("of alias").or_else(|| voice("of thing"))
    }

    fn voice_of_person(&self, who: ActorKey) -> Option<FormId> {
        let base = self.references.get(who.into()).unwrap().base.unwrap();
        self.side.one_of(&VOICES, format!("voice of person {}", base.id))
    }

    fn has_effect(&self, thing: ReferenceKey, keyword: Link<Keyword>) -> bool {
        self.side.ask(format!("effect {} {}", self.id(thing), keyword.id)) % 2 == 0
    }

    fn count_inside(&self, trigger: ReferenceKey) -> u32 {
        self.side.ask(format!("inside {}", self.id(trigger))) % 9
    }

    fn mass(&self, thing: ReferenceKey) -> f32 {
        self.side.ask(format!("mass {}", self.id(thing))) as f32 / 1000.0
    }
}

/// The thing that talks with the player. It is the one that can, or another one.
pub fn speaker(side: &Side) -> FormId {
    FormId(0xc06 + side.ask("speaker") % 2)
}

impl Values for World {
    fn value(&mut self, whose: ReferenceKey, value: Link<ActorValue>) -> f32 {
        self.value_of("value", self.id(whose), value)
    }

    fn permanent_value(&mut self, whose: ReferenceKey, value: Link<ActorValue>) -> f32 {
        self.value_of("permanent value", self.id(whose), value)
    }

    fn base_value(&mut self, whose: ReferenceKey, value: Link<ActorValue>) -> f32 {
        self.value_of("base value", self.id(whose), value)
    }

    fn value_of_person(&mut self, who: ActorKey, value: Link<ActorValue>) -> f32 {
        let base = self.references.get(who.into()).unwrap().base.unwrap();
        self.value_of("value of person", base.id, value)
    }

    fn set_base_value(&mut self, whose: ReferenceKey, value: Link<ActorValue>, to: f32) {
        self.change("set", self.id(whose), value, to);
    }

    fn change_value(&mut self, whose: ReferenceKey, value: Link<ActorValue>, by: f32) {
        self.change("change 0", self.id(whose), value, by);
    }

    fn damage_value(&mut self, whose: ReferenceKey, value: Link<ActorValue>, by: f32) {
        self.change("change 2", self.id(whose), value, by);
    }

    fn restore_value(&mut self, whose: ReferenceKey, value: Link<ActorValue>, by: f32) {
        self.change("restore", self.id(whose), value, by);
    }

    fn is_child(&self, who: ActorKey) -> bool {
        self.side.ask(format!("child {}", self.id(who))) % 2 == 0
    }

    fn hurt(&mut self, who: ActorKey, by: f32) {
        self.side.does(format!("hurt {} by {}", self.id(who), Side::number(by)));
    }

    fn is_knocked_down(&self, who: ActorKey) -> bool {
        self.side.ask(format!("knocked down {}", self.id(who))) % 3 == 0
    }

    fn can_move(&self, who: ActorKey) -> bool {
        self.side.ask(format!("can move {}", self.id(who))) % 3 > 0
    }

    fn body(&self, _: ActorKey) -> Option<Link<BodyParts>> {
        Some(Link::new(BODY))
    }

    fn cripple(&mut self, who: ActorKey, blow: Blow) {
        let who = self.id(who);
        self.side.does(match blow {
            Blow::LegsFail => format!("legs fail {who}"),
            Blow::Stagger => format!("stagger {who}"),
            Blow::Part(part) => format!("cripple {who} {part}"),
        });
    }
}
