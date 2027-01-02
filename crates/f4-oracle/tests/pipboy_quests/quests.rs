//! Quests with their objectives: made-up ones, and those of the owner's plugins. What became of them is made up.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
    ffi::c_void,
    fs, mem,
    time::SystemTime,
};

use f4_core::{name::Name, random::Random};
use f4_formats::plugin::{self, Fields, Item, Items, Tag};
use f4_forms::{
    FormId, FormType, Forms,
    load_order::{Found, LoadOrder},
    quest::Quest,
};
use f4_oracle::{data, game::Game};
use f4_ui::{
    Movie, Value,
    movie::Object,
    pipboy::{
        data::{Group, Source, Tree as ValueTree},
        menu::Part,
        quests::{Course, Follow, Journal, News, Objective, ObjectiveKey, Progress, page::QuestsPage, source::Quests},
    },
};

use super::{
    Address, call,
    engine::Engine,
    leaked_text, locked, make_reference,
    movies::{Movies, member},
    nothing, read, series,
    trees::{Both, Filling, set_global},
    values::{Raw, Store, THEIRS, Tree},
    with_game, write, zeros,
};

const QUESTS: Filling = Filling { group: Group::Quests, fill: 0x1_40c3_5120, empty: 0x1_40c3_5300 };
const SMALL: u8 = 6;
const VERSION: u16 = 131;

/// Quests as both sides have them.
struct Loaded {
    forms: Forms,
    addresses: HashMap<FormId, Address>,
}

/// The number of a quest and the fields that matter here.
type Record = (u32, Vec<u8>);

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &u16::try_from(data.len()).unwrap().to_le_bytes(), data].concat()
}

/// A quest with objectives of which it is often enough to do one.
fn made_up(id: u32, random: &mut Random) -> Record {
    const OR_PREVIOUS: u32 = 1;
    let kind = [0, 1, SMALL, SMALL][random.below(4) as usize];
    let mut data = field(b"DNAM", &[0, 0, 0, 0, 0, 0, 0, 0, kind, 0, 0, 0]);
    if random.below(2) == 0 {
        data.extend(field(b"SNAM", format!("Quest{id}.swf\0").as_bytes()));
    }
    for number in 0..1 + random.below(7) {
        data.extend(field(b"QOBJ", &(number as u16 * 10).to_le_bytes()));
        let flags = if random.below(5) < 3 { OR_PREVIOUS } else { 0 } | random.below(2) << 1;
        data.extend(field(b"FNAM", &flags.to_le_bytes()));
        data.extend(field(b"NNAM", b"Do it\0"));
        for _ in 0..random.below(4) {
            data.extend(field(b"QSTA", &[0; 12]));
        }
    }
    (id, data)
}

/// The quests of a plugin that have objectives, without what is not about these.
fn records(items: Items<'_>, found: &mut Vec<(u32, u16, Vec<u8>)>) {
    for item in items {
        match item.unwrap() {
            Item::Group(group) => records(group.items, found),
            Item::Record(record) if record.tag == Quest::TAG => {
                let data = record.data().unwrap();
                let mut kept = Vec::new();
                let mut has_objectives = false;
                for part in Fields::new(&data).map(Result::unwrap) {
                    match &part.tag.0 {
                        b"DNAM" | b"SNAM" | b"FNAM" | b"QSTA" => kept.extend(field(&part.tag.0, part.data)),
                        b"NNAM" => kept.extend(field(b"NNAM", b"Do it\0")),
                        b"QOBJ" => {
                            has_objectives = true;
                            kept.extend(field(b"QOBJ", part.data));
                        }
                        // The number of the next alias ends the part with objectives.
                        b"ANAM" => break,
                        _ => {}
                    }
                }
                if has_objectives {
                    found.push((record.id, record.version, kept));
                }
            }
            Item::Record(_) => {}
        }
    }
}

impl Loaded {
    /// Lets both read the same records.
    fn new(game: &Game, quests: Vec<(u32, u16, Vec<u8>)>) -> Self {
        const ID: usize = 0x14;
        let numbers = |all: &[u32]| all.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<u8>>();
        let record = |tag: &[u8; 4], flags: u32, id: u32, version: u16, data: &[u8]| {
            [&tag[..], &numbers(&[data.len() as u32, flags, id, 0, version.into()]), data].concat()
        };
        let head = [&1.0_f32.to_le_bytes()[..], &numbers(&[0, 0x800])].concat();
        let mut contents = record(b"TES4", 1, 0, VERSION, &field(b"HEDR", &head));
        let all: Vec<u8> =
            quests.iter().flat_map(|(id, version, data)| record(b"QUST", 0, *id, *version, data)).collect();
        contents.extend([&b"GRUP"[..], &numbers(&[all.len() as u32 + 24]), b"QUST", &[0; 12], &all].concat());

        let header = plugin::read(&contents).unwrap().0;
        let found = Found { name: "MadeUp.esm".to_owned(), written: SystemTime::UNIX_EPOCH, header };
        let order = LoadOrder::new(vec![found], &[], "*MadeUp.esm\n").unwrap();
        let mut forms = Forms::default();
        forms.load(&order.plugins()[0], &contents, None).unwrap();
        let mut addresses = HashMap::new();
        for (id, version, data) in &quests {
            let form = game.load_form_with(Tag(*b"QUST"), 0, *version, data).address;
            write(form, ID, *id);
            // `TESQuest::InitSearchTables`, which the game does after it has read a quest.
            call!(game, 0x1_405e_07d0, fn(Address), form);
            addresses.insert(FormId(*id), form);
        }
        assert_eq!(forms.quests.iter().count(), quests.len());
        Self { forms, addresses }
    }

    fn made_up(game: &Game) -> Self {
        let random = &mut Random::new(3);
        let quests = (1..=120).map(|number| made_up(0x900 + number, random));
        Self::new(game, quests.map(|(id, data)| (id, VERSION, data)).collect())
    }

    /// Those of the main plugin, by their numbers in it.
    fn of_owner(game: &Game) -> Self {
        let mut found = Vec::new();
        let data = fs::read(data::folder().join("Fallout4.esm")).expect("the main plugin");
        records(plugin::read(&data).unwrap().1, &mut found);
        assert!(found.len() > 200, "only {} quests have objectives", found.len());
        Self::new(game, found)
    }

    fn objectives(&self, quest: FormId) -> &[f4_forms::quest::Objective] {
        &self.forms.quests.get(quest).unwrap().data.objectives
    }

    /// The objective of the game.
    fn objective(&self, key: ObjectiveKey) -> Address {
        const OBJECTIVES: usize = 0x118;
        let place = self.objectives(key.quest).iter().position(|objective| objective.number == key.number);
        read(read(self.addresses[&key.quest], OBJECTIVES), place.unwrap() * 8)
    }
}

/// Something that quests lead to, by its number.
type Place = u32;
const PLACES: u32 = 12;
/// The number of the form of the first one.
const FIRST_PLACE: u32 = 0xff00_0100;

/// What became of the quests.
#[derive(Clone, Default)]
struct World {
    loaded: Option<&'static Loaded>,
    journal: Vec<Objective>,
    courses: BTreeMap<FormId, Course>,
    /// Part of all texts, so that they change.
    version: u32,
    /// The targets of objectives that are shown, by their places in the record.
    shown: HashSet<(FormId, u16, usize)>,
    /// What each target leads to. Nothing at all, something that is gone, or something that is there.
    leads_to: HashMap<(FormId, u16, usize), Vec<Option<Place>>>,
    /// Who is where: the same number is the same cell.
    cells: Vec<u32>,
    player: u32,
    is_inside: bool,
    /// What the markers of each place stand at, on the map of the world and on the local one.
    markers: Vec<[Option<Place>; 2]>,
    news: Vec<News>,
}

fn title(quest: FormId, instance: u32, version: u32) -> String {
    // Some have no name.
    if quest.0 % 5 == 0 { String::new() } else { format!("Quest {} {instance} {}", quest.0, version / 4) }
}
fn story(quest: FormId, instance: u32, version: u32) -> String {
    format!("Story {} {instance} {}", quest.0, version / 2)
}
fn task(key: ObjectiveKey, version: u32) -> String {
    let words = "Find it. ".repeat(if key.number % 30 == 20 { 60 } else { 1 });
    format!("{words}{} {} {} {}", key.quest.0, key.number, key.instance, version / 3)
}

impl Journal for World {
    fn forms(&self) -> &Forms {
        &self.loaded.unwrap().forms
    }
    fn objectives(&self) -> Vec<Objective> {
        self.journal.clone()
    }
    fn course(&self, quest: FormId) -> Course {
        self.courses[&quest]
    }
    fn title(&self, quest: FormId, instance: u32) -> String {
        title(quest, instance, self.version)
    }
    fn story(&self, quest: FormId, instance: u32) -> String {
        story(quest, instance, self.version)
    }
    fn task(&self, objective: ObjectiveKey) -> String {
        task(objective, self.version)
    }
    fn targets(&self, key: ObjectiveKey) -> Vec<FormId> {
        let objective = self.loaded.unwrap().objectives(key.quest).iter().find(|it| it.number == key.number).unwrap();
        let places = (0..objective.targets.len()).map(|target| (key.quest, key.number, target));
        let shown = places.filter(|place| self.shown.contains(place));
        let first = |place| self.leads_to.get(&place).and_then(|all| all.first().copied().flatten());
        shown.filter_map(first).map(|place| FormId(FIRST_PLACE + place)).collect()
    }
    fn shares_room(&self, reference: FormId) -> bool {
        self.is_inside && self.cells[(reference.0 - FIRST_PLACE) as usize] == self.player
    }
    fn marker(&self, reference: FormId, is_local: bool) -> Option<FormId> {
        let marker = self.markers[(reference.0 - FIRST_PLACE) as usize][usize::from(is_local)];
        marker.map(|place| FormId(FIRST_PLACE + place))
    }
    fn quest_news(&self) -> &[News] {
        &self.news
    }
}

impl Journal for Engine<World> {
    fn forms(&self) -> &Forms {
        self.world.forms()
    }
    fn objectives(&self) -> Vec<Objective> {
        self.world.objectives()
    }
    fn course(&self, quest: FormId) -> Course {
        self.world.course(quest)
    }
    fn title(&self, quest: FormId, instance: u32) -> String {
        self.world.title(quest, instance)
    }
    fn story(&self, quest: FormId, instance: u32) -> String {
        self.world.story(quest, instance)
    }
    fn task(&self, objective: ObjectiveKey) -> String {
        self.world.task(objective)
    }
    fn targets(&self, objective: ObjectiveKey) -> Vec<FormId> {
        self.world.targets(objective)
    }
    fn shares_room(&self, reference: FormId) -> bool {
        self.world.shares_room(reference)
    }
    fn marker(&self, reference: FormId, is_local: bool) -> Option<FormId> {
        self.world.marker(reference, is_local)
    }
    fn quest_news(&self) -> &[News] {
        self.world.quest_news()
    }
}

impl Follow for Engine<World> {
    fn follow(&mut self, quest: FormId, is_followed: bool) {
        self.world.courses.get_mut(&quest).unwrap().is_followed = is_followed;
        FOLLOWED.with_borrow_mut(|followed| followed.push((quest, is_followed)));
    }
}

thread_local! {
    /// What the stand-ins answer from.
    static WORLD: RefCell<World> = RefCell::default();
    /// Which quests the player decided about.
    static FOLLOWED: RefCell<Vec<(FormId, bool)>> = RefCell::default();
    /// The player and the places in the game, with their handles.
    static SCENE: RefCell<Option<&'static Scene>> = const { RefCell::new(None) };
}

// The game's side.

struct Scene {
    player: Address,
    places: Vec<(Address, u32)>,
    cells: Vec<Address>,
}

mod place {
    /// Of all forms.
    pub const ID: usize = 0x14;
    /// Of a reference.
    pub const CELL: usize = 0xb8;
    /// Of the player.
    pub const JOURNAL: usize = 0x7d8;
    /// Of a quest.
    pub const INSTANCE: usize = 0x50;
    pub const FLAGS: usize = 0xf4;
    /// Of an objective.
    pub const TARGETS: usize = 0x10;
    /// Of a target.
    pub const LEADS_TO: usize = 0x20;
    pub const LEADS_TO_COUNT: usize = 0x30;
    /// Of what it leads to.
    pub const REFERENCE: usize = 0x50;
}

const CELLS: u32 = 3;

impl Scene {
    fn of(game: &Game) -> &'static Self {
        if let Some(scene) = SCENE.with_borrow(|scene| *scene) {
            return scene;
        }
        let player = zeros(0x1000);
        let places = (0..PLACES).map(|number| make_reference(game, FIRST_PLACE + number));
        let scene = Box::leak(Box::new(Self {
            player,
            places: places.collect(),
            cells: (0..CELLS).map(|_| zeros(0x100)).collect(),
        }));
        SCENE.set(Some(scene));
        scene
    }

    /// Lets the game have what the world has.
    fn take_over(&self, game: &Game, world: &World) {
        const IS_ROOM: usize = 0x40;
        set_global(game, 0x1_45aa_4388, self.player);
        self.cells.iter().for_each(|cell| write(*cell, IS_ROOM, world.is_inside));
        write(self.player, place::CELL, self.cells[world.player as usize]);
        for ((reference, _), cell) in self.places.iter().zip(&world.cells) {
            write(*reference, place::CELL, self.cells[*cell as usize]);
        }
        let loaded = world.loaded.unwrap();
        for (quest, course) in &world.courses {
            const IS_RUNNING: u16 = 1;
            const IS_COMPLETED: u16 = 1 << 1;
            const IS_FOLLOWED: u16 = 1 << 11;
            let address = loaded.addresses[quest];
            let bits = [
                (course.is_running, IS_RUNNING),
                (course.is_completed, IS_COMPLETED),
                (course.is_followed, IS_FOLLOWED),
            ];
            let flags = bits.iter().filter(|(is, _)| *is).fold(0, |flags, (_, bit)| flags | bit);
            write(address, place::FLAGS, flags);
            write(address, place::INSTANCE, course.instance);
        }
        let objectives: &[Shown] = world.journal.iter().map(|it| Shown::new(it, loaded)).collect::<Vec<_>>().leak();
        write(self.player, place::JOURNAL, objectives.as_ptr());
        write(self.player, place::JOURNAL + 0x10, objectives.len() as u32);
    }

    /// Lets the targets of a quest lead to what they do in the world.
    fn set_targets(&self, world: &World, quest: FormId) {
        let loaded = world.loaded.unwrap();
        for objective in loaded.objectives(quest) {
            let key = ObjectiveKey { quest, instance: 0, number: objective.number };
            for target in 0..objective.targets.len() {
                let address: Address = read(read(loaded.objective(key), place::TARGETS), target * 8);
                let none = Vec::new();
                let all = world.leads_to.get(&(quest, objective.number, target)).unwrap_or(&none);
                let data = all.iter().map(|lead| {
                    let data = zeros(0x60);
                    write(data, place::REFERENCE, lead.map_or(0, |place| self.places[place as usize].1));
                    data
                });
                let data: &[Address] = data.collect::<Vec<_>>().leak();
                write(address, place::LEADS_TO, data.as_ptr());
                write(address, place::LEADS_TO_COUNT, data.len() as u32);
            }
        }
    }
}

/// `BGSInstancedQuestObjective`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Shown {
    objective: Address,
    instance: u32,
    state: u32,
}

impl Shown {
    fn new(objective: &Objective, loaded: &Loaded) -> Self {
        let state = match (objective.progress, objective.is_displayed) {
            (Progress::Open, false) => 0,
            (Progress::Open, true) => 1,
            (Progress::Done, false) => 2,
            (Progress::Done, true) => 3,
            (Progress::Failed, false) => 4,
            (Progress::Failed, true) => 5,
        };
        Self { objective: loaded.objective(objective.key), instance: objective.key.instance, state }
    }
}

fn id_of(form: Address) -> FormId {
    FormId(read(form, place::ID))
}

/// Puts text into a `BSString` of the game.
fn set_text(string: Address, text: &str) {
    type Set = unsafe extern "win64" fn(Address, Address, u32) -> bool;
    // SAFETY: `BSString::Set` has this signature, and the game is loaded, as it calls the stand-ins.
    unsafe { mem::transmute::<usize, Set>(0x1_4004_4040)(string, leaked_text(text), 0) };
}

fn version() -> u32 {
    WORLD.with_borrow(|world| world.version)
}

/// `BGSQuestInstanceText::ParseString`, which only the name of a quest still goes through.
extern "win64" fn complete_title(string: Address, quest: Address, instance: u32) {
    set_text(string, &title(id_of(quest), instance, version()));
}
/// `TESQuest::GetJournalTextForInstance`.
extern "win64" fn story_then(quest: Address, string: Address, instance: u32) {
    set_text(string, &story(id_of(quest), instance, version()));
}
/// `TESQuest::GetCurrentJournalText`.
extern "win64" fn story_now(quest: Address, string: Address) {
    set_text(string, &story(id_of(quest), read(quest, place::INSTANCE), version()));
}
/// `BGSInstancedQuestObjective::GetDisplayText`.
extern "win64" fn text_of_task(shown: &Shown, string: Address) {
    const QUEST: usize = 8;
    const NUMBER: usize = 0x1c;
    let quest = id_of(read(shown.objective, QUEST));
    let key = ObjectiveKey { quest, instance: shown.instance, number: read(shown.objective, NUMBER) };
    set_text(string, &task(key, version()));
}

/// `PlayerCharacter::GetQuestTargetArray`.
extern "win64" fn targets_of(_: Address, quest: &Address, list: &mut Address) -> bool {
    let id = id_of(*quest);
    let targets = WORLD.with_borrow(|world| {
        let loaded = world.loaded.unwrap();
        let address = |number: u16, target: usize| -> Address {
            let objective = loaded.objective(ObjectiveKey { quest: id, instance: 0, number });
            read(read(objective, place::TARGETS), target * 8)
        };
        let shown = world.shown.iter().filter(|(quest, ..)| *quest == id);
        shown.map(|(_, number, target)| address(*number, *target)).collect::<Vec<Address>>()
    });
    if targets.is_empty() {
        return false;
    }
    *list = zeros(0x18);
    write(*list, 0x10, targets.len() as u32);
    write(*list, 0, targets.leak().as_ptr());
    true
}

/// `MapMarker::GetTrackingRef`. The game wants to know whether it is for the local map.
extern "win64" fn marker_of(to: &mut u32, handle: &u32, _: Address, is_local: u32, is_checked: bool) -> Address {
    assert!(is_checked && is_local < 2);
    let places = &SCENE.with_borrow(|scene| *scene).unwrap().places;
    let target = places.iter().position(|(_, other)| other == handle);
    let marker = WORLD.with_borrow(|world| target.and_then(|target| world.markers[target][is_local as usize]));
    *to = marker.map_or(0, |marker| places[marker as usize].1);
    std::ptr::from_mut(to).expose_provenance()
}

/// `TESForm::GetFormByNumericID`.
extern "win64" fn find_form(id: u32) -> Address {
    WORLD.with_borrow(|world| world.loaded.and_then(|loaded| loaded.addresses.get(&FormId(id)).copied()).unwrap_or(0))
}

/// `TESQuest::SetActive`.
extern "win64" fn follow(quest: Address, is_followed: bool) {
    FOLLOWED.with_borrow_mut(|followed| followed.push((id_of(quest), is_followed)));
}

fn stand_ins() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_4057_5430, complete_title as *const c_void),
        (0x1_405d_d7e0, story_then as *const c_void),
        (0x1_405d_d770, story_now as *const c_void),
        (0x1_4056_84f0, text_of_task as *const c_void),
        (0x1_40ea_4cf0, targets_of as *const c_void),
        (0x1_40af_8790, marker_of as *const c_void),
        (0x1_4015_2c90, find_form as *const c_void),
        (0x1_405d_6ac0, follow as *const c_void),
        // Listening to quests and to the player's journal.
        (0x1_40e9_7310, nothing as *const c_void),
        (0x1_405d_4190, nothing as *const c_void),
    ]
}

// What happens.

fn one_in(random: &mut Random, times: u32) -> bool {
    random.below(times) == 0
}

fn pick<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize]
}

/// An event of the game: of the journal with an objective, or of a quest.
#[derive(Clone, Copy, Debug)]
enum Told {
    Journal(u32, ObjectiveKey),
    Quest(u32, FormId),
}

impl World {
    fn new(loaded: &'static Loaded, random: &mut Random) -> Self {
        let all: Vec<FormId> = loaded.forms.quests.iter().map(|quest| quest.id).collect();
        let quests: HashSet<FormId> = (0..6).map(|_| pick(random, &all)).collect();
        let mut world = Self { loaded: Some(loaded), ..Self::default() };
        let mut quests: Vec<FormId> = quests.into_iter().collect();
        quests.sort_unstable();
        for quest in quests {
            let course = Course { instance: 1 + random.below(2), is_running: !one_in(random, 4), ..Course::default() };
            world.courses.insert(quest, course);
            for objective in loaded.objectives(quest) {
                for target in 0..objective.targets.len() {
                    let place = (quest, objective.number, target);
                    let lead = |random: &mut Random| (!one_in(random, 5)).then(|| random.below(PLACES));
                    world.leads_to.insert(place, (0..random.below(3)).map(|_| lead(random)).collect());
                }
            }
        }
        world.markers = vec![[None; 2]; PLACES as usize];
        world.cells = vec![0; PLACES as usize];
        world.move_around(random);
        for _ in 0..random.below(12) {
            world.change_objective(random);
        }
        world
    }

    fn move_around(&mut self, random: &mut Random) {
        self.is_inside = one_in(random, 2);
        self.player = random.below(CELLS);
        self.cells.iter_mut().for_each(|cell| *cell = random.below(CELLS));
        for markers in &mut self.markers {
            *markers = [0; 2].map(|_| (!one_in(random, 4)).then(|| random.below(PLACES)));
        }
    }

    fn any_quest(&self, random: &mut Random) -> FormId {
        pick(random, &self.courses.keys().copied().collect::<Vec<_>>())
    }

    /// Lets something become of an objective.
    fn change_objective(&mut self, random: &mut Random) -> Told {
        let quest = self.any_quest(random);
        let number = pick(
            random,
            self.loaded.unwrap().objectives(quest).iter().map(|it| it.number).collect::<Vec<_>>().as_slice(),
        );
        let instance = if one_in(random, 5) { 1 + random.below(2) } else { self.courses[&quest].instance };
        let key = ObjectiveKey { quest, instance, number };
        let progress = pick(random, &[Progress::Open, Progress::Open, Progress::Done, Progress::Failed]);
        let objective = Objective { key, progress, is_displayed: !one_in(random, 8) };
        for target in 0..3 {
            let place = (quest, number, target);
            let _ = if one_in(random, 2) { self.shown.remove(&place) } else { self.show(place) };
        }
        if let Some(known) = self.journal.iter_mut().find(|known| known.key == key) {
            *known = objective;
            return Told::Journal(1, key);
        }
        let place =
            if one_in(random, 2) { self.journal.len() } else { random.below(self.journal.len() as u32 + 1) as usize };
        self.journal.insert(place, objective);
        Told::Journal(0, key)
    }

    /// Shows a target, if there is such a one.
    fn show(&mut self, place: (FormId, u16, usize)) -> bool {
        self.leads_to.contains_key(&place) && self.shown.insert(place)
    }

    /// Lets something happen, and gives what the game tells, if it tells anything.
    fn go_on(&mut self, random: &mut Random) -> Option<Told> {
        self.version += random.below(2);
        if one_in(random, 6) {
            self.move_around(random);
        }
        let quest = self.any_quest(random);
        let course = self.courses.get_mut(&quest).unwrap();
        match random.below(20) {
            0 => {
                course.is_completed = !one_in(random, 3);
                Some(Told::Quest(1, quest))
            }
            1..3 => {
                course.is_followed = !course.is_followed;
                Some(Told::Quest(0, quest))
            }
            3 => Some(Told::Quest(2, quest)),
            4 => {
                // The quest begins anew, and nobody is told.
                *course = Course { instance: 3 - course.instance, is_running: true, ..*course };
                None
            }
            5 if !self.journal.is_empty() => {
                let key = pick(random, &self.journal).key;
                self.journal.retain(|other| (other.key.quest, other.key.instance) != (key.quest, key.instance));
                Some(Told::Journal(2, key))
            }
            6..8 if !self.journal.is_empty() => {
                let key = pick(random, &self.journal).key;
                self.shown.retain(|place| place.0 != key.quest || place.1 % 20 == 0);
                Some(Told::Journal(3 + random.below(2), key))
            }
            _ => Some(self.change_objective(random)),
        }
    }
}

impl Told {
    fn news(self) -> News {
        match self {
            Self::Journal(0 | 1, key) => News::Objective(key),
            Self::Journal(2, key) => News::Dropped { quest: key.quest, instance: key.instance },
            Self::Journal(_, key) => News::Targets(key),
            Self::Quest(0, quest) => News::Followed(quest),
            Self::Quest(1, quest) => News::Completed(quest),
            Self::Quest(_, quest) => News::Story(quest),
        }
    }

    /// Tells the game. `before` has the journal with what is not in it any more.
    fn tell(self, both: &Both<'_, Quests>, world: &World, before: &[Objective]) {
        let loaded = world.loaded.unwrap();
        match self {
            Self::Journal(kind, key) => {
                let known = world.journal.iter().chain(before).find(|objective| objective.key == key);
                let shown = Shown::new(known.expect("an objective of the journal"), loaded);
                both.tell(0x98, 0x1_40c3_5420, &(u64::from(kind), &raw const shown));
            }
            Self::Quest(kind, quest) => {
                both.tell(0xa0, 0x1_40c3_5640, &(u64::from(kind), loaded.addresses[&quest]));
            }
        }
    }
}

/// Lets both pages list the objectives of each quest in the movie, and gives how many there are, and how many of them
/// stand for several.
fn compare_objectives(
    game: &Game,
    both: &mut Both<'_, Quests>,
    world: &World,
    quests: &[Tree],
    when: &str,
) -> [usize; 2] {
    let mut counts = [0; 2];
    let mut engine = Engine::new(world.clone());
    engine.pipboy.tree = mem::take(&mut both.tree);
    for quest in quests {
        let ask = |store: &mut Store| -> [Object; 3] {
            let object = |store: &mut Store| store.create_object(None).object().unwrap().clone();
            let (chosen, menu) = (object(store), object(store));
            for name in ["formID", "instance", "type"] {
                let Tree::Unsigned(number) = *member(quest, name) else { panic!("no {name}") };
                store.set_member(&chosen, name, number.into());
            }
            let list = store.create_array(&["old".into()]).object().unwrap().clone();
            [list, chosen, menu]
        };
        let mut store = Store::new();
        let objects = ask(&mut store);
        let list = objects[0].number();
        let arguments = objects.map(Value::Object);
        let answer = engine.reach(&mut store, |reach| QuestsPage.call("onQuestSelection", &arguments, reach));
        assert_eq!((answer, &store.log[..]), (Value::Undefined, &["onObjectivesReady []".to_owned()][..]));
        let objects = ask(&mut locked(&THEIRS));
        let [their_list, their_quest, their_menu] =
            objects.clone().map(|object| Raw::of_object(object.number() as usize));
        locked(&THEIRS).log.clear();
        call!(game, 0x1_40b9_9680, fn(Address, &Raw, &Raw, &Raw), 0, &their_list, &their_quest, &their_menu);
        let theirs = locked(&THEIRS);
        assert_eq!(store.object(list), theirs.object(objects[0].number()), "objectives {when}");
        assert_eq!(theirs.log, ["onObjectivesReady []"]);
        let Tree::List(lines) = store.object(list) else { panic!("no list") };
        counts[0] += lines.len();
        let is_joined = |line: &&Tree| matches!(member(line, "text"), Tree::Text(text) if text.contains(" OR "));
        counts[1] += lines.iter().filter(is_joined).count();
    }
    both.tree = engine.pipboy.tree;
    counts
}

fn live(game: &Game, loaded: &'static Loaded, seed: u32, number_of_series: u32) {
    let random = &mut Random::new(seed);
    let mut counts = BTreeMap::<&str, usize>::new();
    for number in 0..number_of_series {
        let mut world = World::new(loaded, random);
        let scene = Scene::of(game);
        world.courses.keys().for_each(|quest| scene.set_targets(&world, *quest));
        scene.take_over(game, &world);
        WORLD.set(world.clone());
        let mut both = Both::new(game, QUESTS, Quests::default());
        let mut movies = Movies::new("QuestsList");
        both.fill(&world);
        both.compare(&format!("at the start of series {number}"));
        for step in 0..40 {
            if one_in(random, 3) {
                both.take_changes();
            }
            let before = world.journal.clone();
            let told = world.go_on(random);
            world.news = told.iter().map(|told| told.news()).collect();
            scene.take_over(game, &world);
            WORLD.set(world.clone());
            both.update(&world);
            if let Some(told) = told {
                told.tell(&both, &world, &before);
            }
            let when = format!("after {told:?} in step {step} of series {number}");
            both.compare(&when);
            QuestsPage::write(&both.tree, &movies.info, &mut movies.ours);
            movies.show(game, 0x1_40b9_9570);
            let quests = movies.compare(&when);
            if step % 4 == 0 {
                let [lines, joined] = compare_objectives(game, &mut both, &world, &quests, &when);
                *counts.entry("lines").or_default() += lines;
                *counts.entry("joined lines").or_default() += joined;
            }
            *counts.entry("quests").or_default() += quests.len();
            *counts.entry("frames").or_default() += 1;
            let active = quests.iter().filter(|quest| *member(quest, "active") == Tree::Bool(true));
            *counts.entry("followed quests").or_default() += active.count();
        }
    }
    let least = number_of_series as usize / 2;
    for what in ["lines", "joined lines", "quests", "followed quests"] {
        assert!(counts[what] > least, "there are few {what}: {counts:?}");
    }
}

#[test]
#[ignore = "needs the game"]
fn made_up_quests_are_listed_the_same() {
    with_game(&stand_ins(), |game| {
        let loaded = Box::leak(Box::new(Loaded::made_up(game)));
        live(game, loaded, 11, series(250));
    });
}

#[test]
#[ignore = "needs the game and the owner's plugins"]
fn quests_of_the_owner_are_listed_the_same() {
    with_game(&stand_ins(), |game| {
        let loaded = Box::leak(Box::new(Loaded::of_owner(game)));
        live(game, loaded, 13, series(150));
    });
}

/// The function that the movie calls to follow a quest, with quests that are over, others, and numbers of nothing.
#[test]
#[ignore = "needs the game"]
fn the_same_quests_are_followed() {
    with_game(&stand_ins(), |game| {
        let loaded: &'static Loaded = Box::leak(Box::new(Loaded::made_up(game)));
        let random = &mut Random::new(17);
        let (mut started, mut ended) = (0, 0);
        for _ in 0..series(2_000) {
            let mut world = World::new(loaded, random);
            for course in world.courses.values_mut() {
                course.is_completed = one_in(random, 4);
                course.is_followed = one_in(random, 2);
            }
            Scene::of(game).take_over(game, &world);
            WORLD.set(world.clone());
            let quest = if one_in(random, 10) { FormId(7) } else { world.any_quest(random) };
            let instance = 1 + random.below(2);

            let mut ours = Store::new();
            let ask = |store: &mut Store| {
                let object = store.create_object(None).object().unwrap().clone();
                store.set_member(&object, "formID", quest.0.into());
                store.set_member(&object, "instance", instance.into());
                store.set_member(&object, "type", 0_u32.into());
                object
            };
            let chosen = ask(&mut ours);
            let mut engine = Engine::new(world);
            engine.reach(&mut ours, |reach| {
                assert_eq!(QuestsPage.call("SetQuestActive", &[Value::Object(chosen)], reach), Value::Undefined);
            });
            let our_choice = FOLLOWED.take();
            let chosen = ask(&mut locked(&THEIRS));
            let chosen = Raw::of_object(chosen.number() as usize);
            call!(game, 0x1_40b9_9880, fn(Address, &Raw), 0, &chosen);
            assert_eq!(our_choice, FOLLOWED.take(), "{quest} at its time {instance}");
            match our_choice[..] {
                [(_, true)] => started += 1,
                [(_, false)] => ended += 1,
                _ => {}
            }
        }
        assert!(started > 100 && ended > 100, "{started} began, {ended} ended");
    });
}

/// Where a single objective leads to, as the game's own function for one target after the other says.
#[test]
#[ignore = "needs the game"]
fn objectives_lead_to_the_same() {
    /// `GetQuestTargetInfoFunctor`.
    #[repr(C)]
    struct Search {
        targets: Address,
        is_found: bool,
        form: u32,
    }
    with_game(&stand_ins(), |game| {
        let loaded: &'static Loaded = Box::leak(Box::new(Loaded::made_up(game)));
        let random = &mut Random::new(19);
        let mut counts = [0; 2];
        for _ in 0..series(1_500) {
            let mut world = World::new(loaded, random);
            let Some(mut objective) = world.journal.first().copied() else { continue };
            objective = Objective { progress: Progress::Open, is_displayed: true, ..objective };
            world.journal = vec![objective];
            let scene = Scene::of(game);
            world.courses.keys().for_each(|quest| scene.set_targets(&world, *quest));
            scene.take_over(game, &world);
            WORLD.set(world.clone());

            let (mut tree, name) = (ValueTree::default(), |name| Name::new(name));
            Quests::default().fill(&mut tree, &world, false);
            let list = tree.member(tree.items(tree.group(Group::Quests))[0], name("objectives")).unwrap();
            let found = tree.member(tree.items(list)[0], name("questTargetID"));
            let ours = found.and_then(|entry| tree.value(entry).cloned());

            let address = loaded.objective(objective.key);
            let (mut targets, quest) = (0, loaded.addresses[&objective.key.quest]);
            let mut theirs = None;
            if targets_of(0, &quest, &mut targets) {
                let mut search = Search { targets, is_found: false, form: 0 };
                let count: u32 = read(address, place::TARGETS + 8);
                for target in 0..count as usize {
                    let target: Address = read(read(address, place::TARGETS), target * 8);
                    let goes_on = call!(game, 0x1_40c3_9a60, fn(&mut Search, Address) -> u32, &mut search, target);
                    let is_found = call!(game, 0x1_40c3_a3c0, fn(&Search) -> u8, &search) != 0;
                    assert_eq!(goes_on == 0, is_found, "it stops at the first one");
                    if is_found {
                        theirs = Some(search.form.cast_signed().into());
                        break;
                    }
                }
            }
            counts[usize::from(ours.is_some())] += 1;
            assert_eq!(ours, theirs, "{objective:?}");
        }
        assert!(counts.iter().all(|count| *count > 100), "too few of one kind: {counts:?}");
    });
}
