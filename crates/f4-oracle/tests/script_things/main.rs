//! What scripts ask and change about things: each function of `ObjectReference` for that gives the same answer as the
//! game's own, and leaves the same behind.
//!
//! The game makes the references, and its own functions fill them. What lies outside of these functions, such as
//! whether somebody is dead, answers both sides alike, and what they do there is written down and compared.

use std::collections::BTreeMap;

use f4_core::random::Random;
use f4_forms::{FormId, Link};
use f4_gameplay::scripts::reference::{self, ObjectReference, activity::PlaceUse, keywords::KeywordChanges};
use f4_save::ReferenceChanges;
use f4_script::{
    Call, Carried, Class, Handle, Natives, Reading, Scripted, Value, ValueType,
    native::{Complaint, Outcome, Severity},
};
use f4_world::{
    Reference, ReferenceKey,
    cells::grid::Place,
    door::Door,
    lock::{Lock, LockLevels},
};
use glam::{Vec2, Vec3};
use proptest::prelude::*;

mod original;
mod plugin;
mod stage;
mod world;

use self::{
    original::{Answer, FUNCTIONS, Object, Original},
    plugin::{BASES, KEYWORDS, LISTS, LOCATIONS, MESSAGES, ROLES, ROOMS},
    stage::with_theirs,
    world::{Item, World},
};

/// Things that the game made, which are in no cell here.
const MADE: [FormId; 3] = [FormId(0xff00_0800), FormId(0xff00_0801), FormId(0xff00_0802)];
/// The one who carries items, and the items with their numbers.
const OWNER: FormId = FormId(0xc03);
const ITEMS: [(u16, FormId); 3] = [(5, BASES[0].1), (2, BASES[0].1), (1, BASES[3].1)];
/// Flags of references: gone for now, and for good.
const DISABLED: u32 = 1 << 11;
const DELETED: u32 = 1 << 5;
const IGNORES_FRIENDLY_HITS: u32 = 1 << 20;

/// Parts of deeds and complaints that are not their first word.
const SAID: [&str; 8] = [
    "attempt made",
    "cannot be modified",
    "cannot be set",
    "change 0",
    "change 2",
    "forced from the base",
    "value of person",
    "was not created",
];

/// The same things here and in the game.
struct Both {
    original: Original,
    ours: World,
    natives: Natives<World>,
    /// Each thing with its place on both sides.
    things: Vec<(FormId, ReferenceKey, Object)>,
    /// The extra data of each item in the game.
    items: Vec<(Carried, Object)>,
    /// What kinds of deeds and complaints came up.
    said: Vec<String>,
}

fn name(text: &str) -> f4_core::name::Name {
    f4_core::name::Name::new(text)
}

impl Both {
    fn new(seed: u32) -> Self {
        let original = Original::new(seed);
        let mut ours = World::new(seed);
        ours.lock_levels = original.game.settings::<LockLevels>(seed);
        let mut natives = Natives::default();
        reference::add_to(&mut natives);
        Self { original, ours, natives, things: Vec::new(), items: Vec::new(), said: Vec::new() }
    }

    /// Adds what is in our world already to that of the game.
    fn add(&mut self, id: FormId) {
        let key = self.ours.key(id);
        let thing = self.ours.references.get(key).unwrap();
        let (base, cell) = (thing.base.unwrap().id, thing.cell);
        let theirs = self.original.add(id, base, self.ours.references.actor(key).is_some());
        if let Some(cell) = cell.filter(|cell| ROOMS.contains(&cell.id)) {
            self.original.set_cell(theirs, cell.id);
        }
        self.things.push((id, key, theirs));
    }

    fn theirs(&self, id: FormId) -> Object {
        self.things.iter().find(|thing| thing.0 == id).unwrap().2
    }

    /// The room with a thing for each base, things that the game made, and items, all in a random state.
    fn in_room(seed: u32, random: &mut Random) -> Self {
        let mut both = Self::new(seed);
        both.ours.enter(Some(ROOMS[0]), Vec2::ZERO);
        for (id, base) in MADE.into_iter().zip([0, 2, 6]) {
            let mut made = Reference::object(id);
            made.base = Some(Link::new(BASES[base].1));
            both.ours.references.add(made).unwrap();
        }
        plugin::things().map(|(id, _)| id).chain(MADE).for_each(|id| both.add(id));

        for place in 0..both.things.len() {
            both.prepare(place, random);
        }
        // Both doors of a pair, and a third that is none.
        for (from, to) in [(1, 2), (2, 1), (3, 4)] {
            let (from, to) = (both.things[from], both.things[to]);
            both.original.lead(from.2, to.2);
            let cell = ROOMS[usize::from(to.1 == both.things[2].1)];
            both.original.set_cell(to.2, cell);
            both.ours.references.get_mut(to.1).unwrap().cell = Some(Link::new(cell));
            let door =
                Door { other: Some(Link::new(to.0)), position: Vec3::ZERO, angle: Vec3::ZERO, flags: 0, cell: None };
            both.ours.references.set_door(from.1, Some(door));
        }
        both.add_items();
        // Many are linked to the same few, and people to the same one.
        let (count, people) = (both.things.len() as u32, 9..11);
        let links: Vec<_> = (0..20)
            .map(|_| ([count, 3].map(|count| random.below(count) as usize), random.below(3) as usize))
            .chain(people.map(|who| ([who, 0], 1)))
            .collect();
        for ([from, to], keyword) in links {
            let keyword = [None, Some(KEYWORDS[0]), Some(KEYWORDS[1])][keyword];
            let [from, to] = [from, to].map(|place| both.things[place]);
            both.original.link(from.2, to.2, keyword);
            both.ours.references.set_linked(from.1, keyword.map(Link::new), Some(Link::new(to.0)));
        }
        let speaker = world::speaker(&both.ours.side);
        both.original.set_speaker(both.theirs(speaker));
        for list in LISTS {
            let all = [KEYWORDS[1], BASES[7].1, MADE[0]];
            let added: Vec<_> = all.into_iter().filter(|_| random.below(3) == 0).collect();
            both.original.set_added(list, &added);
            both.ours.added.insert(list, added);
        }
        // What is always looked at from the last one back.
        let here = Place::Room(Link::new(ROOMS[0]));
        let contents: Vec<_> = both.ours.cells.contents(here).iter().map(|&key| both.ours.id(key)).collect();
        assert_eq!(contents.len(), BASES.len());
        let contents: Vec<_> = contents.into_iter().map(|id| both.theirs(id)).collect();
        both.original.enter(Some(&contents), &[], &[]);
        both.forget_changes();
        both
    }

    /// Puts something into a random state.
    fn prepare(&mut self, place: usize, random: &mut Random) {
        let (_, key, theirs) = self.things[place];
        let flags = [0, 0, 0, DISABLED, DELETED][random.below(5) as usize];
        self.original.set_flags(theirs, flags);
        let position = Vec3::from_array([0; 3].map(|_| random.below(9) as f32 * 50.0 - 200.0));
        self.original.set_position(theirs, position);
        let thing = self.ours.references.get_mut(key).unwrap();
        thing.flags |= flags;
        thing.position = position;
        if random.below(3) == 0 {
            self.original.set_open(theirs);
            thing.actions |= 1 << 2;
        }
        if random.below(2) == 0 {
            let levels = [0, 25, 26, 50, 75, 100, 251, 252, 253, 254, 255];
            let level = levels[random.below(levels.len() as u32) as usize];
            let (flags, failed_tries) = (random.below(8) as u8, random.below(3));
            self.original.add_lock(theirs, level, flags, failed_tries);
            self.ours.references.extra.locks.insert(key, Lock { level, flags, failed_tries, key: None });
        }
        for role in ROLES {
            if random.below(4) == 0 {
                self.original.add_role(theirs, role);
                let roles = self.ours.references.extra.roles.entry(key).unwrap().or_default();
                roles.kinds.push(Link::new(role));
            }
        }
        // Only earlier ones, as the game never ends if things use each other in a circle.
        let parents: Vec<_> =
            self.things[..place].iter().map(|thing| thing.0).filter(|_| random.below(6) == 0).collect();
        // The game does not ask those of which it only has the number what they are used with.
        let (by_number, by_handle): (Vec<_>, Vec<_>) = parents
            .iter()
            .partition(|&&parent| self.ours.used_with[&self.ours.key(parent)].is_empty() && random.below(2) == 0);
        self.original.use_with(theirs, &by_handle, &by_number);
        self.ours.used_with.insert(key, parents);
        let usages = [PlaceUse::Free, PlaceUse::Expected, PlaceUse::ExpectedGone, PlaceUse::Taken];
        let usage = |random: &mut Random| {
            if random.below(3) > 0 { PlaceUse::Free } else { usages[random.below(4) as usize] }
        };
        let places: Vec<_> = (0..24).filter(|place| [0, 1, 2, 3, 21, 23].contains(place)).collect();
        let places: Vec<_> = places.into_iter().map(|place| (place, usage(random))).collect();
        self.original.set_places(theirs, &places);
        self.ours.places.extend(places.into_iter().map(|(place, usage)| ((key, place), usage)));
    }

    fn add_items(&mut self) {
        let owner = self.theirs(OWNER);
        for (number, base) in ITEMS {
            let item = Carried { owner: OWNER, item: number };
            self.items.push((item, self.original.carry(owner, base, number)));
            self.ours.carry(item, base);
        }
    }

    fn forget_changes(&mut self) {
        for &(_, key, theirs) in &self.things {
            self.ours.references.get_mut(key).unwrap().changes = ReferenceChanges::empty();
            original::write(theirs, 0x488, 0_u32);
        }
    }

    /// Something that a script could give for a parameter of this type: here, and for the game.
    fn argument(&self, kind: &ValueType, random: &mut Random) -> (Value, u64) {
        match kind {
            ValueType::Integer => {
                // The game follows links in a circle for as long as a script says, so this ends at some point.
                let numbers = [0, 1, 2, 3, 5, 21, 23, 100, 128, 129, 400, 70_003, -1, i32::MIN];
                let number = numbers[random.below(numbers.len() as u32) as usize];
                // All whole numbers here have no sign, so the game gets 0 for what is less.
                (Value::Integer(number), number.max(0) as u64)
            }
            ValueType::Number => {
                let numbers =
                    [0.0, 1.0, -1.0, 2.0, 3.0, 4.0, 5.0, 2.5, 100.0, 250.0, 300.5, -3e9, 3e9, f32::INFINITY, f32::NAN];
                let number = numbers[random.below(numbers.len() as u32) as usize];
                (Value::Number(number), number.to_bits().into())
            }
            ValueType::Bool => {
                let truth = random.below(2) == 0;
                (Value::Bool(truth), truth.into())
            }
            ValueType::Text => {
                let text = ["", "Name", "name", "Other"][random.below(4) as usize];
                (Value::Text(text.into()), self.original.text(text))
            }
            ValueType::Object(class) => {
                let forms = self.forms_of(class);
                let none = random.below(5) == 0;
                let form = (!none).then_some(forms[random.below(forms.len() as u32) as usize]);
                let value =
                    form.map_or(Value::None, |form| Value::Object { handle: Handle::Form(form), class: *class });
                (value, form.map_or(0, original::find) as u64)
            }
            _ => panic!("no function here takes {kind:?}"),
        }
    }

    fn forms_of(&self, class: &str) -> Vec<FormId> {
        let references = || self.things.iter().map(|thing| thing.0);
        match class.to_ascii_lowercase().as_str() {
            "objectreference" => references().collect(),
            "keyword" => KEYWORDS.to_vec(),
            "locationreftype" => ROLES.to_vec(),
            "location" => LOCATIONS.to_vec(),
            "message" => MESSAGES.to_vec(),
            "formlist" => LISTS.to_vec(),
            // Health, those that are choices, radiation, conditions, one that scripts may not change, and others.
            "actorvalue" => {
                [724, 724, 700, 701, 703, 705, 737, 880, 880, 880, 881, 760, 702, 880, 880, 881, 881, plugin::CHOICE.0]
                    .map(FormId)
                    .to_vec()
            }
            "form" => {
                let bases = BASES.iter().map(|base| base.1);
                bases.chain(KEYWORDS).chain(ROLES).chain(LISTS).chain(LISTS).chain(references().take(3)).collect()
            }
            _ => panic!("no function here takes a {class}"),
        }
    }

    /// Calls a function on one of the things, as [`call_on`](Self::call_on).
    fn call(&mut self, place: usize, random: &mut Random) -> Answer {
        // People and what the game made can do most, and most is linked to the first thing.
        let count = self.things.len() as u32;
        let thing = match random.below(8) {
            0 => 0,
            1..=3 => BASES.len() as u32 - 2 + random.below(count + 2 - BASES.len() as u32),
            _ => random.below(count),
        };
        self.call_on(thing as usize, place, random)
    }

    /// Calls a function on both sides, with the same things, and compares what came of it. Gives the answer.
    fn call_on(&mut self, thing: usize, place: usize, random: &mut Random) -> Answer {
        let (function, address) = FUNCTIONS[place];
        let class = name(ObjectReference::NAME);
        let native = self.natives.get(class, name(function)).unwrap_or_else(|| panic!("{function} is missing"));
        let (id, _, theirs) = self.things[thing];
        let mut handle = Handle::Form(id);
        let receiver = if native.receiver() == Some(Reading::MaybeCarried) {
            // A reference, who carries the item, and its number.
            let mut thing = [theirs, 0, 0];
            if random.below(3) == 0 {
                let (Carried { owner, mut item }, _) = self.items[random.below(3) as usize];
                // One that is not there any more.
                item += u16::from(random.below(8) == 0) * 10;
                handle = Handle::Item { owner, item };
                thing = [0, self.theirs(owner), item.into()];
            }
            Box::leak(Box::new(thing)).as_ptr().expose_provenance() as u64
        } else {
            theirs as u64
        };
        let arguments: Vec<_> = native.parameters().iter().map(|kind| self.argument(kind, random)).collect();
        let (ours, theirs): (Vec<_>, Vec<_>) = arguments.into_iter().unzip();
        let context = format!("{function} on {handle:?} with {ours:?}");
        if function == "SetLinkedRef" && self.confuses_links(id, &ours[1]) {
            return Answer::Nothing;
        }
        let theirs = self.original.call(address, receiver, &theirs, native.result());

        let mut complaints = Vec::new();
        let script = Scripted { handle: Some(handle), class };
        let outcome = native.call(&mut Call::new(stack(), &mut complaints), &mut self.ours, Some(script), ours);
        let Ok(Outcome::Done(answer)) = outcome else { panic!("{context}: {outcome:?}") };
        let ours = answer_of(answer, native.result());
        assert_eq!(ours, theirs, "{context}");
        self.ours.side.complaints.extend(complaints.into_iter().map(|Complaint { severity, text, .. }| {
            let severity = match severity {
                Severity::Info => 0,
                Severity::Warning => 1,
                Severity::Error => 2,
            };
            (severity, text)
        }));
        self.same_deeds(&context);
        self.same_state(&context);
        ours
    }

    /// Whether the game forgets the wrong link if a script sets this one: it looks up the old one among those of aliases
    /// first, and then takes the thing out of what is linked to that. Here, the thing's own link counts.
    fn confuses_links(&self, id: FormId, keyword: &Value) -> bool {
        let keyword = match keyword {
            Value::Object { handle: Handle::Form(keyword), .. } => Some(*keyword),
            _ => None,
        };
        let references = &self.ours.references;
        world::alias_link(&self.ours.side, id, keyword).is_some_and(|other| {
            let is_child = references.extra.links.children(other).iter().any(|child| child.child == id);
            is_child || references.linked(references.key(id).unwrap(), keyword.map(Link::new)).is_some()
        })
    }

    /// Whether both did and said the same, which is forgotten then.
    fn same_deeds(&mut self, context: &str) {
        with_theirs(|theirs| {
            let ours = &mut self.ours.side;
            let said = ours.deeds.iter().chain(ours.complaints.iter().map(|(_, text)| text));
            self.said.extend(said.flat_map(|text| {
                let words = text.split(' ').next().map(str::to_owned);
                words.into_iter().chain(SAID.iter().filter(|said| text.contains(**said)).map(|&said| said.to_owned()))
            }));
            assert_eq!(std::mem::take(&mut ours.deeds), std::mem::take(&mut theirs.deeds), "{context}");
            assert_eq!(std::mem::take(&mut ours.complaints), std::mem::take(&mut theirs.complaints), "{context}");
        });
    }

    /// Whether all things have the same about them.
    fn same_state(&self, context: &str) {
        let Self { original, ours, .. } = self;
        let keywords = |changes: Option<&KeywordChanges>| {
            KEYWORDS.map(|keyword| changes.and_then(|changes| changes.get(Link::new(keyword))))
        };
        let tokens = |item: Option<&f4_world::item::Item>| -> Vec<FormId> {
            let name = item.and_then(|item| item.name.as_ref());
            name.into_iter().flat_map(|name| &name.tokens).map(|(_, form)| form.id).collect()
        };
        for &(id, key, theirs) in &self.things {
            let context = format!("{id} after {context}");
            let thing = ours.references.get(key).unwrap();
            let (marks, extra) = (&ours.marks, original.extra(theirs));
            assert_eq!(thing.changes.bits(), original.changes(theirs), "{context}");
            let flags = IGNORES_FRIENDLY_HITS;
            assert_eq!(thing.flags & flags, original.flags(theirs) & flags, "{context}");
            let theirs_changed = KEYWORDS.map(|keyword| original.keyword_change(extra, keyword));
            assert_eq!(keywords(marks.keywords.get(key)), theirs_changed, "{context}");
            let ignored = marks.ignored_attractions.get(key).map(Vec::as_slice).unwrap_or_default();
            let is_ignored = KEYWORDS.map(|keyword| ignored.contains(&Link::new(keyword)));
            assert_eq!(
                is_ignored,
                KEYWORDS.map(|keyword| original.is_attraction_ignored(theirs, keyword)),
                "{context}"
            );
            assert_eq!(marks.use_texts.get(key).map(|text| text.id), original.use_text(theirs), "{context}");
            assert_eq!(ours.limits.get(&key).copied().unwrap_or_default(), original.limits(theirs), "{context}");
            let lock = ours.references.extra.locks.get(key);
            let lock = lock.map(|lock| (lock.level, lock.flags, lock.failed_tries));
            assert_eq!(lock, original.lock(theirs), "{context}");
            assert_eq!(tokens(ours.references.extra.items.get(key)), original.tokens(extra), "{context}");
        }
        for &(item, extra) in &self.items {
            let Item { particulars, keywords: changes, .. } = &ours.items[&item];
            let theirs = KEYWORDS.map(|keyword| original.keyword_change(extra, keyword));
            assert_eq!(keywords(Some(changes)), theirs, "{item:?} after {context}");
            assert_eq!(tokens(Some(&particulars.item)), original.tokens(extra), "{item:?} after {context}");
        }
        for location in LOCATIONS {
            let special = ours.locations.get(Link::new(location)).map(|state| {
                let record = &ours.forms.locations.get(location).unwrap().data;
                state.special_objects(record).map(|(role, object)| (role.id, object)).collect::<Vec<_>>()
            });
            assert_eq!(special.unwrap_or_default(), original.special(location), "{location} after {context}");
        }
        for cell in ROOMS {
            const PUBLIC: u16 = 1 << 6 | 1 << 9;
            let state = ours.cells.states.get(Link::new(cell)).map_or(0, |state| state.flags);
            assert_eq!(state & PUBLIC, original.cell_flags(cell) & PUBLIC, "{cell} after {context}");
        }
    }
}

fn stack() -> f4_script::StackId {
    f4_script::StackId(7)
}

fn answer_of(value: Value, kind: &ValueType) -> Answer {
    let form = |value: Value| match value {
        Value::None => None,
        Value::Object { handle: Handle::Form(form), .. } => Some(form),
        _ => panic!("{value:?} is no form"),
    };
    match (kind, value) {
        (ValueType::None, Value::None) => Answer::Nothing,
        (_, Value::Integer(number)) => Answer::Whole(number),
        (_, Value::Number(number)) => {
            Answer::Number(if number.is_nan() { f32::NAN.to_bits() } else { number.to_bits() })
        }
        (_, Value::Bool(truth)) => Answer::Bool(truth),
        (ValueType::List(_), Value::List(values)) => Answer::List(values.into_iter().filter_map(form).collect()),
        // An empty one.
        (ValueType::List(_), Value::None) => Answer::List(Vec::new()),
        (_, value) => Answer::Form(form(value)),
    }
}

/// Settings of a test whose cases make objects, which the game never frees.
fn few_cases() -> ProptestConfig {
    let config = ProptestConfig::default();
    if std::env::var_os("PROPTEST_CASES").is_some() { config } else { ProptestConfig { cases: 300, ..config } }
}

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn things_answer_and_change_the_same(seed: u32) {
        let random = &mut Random::new(seed);
        let mut both = Both::in_room(seed, random);
        for _ in 0..80 {
            both.call(random.below(FUNCTIONS.len() as u32) as usize, random);
        }
    }
}

/// Functions that do all that they can only in a few cases.
const RARE: [&str; 13] = [
    "BlockActivation",
    "CountActorsLinkedToMe",
    "CountRefsLinkedToMe",
    "DamageValue",
    "FindAllReferencesOfType",
    "GetActorsLinkedToMe",
    "GetLinkedRefChildren",
    "GetLocRefTypes",
    "GetRefsLinkedToMe",
    "IsFurnitureInUse",
    "IsFurnitureMarkerInUse",
    "IsIgnoringFriendlyHits",
    "SetLocRefType",
];

/// What comes up in many cases, as the function with its answer, or as the first word of a deed.
fn count_answers(cases: u32) -> BTreeMap<String, u32> {
    let mut counts = BTreeMap::new();
    for seed in 0..cases {
        let random = &mut Random::new(seed);
        let mut both = Both::in_room(seed, random);
        for _ in 0..80 {
            // Some do much only rarely.
            let is_rare = |&place: &usize| RARE.contains(&FUNCTIONS[place].0);
            let all = 0..FUNCTIONS.len();
            let choice: Vec<_> = if random.below(2) == 0 { all.filter(is_rare).collect() } else { all.collect() };
            let place = choice[random.below(choice.len() as u32) as usize];
            let answer = match both.call(place, random) {
                Answer::Nothing => "nothing".to_owned(),
                Answer::Whole(number) => number.min(3).to_string(),
                Answer::Number(bits) => if bits == 0 { "0" } else { "a number" }.to_owned(),
                Answer::Bool(truth) => truth.to_string(),
                Answer::Form(form) => if form.is_some() { "a form" } else { "no form" }.to_owned(),
                Answer::List(forms) => format!("{} forms", forms.len().min(2)),
            };
            *counts.entry(format!("{}: {answer}", FUNCTIONS[place].0)).or_default() += 1;
        }
        for deed in both.said {
            *counts.entry(deed).or_default() += 1;
        }
    }
    counts
}

/// The random things and calls are of use only if functions get to all that they can do.
#[test]
#[ignore = "needs the game's executable"]
fn everything_happens() {
    let counts = count_answers(600);
    let yes_or_no = [
        "Activate",
        "HasEffectKeyword",
        "HasKeyword",
        "HasKeywordInFormList",
        "HasLocRefType",
        "IsActivateChild",
        "IsActivationBlocked",
        "IsFurnitureInUse",
        "IsFurnitureMarkerInUse",
        "IsIgnoringFriendlyHits",
        "IsInDialogueWithPlayer",
        "IsLockBroken",
        "IsLocked",
    ];
    let lists = [
        "FindAllReferencesOfType",
        "FindAllReferencesWithKeyword",
        "GetActorsLinkedToMe",
        "GetLinkedRefChain",
        "GetLinkedRefChildren",
        "GetLocRefTypes",
        "GetRefsLinkedToMe",
    ];
    let counted = ["CountActorsLinkedToMe", "CountLinkedRefChain", "CountRefsLinkedToMe"];
    let forms = ["GetBaseObject", "GetCurrentScene", "GetLinkedRef", "GetVoiceType"];
    let said = [
        "Action",
        "Cannot",
        "Limiting",
        "None",
        "activate",
        "animations",
        "attempt made",
        "cannot be modified",
        "cannot be set",
        "change 0",
        "change 2",
        "close",
        "cripple",
        "forced from the base",
        "hurt",
        "last",
        "legs",
        "lock",
        "look",
        "restore",
        "set",
        "stagger",
        "value of person",
        "was not created",
    ];
    let wanted = yes_or_no
        .iter()
        .flat_map(|function| [format!("{function}: true"), format!("{function}: false")])
        .chain(lists.iter().flat_map(|function| [0, 1, 2].map(|count| format!("{function}: {count} forms"))))
        .chain(counted.iter().flat_map(|function| [0, 1].map(|count| format!("{function}: {count}"))))
        .chain(forms.iter().map(|function| format!("{function}: a form")))
        .chain(said.iter().map(|&deed| deed.to_owned()));
    let missing: Vec<_> = wanted.filter(|wanted| !counts.contains_key(wanted)).collect();
    assert!(missing.is_empty(), "{missing:?} of {counts:#?}");
}

proptest! {
    #![proptest_config(few_cases())]

    /// What the game made can be for something in a location, in another one, and for nothing again.
    #[test]
    #[ignore = "needs the game's executable"]
    fn things_get_and_lose_the_same_roles(seed: u32) {
        let random = &mut Random::new(seed);
        let mut both = Both::in_room(seed, random);
        let set = FUNCTIONS.iter().position(|known| known.0 == "SetLocRefType").unwrap();
        for _ in 0..20 {
            both.call_on(BASES.len() + random.below(3) as usize, set, random);
        }
    }

    /// Outside, things are looked for in the squares that one can see, and among what is always there.
    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_is_near_outside(seed: u32) {
        const SQUARES: i32 = 5;
        let random = &mut Random::new(seed);
        let mut both = Both::new(seed);
        both.ours.enter(None, Vec2::ZERO);
        LISTS.into_iter().for_each(|list| both.original.set_added(list, &[]));
        let world = Link::new(plugin::WORLD);
        let there: Vec<_> = plugin::outside().filter(|thing| both.ours.references.key(thing.0).is_some()).collect();
        for &(id, ..) in &there {
            both.add(id);
            let (_, key, theirs) = both.things[both.things.len() - 1];
            both.original.set_position(theirs, both.ours.references.get(key).unwrap().position);
        }
        let is_seen = |[x, y]: [i32; 2]| x.abs() <= SQUARES / 2 && y.abs() <= SQUARES / 2;
        let squares = (0..SQUARES * SQUARES).map(|at| [at / SQUARES, at % SQUARES].map(|at| at - SQUARES / 2));
        let squares: Vec<_> = squares
            .map(|square| {
                let here = both.ours.cells.contents(Place::Square(world, square.map(|at| at as i16)));
                (square, here.iter().map(|&key| both.theirs(both.ours.id(key))).collect())
            })
            .collect();
        let rest: Vec<_> = there.iter().filter(|thing| !is_seen(thing.2)).map(|thing| both.theirs(thing.0)).collect();
        prop_assert!(!rest.is_empty());
        both.original.enter(None, &squares, &rest);

        for (wanted, address) in [(BASES[random.below(9) as usize].1, 0), (LISTS[2], 0), (KEYWORDS[0], 1), (LISTS[1], 1)] {
            let (id, _, theirs) = both.things[random.below(both.things.len() as u32) as usize];
            let radius = [1000.0, 3000.0, 4096.0, 9000.0, 20_000.0, -2000.0, f32::NAN, 1e30][random.below(8) as usize];
            let (function, address) = FUNCTIONS[8 + address];
            let class = name(ObjectReference::NAME);
            let native = both.natives.get(class, name(function)).unwrap();
            let arguments =
                vec![Value::Object { handle: Handle::Form(wanted), class: name("Form") }, Value::Number(radius)];
            let given = [original::find(wanted) as u64, radius.to_bits().into()];
            let theirs = both.original.call(address, theirs as u64, &given, native.result());
            let script = Scripted { handle: Some(Handle::Form(id)), class };
            let mut complaints = Vec::new();
            let call = &mut Call::new(stack(), &mut complaints);
            let Ok(Outcome::Done(ours)) = native.call(call, &mut both.ours, Some(script), arguments) else {
                panic!("{function} takes no time");
            };
            assert_eq!(answer_of(ours, native.result()), theirs, "{function} of {wanted} within {radius} of {id}");
        }
    }
}

/// Scripts can look for things of every kind that the game allows, and of no other.
#[test]
#[ignore = "needs the game's executable"]
fn the_same_kinds_can_be_looked_for() {
    let mut both = Both::in_room(0, &mut Random::new(0));
    let (forms, kinds) = plugin::one_of_each();
    both.ours.forms = forms;
    let class = name(ObjectReference::NAME);
    let native = both.natives.get(class, name("FindAllReferencesOfType")).unwrap();
    let mut allowed = 0;
    for (tag, id) in kinds {
        let Some(form) = both.original.game.create_form(tag) else { continue };
        // Lists stand for what is in them.
        let is_allowed = original::can_be_placed(&both.original.game, form.address) || tag.0 == *b"FLST";
        let arguments = vec![Value::Object { handle: Handle::Form(id), class: name("Form") }, Value::Number(1.0)];
        let script = Scripted { handle: Some(Handle::Form(MADE[0])), class };
        let mut complaints = Vec::new();
        native.call(&mut Call::new(stack(), &mut complaints), &mut both.ours, Some(script), arguments).unwrap();
        assert_eq!(complaints.is_empty(), is_allowed, "{tag:?}");
        allowed += u32::from(is_allowed);
    }
    assert!(allowed > 30, "{allowed}");
}

/// Calls a function of the port alone.
fn ask(world: &mut World, function: &str, thing: FormId, arguments: Vec<Value>) -> Value {
    let mut natives = Natives::default();
    reference::add_to(&mut natives);
    let class = name(ObjectReference::NAME);
    let script = Scripted { handle: Some(Handle::Form(thing)), class };
    let mut complaints = Vec::new();
    let native = natives.get(class, name(function)).unwrap();
    match native.call(&mut Call::new(stack(), &mut complaints), world, Some(script), arguments) {
        Ok(Outcome::Done(answer)) => answer,
        outcome => panic!("{function}: {outcome:?}"),
    }
}

fn thing_value(thing: FormId) -> Value {
    Value::Object { handle: Handle::Form(thing), class: name(ObjectReference::NAME) }
}

/// The game never ends with the first of these, or follows as many links as the script says.
#[test]
fn circles_come_to_an_end() {
    let mut world = World::new(0);
    world.enter(Some(ROOMS[0]), Vec2::ZERO);
    let things: Vec<_> = plugin::things().map(|thing| thing.0).collect();
    let keys: Vec<_> = things.iter().map(|&id| world.key(id)).collect();
    world.used_with.insert(keys[0], vec![things[1]]);
    world.used_with.insert(keys[1], vec![things[0]]);
    let mut is_child = |parent: usize| ask(&mut world, "IsActivateChild", things[parent], vec![thing_value(things[0])]);
    assert_eq!([0, 1, 2].map(&mut is_child), [true, true, false].map(Value::Bool));

    // Three that no alias links: the first leads to the second, and that and the third lead to each other.
    let free: Vec<_> = (0..things.len())
        .filter(|&place| world::alias_link(&world.side, things[place], None).is_none())
        .take(3)
        .collect();
    for [from, to] in [[0, 1], [1, 2], [2, 1]] {
        world.references.set_linked(keys[free[from]], None, Some(Link::new(things[free[to]])));
    }
    let mut after =
        |links| ask(&mut world, "GetNthLinkedRef", things[free[0]], vec![Value::Integer(links), Value::None]);
    let expected = [0, 1, 2, 1, 2, 1].map(|place| thing_value(things[free[place]]));
    assert_eq!([0, 1, 2, 3, 4, i32::MAX].map(&mut after), expected);
}

/// The game looks for the old link among those of aliases first. So it goes on saying that the thing is linked to what
/// its own link led to.
#[test]
fn the_own_link_is_forgotten_although_an_alias_has_one() {
    let mut world = World::new(1);
    world.enter(Some(ROOMS[0]), Vec2::ZERO);
    let things: Vec<_> = plugin::things().map(|thing| thing.0).collect();
    let linked = things.iter().find_map(|&id| Some((id, world::alias_link(&world.side, id, None)?)));
    let (thing, by_alias) = linked.expect("some things are in aliases");
    let others: Vec<_> = things.into_iter().filter(|&id| ![thing, by_alias].contains(&id)).collect();
    for other in &others[..2] {
        ask(&mut world, "SetLinkedRef", thing, vec![thing_value(*other), Value::None]);
        assert_eq!(ask(&mut world, "GetLinkedRef", thing, vec![Value::None]), thing_value(by_alias));
    }
    let mut children = |of| ask(&mut world, "GetLinkedRefChildren", of, vec![Value::None]);
    assert_eq!(children(others[0]), Value::None);
    assert_eq!(children(others[1]), Value::List(vec![thing_value(thing)]));
}

/// What the game does in the place of that.
#[test]
#[ignore = "needs the game's executable"]
fn the_game_forgets_the_wrong_link() {
    const SEED: u32 = 1;
    let mut both = Both::new(SEED);
    both.ours.enter(Some(ROOMS[0]), Vec2::ZERO);
    plugin::things().for_each(|thing| both.add(thing.0));
    let has_alias = |id: &FormId| world::alias_link(&both.ours.side, *id, None);
    let (thing, by_alias) =
        plugin::things().find_map(|(id, _)| Some((id, has_alias(&id)?))).expect("some things are in aliases");
    let others: Vec<_> = plugin::things().map(|other| other.0).filter(|id| ![thing, by_alias].contains(id)).collect();
    let [theirs, old, new] = [thing, others[0], others[1]].map(|id| both.theirs(id));
    both.original.link(theirs, old, None);
    let address = |function| FUNCTIONS.iter().find(|known| known.0 == function).unwrap().1;
    both.original.call(address("SetLinkedRef"), theirs as u64, &[new as u64, 0], &ValueType::None);
    let forms = ValueType::List(Box::new(ValueType::Object(name(ObjectReference::NAME))));
    for other in [old, new] {
        let children = both.original.call(address("GetLinkedRefChildren"), other as u64, &[0], &forms);
        assert_eq!(children, Answer::List(vec![thing]));
    }
}
