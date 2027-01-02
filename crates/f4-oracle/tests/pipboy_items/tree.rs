//! The list of things in the tree, after the same things happened to the player.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::atomic::Ordering::Relaxed,
};

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, FormType, Forms, Link, actor_value::ActorValue};
use f4_gameplay::inventory::{Marks, Stack};
use f4_oracle::game::text;
use f4_ui::{
    items::{Object, Thing, Worn, order::SortBy},
    pipboy::{
        data::{Entry, Group, Source, Tree, Value},
        items::{self, Change, icon::Icons, source::Items},
    },
};
use f4_world::item::Item;

use super::{
    Address, call,
    loaded::Loaded,
    player::{ARMOR_FACTOR, HAS_LOADED_THINGS},
    read, rounds,
    stage::{
        Belongings, IS_SURVIVAL, LOOKS_FOR, Listener, PLAYER, PLAYS_HOLOTAPE, Shelf, Theirs, default_object, is_thing,
        labels_for_pictures, made_up, rules, some_object, their_form, with_stage,
    },
    write, zeros,
};

/// The names of the lists that have lines.
const SECTIONS: [&str; 10] = ["29", "30", "31", "32", "35", "43", "44", "47", "48", "50"];

/// A value of a tree with all that is in it.
#[derive(Clone, Debug)]
pub struct Node {
    number: u32,
    is_changed: bool,
    content: Content,
}

#[derive(Clone, Debug)]
enum Content {
    Value(String),
    List(Vec<Node>),
    /// By the names in small letters, as whoever names something first in the game decides about capital ones.
    Object(BTreeMap<String, Node>),
}

impl Content {
    /// A whole number.
    #[track_caller]
    fn number(&self) -> u32 {
        let Self::Value(value) = self else { panic!("no number: {self:?}") };
        value.split(' ').next_back().unwrap().parse().unwrap()
    }
}

impl Node {
    fn member(&self, name: &str) -> Option<&Self> {
        let Content::Object(members) = &self.content else { return None };
        members.get(&name.to_ascii_lowercase())
    }

    fn items(&self) -> &[Self] {
        if let Content::List(items) = &self.content { items } else { &[] }
    }

    fn value(&self, name: &str) -> &str {
        match self.member(name).map(|member| &member.content) {
            Some(Content::Value(value)) => value,
            _ => "",
        }
    }

    fn whole(&self, name: &str) -> u32 {
        self.value(name).split(' ').next_back().and_then(|number| number.parse().ok()).unwrap_or_default()
    }

    /// The numbers of the lines in their order.
    fn order(&self) -> Vec<u32> {
        let order = self.member("sortedIDS").map_or(&[][..], Self::items);
        order.iter().map(|node| node.content.number()).collect()
    }

    /// All lines by their numbers.
    fn lines(&self) -> HashMap<u32, &Self> {
        let sections = SECTIONS.iter().filter_map(|section| self.member(section));
        sections.flat_map(Self::items).map(|line| (line.number, line)).collect()
    }
}

fn shown(value: &Value) -> String {
    match value {
        Value::Bool(value) => format!("bool {value}"),
        Value::Integer(value) => format!("integer {value}"),
        Value::Unsigned(value) => format!("unsigned {value}"),
        // -0 and 0 are the same for both.
        Value::Number(value) => format!("number {:?}", value + 0.0),
        Value::Text(value) => format!("text {value}"),
    }
}

/// What the port has at an entry.
pub fn ours(tree: &Tree, entry: Entry) -> Node {
    let content = if let Some(value) = tree.value(entry) {
        Content::Value(shown(value))
    } else if tree.members(entry).is_empty() {
        Content::List(tree.items(entry).iter().map(|item| ours(tree, *item)).collect())
    } else {
        let members = tree.members(entry).iter();
        Content::Object(members.map(|(name, member)| (name.to_ascii_lowercase(), ours(tree, *member))).collect())
    };
    Node { number: entry.number(), is_changed: tree.is_changed(entry), content }
}

/// What the game has at a `PipboyValue`.
pub fn there(game: &f4_oracle::game::Game, value: Address) -> Node {
    const NUMBER: usize = 8;
    const IS_CHANGED: usize = 0xc;
    const VALUE: usize = 0x18;
    // The fifth function says of which kind it is.
    let kind = call!(game, read(read(value, 0), 4 * 8), fn(Address) -> u8, value);
    let content = match kind {
        0 => Content::Value(shown(&read::<bool>(value, VALUE).into())),
        3 => Content::Value(shown(&read::<i32>(value, VALUE).into())),
        4 => Content::Value(shown(&read::<u32>(value, VALUE).into())),
        5 => Content::Value(shown(&read::<f32>(value, VALUE).into())),
        6 => {
            let chars = call!(game, 0x1_41b4_2900, fn(Address) -> *const u8, value + VALUE);
            // SAFETY: this is the text of the game's string.
            Content::Value(shown(&unsafe { text(chars) }.as_str().into()))
        }
        7 => {
            let count = call!(game, 0x1_40c0_4260, fn(Address) -> u32, value);
            let items: Address = read(value, VALUE);
            Content::List((0..count as usize).map(|place| there(game, read(items, place * 8))).collect())
        }
        8 => {
            let (size, table): (u32, Address) = (read(value, 0x24), read(value, 0x40));
            let entries = (0..if table == 0 { 0 } else { size as usize }).map(|place| table + place * 24);
            let used = entries.filter(|entry| read::<Address>(*entry, 16) != 0);
            let member = |entry: Address| {
                let chars = call!(game, 0x1_41b4_1fe0, fn(Address) -> *const u8, entry);
                // SAFETY: as above.
                (unsafe { text(chars) }.to_ascii_lowercase(), there(game, read(entry, 8)))
            };
            Content::Object(used.map(member).collect())
        }
        other => panic!("a value of kind {other}"),
    };
    Node { number: read(value, NUMBER), is_changed: read(value, IS_CHANGED), content }
}

/// Compares two values with all that is in them, and says what differs.
fn compare(ours: &Node, theirs: &Node, path: &str, found: &mut Vec<String>) {
    // Our number of a thing is that of its form, and nobody but the phone counts versions.
    if path.ends_with("/handleid") || path == "version" {
        return;
    }
    match (&ours.content, &theirs.content) {
        (Content::Value(ours), Content::Value(theirs)) if ours == theirs => {}
        (Content::List(ours), Content::List(theirs)) if ours.len() == theirs.len() => {
            for (place, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
                compare(ours, theirs, &format!("{path}/{place}"), found);
            }
        }
        // An empty object looks like an empty list in ours.
        (Content::Object(ours), Content::Object(theirs)) => {
            for name in ours.keys().chain(theirs.keys()).collect::<BTreeSet<_>>() {
                match (ours.get(name), theirs.get(name)) {
                    (Some(ours), Some(theirs)) => compare(ours, theirs, &format!("{path}/{name}"), found),
                    (ours, _) => {
                        found.push(format!("{path}/{name} is only {}", if ours.is_some() { "here" } else { "there" }));
                    }
                }
            }
        }
        (one, other) => found.push(format!("{path}: {one:?}\n    there {other:?}")),
    }
}

/// One player, for whom the same happens in the game and here.
struct Both<'a> {
    theirs: Theirs<'a>,
    tree: Tree,
    list: Items,
    /// Their number for each line by ours.
    pairs: HashMap<u32, u32>,
    /// Our group when it was compared last.
    before: Option<Node>,
}

/// How often something came up, as a test that never sees it proves nothing.
type Seen = BTreeMap<&'static str, u32>;

impl Both<'_> {
    /// Compares both lists, and forgets what is changed.
    fn check(&mut self, belongings: &Belongings, forms: &Forms, seen: &mut Seen, about: &str) {
        let group = self.tree.group(Group::Inventory);
        let ours = ours(&self.tree, group);
        let theirs = there(self.theirs.game, self.theirs.group());
        let mut found = Vec::new();
        let Content::Object(members) = &ours.content else { panic!("the group is an object") };
        let Content::Object(their_members) = &theirs.content else { panic!("the group is an object") };
        assert!(members.keys().eq(their_members.keys()), "{about}: {:?} {:?}", members.keys(), their_members.keys());

        let (order, their_order) = (ours.order(), theirs.order());
        let listed: BTreeSet<_> = their_order.iter().copied().collect();
        for (name, member) in members {
            let mut other = their_members[name].clone();
            if SECTIONS.contains(&name.as_str()) {
                // The game leaves every other line of a kind behind when it removes them. Nobody shows those.
                if let Content::List(lines) = &mut other.content {
                    let all = lines.len();
                    lines.retain(|line| listed.contains(&line.number));
                    *seen.entry("left behind").or_default() += (all - lines.len()) as u32;
                }
                assert_eq!(member.items().len(), other.items().len(), "{about}: lines in {name}");
                for (ours, theirs) in member.items().iter().zip(other.items()) {
                    assert!(theirs.is_changed || !ours.is_changed, "{about}: only ours is changed: {ours:?}");
                    // Cards take more or fewer numbers in the game, but a line keeps its own.
                    let pair = *self.pairs.entry(ours.number).or_insert(theirs.number);
                    assert_eq!(pair, theirs.number, "{about}: {ours:?}");
                }
                compare(member, &other, name, &mut found);
            } else if name == "invcomponents" {
                compare_components(member, &other, belongings, forms, seen, &mut found);
            } else if name == "stimpakobjectid" || name == "radawayobjectid" {
                let number = |node: &Node| node.content.number();
                // It keeps the number of the last one if there is none any more.
                let pair = self.pairs.get(&number(member)).copied().unwrap_or_default();
                assert_eq!(pair, number(&other), "{about}: {name}");
            } else if name != "sortedids" {
                compare(member, &other, name, &mut found);
            }
        }
        if !found.is_empty() {
            let stacks = belongings.both.ours.held().iter().flat_map(|held| {
                let object = held.object();
                held.stacks()
                    .iter()
                    .map(move |stack| format!("{object} {:?} {:?}", stack.marks, stack.particulars.item))
            });
            let lines = ours.lines();
            let lines =
                lines.values().map(|line| (line.value("formID"), line.member("StackID").unwrap().items().len()));
            panic!(
                "{about}:\n{}\n{}\n{:?}",
                found.join("\n"),
                stacks.collect::<Vec<_>>().join("\n"),
                lines.collect::<Vec<_>>()
            );
        }
        if let Some(before) = &self.before {
            let (old, new) = (before.lines(), ours.lines());
            for (number, line) in new.iter().filter(|(_, line)| !line.is_changed) {
                let mut differences = Vec::new();
                match old.get(number) {
                    Some(old) => compare(line, old, "unmarked", &mut differences),
                    None => differences.push("it is new".into()),
                }
                assert!(differences.is_empty(), "{about}: {number} is not marked: {differences:?}");
            }
            let mut differences = Vec::new();
            compare(&ours, before, "", &mut differences);
            assert!(ours.is_changed || differences.is_empty(), "{about}: the group is not marked: {differences:?}");
        }
        // The game counts a new version also if nothing of it is to be seen.
        assert!(theirs.is_changed || !ours.is_changed, "{about}: only our group is changed");

        // Where nothing says which line comes first, ours keep their order, and the game mixes them up.
        let lines = ours.lines();
        let keys: HashMap<_, _> =
            lines.iter().map(|(number, line)| (self.pairs[number], key(line, belongings, forms))).collect();
        let order: Vec<_> = order.iter().map(|number| self.pairs[number]).collect();
        let keys = |order: &[u32]| order.iter().map(|number| keys[number].clone()).collect::<Vec<_>>();
        let (mut ours_sorted, mut theirs_sorted) = (keys(&order), keys(&their_order));
        for sorted in [&mut ours_sorted, &mut theirs_sorted] {
            // Health only counts if both of two lines have it, so that any order is right once one of them has none.
            for same in sorted
                .chunk_by_mut(|one, other| (&one.0, &one.1, one.2, &one.3) == (&other.0, &other.1, other.2, &other.3))
            {
                if same.iter().any(|key| key.4.is_none()) {
                    same.sort();
                }
            }
        }
        assert_eq!(ours_sorted, theirs_sorted, "{about}: order");
        assert_eq!(order.iter().copied().collect::<BTreeSet<_>>(), listed, "{about}: lines in the order");
        *seen.entry("lines").or_default() += order.len() as u32;
        drop(lines);
        self.before = Some(ours);

        let _ = self.tree.take_changes();
        // `PipboyValue::ClearDirtyToGame`, the second function of each value.
        let group = self.theirs.group();
        call!(self.theirs.game, read(read(group, 0), 8), fn(Address), group);
    }
}

/// What decides in the end about the place of a line: all that the game compares, but for what the player sorts by.
fn key(line: &Node, belongings: &Belongings, forms: &Forms) -> (String, String, u32, String, Option<u32>) {
    let object = FormId(line.whole("formID"));
    let held = belongings.both.ours.held().iter().find(|held| held.object() == object).unwrap();
    let place = &line.member("StackID").unwrap().items()[0];
    let stack = &held.stacks()[place.content.number() as usize];
    let things = belongings.both.things(forms);
    let thing =
        things.iter().find(|thing| thing.object.id() == object && std::ptr::eq(thing.item, &stack.particulars.item));
    let health = thing.filter(|thing| thing.assembly.is_some()).and_then(|thing| Some(thing.armor(forms)?.health));
    let card = line.member("itemCardInfoList").unwrap().items();
    let price = card.iter().find(|row| row.value("text") == "text $val").unwrap().value("value").to_owned();
    (line.value("text").to_owned(), price, stack.count, line.value("formID").to_owned(), health)
}

/// Compares what all junk is made of. The game counts wrong, so the numbers are compared with a sum.
fn compare_components(
    ours: &Node,
    theirs: &Node,
    belongings: &Belongings,
    forms: &Forms,
    seen: &mut Seen,
    found: &mut Vec<String>,
) {
    let mut sums: HashMap<FormId, u32> = HashMap::new();
    for held in belongings.both.ours.held() {
        let Some(junk) = forms.misc_items.get(held.object()) else { continue };
        let is_listed = junk.data.item.title.as_ref().is_some_and(|title| !title.is_empty()) && junk.flags & 4 == 0;
        let shown = held.stacks().iter().filter(|stack| is_listed && !stack.marks.contains(Marks::IS_TEMPORARY));
        let count: u32 = shown.map(|stack| stack.count).sum();
        for (component, each) in &junk.data.components {
            *sums.entry(component.id).or_default() += count * each;
        }
    }
    sums.retain(|_, sum| *sum > 0);
    assert_eq!(ours.items().len(), sums.len());
    let mut theirs = theirs.clone();
    let Content::List(components) = &mut theirs.content else { panic!("components are a list") };
    for (ours, theirs) in ours.items().iter().zip(components) {
        let id = FormId(ours.whole("componentFormID"));
        assert_eq!(ours.whole("count"), sums[&id], "how much there is of {id}");
        *seen.entry("components").or_default() += 1;
        let Content::Object(members) = &mut theirs.content else { panic!("a component is an object") };
        let count = ours.member("count").unwrap().clone();
        let is_same = matches!((&members["count"].content, &count.content), (Content::Value(one), Content::Value(other)) if one == other);
        *seen.entry(if is_same { "right counts" } else { "wrong counts" }).or_default() += 1;
        members.insert("count".into(), count);
    }
    compare(ours, &theirs, "invcomponents", found);
}

/// An event of `BGSInventoryListEvent`.
#[repr(C)]
struct ThingsEvent {
    kind: u16,
    owner: u32,
    object: Address,
    count: u32,
    stack: u32,
}

extern "win64" fn kind_of_entry(_: Address) -> u32 {
    2
}

/// Whether the game hears of a thing. It does not hear of stacks that are only there for a menu.
fn hears(belongings: &Belongings, object: FormId) -> bool {
    let held = belongings.both.ours.held().iter().find(|held| held.object() == object);
    held.is_some_and(|held| !held.stacks()[0].marks.contains(Marks::IS_TEMPORARY))
}

/// What happens to the player.
#[derive(Clone, Copy, Debug)]
enum Step {
    Get,
    Lose,
    Count,
    Wear,
    LoseAll,
    Favorite,
    Perks,
    Difficulty,
    Look,
    Holotape,
    Sort,
}

const STEPS: [Step; 20] = [
    Step::Get,
    Step::Get,
    Step::Get,
    Step::Get,
    Step::Lose,
    Step::Lose,
    Step::Count,
    Step::Count,
    Step::Count,
    Step::Wear,
    Step::Wear,
    Step::Wear,
    Step::Favorite,
    Step::Favorite,
    Step::Perks,
    Step::Difficulty,
    Step::Look,
    Step::Holotape,
    Step::Sort,
    Step::Sort,
];

fn tell_things(theirs: &Theirs<'_>, kind: u16, object: FormId, loaded: &Loaded) {
    let event = ThingsEvent { kind, owner: PLAYER, object: their_form(object, loaded), count: 1, stack: 0 };
    theirs.tell(Listener::Things, &event);
}

impl Both<'_> {
    /// Lets something happen, and gives what the port is told.
    fn step(
        &mut self,
        step: Step,
        belongings: &mut Belongings,
        random: &mut Random,
        loaded: &Loaded,
        player: Address,
    ) -> Vec<Change> {
        let (forms, game) = (&loaded.forms, self.theirs.game);
        let kinds = belongings.kinds();
        let kind = (!kinds.is_empty()).then(|| kinds[random.below(kinds.len().max(1) as u32) as usize]);
        match (step, kind) {
            (Step::Get, _) => self.get(belongings, random, loaded, player),
            (Step::Lose, Some(object)) => {
                // The game tells this before the thing is gone.
                tell_things(&self.theirs, 3, object, loaded);
                belongings.stacks.retain(|(other, _)| *other != object);
                belongings.hand_over(player, loaded, game);
                let mut changes = vec![Change::Thing(object)];
                if forms.ammo.get(object).is_some() {
                    // The game would leave the old number on the cards of weapons, see below.
                    self.theirs.tell(Listener::Difficulty, &[0_u64; 2]);
                    changes.push(Change::Difficulty);
                }
                changes
            }
            (Step::Count, Some(object)) => {
                let stack = belongings.stacks.iter_mut().find(|(other, _)| *other == object).unwrap();
                stack.1.count = 1 + random.below(9);
                belongings.hand_over(player, loaded, game);
                if !hears(belongings, object) {
                    return vec![];
                }
                // Another kind of event is ignored if nobody can have the first stack. Then there is nothing to see either.
                tell_things(&self.theirs, 1, object, loaded);
                vec![Change::Thing(object)]
            }
            (Step::Wear, Some(_)) => {
                let can_wear =
                    |object: &FormId| forms.weapons.get(*object).is_some() || forms.armor.get(*object).is_some();
                let Some(object) = kinds.into_iter().filter(can_wear).nth(random.below(3) as usize) else {
                    return vec![];
                };
                let is_weapon = forms.weapons.get(object).is_some();
                let marks = [Marks::empty(), Marks::FIRST_SLOT, Marks::FIRST_SLOT | Marks::SECOND_SLOT];
                for (_, stack) in belongings.stacks.iter_mut().filter(|(other, _)| *other == object) {
                    stack.marks = marks[random.below(if is_weapon { 3 } else { 2 }) as usize];
                }
                belongings.hand_over(player, loaded, game);
                // An `ActorEquipManagerEvent` has the thing at its second place, and who wears it at the third.
                let thing = [their_form(object, loaded), 0];
                self.theirs.tell(Listener::Worn, &[0, thing.as_ptr() as Address, player]);
                vec![Change::Worn(object)]
            }
            (Step::LoseAll, _) => {
                belongings.stacks.clear();
                let event = ThingsEvent { kind: 4, owner: PLAYER, object: 0, count: 0, stack: 0 };
                self.theirs.tell(Listener::Things, &event);
                belongings.hand_over(player, loaded, game);
                vec![Change::NothingLeft]
            }
            (Step::Favorite, Some(object)) => self.favor(object, belongings, random, loaded, player),
            (Step::Perks, _) => {
                ARMOR_FACTOR.store([0.0_f32, 1.0, 1.35, 2.5][random.below(4) as usize].to_bits(), Relaxed);
                if random.below(2) == 0 {
                    self.theirs.tell(Listener::Perks, &[0, PLAYER]);
                } else {
                    // The entry of a perk, whose fifth function says of which kind it is. Those of kind 1 do not count.
                    let entry = [vec![kind_of_entry as *const () as usize; 8].leak().as_ptr() as usize];
                    self.theirs.tell(Listener::Entries, &[PLAYER as usize, entry.as_ptr() as usize]);
                }
                vec![Change::Perks]
            }
            (Step::Difficulty, _) => {
                self.theirs.tell(Listener::Difficulty, &[0_u64; 2]);
                vec![Change::Difficulty]
            }
            (Step::Look, _) => self.look(random, loaded),
            (Step::Holotape, _) => {
                /// Where the player has the holotape that is in the Pip-Boy.
                const HOLOTAPE: usize = 0xa40;
                PLAYS_HOLOTAPE.store(random.below(2) == 0, Relaxed);
                write(player, HOLOTAPE, 1_usize);
                self.theirs.tell(Listener::Holotape, &[0_u64; 2]);
                vec![]
            }
            (Step::Sort, _) => {
                let by = random.below(7);
                self.theirs.sort(by);
                let sorting = [
                    SortBy::Name,
                    SortBy::Damage,
                    SortBy::Rate,
                    SortBy::Range,
                    SortBy::Accuracy,
                    SortBy::Price,
                    SortBy::Weight,
                ][by as usize];
                items::order::sort(&mut self.tree, sorting, &Shelf::new(forms, &belongings.both, vec![]));
                vec![]
            }
            (Step::Lose | Step::Count | Step::Wear | Step::Favorite, None) => vec![],
        }
    }

    /// The player gets something.
    fn get(
        &mut self,
        belongings: &mut Belongings,
        random: &mut Random,
        loaded: &Loaded,
        player: Address,
    ) -> Vec<Change> {
        let (forms, game) = (&loaded.forms, self.theirs.game);
        let kinds = belongings.kinds();
        let object = some_object(random, loaded, belongings);
        belongings.add(object, random, forms);
        belongings.hand_over(player, loaded, game);
        if !hears(belongings, object) {
            belongings.stacks.retain(|(other, _)| *other != object);
            belongings.hand_over(player, loaded, game);
            if !kinds.contains(&object) {
                return vec![];
            }
            // It was there before, so that both have to hear that it is gone.
            belongings.stacks.push((object, Stack::new(1, Default::default())));
            belongings.hand_over(player, loaded, game);
        }
        tell_things(&self.theirs, random.below(2) as u16, object, loaded);
        vec![Change::Thing(object)]
    }

    /// Something becomes a favorite, or is none any more.
    fn favor(
        &mut self,
        object: FormId,
        belongings: &mut Belongings,
        random: &mut Random,
        loaded: &Loaded,
        player: Address,
    ) -> Vec<Change> {
        let game = self.theirs.game;
        for (_, stack) in belongings.stacks.iter_mut().filter(|(other, _)| *other == object) {
            stack.particulars.item.favorite_key = [None, Some(-1), Some(0), Some(7)][random.below(4) as usize];
        }
        belongings.hand_over(player, loaded, game);
        let place = belongings.kinds().iter().position(|other| *other == object).unwrap();
        let theirs = there(game, self.theirs.group());
        let (lines, listed) = (theirs.lines(), theirs.order());
        let is_it = |line: &&&Node| line.whole("formID") == object.0 && listed.contains(&line.number);
        let handle = lines.values().find(is_it);
        if let Some(line) = handle.filter(|_| random.below(2) == 0) {
            self.theirs.tell(Listener::Thing, &[PLAYER, line.whole("HandleID")]);
        } else {
            self.theirs.tell(Listener::Favorites, &[belongings.both.item(place)]);
        }
        vec![Change::Thing(object)]
    }

    /// The player looks for other components.
    fn look(&mut self, random: &mut Random, loaded: &Loaded) -> Vec<Change> {
        let forms = &loaded.forms;
        let before = self.looked_for(forms);
        LOOKS_FOR.store(random.below(50), Relaxed);
        let after = self.looked_for(forms);
        let changed = forms.components.iter().zip(before).zip(after);
        let changed = changed.filter(|((_, before), after)| before != after);
        let changed: Vec<_> = changed.map(|((form, _), after)| (form.id, after)).collect();
        for (component, is_looked_for) in &changed {
            let event = [loaded.address(*component), usize::from(*is_looked_for)];
            self.theirs.tell(Listener::Components, &event);
        }
        changed.into_iter().map(|(component, _)| Change::Tagged(Link::new(component))).collect()
    }

    fn looked_for(&self, forms: &Forms) -> Vec<bool> {
        let both = super::player::Both::new(self.theirs.game);
        let shelf = Shelf::new(forms, &both, vec![]);
        use f4_ui::pipboy::items::Stock;
        forms.components.iter().map(|form| shelf.judge().is_tagged(Link::new(form.id))).collect()
    }
}

/// Lets the player have some things, and fills both lists.
fn begin<'a>(
    belongings: &mut Belongings,
    kinds: u32,
    seed: u32,
    random: &mut Random,
    loaded: &Loaded,
    game: &'a f4_oracle::game::Game,
    player: Address,
) -> Both<'a> {
    let forms = &loaded.forms;
    for _ in 0..kinds {
        let object = some_object(random, loaded, belongings);
        assert!(is_thing(object, forms));
        belongings.add(object, random, forms);
    }
    belongings.hand_over(player, loaded, game);
    let has_loaded_things = random.below(3) == 0;
    HAS_LOADED_THINGS.store(has_loaded_things, Relaxed);
    write(player, 0xd80, usize::from(has_loaded_things));
    PLAYS_HOLOTAPE.store(false, Relaxed);
    ARMOR_FACTOR.store([0.0_f32, 1.35][random.below(2) as usize].to_bits(), Relaxed);

    let mut tree = Tree::default();
    let mut list = Items::new(rules(game, seed), forms);
    let theirs = Theirs::new(game);
    let shelf = Shelf::new(forms, &belongings.both, vec![]);
    list.fill(&mut tree, &shelf, true);
    theirs.fill();
    Both { theirs, tree, list, pairs: HashMap::new(), before: None }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_list_is_the_same_whatever_happens() {
    with_stage(|loaded, game, player| {
        let forms = &loaded.forms;
        let mut seen = Seen::new();
        for seed in 0..rounds(60) {
            let random = &mut Random::new(seed + 1);
            let mut belongings = Belongings::new(game);
            let kinds = random.below(40);
            let mut both = begin(&mut belongings, kinds, seed % 4, random, loaded, game, player);
            both.check(&belongings, forms, &mut seen, &format!("player {seed} at first"));
            for number in 0..25 {
                let step = if random.below(60) == 0 { Step::LoseAll } else { STEPS[random.below(20) as usize] };
                let changes = both.step(step, &mut belongings, random, loaded, player);
                both.theirs.rewrite_cards();
                both.list.update(&mut both.tree, &Shelf::new(forms, &belongings.both, changes));
                both.check(&belongings, forms, &mut seen, &format!("player {seed}, step {number}, {step:?}"));
                *seen.entry(name_of(step)).or_default() += 1;
            }
        }
        game.settings::<f4_ui::items::card::Ratings>(0);
        game.settings::<f4_ui::items::card::Numbers>(0);
        println!("{seen:?}");
        for what in ["left behind", "wrong counts", "right counts", "lose all"] {
            assert!(seen.get(what).is_some_and(|count| *count > 0), "{what} never came up: {seen:?}");
        }
    });
}

fn name_of(step: Step) -> &'static str {
    match step {
        Step::Get => "get",
        Step::Lose => "lose",
        Step::Count => "count",
        Step::Wear => "wear",
        Step::LoseAll => "lose all",
        Step::Favorite => "favorite",
        Step::Perks => "perks",
        Step::Difficulty => "difficulty",
        Step::Look => "look",
        Step::Holotape => "holotape",
        Step::Sort => "sort",
    }
}

/// Where the game has the list of actor values that decide about food in survival mode.
const SURVIVAL_VALUES: usize = 0x1_459d_de48;

#[test]
#[ignore = "needs the game's executable and files"]
fn actor_values_make_the_same_cards_outdated() {
    with_stage(|loaded, game, player| {
        let forms = &loaded.forms;
        let random = &mut Random::new(3);
        let mut belongings = Belongings::new(game);
        let mut both = begin(&mut belongings, 80, 0, random, loaded, game, player);
        let mut seen = Seen::new();
        both.check(&belongings, forms, &mut seen, "at first");
        // In survival mode, a list says which values are about food too.
        let values = game.actor_values();
        let listed: Vec<_> = [3, 50, 90].map(|place: usize| values[place].address).into();
        let list = zeros(0x40);
        write(list, 0x20, listed.as_ptr());
        write(list, 0x30, listed.len() as u32);
        // SAFETY: the game has a pointer there.
        unsafe { *game.global::<Address>(SURVIVAL_VALUES) = list };
        let ids: Vec<_> = listed.iter().map(|value| (ActorValue::TAG, FormId(read(*value, 0x14)))).collect();
        let list = made_up("HC_ActorValueCausesAlchemyItemRepopulateList", &ids, &[], FormId(0x801));

        let mut outdated = 0;
        for (value, is_survival) in values.iter().flat_map(|value| [(value, false), (value, true)]) {
            IS_SURVIVAL.store(is_survival, Relaxed);
            both.theirs.tell(Listener::Values, &[value.address, player]);
            both.theirs.rewrite_cards();
            let id = FormId(read(value.address, 0x14));
            let change = Change::Value(Link::new(id));
            let shelf = Shelf::new(forms, &belongings.both, vec![change]);
            // The list of actor values is not among the forms of the owner that are read here.
            Items::new(rules(game, 0), &list).update(&mut both.tree, &shelf);
            let group = both.tree.group(Group::Inventory);
            let changed = |node: &Node| {
                let sections =
                    SECTIONS.iter().filter(|name| node.member(name).is_some_and(|section| section.is_changed));
                sections.copied().collect::<Vec<_>>()
            };
            let (here, there) = (changed(&ours(&both.tree, group)), changed(&there(game, both.theirs.group())));
            assert_eq!(here, there, "{id}, in survival mode: {is_survival}");
            outdated += here.len();
            // What another list wrote has other comparisons, and ammunition only weighs something in survival mode.
            IS_SURVIVAL.store(false, Relaxed);
            both.theirs.tell(Listener::Difficulty, &[0_u64; 2]);
            both.theirs.rewrite_cards();
            both.list.update(&mut both.tree, &Shelf::new(forms, &belongings.both, vec![Change::Difficulty]));
            both.check(&belongings, forms, &mut seen, &format!("{id}"));
        }
        // SAFETY: as above.
        unsafe { *game.global::<Address>(SURVIVAL_VALUES) = 0 };
        assert_eq!(
            outdated,
            2 * 3 + 3,
            "two values are about weapons, one about food, and three more in survival mode"
        );
    });
}

/// What the player wears below armor, and the figure, for all armor of the owner.
#[test]
#[ignore = "needs the game's executable and files"]
fn all_armor_is_worn_in_the_same_places() {
    with_stage(|loaded, game, player| {
        let forms = &loaded.forms;
        let mut kinds = BTreeSet::new();
        let frame = default_object("PowerArmorFrameKeyword_DO", forms).map(Link::new);
        for armor in forms.armor.iter() {
            let covered = call!(game, 0x1_40c0_a960, fn(Address) -> u32, loaded.address(armor.id));
            assert_eq!(items::body::covered_places(Object::Armor(armor), frame), covered as usize, "{}", armor.id);
            let mut belongings = Belongings::new(game);
            let marks = Marks::from_bits_retain(1);
            belongings.stacks.push((armor.id, Stack { count: 1, marks, particulars: Default::default() }));
            belongings.hand_over(player, loaded, game);
            let random = &mut Random::new(1);
            let mut both = begin(&mut belongings, 0, 0, random, loaded, game, player);
            both.check(&belongings, forms, &mut Seen::new(), &armor.id.to_string());
            let group = both.tree.group(Group::Inventory);
            let underwear = both.tree.member(group, Name::new("UnderwearType")).unwrap();
            kinds.insert(shown(both.tree.value(underwear).unwrap()));
        }
        assert_eq!(kinds.len(), 3, "{kinds:?}");
    });
}

/// The picture among favorites and everything else that a line has, for all things of the owner, and their cards.
#[test]
#[ignore = "needs the game's executable and files"]
fn all_things_have_the_same_line() {
    with_stage(|loaded, game, player| {
        let forms = &loaded.forms;
        let all = [
            forms.weapons.iter().map(|form| form.id).collect::<Vec<_>>(),
            forms.ingestibles.iter().map(|form| form.id).collect(),
            forms.ammo.iter().map(|form| form.id).collect(),
            forms.misc_items.iter().map(|form| form.id).collect(),
            forms.books.iter().map(|form| form.id).collect(),
            forms.keys.iter().map(|form| form.id).collect(),
            forms.holotapes.iter().map(|form| form.id).collect(),
        ]
        .concat();
        let mut icons = BTreeSet::new();
        for (seed, objects) in all.chunks(60).enumerate() {
            let random = &mut Random::new(seed as u32 + 1);
            let mut belongings = Belongings::new(game);
            objects.iter().for_each(|object| belongings.add(*object, random, forms));
            let mut both = begin(&mut belongings, 0, 0, random, loaded, game, player);
            both.check(&belongings, forms, &mut Seen::new(), &format!("from {}", objects[0]));
            let group = both.tree.group(Group::Inventory);
            icons.extend(ours(&both.tree, group).lines().values().map(|line| line.whole("favIconType")));
        }
        println!("{} things, pictures {icons:?}", all.len());
        assert!(icons.len() > 30, "{icons:?}");
    });
}

/// The game counts all things of a kind once for each of its lines, and takes away as many as there are afterwards.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_game_counts_components_wrong() {
    with_stage(|loaded, game, player| {
        let forms = &loaded.forms;
        let junk: Vec<_> = forms
            .misc_items
            .iter()
            .filter(|form| matches!(&form.data.components[..], [(_, 1)]) && form.flags & 4 == 0)
            .filter(|form| form.data.item.title.as_ref().is_some_and(|title| !title.is_empty()))
            .collect();
        let component = junk[0].data.components[0].0;
        let mut same = junk.iter().filter(|form| form.data.components[0].0 == component);
        let (one, other) = (same.next().unwrap().id, same.next().unwrap().id);
        let random = &mut Random::new(1);
        let mut belongings = Belongings::new(game);
        belongings.stacks.push((one, Stack::new(3, Default::default())));
        belongings.stacks.push((other, Stack::new(5, Default::default())));
        let mut both = begin(&mut belongings, 0, 0, random, loaded, game, player);
        let counts = |both: &Both<'_>| {
            let ours = ours(&both.tree, both.tree.group(Group::Inventory));
            let theirs = there(game, both.theirs.group());
            [ours, theirs].map(|group| group.member("InvComponents").unwrap().items()[0].whole("count"))
        };
        assert_eq!(counts(&both), [8, 8]);

        // The player loses two of the three.
        belongings.stacks[0].1.count = 1;
        belongings.hand_over(player, loaded, game);
        tell_things(&both.theirs, 2, one, loaded);
        both.list.update(&mut both.tree, &Shelf::new(forms, &belongings.both, vec![Change::Thing(one)]));
        assert_eq!(counts(&both), [6, 8]);

        // One of them gets a line of its own, as it is worse.
        let mut worn_out = Stack::new(2, Default::default());
        worn_out.particulars.item.set_health(0.5);
        belongings.stacks.push((one, worn_out));
        belongings.hand_over(player, loaded, game);
        tell_things(&both.theirs, 2, one, loaded);
        both.list.update(&mut both.tree, &Shelf::new(forms, &belongings.both, vec![Change::Thing(one)]));
        assert_eq!(counts(&both), [8, 11]);
        assert!(matches!(Object::find(forms, one), Some(Object::Misc(_))));
    });
}

/// When all ammunition of a kind is gone, the game does not say so on the cards of weapons.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_game_keeps_shots_that_are_gone() {
    with_stage(|loaded, game, player| {
        let forms = &loaded.forms;
        let is_shown = |weapon: &&f4_forms::Form<f4_forms::equipment::Weapon>| {
            weapon.flags & 4 == 0 && weapon.data.equipment.title.as_ref().is_some_and(|title| !title.is_empty())
        };
        let shot = |weapon: &f4_forms::Form<f4_forms::equipment::Weapon>| {
            let ammo = forms.ammo.get(weapon.data.stats.ammo?.id)?;
            let can_be_had = ammo.data.flags & f4_forms::equipment::Ammo::IS_NOT_PLAYABLE == 0;
            can_be_had.then_some((weapon.id, ammo.id, ammo.data.short_title.clone()?))
        };
        let (weapon, ammo, title) = forms.weapons.iter().filter(is_shown).find_map(shot).unwrap();
        let random = &mut Random::new(1);
        let mut belongings = Belongings::new(game);
        belongings.stacks.push((weapon, Stack::new(1, Default::default())));
        belongings.stacks.push((ammo, Stack::new(33, Default::default())));
        let mut both = begin(&mut belongings, 0, 0, random, loaded, game, player);
        both.step(Step::Holotape, &mut belongings, random, loaded, player);
        HAS_LOADED_THINGS.store(false, Relaxed);
        write(player, 0xd80, 0_usize);
        let shots = |both: &Both<'_>| {
            let ours = ours(&both.tree, both.tree.group(Group::Inventory));
            let theirs = there(game, both.theirs.group());
            [ours, theirs].map(|group| {
                let card = group.member("43").unwrap().items()[0].member("itemCardInfoList").unwrap().items().to_vec();
                card.iter().find(|row| row.value("text") == format!("text {title}")).unwrap().whole("value")
            })
        };
        assert_eq!(shots(&both), [33, 33]);
        tell_things(&both.theirs, 3, ammo, loaded);
        belongings.stacks.pop();
        belongings.hand_over(player, loaded, game);
        both.list.update(&mut both.tree, &Shelf::new(forms, &belongings.both, vec![Change::Thing(ammo)]));
        assert_eq!(shots(&both), [0, 33]);
    });
}

/// One thing without anything of its own.
fn bare<'a>(object: Object<'a>, item: &'a Item) -> Thing<'a> {
    Thing {
        object,
        stack: 0,
        count: 1,
        item,
        assembly: None,
        worn: Worn::empty(),
        is_worn_again: false,
        is_temporary: false,
        is_needed_by_quest: false,
        is_safe_from_thieves: false,
        has_reference: false,
        is_loose_part: false,
        name: "".into(),
        weight: 0.0,
        load: 0.0,
        price: 0,
    }
}

/// The picture among favorites, for a thing of each kind that has any two of the labels that decide.
///
/// Few things of the plugins have two of them, and only then does it matter which one comes first.
#[test]
#[ignore = "needs the game's executable and files"]
fn pictures_follow_from_the_labels() {
    with_stage(|loaded, game, _| {
        let forms = &loaded.forms;
        let labels = labels_for_pictures(forms);
        let icons = Icons::find(forms);
        let item = Item::default();
        let mut weapon = forms.weapons.iter().next().unwrap().clone();
        let mut armor = forms.armor.iter().next().unwrap().clone();
        let mut junk = forms.misc_items.iter().next().unwrap().clone();
        // Effects have labels too, so this one has none.
        let food = forms.ingestibles.iter().find(|form| {
            let effects = form.data.magic.effects.iter().filter_map(|effect| forms.get(effect.effect));
            effects.flat_map(|effect| &effect.data.keywords.0).all(|label| !labels.contains(label))
        });
        let mut food = food.unwrap().clone();
        let mut seen = BTreeSet::new();
        for one in &labels {
            for other in &labels {
                let both = vec![*one, *other];
                weapon.data.equipment.keywords.0.clone_from(&both);
                armor.data.equipment.keywords.0.clone_from(&both);
                junk.data.item.keywords.0.clone_from(&both);
                food.data.magic.keywords.0.clone_from(&both);
                let addresses = both.iter().map(|label| loaded.address(label.id)).collect::<Vec<_>>();
                // Each kind of form has its labels in another place.
                let objects = [
                    (Object::Weapon(&weapon), 0x150),
                    (Object::Armor(&armor), 0x208),
                    (Object::Misc(&junk), 0x128),
                    (Object::Ingestible(&food), 0x78),
                ];
                for (object, place) in objects {
                    let form = loaded.address(object.id());
                    let old: (Address, u32) = (read(form, place + 0x10), read(form, place + 0x18));
                    write(form, place + 0x10, addresses.as_ptr());
                    write(form, place + 0x18, 2_u32);
                    // `PipboyInventoryData::GetItemIconID`.
                    let theirs = call!(game, 0x1_40c0_c4a0, fn(Address, Address) -> u32, form, 0);
                    write(form, place + 0x10, old.0);
                    write(form, place + 0x18, old.1);
                    assert_eq!(icons.of(&bare(object, &item), forms), theirs, "{} with {both:?}", object.id());
                    seen.insert(theirs);
                }
            }
        }
        println!("{} labels, pictures {seen:?}", labels.len());
        assert!([10, 11, 3, 4, 41, 44, 45, 47].iter().all(|icon| seen.contains(icon)), "{seen:?}");
    });
}
