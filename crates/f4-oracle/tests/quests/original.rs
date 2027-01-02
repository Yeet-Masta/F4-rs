//! The game's own quests, in the made-up world of [`crate::facts`].

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    ffi::{CStr, CString, c_char, c_void},
    fs,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

use f4_formats::plugin::{self, Fields, Header, Item, Items, Record, Tag};
use f4_forms::{
    FormId, FormType, Forms, Link,
    alias::Fill,
    global::Global,
    item::MiscItem,
    keyword::Keyword,
    load_order::{Found, LoadOrder, Plugin},
    person::Person,
    placed::{PlacedObject, PlacedPerson},
    quest::Quest,
    story::{StoryBranch, StoryEvent, StoryQuests},
    world_location::WorldLocation,
};
use f4_gameplay::quests::{
    AliasId, ObjectiveState, Request,
    event::{Event, KINDS, Member, Told},
    request::{Notice, RoleChange},
    world::{PLAYER, PLAYER_PERSON, Status},
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};

use crate::{
    facts::{Facts, Fingerprint, Question, facts, names},
    made_up,
};

pub type Object = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:literal, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
pub(crate) use call;

/// Calls one of the game's functions from within a stand-in, when the game is locked already.
fn function<F: Copy>(address: usize) -> F {
    const { assert!(size_of::<F>() == size_of::<usize>()) };
    // SAFETY: the game is loaded, as it called the stand-in. The callers give the signature of the original.
    unsafe { std::mem::transmute_copy(&address) }
}

pub fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

pub fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { GameForm { address: object }.get(offset) }
}

pub fn array<T: Copy>(object: Object, offset: usize) -> Vec<T> {
    // SAFETY: the callers know that there is such an array.
    unsafe { GameForm { address: object }.array(offset) }
}

pub fn id_of(form: Object) -> FormId {
    FormId(read(form, 0x14))
}

fn maybe_id(form: Object) -> Option<FormId> {
    (form != 0).then(|| id_of(form)).filter(|id| id.0 != 0)
}

/// Memory of the game that is never freed.
fn leak(size: usize) -> Object {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// Where the game has its objects.
#[derive(Debug, Default)]
pub struct Objects {
    pub forms: BTreeMap<FormId, Object>,
    /// The references by their lists of extra data.
    lists: BTreeMap<Object, FormId>,
}

static OBJECTS: LazyLock<Mutex<Objects>> = LazyLock::new(Mutex::default);

pub fn objects() -> MutexGuard<'static, Objects> {
    OBJECTS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn object(id: FormId) -> Object {
    objects().forms.get(&id).copied().unwrap_or(0)
}

/// What the game wanted to happen.
#[derive(Clone, Debug, PartialEq)]
pub enum Log {
    Request(Request),
    /// The experience for a finished quest, in bits.
    Reward(u32),
}

pub static LOG: Mutex<Vec<Log>> = Mutex::new(Vec::new());

fn log(request: Request) {
    LOG.lock().unwrap_or_else(PoisonError::into_inner).push(Log::Request(request));
}

pub fn take_log() -> Vec<Log> {
    std::mem::take(&mut LOG.lock().unwrap_or_else(PoisonError::into_inner))
}

/// The addresses of single objects of which the game has only one.
pub mod place {
    pub const SAVE_LOAD: usize = 0x1_45a7_3360;
    pub const PLAYER: usize = 0x1_45aa_4388;
    pub const PLAYER_HANDLE: usize = 0x1_45aa_4390;
    pub const TELLER: usize = 0x1_458d_0778;
    pub const STORY: usize = 0x1_458d_32f8;
    pub const CALENDAR: usize = 0x1_458d_0ac0;
    pub const DATA: usize = 0x1_458c_f080;
    pub const CELLS: usize = 0x1_45aa_4288;
    pub const PROCESSES: usize = 0x1_458c_ee98;
    pub const KEEPER: usize = 0x1_458d_0888;
    pub const MARKER: usize = 0x1_459d_6f18;
}

// Stand-ins for what the made-up world answers.

extern "win64" fn same_number(_: Object, _: Object) {}

/// The form is in none of the game's lists, so only its flag is set.
extern "win64" fn set_temporary(form: Object) {
    write(form, 0x10, read::<u32>(form, 0x10) | 1 << 14);
}

/// Stands in for the constructor of `Actor`, for somebody who is not loaded. The original throws dice there, for things
/// that quests do not see.
extern "win64" fn make_unloaded(memory: Object, _: bool) -> Object {
    function::<extern "win64" fn(Object) -> Object>(0x1_403e_b590)(memory)
}

extern "win64" fn nothing(_: Object, _: Object, _: Object, _: Object) -> usize {
    0
}

extern "win64" fn yes(_: Object, _: Object, _: Object, _: Object) -> usize {
    1
}

extern "win64" fn find_form(id: u32) -> Object {
    object(FormId(id))
}

extern "win64" fn holds(conditions: Object, asked: Object, _: Object) -> bool {
    /// `ExtraDataList::GetLocation`.
    const PLACE_OF_LIST: usize = 0x1_4009_0360;
    let mut fingerprint = Fingerprint::new();
    let mut item: Object = read(conditions, 0);
    while item != 0 {
        fingerprint.push((read(item, 0x18), read(item, 0x14)));
        item = read(item, 0);
    }
    let [subject, target, quest, event]: [Object; 4] = read(asked, 0);
    let mut question = Question {
        subject: maybe_id(subject),
        place: None,
        target: maybe_id(target),
        quest: maybe_id(quest),
        has_event: event != 0,
    };
    if subject != 0 && question.subject.is_none() {
        let place = function::<extern "win64" fn(Object) -> Object>(PLACE_OF_LIST)(read(subject, 0x100));
        question.place = maybe_id(place);
    }
    facts().answer(&fingerprint, question)
}

fn status(reference: Object) -> Status {
    facts().status(id_of(reference)).unwrap_or_default()
}

extern "win64" fn is_dead(actor: Object, _: bool) -> bool {
    status(actor).contains(Status::DEAD)
}

extern "win64" fn comes_back(actor: Object, _: u32, _: bool) -> bool {
    status(actor).contains(Status::COMES_BACK)
}

extern "win64" fn is_dead_by_number(id: u32) -> bool {
    facts().status(FormId(id)).is_some_and(|status| status.contains(Status::DEAD))
}

extern "win64" fn is_disabled_by_number(id: u32) -> bool {
    facts().status(FormId(id)).is_some_and(|status| status.contains(Status::DISABLED))
}

extern "win64" fn is_destroyed_by_number(id: u32) -> bool {
    facts().status(FormId(id)).is_some_and(|status| status.contains(Status::DESTROYED))
}

/// How many of a kind of people are dead.
extern "win64" fn dead_count(_: Object, person: Object) -> u16 {
    let (person, facts) = (id_of(person), facts());
    let people = facts.places.values().flat_map(|place| &place.people);
    let mut references = people.filter(|known| known.0 == person).map(|known| known.1);
    references.any(|reference| facts.status(reference).is_some_and(|status| status.contains(Status::DEAD))).into()
}

extern "win64" fn unique_actor(person: Object) -> Object {
    let Some(person) = maybe_id(person) else { return 0 };
    let found = {
        let facts = facts();
        let loaded = facts.lists.get("loaded actors").cloned().unwrap_or_default();
        let is_them = |actor: &FormId| facts.references.get(actor).is_some_and(|thing| thing.base == person);
        loaded.into_iter().find(is_them)
    };
    found.map_or(0, object)
}

extern "win64" fn place_of(reference: Object) -> Object {
    let place = facts().references.get(&id_of(reference)).and_then(|thing| thing.place);
    place.map_or(0, object)
}

extern "win64" fn is_cleared(place: Object, _: u32, _: bool) -> bool {
    facts().places.get(&id_of(place)).is_some_and(|place| place.is_cleared)
}

extern "win64" fn days(_: Object) -> f32 {
    facts().days
}

/// Shows a visitor of the game these references.
fn show(visitor: Object, references: &[FormId]) -> u32 {
    /// What looks at one reference for an alias.
    const LOOK: usize = 0x1_405f_02a0;
    for &reference in references {
        function::<extern "win64" fn(Object, Object) -> u32>(LOOK)(visitor, object(reference));
    }
    1
}

fn show_list(visitor: Object, name: &str) -> u32 {
    let list = facts().lists.get(name).cloned().unwrap_or_default();
    show(visitor, &list)
}

extern "win64" fn each_loaded(_: Object, visitor: Object, _: Object) -> u32 {
    show_list(visitor, "loaded")
}

extern "win64" fn each_loaded_actor(_: Object, visitor: Object) -> u32 {
    show_list(visitor, "loaded actors")
}

extern "win64" fn each_persistent(visitor: Object, _: Object, _: Object, _: u32) -> u32 {
    show_list(visitor, "persistent")
}

extern "win64" fn each_actor(_: Object, visitor: Object) -> u32 {
    show_list(visitor, "actors")
}

fn owner_of(list: Object) -> FormId {
    objects().lists.get(&list).copied().unwrap_or_default()
}

extern "win64" fn each_link(list: Object, visitor: Object) -> u32 {
    let links = facts().references.get(&owner_of(list)).map_or(Vec::new(), |thing| thing.links.clone());
    show(visitor, &links)
}

extern "win64" fn each_linked(list: Object, visitor: Object) -> u32 {
    let owner = owner_of(list);
    let linked: Vec<_> = {
        let facts = facts();
        facts.references.iter().filter(|(_, thing)| thing.links.contains(&owner)).map(|(&id, _)| id).collect()
    };
    show(visitor, &linked)
}

// Stand-ins for what quests want to happen.

extern "win64" fn initialized(quest: u32) {
    log(Request::Initialized(FormId(quest)));
}

extern "win64" fn stage_entry(quest: u32, stage: u16, entry: u8, _: Object) {
    log(Request::Entry { quest: FormId(quest), stage, entry });
}

/// The original tells all who listen. Only who tells the story does here.
extern "win64" fn entry_done(quest: u32, stage: u16, entry: u8) {
    function::<extern "win64" fn(Object, u32, u32, u32)>(0x1_407f_afd0)(
        read(place::TELLER, 0),
        quest,
        stage.into(),
        entry.into(),
    );
}

extern "win64" fn started_or_stopped(quest: u32, started: bool, failed: bool) {
    let quest = FormId(quest);
    log(match (started, failed) {
        (true, true) => Request::CouldNotStart(quest),
        (true, false) => Request::Started(quest),
        (false, _) => Request::Stopped(quest),
    });
}

/// What the story wrote into its log: the kind of entry, the quest or node, the node above it, whether the event ends, and
/// two numbers of days.
pub type Note = (u32, FormId, FormId, bool, [u32; 2]);

static STORY: Mutex<Vec<Note>> = Mutex::new(Vec::new());

/// What the story wrote into its log since the last time.
pub fn take_story() -> Vec<Note> {
    std::mem::take(&mut STORY.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Stands in for `BGSStoryManager::AddLogEntry`, which writes nothing if it is not told the event.
extern "win64" fn story_note(
    _: Object,
    kind: u32,
    event: Object,
    form: Object,
    parent: Object,
    ends_event: bool,
    passed: f32,
    needed: f32,
) {
    if event != 0 {
        let note = (kind, id_of(form), id_of(parent), ends_event, [passed.to_bits(), needed.to_bits()]);
        STORY.lock().unwrap_or_else(PoisonError::into_inner).push(note);
    }
}

static PRINTED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Stands in for `ConsoleLog::AddString`.
unsafe extern "win64" fn print(_: Object, line: *const u8) {
    // SAFETY: the game passes a text.
    let line = unsafe { f4_oracle::game::text(line) };
    PRINTED.lock().unwrap_or_else(PoisonError::into_inner).push(line.trim_end_matches('\n').to_owned());
}

extern "win64" fn event_done(event: u32, began: bool) {
    log(Request::EventDone { event, began });
}

extern "win64" fn quest_changed(_: Object, event: Object) {
    let quest = id_of(read(event, 8));
    log(match read::<u32>(event, 0) {
        0 => Request::ActiveChanged(quest),
        1 => Request::StatusChanged(quest),
        2 => Request::StageChanged(quest),
        other => panic!("another change: {other}"),
    });
}

extern "win64" fn quest_counted(_: Object, event: Object) {
    let quest = id_of(read(event, 8));
    log(if read::<u32>(event, 0) == 0 { Request::Completed(quest) } else { Request::Announced(quest) });
}

pub fn objective_state(number: u32) -> ObjectiveState {
    use ObjectiveState::{Completed, CompletedDisplayed, Displayed, Dormant, Failed, FailedDisplayed};
    [Dormant, Displayed, Completed, CompletedDisplayed, Failed, FailedDisplayed][number as usize]
}

/// The quest and the number of an objective.
fn of_objective(objective: Object) -> (FormId, u16) {
    (id_of(read(objective, 8)), read(objective, 0x1c))
}

extern "win64" fn objective_changed(_: Object, event: Object) {
    let [from, to] = read::<[u32; 2]>(event, 0).map(objective_state);
    let (quest, objective) = of_objective(read(event, 8));
    log(Request::ObjectiveChanged { quest, objective, from, to });
}

extern "win64" fn show_started(quest: Object) {
    log(Request::Show { notice: Notice::Started, quest: id_of(quest) });
}

extern "win64" fn show_failed(quest: Object) {
    log(Request::Show { notice: Notice::Failed, quest: id_of(quest) });
}

extern "win64" fn show_completed(quest: Object, _: Object) {
    log(Request::Show { notice: Notice::Completed, quest: id_of(quest) });
}

extern "win64" fn show_objective(objective: Object) {
    let (quest, objective) = of_objective(objective);
    log(Request::Show { notice: Notice::Objective(objective), quest });
}

extern "win64" fn show_objective_completed(objective: Object) {
    let (quest, objective) = of_objective(objective);
    log(Request::Show { notice: Notice::ObjectiveCompleted(objective), quest });
}

extern "win64" fn show_objective_failed(objective: Object) {
    let (quest, objective) = of_objective(objective);
    log(Request::Show { notice: Notice::ObjectiveFailed(objective), quest });
}

extern "win64" fn reward(_: Object, experience: f32, _: bool, _: Object, _: Object) {
    LOG.lock().unwrap_or_else(PoisonError::into_inner).push(Log::Reward(experience.to_bits()));
}

extern "win64" fn keep(_: Object, reference: Object, quest: Object) -> bool {
    log(Request::Keep { quest: id_of(quest), reference: id_of(reference) });
    true
}

extern "win64" fn let_go(_: Object, reference: Object, quest: Object, _: bool) -> bool {
    log(Request::LetGo { quest: id_of(quest), reference: id_of(reference) });
    true
}

extern "win64" fn let_go_of_all(_: Object, references: Object, quest: Object) {
    for handle in array::<u32>(references, 0) {
        log(Request::LetGo { quest: id_of(quest), reference: maybe_id(reference_of(handle)).unwrap_or_default() });
    }
}

/// A reference, and who begins or stops to do something with it. The alias is known from where roles begin and end.
static ROLE: Mutex<Option<AliasId>> = Mutex::new(None);

// Stand-ins for what texts ask about names.

/// Text that the game can keep, as it is never freed.
fn leak_text(text: String) -> *const c_char {
    CString::new(text).unwrap().into_raw()
}

/// The text of a `BSFixedString`.
fn fixed_text(text: Object) -> String {
    let letters = function::<extern "win64" fn(Object) -> *const c_char>(0x1_41b4_1fe0)(text);
    if letters.is_null() {
        return String::new();
    }
    // SAFETY: the game gives text that ends with a zero.
    unsafe { CStr::from_ptr(letters) }.to_string_lossy().into_owned()
}

/// Gives a `BSString` of the game this text.
fn set_text(out: Object, text: &str) {
    let text = CString::new(text).unwrap();
    function::<extern "win64" fn(Object, *const c_char, u32) -> bool>(0x1_4004_4040)(out, text.as_ptr(), 0);
}

/// The global variables by their names in small letters.
pub static VARIABLES: LazyLock<Mutex<BTreeMap<String, FormId>>> = LazyLock::new(Mutex::default);

extern "win64" fn find_by_name(name: *const c_char) -> Object {
    // SAFETY: the game passes text that ends with a zero.
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy().to_ascii_lowercase();
    VARIABLES.lock().unwrap_or_else(PoisonError::into_inner).get(&name).map_or(0, |&id| object(id))
}

extern "win64" fn text_of_form(form: Object, tag: Object) -> *const c_char {
    leak_text(names::of_form(id_of(form), &fixed_text(tag)))
}

extern "win64" fn name_from_message(out: Object, _: Object, form: Object, quest: Object, instance: u32) {
    set_text(out, &names::from_message(maybe_id(form)));
    function::<extern "win64" fn(Object, Object, u32)>(0x1_4057_5430)(out, quest, instance);
}

extern "win64" fn name_now(reference: Object) -> *const c_char {
    leak_text(names::now(id_of(reference)))
}

extern "win64" fn date(tag: Object, days: f32, out: Object) {
    set_text(out, &names::date(&fixed_text(tag), days));
}

/// What the label of the next relationship is that the game asks for.
static LABEL: Mutex<String> = Mutex::new(String::new());

extern "win64" fn relationship(first: Object, second: Object) -> Object {
    let Some((first, second)) = maybe_id(first).zip(maybe_id(second)) else { return 0 };
    *LABEL.lock().unwrap_or_else(PoisonError::into_inner) = names::relationship(first, second);
    static ANY: LazyLock<Object> = LazyLock::new(|| leak(0x100));
    *ANY
}

extern "win64" fn label(_: Object) -> *const c_char {
    leak_text(LABEL.lock().unwrap_or_else(PoisonError::into_inner).clone())
}

extern "win64" fn player_person(_: Object) -> Object {
    object(PLAYER_PERSON)
}

/// Whether a form is somebody, for the game.
pub fn is_person(id: FormId) -> bool {
    const PERSON: u8 = 0x2d;
    let form = object(id);
    form != 0 && read::<u8>(form, 0x1a) == PERSON
}

/// What the original does with a function that is the same for everything that actors do next.
pub const NOT_SEEN: RoleChange = RoleChange::Reconsiders;

fn log_role(reference: Object, change: RoleChange) {
    let alias = ROLE.lock().unwrap_or_else(PoisonError::into_inner).unwrap();
    log(Request::Role { alias, reference: id_of(reference), change });
}

pub fn alias_id(alias: Object) -> AliasId {
    AliasId { quest: id_of(read(alias, 0x10)), number: read(alias, 0x18) }
}

/// Which aliases stand for which references, by their lists of extra data.
static ROLES: Mutex<BTreeSet<(Object, Object)>> = Mutex::new(BTreeSet::new());

/// The original asks this first when a role begins or ends.
extern "win64" fn has_role(list: Object, alias: Object) -> bool {
    *ROLE.lock().unwrap_or_else(PoisonError::into_inner) = Some(alias_id(alias));
    ROLES.lock().unwrap_or_else(PoisonError::into_inner).contains(&(list, alias))
}

extern "win64" fn role_begins(reference: Object, _: Object, alias: Object, _: Object) {
    log_role(reference, RoleChange::Begins);
    ROLES.lock().unwrap_or_else(PoisonError::into_inner).insert((read(reference, 0x100), alias));
}

extern "win64" fn role_ends(reference: Object, alias: Object) {
    log_role(reference, RoleChange::Ends);
    ROLES.lock().unwrap_or_else(PoisonError::into_inner).remove(&(read(reference, 0x100), alias));
}

extern "win64" fn set_rank(actor: Object, faction: Object, rank: i32) {
    let faction = Link::new(id_of(faction));
    log_role(actor, if rank == 0 { RoleChange::Joins(faction) } else { RoleChange::Leaves(faction) });
}

extern "win64" fn add_spell(actor: Object, spell: Object) -> bool {
    log_role(actor, RoleChange::Learns(Link::new(id_of(spell))));
    true
}

extern "win64" fn remove_spell(actor: Object, spell: Object) -> bool {
    log_role(actor, RoleChange::Forgets(Link::new(id_of(spell))));
    true
}

extern "win64" fn add_items(reference: Object, _: Object, _: Object, _: u32) {
    log_role(reference, RoleChange::GetsItems);
}

extern "win64" fn set_name(reference: Object, _: Object, _: Object, _: u32) {
    log_role(reference, RoleChange::GetsName);
}

extern "win64" fn clear_name(list: Object, _: Object, _: Object, _: Object) {
    log_role(object(owner_of(list)), RoleChange::LosesName);
}

/// Stands in for what asks whether nobody says a line of a quest.
extern "win64" fn is_quiet(quest: Object) -> bool {
    !facts().talked_about.contains(&id_of(quest))
}

/// What the next references are that the game makes, which the test has made already.
pub static NEXT_CREATED: Mutex<VecDeque<FormId>> = Mutex::new(VecDeque::new());

extern "win64" fn create_reference(_: Object, handle: &mut u32, _: Object) -> *mut u32 {
    let next = NEXT_CREATED.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
    *handle = next.map_or(0, |next| handle_of(object(next)));
    handle
}

/// Stands in for what loads the references of a quest: it is done when the test says so.
extern "win64" fn start_up(quest: Object) {
    write(quest, 0x2b6, true);
    write(quest, 0xf4, read::<u16>(quest, 0xf4) | 1);
    let task = leak(0x98);
    // Nobody ever has to free it.
    write(task, 8, 1000_u32);
    write(quest, 0x2d0, task);
    for handles in 0..read::<u32>(quest, 0xc8) as usize {
        for handle in handles_at(quest, handles) {
            /// Adds to an array what is not in it.
            const ADD_UNIQUE: usize = 0x1_4021_f080;
            function::<extern "win64" fn(Object, &u32)>(ADD_UNIQUE)(quest + 0x2d8, &handle);
        }
    }
    log(Request::Load(id_of(quest)));
}

/// The references of an alias by its place, as the game holds on to them.
fn handles_at(quest: Object, place: usize) -> Vec<u32> {
    const SIZE: usize = 0x18;
    const IS_INLINE: u32 = 1 << 31;
    let list = read::<Object>(quest, 0xb8) + place * SIZE;
    let items = if read::<u32>(list, 0) & IS_INLINE == 0 { read(list, 8) } else { list + 8 };
    (0..read::<u32>(list, 0x10) as usize).map(|index| read(items, index * 4)).collect()
}

fn reference_of(handle: u32) -> Object {
    let mut reference = 0;
    function::<extern "win64" fn(&u32, &mut Object) -> bool>(0x1_4000_ac90)(&handle, &mut reference);
    if reference != 0 {
        write(reference, 0x28, read::<u32>(reference, 0x28) - 1);
    }
    reference
}

pub fn handle_of(reference: Object) -> u32 {
    let mut handle = 0;
    function::<extern "win64" fn(Object, &mut u32) -> Object>(0x1_4041_1410)(reference, &mut handle);
    handle
}

/// Whether a reference is an actor in the game.
pub fn is_actor(id: FormId) -> bool {
    /// The type of actors.
    const ACTOR: u8 = 0x41;
    let reference = object(id);
    reference != 0 && read::<u8>(reference, 0x1a) == ACTOR
}

/// The places of the made-up world, apart from those that quests name.
pub fn made_up_places() -> impl Iterator<Item = FormId> {
    const PLACES: u32 = 10;
    (0..PLACES).map(|number| FormId(0x0f00_2000 + number))
}

/// Writes an array with these items into an object of the game.
fn write_array<T: Copy>(object: Object, offset: usize, items: &[T]) {
    let count = items.len() as u32;
    let memory = leak(size_of_val(items).max(1));
    for (place, &item) in items.iter().enumerate() {
        write(memory, place * size_of::<T>(), item);
    }
    write(object, offset, memory);
    write(object, offset + 8, count);
    write(object, offset + 0x10, count);
}

/// Lets the objects of the game be as they are in this world.
pub fn enter(world: &Facts) {
    const FLAGS: [(Status, u32); 3] =
        [(Status::DELETED, 1 << 5), (Status::DISABLED, 1 << 11), (Status::DESTROYED, 1 << 23)];
    /// Where the game has all places.
    const PLACES: usize = 0x68 + 107 * 0x18;
    for (&id, thing) in &world.references {
        let reference = object(id);
        let mut flags: u32 = read(reference, 0x10);
        for (status, flag) in FLAGS {
            flags = if thing.status.contains(status) { flags | flag } else { flags & !flag };
        }
        write(reference, 0x10, flags);
        write(reference, 0xd0, thing.position);
        write(reference, 0xe0, object(thing.base));
    }
    for (&id, known) in &world.places {
        let place = object(id);
        write(place, 0x50, known.parent.map_or(0, object));
        write(place, 0x70, known.marker.map_or(0, |marker| handle_of(object(marker))));
        write(place, 0x134, known.is_cleared);
        let keywords: Vec<Object> = known.keywords.iter().map(|&keyword| object(keyword)).collect();
        let list = leak(8 * keywords.len().max(1));
        keywords.iter().enumerate().for_each(|(at, &keyword)| write(list, 8 * at, keyword));
        write(place, 0x40, list);
        write(place, 0x48, keywords.len() as u32);
        let special: Vec<[usize; 3]> =
            known.special.iter().map(|&(meaning, reference)| [object(meaning), reference.0 as usize, 0]).collect();
        write_array(place, 0x80, &special);
        let people: Vec<[usize; 3]> =
            known.people.iter().map(|&(person, reference)| [object(person), reference.0 as usize, 0]).collect();
        write_array(place, 0x98, &people);
    }
    for (&variable, &value) in &world.variables {
        write(object(variable), 0x30, value);
    }
    let places: Vec<Object> = world.places.keys().map(|&place| object(place)).collect();
    write_array(read(place::DATA, 0), PLACES, &places);
}

/// The owner's plugins as the port has them, with those of their quests that the game has too.
pub struct Plugins {
    pub forms: Forms,
}

/// The types of records that the game reads too.
const TYPES: [Tag; 4] = [Quest::TAG, StoryBranch::TAG, StoryQuests::TAG, StoryEvent::TAG];

type Records<'a> = BTreeMap<FormId, (&'a Plugin, Record<'a>)>;

/// The flag of a record that only changes a part of a form.
const PARTIAL: u32 = 0x4000;

fn find_records<'a>(items: Items<'a>, plugin: &'a Plugin, records: &mut Records<'a>) {
    for item in items {
        match item.unwrap() {
            // Records that only change a part of a quest add nothing that is compared here.
            Item::Record(record) if TYPES.contains(&record.tag) => {
                let id = plugin.form_id(record.id);
                let is_part = record.flags & PARTIAL != 0;
                if !(is_part && records.contains_key(&id)) {
                    records.insert(id, (plugin, record));
                }
            }
            Item::Record(_) => {}
            Item::Group(group) => find_records(group.items, plugin, records),
        }
    }
}

/// The plugin whose record the game is reading, and those that forms come from.
static READING: Mutex<Option<Plugin>> = Mutex::new(None);
static COMES_FROM: Mutex<BTreeMap<Object, Plugin>> = Mutex::new(BTreeMap::new());

/// Stands in for `TESForm::GetFile`. What it gives is only used for [`number_in_game`], which knows the form.
extern "win64" fn file_of(form: Object, _: i32) -> Object {
    form
}

/// Stands in for `TESForm::AddCompileIndex`, which turns a number of a plugin into that of the running game.
extern "win64" fn number_in_game(id: &mut u32, file_or_form: Object) {
    let known = COMES_FROM.lock().unwrap_or_else(PoisonError::into_inner);
    let reading = READING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(plugin) = known.get(&file_or_form).or(reading.as_ref()) {
        *id = plugin.form_id(*id).0;
    }
}

/// The game and the port with the same plugins.
pub struct Originals {
    pub game: MutexGuard<'static, Game>,
    pub forms: &'static Forms,
}

pub fn originals() -> Originals {
    static FORMS: LazyLock<Plugins> = LazyLock::new(|| {
        let mut game = game();
        prepare(&mut game);
        let plugins = load_plugins(&game);
        // SAFETY: both make an object and give it back.
        unsafe { game.replace(0x1_40d6_e9a0, make_unloaded as *const c_void) };
        plugins
    });
    let forms = &LazyLock::force(&FORMS).forms;
    let originals = Originals { game: game(), forms };
    take_log();
    originals
}

/// Lets the game ask the made-up world.
fn replace_functions(game: &mut Game) {
    let stand_ins: [(usize, *const c_void); 84] = [
        (0x1_4015_2950, nothing as *const c_void),
        (0x1_4015_2c90, find_form as *const c_void),
        (0x1_4015_49f0, number_in_game as *const c_void),
        (0x1_4015_3690, file_of as *const c_void),
        (0x1_4015_3f00, set_temporary as *const c_void),
        (0x1_4072_aae0, same_number as *const c_void),
        (0x1_4072_b6b0, holds as *const c_void),
        (0x1_4040_ec60, comes_back as *const c_void),
        (0x1_40da_8700, comes_back as *const c_void),
        (0x1_4038_0820, is_dead_by_number as *const c_void),
        (0x1_4038_0600, is_disabled_by_number as *const c_void),
        (0x1_4038_0900, is_destroyed_by_number as *const c_void),
        (0x1_400f_95e0, dead_count as *const c_void),
        (0x1_405b_4000, unique_actor as *const c_void),
        (0x1_4040_eff0, place_of as *const c_void),
        (0x1_4037_ffc0, is_cleared as *const c_void),
        (0x1_40d1_db40, nothing as *const c_void),
        (0x1_40d1_db20, days as *const c_void),
        (0x1_403f_4ee0, yes as *const c_void),
        (0x1_403e_b220, yes as *const c_void),
        (0x1_405e_a4d0, each_loaded as *const c_void),
        (0x1_405e_8590, each_loaded_actor as *const c_void),
        (0x1_405e_a620, each_persistent as *const c_void),
        (0x1_405e_7150, each_actor as *const c_void),
        (0x1_405e_a3c0, each_link as *const c_void),
        (0x1_4008_e440, each_linked as *const c_void),
        (0x1_4047_f420, nothing as *const c_void),
        (0x1_4047_f540, nothing as *const c_void),
        (0x1_4043_6ed0, initialized as *const c_void),
        (0x1_4043_6f60, stage_entry as *const c_void),
        (0x1_4043_7020, entry_done as *const c_void),
        (0x1_4043_70b0, started_or_stopped as *const c_void),
        (0x1_4043_4810, event_done as *const c_void),
        (0x1_405f_5110, quest_changed as *const c_void),
        (0x1_405f_4e10, quest_counted as *const c_void),
        (0x1_4057_93c0, objective_changed as *const c_void),
        (0x1_40ae_21f0, show_started as *const c_void),
        (0x1_40ae_2270, show_failed as *const c_void),
        (0x1_40ae_22f0, show_completed as *const c_void),
        (0x1_40ae_2370, show_objective as *const c_void),
        (0x1_40ae_23f0, show_objective_failed as *const c_void),
        (0x1_40ae_2470, show_objective_completed as *const c_void),
        (0x1_40db_90f0, reward as *const c_void),
        (0x1_4018_bf80, keep as *const c_void),
        (0x1_4018_c160, let_go as *const c_void),
        (0x1_4018_beb0, let_go_of_all as *const c_void),
        (0x1_4009_8c20, has_role as *const c_void),
        (0x1_403f_7830, role_begins as *const c_void),
        (0x1_403f_7890, role_ends as *const c_void),
        (0x1_40da_3ac0, set_rank as *const c_void),
        (0x1_40e1_0890, add_spell as *const c_void),
        (0x1_40e1_0a60, remove_spell as *const c_void),
        (0x1_4040_1210, add_items as *const c_void),
        (0x1_4040_b730, set_name as *const c_void),
        (0x1_4008_94f0, clear_name as *const c_void),
        (0x1_40d7_f980, nothing as *const c_void),
        (0x1_40d7_4ed0, nothing as *const c_void),
        (0x1_403e_df30, nothing as *const c_void),
        (0x1_4008_0710, nothing as *const c_void),
        (0x1_41ca_3420, nothing as *const c_void),
        (0x1_4015_2eb0, find_by_name as *const c_void),
        (0x1_4015_4510, text_of_form as *const c_void),
        (0x1_405b_b1b0, text_of_form as *const c_void),
        (0x1_400c_0920, name_from_message as *const c_void),
        (0x1_4040_b760, name_now as *const c_void),
        (0x1_40d1_dff0, date as *const c_void),
        (0x1_4058_91a0, relationship as *const c_void),
        (0x1_4058_8820, label as *const c_void),
        (0x1_4058_8860, label as *const c_void),
        (0x1_40da_4320, player_person as *const c_void),
        (0x1_400f_b180, nothing as *const c_void),
        (0x1_407e_ebe0, story_note as *const c_void),
        (0x1_4126_2f50, print as *const c_void),
        (0x1_405d_f6f0, is_quiet as *const c_void),
        (0x1_4011_40b0, create_reference as *const c_void),
        (0x1_4015_47a0, nothing as *const c_void),
        (0x1_4048_0130, nothing as *const c_void),
        (0x1_4040_11f0, nothing as *const c_void),
        (0x1_4041_15c0, nothing as *const c_void),
        (0x1_4058_e330, nothing as *const c_void),
        (0x1_405d_9b50, start_up as *const c_void),
        (0x1_405d_e630, nothing as *const c_void),
        (0x1_405f_b4a0, nothing as *const c_void),
        (0x1_405f_bb70, nothing as *const c_void),
    ];
    for (address, stand_in) in stand_ins {
        // SAFETY: each has the signature of the original, as far as it looks at its arguments. All tests of this program
        // want the same ones.
        unsafe { game.replace(address, stand_in) };
    }
}

/// Makes what the game has only one of.
fn prepare(game: &mut Game) {
    replace_functions(game);
    // The game holds on to references by places in a table, which it only prepares when it starts.
    call!(game, 0x1_40d4_d320, fn());

    for (place, size) in [
        (place::SAVE_LOAD, 0x1000),
        (place::CALENDAR, 0x40),
        (place::CELLS, 0x1000),
        (place::PROCESSES, 0x218),
        (place::KEEPER, 0x200),
    ] {
        write(place, 0, leak(size));
    }
    give_no_numbers(game);
    let data = leak(0x1020);
    game.with_actor_values(|| {
        let original: [u8; 0x1020] = read(read(place::DATA, 0), 0);
        write(data, 0, original);
    });
    write(place::DATA, 0, data);

    let teller = leak(0x108);
    call!(game, 0x1_407f_8980, fn(Object) -> Object, teller);
    write(place::TELLER, 0, teller);
    let story = leak(0x60);
    call!(game, 0x1_407e_e5b0, fn(Object) -> Object, story);
    write(place::STORY, 0, story);
    // The node above those for the kinds of events, which has no conditions.
    write(story, 0x10, make(game, StoryBranch::TAG, FormId(0x0f00_3000)));

    make_player(game);
    let marker = make(game, MiscItem::TAG, NOTHING_SPECIAL);
    write(place::MARKER, 0, marker);
}

/// New forms get no number. The game would look for a free one among all forms.
fn give_no_numbers(game: &Game) {
    const HAS_NO_NUMBER: usize = 0x6fa;
    // SAFETY: a byte of the thread that has the game.
    unsafe { game.thread_local::<u8>(HAS_NO_NUMBER).write(1) };
}

/// Makes a form with this number, which the game finds.
fn make(game: &Game, tag: Tag, id: FormId) -> Object {
    let data: Object = read(place::DATA, 0);
    let form = game.create_form(tag).unwrap().address;
    write(place::DATA, 0, data);
    give_no_numbers(game);
    write(form, 0x14, id.0);
    write(form, 0x10, read::<u32>(form, 0x10) | 8);
    objects().forms.insert(id, form);
    form
}

pub fn make_reference(game: &Game, id: FormId, is_actor: bool) {
    let reference = make(game, if is_actor { PlacedPerson::TAG } else { PlacedObject::TAG }, id);
    objects().lists.insert(read(reference, 0x100), id);
    assert_ne!(handle_of(reference), 0);
}

/// The player is an actor with more behind it: the journal among that.
fn make_player(game: &Game) {
    const SIZE: usize = 0xe10;
    const TARGETS: usize = 0x7f0;
    let player = leak(SIZE);
    let data: Object = read(place::DATA, 0);
    game.with_actor_values(|| call!(game, 0x1_40d6_e9a0, fn(Object, bool) -> Object, player, false));
    write(place::DATA, 0, data);
    write(player, 0x14, PLAYER.0);
    // The map of targets is empty like any other.
    let empty: [u8; 0x30] = read(read(place::TELLER, 0), 0xd8);
    write(player, TARGETS, empty);
    objects().forms.insert(PLAYER, player);
    write(place::PLAYER, 0, player);
    write(place::PLAYER_HANDLE, 0, handle_of(player));
    // All actors ask the same function whether they are dead.
    let address: usize = read(read(player, 0), 0x600);
    // SAFETY: the signature is that of `Actor::IsDead`. The guard is not needed any more, as the process ends with it.
    unsafe { write_jump(address, is_dead as *const c_void) };
}

/// Writes a jump over the start of a function, as [`Game::replace`] does.
///
/// # Safety
///
/// Both functions must have the same signature.
unsafe fn write_jump(address: usize, to: *const c_void) {
    let mut jump: [u8; 12] = [0x48, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xe0];
    jump[2..10].copy_from_slice(&to.addr().to_le_bytes());
    write(address, 0, jump);
}

/// What references are of if that does not matter. It is the marker that stands in for places.
pub const NOTHING_SPECIAL: FormId = FormId(0x3b);
/// The references and places of the made-up world.
pub const FIRST_ACTOR: u32 = 0x0f00_0000;
pub const ACTORS: u32 = 24;
pub const FIRST_THING: u32 = 0x0f00_1000;
pub const THINGS: u32 = 16;

fn load_plugins(game: &Game) -> Plugins {
    let owners = data::files("esm")
        .into_iter()
        .map(|path| (path.file_name().unwrap().to_string_lossy().into_owned(), fs::read(path).unwrap()));
    let contents: Vec<(String, Vec<u8>)> = owners.chain([(made_up::NAME.to_owned(), made_up::plugin())]).collect();
    let found = contents.iter().map(|(name, data)| {
        let header: Header = plugin::read(data).unwrap().0;
        Found { name: name.clone(), written: SystemTime::UNIX_EPOCH, header }
    });
    let chosen: String = contents.iter().map(|(name, _)| format!("*{name}\n")).collect();
    let order = LoadOrder::new(found.collect(), &[], &chosen).unwrap();
    let mut forms = Forms::default();
    let mut records = Records::new();
    for plugin in order.plugins() {
        let (_, data) = contents.iter().find(|(name, _)| *name == plugin.name).unwrap();
        forms.load(plugin, data, None).unwrap();
        find_records(plugin::read(data).unwrap().1, plugin, &mut records);
    }

    (0..ACTORS).for_each(|number| make_reference(game, FormId(FIRST_ACTOR + number), true));
    (0..THINGS).for_each(|number| make_reference(game, FormId(FIRST_THING + number), false));
    made_up_places().for_each(|place| {
        make(game, WorldLocation::TAG, place);
    });
    make_what_quests_need(game, &forms);
    // In the order in which the plugins have them, type after type, as the game looks for other forms later.
    let quests = forms.quests.iter().map(|form| form.id);
    let branches = forms.story_branches.iter().map(|form| form.id);
    let lists = forms.story_quests.iter().map(|form| form.id);
    let events = forms.story_events.iter().map(|form| form.id);
    let all: Vec<_> = quests.chain(branches).chain(lists).chain(events).collect();
    let mut made = Vec::new();
    for id in all {
        let (plugin, record) = &records[&id];
        *READING.lock().unwrap() = Some((*plugin).clone());
        let data = record.data().unwrap();
        let fields = Fields::new(&data).map(Result::unwrap).filter(|part| part.tag != Tag(*b"VMAD"));
        let data: Vec<u8> = fields.flat_map(|part| field(&part.tag.0, part.data)).collect();
        let keep: Object = read(place::DATA, 0);
        let form = game.load_form_with(record.tag, record.flags & !Record::COMPRESSED, record.version, &data).address;
        write(place::DATA, 0, keep);
        give_no_numbers(game);
        write(form, 0x14, id.0);
        objects().forms.insert(id, form);
        COMES_FROM.lock().unwrap().insert(form, (*plugin).clone());
        made.push(form);
    }
    *READING.lock().unwrap() = None;
    for quest in forms.quests.iter() {
        // `TESQuest::InitSearchTables`, which the original calls for all quests before they look for other forms.
        call!(game, 0x1_405e_07d0, fn(Object), object(quest.id));
    }
    for form in made {
        let initialize: usize = read(read(form, 0), 0xb0);
        function::<extern "win64" fn(Object)>(initialize)(form);
    }
    /// Where the game has all quests.
    const QUESTS: usize = 0x68 + 80 * 0x18;
    let quests: Vec<Object> = forms.quests.iter().map(|quest| object(quest.id)).collect();
    write_array(read(place::DATA, 0), QUESTS, &quests);
    Plugins { forms }
}

/// A field of a record. Large ones have their size in a field of its own.
pub fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut field = Vec::new();
    if let Ok(size) = u16::try_from(data.len()) {
        field.extend(tag);
        field.extend(size.to_le_bytes());
    } else {
        field.extend(b"XXXX\x04\0");
        field.extend((data.len() as u32).to_le_bytes());
        field.extend(tag);
        field.extend([0; 2]);
    }
    field.extend(data);
    field
}

/// Makes forms, without what is in them, for what quests and their aliases name.
fn make_what_quests_need(game: &Game, forms: &Forms) {
    let mut wanted: BTreeMap<FormId, Tag> = BTreeMap::new();
    let mut references = BTreeSet::new();
    wanted.extend(forms.globals.iter().map(|global| (global.id, Global::TAG)));
    for quest in forms.quests.iter().map(|quest| &quest.data) {
        wanted.extend(quest.location.map(|place| (place.id, WorldLocation::TAG)));
        for alias in &quest.aliases {
            let gifts = &alias.gifts;
            let linked = gifts.factions.iter().flatten().map(|link| link.id);
            let linked = linked.chain(gifts.spells.iter().flatten().map(|link| link.id));
            let linked = linked.chain(gifts.name.map(|link| link.id));
            let linked = linked.chain(gifts.packages.iter().flatten().map(|link| link.id));
            let linked = linked.chain(gifts.contents.items.iter().filter_map(|item| item.item).map(|link| link.id));
            let linked = linked.chain(gifts.keywords.0.iter().map(|link| link.id));
            wanted.extend(linked.filter_map(|id| Some((id, forms.type_of(id)?))));
            match alias.fill {
                Fill::Forced(Some(form)) if forms.locations.get(form.id).is_some() => {
                    wanted.insert(form.id, WorldLocation::TAG);
                }
                Fill::Forced(Some(form)) => {
                    references.insert(form.id);
                }
                Fill::FromAlias { filter: Some(form), .. } => {
                    wanted.extend(forms.type_of(form.id).map(|tag| (form.id, tag)));
                }
                // Anything with a place will do. A list would be asked what is in it.
                Fill::Created { object: Some(form), .. } => {
                    wanted.insert(form.id, MiscItem::TAG);
                }
                Fill::Unique(Some(form)) => {
                    wanted.insert(form.id, Person::TAG);
                }
                _ => {}
            }
        }
    }
    // Persons can be made for an alias too, and it is only asked once what they are.
    for (id, tag) in wanted {
        if forms.type_of(id).is_none() || [Keyword::TAG, Quest::TAG].contains(&tag) && object(id) != 0 {
            continue;
        }
        let form = make(game, tag, id);
        if let Some(person) = forms.people.get(id).filter(|_| tag == Person::TAG) {
            write(form, 0x70, person.data.stats.flags);
        }
        if let Some(global) = forms.globals.get(id) {
            write(form, 0x30, global.data.value);
        }
    }
    references.remove(&PLAYER);
    write(read::<Object>(place::PLAYER, 0), 0xe0, object(PLAYER_PERSON));
    let named = forms.globals.iter().filter_map(|global| Some((global.name?.to_ascii_lowercase(), global.id)));
    VARIABLES.lock().unwrap().extend(named);
    for id in references {
        make_reference(game, id, id.0 % 3 != 0);
    }
}

/// What the game knows of a quest and its player, as plain data.
impl Originals {
    pub fn flags(&self, quest: Object) -> u16 {
        read(quest, 0xf4)
    }

    /// The highest stage, and for each stage whether the quest has been there.
    pub fn stages(&self, quest: Object) -> (u16, Vec<bool>) {
        let stages: Vec<Object> = array(quest, 0x100);
        (read(quest, 0x2b4), stages.into_iter().map(|stage| read::<u8>(stage, 0x1a) & 1 != 0).collect())
    }

    pub fn objectives(&self, quest: Object) -> Vec<ObjectiveState> {
        let objectives: Vec<Object> = array(quest, 0x118);
        objectives.into_iter().map(|objective| objective_state(read::<u8>(objective, 0x1f).into())).collect()
    }

    /// What the editor calls a form: `GetFormEditorID`.
    pub fn editor_name(&self, form: Object) -> String {
        const PLACE: usize = 0x1d0;
        let name = function::<extern "win64" fn(Object) -> *const u8>(read(read(form, 0), PLACE))(form);
        // SAFETY: the game gives a text.
        unsafe { f4_oracle::game::text(name) }
    }

    /// What the console prints about the aliases of a quest: `TESQuest::OutputAliases`.
    pub fn describe_aliases(&self, quest: Object) -> Vec<String> {
        call!(self.game, 0x1_405d_ca50, fn(Object), quest);
        std::mem::take(&mut PRINTED.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The objectives in the journal: quest, number, which texts, and state.
    pub fn journal(&self) -> Vec<(FormId, u16, u32, ObjectiveState)> {
        let shown: Vec<[u32; 4]> = array(read(place::PLAYER, 0), 0x7d8);
        let shown = shown.into_iter().map(|[low, high, instance, state]| {
            let objective = low as usize | (high as usize) << 32;
            let (quest, number) = of_objective(objective);
            (quest, number, instance, objective_state(state))
        });
        shown.collect()
    }

    /// The entries in the journal: quest, stage and which entry.
    pub fn entries(&self) -> Vec<(FormId, u16, u8)> {
        let mut entries = Vec::new();
        let mut node: Object = read::<Object>(place::PLAYER, 0) + 0x7c8;
        while node != 0 {
            let item: Object = read(node, 0);
            if item != 0 {
                let stage: Object = read(item, 0x20);
                entries.push((id_of(read(item, 0x18)), read(stage, 0x18), read(item, 0x15)));
            }
            node = read(node, 8);
        }
        entries
    }

    /// To what the markers of a quest lead: the alias of each target in the list, with the references.
    pub fn targets(&self, quest: Object) -> Vec<(u32, Vec<FormId>)> {
        const MAP: usize = 0x7f8;
        let player: Object = read(place::PLAYER, 0);
        let (size, entries): (u32, Object) = (read(player, MAP + 4), read(player, MAP + 0x20));
        let mut entries = (0..if entries == 0 { 0 } else { size as usize }).map(|place| entries + place * 0x18);
        let found = entries.find(|&entry| read::<Object>(entry, 0x10) != 0 && read::<Object>(entry, 0) == quest);
        let Some(entry) = found else { return Vec::new() };
        let targets: Vec<Object> = array(read(entry, 8), 0);
        let leads_to = |target| {
            let references: Vec<Object> = array(target, 0x20);
            references.into_iter().map(|data| id_of(reference_of(read(data, 0x50)))).collect()
        };
        targets.into_iter().map(|target| (read(target, 0x10), leads_to(target))).collect()
    }

    /// Lists of the teller: quests that begin, that go on, that end, and that are talked about.
    pub fn lists(&self) -> [Vec<FormId>; 4] {
        let teller: Object = read(place::TELLER, 0);
        [0x40, 0x58, 0x70, 0x88].map(|list| array::<Object>(teller, list).into_iter().map(id_of).collect())
    }

    /// What the texts of a quest say now: which time it is, names, values, and the entry.
    pub fn texts(&self, quest: Object) -> (u32, Option<OriginalTexts>) {
        let instance: u32 = read(quest, 0x50);
        let all: Vec<Object> = array(quest, 0x38);
        let text = all.into_iter().find(|&text| read::<u32>(text, 0) == instance);
        let text = text.map(|text| {
            let values: Vec<[u32; 4]> = array(text, 0x20);
            let variable = |value: [u32; 4]| id_of(value[0] as usize | (value[1] as usize) << 32);
            OriginalTexts {
                names: array(text, 8),
                values: values.into_iter().map(|value| (variable(value), value[2])).collect(),
                entry: (read(text, 0x38), read(text, 0x3a)),
            }
        });
        (instance, text)
    }

    /// Tells the game that something happened, and gives the number of the event.
    pub fn tell(&self, event: &Event) -> u32 {
        let whole = self.event(event);
        let mut packed: Vec<u32> = Vec::new();
        for (place, (_, member)) in event.kind.members.iter().enumerate() {
            let value: [u32; 2] = read(whole, 8 + 8 * place);
            if matches!(member, Member::Reference | Member::Number) {
                packed.push(value[0]);
            } else {
                // Addresses begin at multiples of 8.
                packed.resize(packed.len().next_multiple_of(2), 0);
                packed.extend(value);
            }
        }
        let data = leak(packed.len() * 4);
        packed.iter().enumerate().for_each(|(place, &part)| write(data, place * 4, part));
        let manager = call!(self.game, 0x1_4038_ad70, fn() -> Object);
        call!(self.game, 0x1_407e_d840, fn(Object, u32, Object) -> u32, manager, read(whole, 4), data)
    }

    /// Lets the game look for quests for all events, and go on with those that begin or end.
    pub fn update(&self) {
        let teller: Object = read(place::TELLER, 0);
        let manager = call!(self.game, 0x1_4038_ad70, fn() -> Object);
        call!(self.game, 0x1_407e_d610, fn(Object), manager);
        call!(self.game, 0x1_407f_93c0, fn(Object), teller);
        call!(self.game, 0x1_407f_96d0, fn(Object, Object), teller, 0);
    }
}

/// See [`Originals::texts`].
#[derive(Clone, Debug, PartialEq)]
pub struct OriginalTexts {
    pub names: Vec<(u32, u32)>,
    pub values: Vec<(FormId, u32)>,
    pub entry: (u16, u8),
}

impl Originals {
    /// The number of a reference that an alias has, or what it was made of and where if it was made for it.
    pub fn filled(&self, quest: Object) -> Vec<Vec<Made>> {
        (0..read::<u32>(quest, 0xc8) as usize)
            .map(|place| handles_at(quest, place).into_iter().map(|handle| Made::new(reference_of(handle))).collect())
            .collect()
    }

    /// The places that aliases stand for.
    pub fn places(&self, quest: Object) -> BTreeMap<u32, FormId> {
        const MAP: usize = 0x90;
        const ENTRY: usize = 0x18;
        let (size, entries): (u32, Object) = (read(quest, MAP + 4), read(quest, MAP + 0x20));
        let entries = (0..if entries == 0 { 0 } else { size as usize }).map(|place| entries + place * ENTRY);
        let used = entries.filter(|&entry| read::<Object>(entry, 0x10) != 0);
        used.map(|entry| (read(entry, 0), id_of(read(entry, 8)))).collect()
    }

    /// An event as the game has it.
    pub fn event(&self, event: &Event) -> Object {
        const SIZE: usize = 0x38;
        let theirs = leak(SIZE);
        let kind = KINDS.iter().position(|kind| kind == event.kind).unwrap();
        write(theirs, 4, kind as u32);
        for (place, (told, member)) in event.told.iter().zip(event.kind.members).enumerate() {
            let value = match *told {
                Told::Number(number) => u64::from(number as u32),
                Told::Form(form) => {
                    let form = form.map_or(0, object);
                    let is_reference = member.1 == Member::Reference;
                    if is_reference && form != 0 { handle_of(form).into() } else { form as u64 }
                }
            };
            write(theirs, 8 + 8 * place, value);
        }
        theirs
    }
}

/// What an alias stands for in the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    Known(FormId),
    /// Something that was made for it, of this.
    New(FormId),
    Nothing,
}

impl Made {
    fn new(reference: Object) -> Self {
        if reference == 0 {
            return Self::Nothing;
        }
        let id = id_of(reference);
        if id.0 == 0 { Self::New(id_of(read(reference, 0xe0))) } else { Self::Known(id) }
    }
}

/// Lets the game complete a text of a quest.
pub fn complete_text(originals: &Originals, text: &str, quest: Object, instance: u32) -> String {
    /// A pointer to letters, and two lengths.
    const SIZE: usize = 0x10;
    let theirs = leak(SIZE);
    set_text(theirs, text);
    call!(originals.game, 0x1_4057_5430, fn(Object, Object, u32), theirs, quest, instance);
    let letters: *const c_char = std::ptr::with_exposed_provenance(read(theirs, 0));
    if letters.is_null() {
        return String::new();
    }
    // SAFETY: the game has put a pointer to its text there, which ends with a zero.
    unsafe { CStr::from_ptr(letters) }.to_string_lossy().into_owned()
}
