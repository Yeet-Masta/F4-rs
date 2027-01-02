//! The game's own handlers of events, with a made-up world around them.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    ptr,
    rc::Rc,
};

use f4_core::name::Name;
use f4_formats::archive::Archive;
use f4_forms::FormId;
use f4_oracle::{data, game::Game};
use f4_script::{Handle, Value};

use super::{
    original::{self, Original, Variable, get, make_text, memory},
    world::{self, ALIASES, FACTS, LISTS, QUESTS, THINGS, facts, form, type_of},
};

/// What a script is told, or that it goes on.
#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    /// The number of the listener, the event, and what it says.
    Event(usize, String, Vec<Value>),
    /// The stack, and what it gets.
    Return(u32, Value),
    /// An event for all scripts on a thing, whether those are told who are related, and the listeners that it is for.
    All { target: Option<Handle>, name: String, arguments: Vec<Value>, and_related: bool, wanted: Vec<usize> },
    /// An event only for those who are related to a thing.
    Related(Option<Handle>, String, Vec<Value>),
    /// All that the scripts on a thing have asked for ends.
    Forgotten(Option<Handle>),
}

/// What a function for scripts is given.
#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    /// A script on something.
    Script(Option<Handle>),
    Form(Option<FormId>),
    Number(f32),
    Whole(i32),
    Yes(bool),
    Text(&'static str),
}

thread_local! {
    static TOLD: RefCell<Vec<Told>> = RefCell::default();
    static ORIGINAL: Cell<*const c_void> = const { Cell::new(ptr::null()) };
    /// The objects of the listeners.
    static OBJECTS: RefCell<Vec<usize>> = RefCell::default();
    /// Where each form is, and each alias.
    static FORMS: RefCell<HashMap<FormId, usize>> = RefCell::default();
    static ALIAS_OBJECTS: RefCell<Vec<usize>> = RefCell::default();
    static DAYS: Cell<f32> = const { Cell::new(0.0) };
    static IS_RESTING: Cell<bool> = const { Cell::new(false) };
    /// The parts of the stages, and what happens when one is set.
    static STAGES: RefCell<Vec<(u16, Vec<u8>)>> = RefCell::default();
    static IS_STAGE_SET: Cell<bool> = const { Cell::new(true) };
    static QUEST_CALLBACKS: Cell<usize> = const { Cell::new(0) };
}

/// Where a form has its number and its type.
const NUMBER: usize = 0x14;
const KIND: usize = 0x1a;
const FORM_SIZE: usize = 0x800;
/// Where a form of the test has what the game gets for its keywords.
const KEYWORD_FORM: usize = 0x600;

fn write<T>(address: usize, offset: usize, value: T) {
    // SAFETY: memory of the test, or fields of the game's objects that the test has made.
    unsafe { ((address + offset) as *mut T).write_unaligned(value) };
}

fn address(form: FormId) -> usize {
    FORMS.with_borrow(|forms| forms[&form])
}

/// The address of a form, or nothing if it is gone.
fn find(form: FormId) -> usize {
    if facts(|facts| facts.is_there(form)) { address(form) } else { 0 }
}

fn number(form: usize) -> FormId {
    FormId(get(form, NUMBER))
}

extern "win64" fn zero() -> usize {
    0
}

extern "win64" fn one() -> usize {
    1
}

extern "win64" fn itself(form: usize) -> usize {
    form
}

// Stand-ins for functions of the game's handles.

extern "win64" fn is_type(_: usize, kind: u32, handle: u64) -> bool {
    const EVERYTHING: u32 = u32::MAX;
    match Handle::from_bits(handle) {
        Some(Handle::Form(form)) => {
            let own = type_of(form);
            kind == 0 || kind == EVERYTHING || kind == own || kind == 0x40 && own == 0x41
        }
        Some(alias @ Handle::Alias { .. }) => kind == alias_type(alias) || kind == EVERYTHING,
        _ => kind == EVERYTHING,
    }
}

fn alias_type(alias: Handle) -> u32 {
    if alias == ALIASES[2] { 0xa5 } else { 0xa1 }
}

extern "win64" fn type_of_handle(_: usize, handle: u64, kind: *mut u32) -> bool {
    let found = match Handle::from_bits(handle) {
        Some(Handle::Form(form)) => type_of(form),
        Some(alias @ Handle::Alias { .. }) => alias_type(alias),
        _ => 0,
    };
    // SAFETY: the game passes a place for the number.
    unsafe { *kind = found };
    found != 0
}

extern "win64" fn handle_of(_: usize, kind: u32, object: usize) -> u64 {
    if kind >= 0xa0 {
        let place = ALIAS_OBJECTS.with_borrow(|aliases| aliases.iter().position(|&alias| alias == object));
        return ALIASES[place.unwrap()].bits();
    }
    Handle::Form(number(object)).bits()
}

extern "win64" fn object_of(_: usize, kind: u32, handle: u64) -> usize {
    match Handle::from_bits(handle) {
        Some(Handle::Form(form)) if kind == 0 || kind == 0x40 && world::is_reference(form) => find(form),
        Some(alias @ Handle::Alias { .. }) if kind == alias_type(alias) => {
            let place = ALIASES.iter().position(|&other| other == alias).unwrap();
            ALIAS_OBJECTS.with_borrow(|aliases| aliases[place])
        }
        _ => 0,
    }
}

// Stand-ins for functions of forms.

/// `TESForm::GetFormByNumericID`.
extern "win64" fn find_form(number: u32) -> usize {
    find(form(number))
}

/// `TESObjectREFR::IsInFaction`, or how ever it is called.
extern "win64" fn is_member(person: usize, _: usize) -> bool {
    facts(|facts| facts.members.contains(&number(person)))
}

/// `HasKeyword` of what a reference has, and of what a form has.
extern "win64" fn has_keyword(keywords: usize, keyword: usize, _: usize) -> bool {
    let owner = FORMS.with_borrow(|forms| {
        let is_inside = |at: &usize| (*at..*at + FORM_SIZE).contains(&keywords);
        forms.iter().find(|(_, at)| is_inside(at)).map(|(&form, _)| form)
    });
    facts(|facts| facts.keywords.contains(&(owner.unwrap(), number(keyword))))
}

/// `BGSKeywordForm::GetFormAsKeywordFormConst`.
extern "win64" fn keywords_of(form: usize) -> usize {
    form + KEYWORD_FORM
}

/// `TESContainer::ContainerCanHoldType`.
extern "win64" fn can_hold(kind: u32) -> bool {
    matches!(kind, 0x2b | 0x23)
}

/// `UI::IsMenuRegistered`.
extern "win64" fn has_menu(_: usize, name: *const usize) -> bool {
    !original::text(name).eq_ignore_ascii_case("NoMenu")
}

/// `BGSTypedFormValuePair::GetFormValue`.
extern "win64" fn count_component(_: usize, _: usize) -> u32 {
    facts(|facts| facts.has_component).into()
}

/// `ExtraDataList::GetLevCreaOriginalBase`. The list of a made-up reference is its number.
extern "win64" fn original_base(extra: usize) -> usize {
    let base = facts(|facts| facts.bases.get(&form(extra as u32)).and_then(|bases| bases[1]));
    base.map_or(0, address)
}

/// `TESObjectREFR::HasAliasedObject` and `HasAlias`.
extern "win64" fn has_alias(reference: usize) -> bool {
    facts(|facts| !facts.aliases_of(number(reference)).is_empty())
}

/// `TESObjectREFR::ForEachAlias`.
extern "win64" fn for_each_alias(reference: usize, visitor: usize) {
    for alias in facts(|facts| facts.aliases_of(number(reference))) {
        let place = ALIASES.iter().position(|&other| other == alias).unwrap();
        let object = ALIAS_OBJECTS.with_borrow(|aliases| aliases[place]);
        call!(get::<usize>(get(visitor, 0), 8), visitor, object => usize);
    }
}

/// `TESQuest::GetAliasedRef`, which gives the number of a handle. Here that is the number of the form.
extern "win64" fn aliased(quest: usize, handle: *mut u32, alias: u32) -> *mut u32 {
    let alias = Handle::Alias { quest: number(quest), alias: alias as u16 };
    let found = facts(|facts| facts.filled.get(&alias).and_then(|all| all.first().copied()));
    // SAFETY: the game passes a place for it.
    unsafe { *handle = found.map_or(0, |found| found.0) };
    handle
}

/// The function that finds the reference of a handle.
extern "win64" fn look_up(handle: *const u32, found: *mut usize) {
    // SAFETY: the game passes a handle and an empty smart pointer.
    unsafe {
        if *handle != 0 {
            *found = address(form(*handle));
        }
    }
}

/// `TESQuest::FindRefInCollectionAlias`.
extern "win64" fn place_in_alias(_: usize, _: usize, reference: usize) -> u32 {
    let is_in = facts(|facts| facts.filled.get(&ALIASES[2]).is_some_and(|all| all.contains(&number(reference))));
    if is_in { 0 } else { u32::MAX }
}

/// `TESObjectREFR::GetDistanceSqFromReference`.
extern "win64" fn distance(one: usize, other: usize) -> f32 {
    facts(|facts| facts.distance(number(one), number(other)))
}

/// `DetectionLOSToTarget`.
extern "win64" fn detects(viewer: usize, target: usize, took_ray: *mut bool) -> bool {
    let look = facts(|facts| facts.look(number(viewer), number(target)));
    FACTS.with_borrow_mut(|facts| facts.looked += 1);
    // SAFETY: the game passes a place for it.
    unsafe { *took_ray = look.took_ray };
    look.is_seen
}

/// `DirectLOSToTarget`.
unsafe extern "win64" fn sees(
    viewer: usize,
    from: *const usize,
    target: usize,
    to: *const usize,
    took_ray: *mut bool,
) -> bool {
    let look = facts(|facts| facts.look(number(target), number(viewer)));
    FACTS.with_borrow_mut(|facts| facts.looked += 1);
    // SAFETY: the game passes a place for it.
    unsafe { *took_ray = look.took_ray };
    look.is_seen ^ (original::text(from).eq_ignore_ascii_case("Head") && original::text(to).is_empty())
}

/// `Calendar::GetDaysPassedExact`.
extern "win64" fn days() -> f32 {
    DAYS.get()
}

/// `PlayerCharacter::IsSleepingorResting`.
extern "win64" fn is_resting() -> bool {
    IS_RESTING.get()
}

/// `IAnimationGraphManagerHolder::GetAnimationGraphManagerImpl`, whose object is a part of the reference.
extern "win64" fn animations_of(holder: usize, found: *mut usize) -> bool {
    let reference = holder - HOLDER;
    let is_animated = facts(|facts| facts.animated.contains(&number(reference)));
    if is_animated {
        // SAFETY: the game passes an empty smart pointer.
        unsafe { *found = get(reference, ANIMATIONS) };
    }
    is_animated
}

/// Where a reference has the part that knows its animations, and where those of the test have them.
const HOLDER: usize = 0x48;
const ANIMATIONS: usize = 0x700;

/// `TESQuest::GetStage`.
extern "win64" fn stage(_: usize, number: u16) -> usize {
    let parts = STAGES.with_borrow(|stages| stages.iter().find(|(stage, _)| *stage == number).cloned());
    let Some((_, parts)) = parts else { return 0 };
    let stage = memory(0x20);
    let items = memory(parts.len() * 8 + 8);
    for (place, &part) in parts.iter().enumerate() {
        let item = memory(0x28);
        write(item, 0x15, part);
        write(items, place * 8, item);
    }
    write(stage, 0, items);
    write(stage, 0x10, parts.len() as u32);
    stage
}

/// `TESQuest::SetStage`. The first part of the stage is done at once.
extern "win64" fn set_stage(quest: usize, number: u16) -> bool {
    let first = STAGES.with_borrow(|stages| {
        stages.iter().find(|(stage, _)| *stage == number).and_then(|(_, parts)| parts.first().copied())
    });
    if let Some(part) = first.filter(|_| IS_STAGE_SET.get()) {
        end_stage_part(QUEST_CALLBACKS.get(), self::number(quest), number, part);
    }
    IS_STAGE_SET.get()
}

fn end_stage_part(callbacks: usize, quest: FormId, stage: u16, part: u8) {
    let event = memory(8);
    write(event, 0, quest.0);
    write(event, 4, stage);
    write(event, 6, part);
    call!(0x1_4134_9d60, callbacks, event, 0 => usize);
}

// What the game tells scripts.

/// What an event says, from the `std::function` that puts it into an array.
fn arguments(function: usize) -> Vec<Value> {
    /// Where a `std::function` has the address of what it calls, and the place of the call in its table.
    const TARGET: usize = 0x18;
    const CALL: usize = 2 * size_of::<usize>();

    let closure: usize = get(function, TARGET);
    // A `BSScrapArray`: its heap, its items, and how many there can be and are.
    let mut array = [0_usize; 8];
    let call: usize = get(get::<usize>(closure, 0), CALL);
    assert!(call!(call, closure, array.as_mut_ptr() => bool));
    // SAFETY: the test keeps the machine until the game has told all.
    let original = unsafe { &*ORIGINAL.get().cast::<Original<'static>>() };
    let value = |index| original.value(&get::<Variable>(array[1], index * size_of::<Variable>()));
    (0..array[3] as u32 as usize).map(value).collect()
}

fn note(told: Told) {
    TOLD.with_borrow_mut(|all| all.push(told));
}

/// Stands in for `VirtualMachine::SendEvent` to one object.
extern "win64" fn tell_object(_: usize, object: *const usize, name: *const usize, function: usize) {
    // SAFETY: the game passes a smart pointer to an object.
    let object = unsafe { *object };
    let listener = OBJECTS.with_borrow(|objects| objects.iter().position(|&other| other == object));
    note(Told::Event(listener.unwrap(), original::text(name), arguments(function)));
}

/// Stands in for `VirtualMachine::ReturnFromLatent`.
extern "win64" fn end_wait(_: usize, stack: u32, result: *const Variable) {
    // SAFETY: as in `arguments`, and the game passes a variable.
    let value = unsafe { (*ORIGINAL.get().cast::<Original<'static>>()).value(&*result) };
    note(Told::Return(stack, value));
}

/// The listeners that a filter lets through, a `std::function` or nothing.
fn wanted(filter: usize) -> Vec<usize> {
    let closure: usize = get(filter, 0x18);
    let objects = OBJECTS.with_borrow(Clone::clone);
    let is_wanted = |object: &usize| {
        closure == 0 || call!(get::<usize>(get(closure, 0), 0x10), closure, &raw const *object => bool)
    };
    objects.iter().enumerate().filter(|(_, object)| is_wanted(object)).map(|(place, _)| place).collect()
}

/// Stands in for `VirtualMachine::SendEvent` to all on a thing.
unsafe extern "win64" fn tell_thing(_: usize, target: u64, name: *const usize, function: usize, filter: usize) {
    tell_all(target, name, function, filter, false);
}

/// Stands in for `GameVM::SendEventToObjectAndRelated`.
unsafe extern "win64" fn tell_everybody(_: usize, target: u64, name: *const usize, function: usize, filter: usize) {
    tell_all(target, name, function, filter, true);
}

fn tell_all(target: u64, name: *const usize, function: usize, filter: usize, and_related: bool) {
    let name = original::text(name);
    let arguments = if name.ends_with("Shutdown") { Vec::new() } else { arguments(function) };
    note(Told::All { target: Handle::from_bits(target), name, arguments, and_related, wanted: wanted(filter) });
}

/// Stands in for `GameVM::SendEventToRelated`.
extern "win64" fn tell_related(_: usize, target: u64, name: *const usize, function: usize) {
    note(Told::Related(Handle::from_bits(target), original::text(name), arguments(function)));
}

/// Stands in for `GameVM::UnregisterForAllEvents` of a thing.
extern "win64" fn forget_thing(_: usize, thing: u64) {
    note(Told::Forgotten(Handle::from_bits(thing)));
}

/// What the test changes in the game. It is put back at the end, as other tests need it.
struct Before(Vec<(usize, [u8; Self::SIZE])>);

impl Before {
    /// More than a jump to another function needs.
    const SIZE: usize = 0x10;
}

impl Drop for Before {
    fn drop(&mut self) {
        for &(place, bytes) in &self.0 {
            // SAFETY: the image is writable, and the test still has the game to itself.
            unsafe { *(place as *mut [u8; Self::SIZE]) = bytes };
        }
    }
}

/// Who can be told something: the scripts of two classes on each of three things.
pub fn listeners() -> Vec<(Handle, &'static str)> {
    let things = [0x800, 0x801, 0x802].map(|number| Handle::Form(form(number)));
    things.into_iter().flat_map(|thing| ["Form", "ObjectReference"].map(|class| (thing, class))).collect()
}

/// The game with its handlers of events.
pub struct Theirs<'a> {
    original: Box<Original<'a>>,
    handlers: Handlers,
    _before: Before,
}

/// Where the handlers are.
#[derive(Default)]
struct Handlers {
    timers: usize,
    distances: usize,
    sights: usize,
    sleep: usize,
    wait: usize,
    teleport: usize,
    fights: usize,
    menus: usize,
    items: usize,
    animations: usize,
    walks: usize,
    sounds: usize,
    quests: usize,
}

/// `AnimCallbackMgr::pinstanceS`.
const ANIMATION_CALLBACKS: usize = 0x1_45ad_c8f8;

impl<'a> Theirs<'a> {
    pub fn new(game: &'a mut Game) -> Self {
        /// `GameVM`, of which there is one.
        const GAME_VM: usize = 0x1_458d_3308;
        /// The name of the event that the last animation of a thing sends, which the game makes when it starts.
        const LAST_EVENT: usize = 0x1_458d_5030;
        /// `UI::pinstanceS` and `TESObjectREFR::pPlayerRefr`.
        const MENUS: usize = 0x1_458d_0898;
        const PLAYER: usize = 0x1_459d_6fd0;
        /// The name that the class of aliases for many has.
        const COLLECTION: usize = 0x1_458e_29a8;

        let replaced: [(usize, *const c_void); 26] = [
            (0x1_4015_2c90, find_form as _),
            (0x1_4014_14e0, keywords_of as _),
            (0x1_4015_4f60, count_component as _),
            (0x1_4008_f820, original_base as _),
            (0x1_403f_5de0, has_alias as _),
            (0x1_403f_7930, has_alias as _),
            (0x1_403f_7960, for_each_alias as _),
            (0x1_405d_cf60, aliased as _),
            (0x1_4000_ac90, look_up as _),
            (0x1_405d_b690, place_in_alias as _),
            (0x1_4040_f6f0, distance as _),
            (0x1_4135_b680, detects as _),
            (0x1_4135_b6d0, sees as _),
            (0x1_40d1_db20, days as _),
            (0x1_40e9_9520, is_resting as _),
            (0x1_405d_7f80, stage as _),
            (0x1_405d_71e0, set_stage as _),
            (0x1_4137_4fb0, tell_everybody as _),
            (0x1_4137_5060, tell_related as _),
            (0x1_4137_2be0, forget_thing as _),
            // `BSSoundHandle::SetCompletionCallback`.
            (0x1_41ac_8850, one as _),
            // Joining the three sources of events about quests.
            (0x1_4043_6fc0, zero as _),
            (0x1_4043_7050, zero as _),
            (0x1_4043_47b0, zero as _),
            (0x1_4014_f1f0, can_hold as _),
            (0x1_4204_3e20, has_menu as _),
        ];
        let changed = replaced.iter().map(|(place, _)| *place);
        let changed = changed.chain([GAME_VM, LAST_EVENT, ANIMATION_CALLBACKS, MENUS, PLAYER]);
        let before = Before(changed.map(|place| (place, get(place, 0))).collect());
        for (place, function) in replaced {
            // SAFETY: all have the signatures of the original, as far as they use them.
            unsafe { game.replace(place, function) };
        }
        make_world(COLLECTION);

        let original = Box::new(Original::new(game, classes()));
        ORIGINAL.set((&raw const *original).cast());
        for (number, name) in [
            (0, "Form"),
            (0x40, "ObjectReference"),
            (0x41, "Actor"),
            (0x33, "Projectile"),
            (0x15, "MagicEffect"),
            (0x6c, "Message"),
        ] {
            original.register(number, name);
        }
        write(GAME_VM, 0, original.keeper);
        write(MENUS, 0, memory(0x10));
        write(PLAYER, 0, address(THINGS[0]));
        write(LAST_EVENT, 0, make_text("GraphDeleting"));
        change_functions(
            original.keeper,
            original.machine,
            &[(43, tell_thing as _), (45, tell_object as _), (49, end_wait as _)],
            &[(1, is_type as _), (2, type_of_handle as _), (7, handle_of as _), (8, zero as _), (12, object_of as _)],
        );
        let objects = listeners().into_iter().map(|(handle, class)| {
            let object = original.object(class).unwrap_or_else(|| panic!("{class}: {:?}", original.log()));
            original.bind(object, handle.bits());
            object.0
        });
        OBJECTS.set(objects.collect());
        Self { original, handlers: Handlers::default(), _before: before }
    }

    /// Begins a new game, in which nobody has asked for anything.
    pub fn begin(&mut self) {
        let keeper = self.original.keeper;
        // All of them tell the game where they are.
        let make = |address: usize, size| {
            let handler = memory(size);
            call!(address, handler, keeper => usize);
            handler
        };
        self.handlers = Handlers {
            timers: make(0x1_4146_c810, 0xb0),
            distances: make(0x1_4147_a3c0, 0x40),
            sights: make(0x1_4132_fda0, 0x40),
            sleep: make(0x1_4135_3b60, 0x40),
            wait: make(0x1_4147_f840, 0x40),
            teleport: make(0x1_4146_c010, 0x40),
            fights: make(0x1_412e_a470, 0x100),
            menus: make(0x1_4133_6620, 0x100),
            items: make(0x1_4132_6980, 0x100),
            walks: make(0x1_4133_fd50, 0x80),
            sounds: make(0x1_4135_5b00, 0x80),
            quests: make(0x1_4134_9720, 0x100),
            animations: 0,
        };
        // Custom events and statistics, which end with all others.
        make(0x1_4131_29c0, 0x80);
        make(0x1_4147_4910, 0x80);
        write(ANIMATION_CALLBACKS, 0, 0_usize);
        call!(0x1_4143_c760 => usize);
        self.handlers.animations = get(ANIMATION_CALLBACKS, 0);
        for thing in THINGS {
            self.renew_animations(thing);
            self.set_base(thing, None);
        }
        QUEST_CALLBACKS.set(self.handlers.quests);
        TOLD.take();
    }

    /// What scripts were told since the last time.
    pub fn told(&self) -> Vec<Told> {
        // Otherwise an argument would be the script that an event before made, if that one extends the class that is
        // wanted now. `RemoveAllBoundObjects` belongs to the second base class of the machine.
        for form in world::all_forms() {
            call!(0x1_4273_81f0, self.original.machine + 0x10, Handle::Form(form).bits() => usize);
        }
        assert_eq!(self.original.log(), []);
        TOLD.take()
    }
}

/// Gives a machine other virtual functions, and the object that knows what handles mean.
fn change_functions(
    keeper: usize,
    machine: usize,
    own: &[(usize, *const c_void)],
    of_handles: &[(usize, *const c_void)],
) {
    /// Where the machine has that object, and how many virtual functions are copied. The class has fewer.
    const HANDLES: usize = 0x90;
    const COUNT: usize = 0x60;

    let theirs: usize = get(machine, 0);
    let table = memory(COUNT * 8);
    for place in 0..COUNT {
        write(table, place * 8, get::<usize>(theirs, place * 8));
    }
    for &(place, function) in own {
        write(table, place * 8, function);
    }
    write(machine, 0, table);
    let handles: usize = get(get::<usize>(machine, HANDLES), 0);
    for &(place, function) in of_handles {
        write(handles, place * 8, function);
    }
    // The `GameVM` has one too.
    write(keeper, 0x1e0, handles);
}

/// Makes the forms and aliases.
fn make_world(collection: usize) {
    let table = |named: &[(usize, *const c_void)]| {
        let table = memory(0x2000);
        for place in 0..0x400 {
            write(table, place * 8, zero as *const c_void);
        }
        for &(place, function) in named {
            write(table, place * 8, function);
        }
        table
    };
    let keywords = table(&[(1, has_keyword as _)]);
    let holder = table(&[(4, animations_of as _)]);
    let of_form = table(&[]);
    // `IsBoundObject`.
    let of_bound = table(&[(46, one as _)]);
    // `GetReference`, twice, and whether somebody is in a faction.
    let of_reference = table(&[(50, itself as _), (51, itself as _), (0x850 / 8, is_member as _)]);
    let mut forms = HashMap::new();
    for form in world::all_forms() {
        let (made, is_reference) = (memory(FORM_SIZE), world::is_reference(form));
        let functions = if is_reference {
            of_reference
        } else if world::is_bound(form) {
            of_bound
        } else {
            of_form
        };
        write(made, 0, functions);
        write(made, NUMBER, form.0);
        write(made, KIND, type_of(form) as u8);
        write(made, KEYWORD_FORM + 8, keywords);
        if is_reference {
            // The count of those who have it, with a table in front for who lets it go.
            write(made, 0x20, of_form);
            write(made, 0x28, 1_000_000_u32);
            write(made, 0x50, keywords);
            write(made, HOLDER, holder);
            write(made, 0x100, form.0 as usize);
        }
        forms.insert(form, made);
    }
    for (list, items) in LISTS {
        // A part of a list comes from plugins, and another from scripts.
        let (from_plugins, from_scripts) = items.split_at(items.len() / 2);
        let (pointers, numbers, added) = (memory(0x80), memory(0x80), memory(0x20));
        for (place, item) in from_plugins.iter().enumerate() {
            write(pointers, place * 8, forms[item]);
        }
        for (place, item) in from_scripts.iter().enumerate() {
            write(numbers, place * 4, item.0);
        }
        write(added, 0, numbers);
        write(added, 0x10, from_scripts.len() as u32);
        write(forms[&list], 0x20, pointers);
        write(forms[&list], 0x30, from_plugins.len() as u32);
        write(forms[&list], 0x38, added);
    }
    if get::<usize>(collection, 0) == 0 {
        write(collection, 0, make_text("RefCollectionAlias"));
    }
    extern "win64" fn name(alias: usize) -> usize {
        alias + 0x40
    }
    let of_alias = table(&[(3, name as _)]);
    let aliases = ALIASES.map(|alias| {
        let Handle::Alias { quest, alias: number } = alias else { panic!("these are aliases") };
        let made = memory(0x80);
        write(made, 0, of_alias);
        write(made, 0x10, forms[&quest]);
        write(made, 0x18, u32::from(number));
        let class = if alias == ALIASES[2] { get(collection, 0) } else { make_text("RefAlias") };
        write(made, 0x40, class);
        made
    });
    for (quest, aliases) in [(QUESTS[0], &aliases[..2]), (QUESTS[1], &aliases[2..])] {
        let list = memory(0x20);
        for (place, &alias) in aliases.iter().enumerate() {
            write(list, place * 8, alias);
        }
        write(forms[&quest], 0x70, list);
        write(forms[&quest], 0x80, aliases.len() as u32);
    }
    FORMS.set(forms);
    ALIAS_OBJECTS.set(aliases.to_vec());
}

/// Gives a reference a `BSAnimationGraphManager` with one graph. Only the source of its events is used.
fn make_animations(reference: usize) {
    let (animations, graph) = (memory(0x100), memory(0x400));
    write(animations, 8, 1_000_000_u32);
    // The one graph is in the object itself.
    write(animations, 0x40, 0x8000_0001_u32);
    write(animations, 0x48, graph);
    write(animations, 0x50, 1_u32);
    write(reference, ANIMATIONS, animations);
}

/// The scripts of the game that are needed here.
fn classes() -> original::Files {
    let archive = Archive::open(data::folder().join("Fallout4 - Misc.ba2")).unwrap();
    let mut files = HashMap::new();
    for entry in archive.entries() {
        let path = data::path_of(entry).replace('\\', "/").to_lowercase();
        // Those of mods and quests are in folders, or have underscores or numbers in their names.
        if let Some(class) = path.strip_prefix("scripts/").and_then(|name| name.strip_suffix(".pex"))
            && class.bytes().all(|letter| letter.is_ascii_alphabetic())
        {
            files.insert(class.to_owned(), archive.read(entry).unwrap());
        }
    }
    Rc::new(files)
}

/// The number for no thing, and that of a thing.
fn bits(handle: Option<Handle>) -> u64 {
    handle.map_or(Handle::NONE, Handle::bits)
}

fn at(form: Option<FormId>) -> usize {
    form.map_or(0, address)
}

/// The place of a smart pointer to the object of a listener.
fn object(listener: usize) -> usize {
    OBJECTS.with_borrow(|objects| (&raw const objects[listener]).expose_provenance())
}

fn name(text: &str) -> usize {
    let name = memory(8);
    write(name, 0, make_text(text));
    name
}

/// An event of the game: memory with these fields.
fn event(fields: &[(usize, u64)]) -> usize {
    let event = memory(0x120);
    for &(offset, value) in fields {
        // Small numbers may stand side by side. All are written from the lowest offset on.
        write(event, offset, value);
    }
    event
}

/// Lets a handler hear of an event. It has a base class for each kind, whose second virtual function hears of it.
fn send(function: usize, handler: usize, event: usize) {
    let hears_with = |base: &usize| {
        let table: usize = get(handler, *base);
        (0x1_4000_0000..0x1_5000_0000).contains(&table) && get::<usize>(table, 8) == function
    };
    let base = [0, 8, 0x10, 0x18].into_iter().find(hears_with).expect("a base class for the event");
    call!(function, handler + base, event, 0 => usize);
}

/// Calls a function with a number that is not whole as the second argument.
fn call_with_length(function: usize, handler: usize, length: f32, number: u32, last: usize) {
    // SAFETY: each caller names a function with this signature.
    unsafe {
        let function: unsafe extern "win64" fn(usize, f32, u32, usize) = std::mem::transmute(function);
        function(handler, length, number, last);
    }
}

/// What can be asked of the handlers. All names are those of the port.
impl Theirs<'_> {
    pub fn set_time(&self, played: u32, with_menus: u32, days: f32, is_resting: bool) {
        let keeper = self.original.keeper;
        DAYS.set(days);
        IS_RESTING.set(is_resting);
        write(keeper, 0x60c, played);
        write(keeper, 0x610, with_menus);
        // `GameVM::UpdateGameTimeImpl`.
        call!(0x1_4137_7980, keeper => usize);
    }

    pub fn update(&self) {
        let mut count = 0_u32;
        let Handlers { timers, distances, sights, .. } = self.handlers;
        for (function, handler) in [(0x1_4146_ca80_usize, timers), (0x1_4132_fea0, sights), (0x1_4147_a4c0, distances)]
        {
            call!(function, handler, &raw mut count => usize);
        }
    }

    /// Calls a function of `ScriptObject` for a listener, or for a script that is on nothing. Gives what it says in the
    /// log, and what it returns if that is a `bool`.
    pub fn ask(&self, function: usize, listener: Option<usize>, given: &[Given]) -> (Vec<String>, bool) {
        let object_on = |handle: Option<Handle>| {
            let object = self.original.object("ScriptObject").expect("the class");
            if let Some(handle) = handle {
                self.original.bind(object, handle.bits());
            }
            object.0
        };
        let script = listener.map_or_else(|| object_on(None), |listener| get(object(listener), 0));
        let mut words = [0_usize; 9];
        for (word, given) in words.iter_mut().zip(given) {
            *word = match *given {
                Given::Script(handle) => handle.map_or(0, |handle| object_on(Some(handle))),
                Given::Form(form) => at(form),
                Given::Number(number) => number.to_bits() as usize,
                Given::Whole(number) => number as u32 as usize,
                Given::Yes(yes) => yes.into(),
                Given::Text(text) => name(text),
            };
        }
        let machine = self.original.machine;
        let [first, second, third, fourth, fifth, sixth, seventh, eighth, ninth] = words;
        // Only the first argument is in a register, and only one of these functions has a number that is not whole there.
        // SAFETY: the caller names a function with these arguments. What it does not take is not looked at.
        let gave = unsafe {
            if let Some(&Given::Number(number)) = given.first() {
                let function: unsafe extern "win64" fn(usize, u32, usize, f32, usize) -> bool =
                    std::mem::transmute(function);
                function(machine, 0, script, number, second)
            } else {
                type Function = unsafe extern "win64" fn(
                    usize,
                    u32,
                    usize,
                    usize,
                    usize,
                    usize,
                    usize,
                    usize,
                    usize,
                    usize,
                    usize,
                    usize,
                ) -> bool;
                let function: Function = std::mem::transmute(function);
                function(machine, 0, script, first, second, third, fourth, fifth, sixth, seventh, eighth, ninth)
            }
        };
        (self.original.log().into_iter().map(|(_, text)| text).collect(), gave)
    }

    /// Calls `Wait`, `WaitMenuMode` or `WaitGameTime`.
    pub fn wait(&self, clock: usize, length: f32, stack: u32) {
        let function: usize = [0x1_4145_2460, 0x1_4145_24c0, 0x1_4145_2490][clock];
        // SAFETY: all of them have this signature. The class that they are called on is never looked at.
        let waits = unsafe {
            let function: unsafe extern "win64" fn(usize, u32, usize, f32) -> bool = std::mem::transmute(function);
            function(self.original.machine, stack, 0, length)
        };
        assert!(waits, "a script always waits");
    }

    pub fn start_timer(&self, in_world: bool, listener: usize, number: u32, length: f32) {
        let function: usize = if in_world { 0x1_4146_dfc0 } else { 0x1_4146_db90 };
        call_with_length(function, self.handlers.timers, length, number, object(listener));
    }

    pub fn cancel_timer(&self, in_world: bool, listener: usize, number: u32) {
        let function: usize = if in_world { 0x1_4146_e290 } else { 0x1_4146_de50 };
        call!(function, self.handlers.timers, number, object(listener) => usize);
    }

    /// `GameVM::UnregisterForAllEvents` of one script.
    pub fn forget(&self, listener: usize) {
        call!(0x1_4137_2f30, self.original.keeper, object(listener) => usize);
    }

    /// The parts of `GameVM::ForceReleaseObject` for what others want to know of a thing.
    pub fn forget_thing(&self, thing: Handle) {
        let Handlers { fights, distances, sights, .. } = self.handlers;
        for (function, handler) in [(0x1_412e_bea0_usize, fights), (0x1_4147_ad70, distances), (0x1_4133_0b30, sights)]
        {
            call!(function, handler, thing.bits() => usize);
        }
    }

    /// The parts of `GameVM::HandleChanged` for what others want to know of a thing.
    pub fn rename(&self, from: Handle, to: Handle) {
        let Handlers { fights, distances, sights, .. } = self.handlers;
        for (function, handler) in [(0x1_412e_bfa0_usize, fights), (0x1_4147_ae90, distances), (0x1_4133_0c50, sights)]
        {
            call!(function, handler, from.bits(), to.bits() => usize);
        }
    }

    pub fn register_distance(&self, listener: usize, [one, other]: [Handle; 2], is_less: bool, distance: f32) {
        let function: usize = if is_less { 0x1_4147_a9f0 } else { 0x1_4147_aac0 };
        // SAFETY: the signature of both.
        unsafe {
            let function: unsafe extern "win64" fn(usize, usize, u64, u64, f32) = std::mem::transmute(function);
            function(self.handlers.distances, object(listener), one.bits(), other.bits(), distance);
        }
    }

    pub fn unregister_distance(&self, listener: usize, [one, other]: [Handle; 2]) {
        call!(0x1_4147_ab90, self.handlers.distances, object(listener), one.bits(), other.bits() => usize);
    }

    pub fn register_sight(
        &self,
        listener: usize,
        [viewer, target]: [Handle; 2],
        is_gain: bool,
        nodes: Option<[&str; 2]>,
    ) {
        let (sights, listener) = (self.handlers.sights, object(listener));
        match nodes {
            None => {
                let function: usize = if is_gain { 0x1_4133_0690 } else { 0x1_4133_0750 };
                call!(function, sights, listener, viewer.bits(), target.bits() => usize);
            }
            Some(nodes) => {
                let function: usize = if is_gain { 0x1_4133_0810 } else { 0x1_4133_08f0 };
                let [from, to] = nodes.map(name);
                call!(function, sights, listener, viewer.bits(), from, target.bits(), to => usize);
            }
        }
    }

    pub fn unregister_sight(&self, listener: usize, [viewer, target]: [Handle; 2]) {
        call!(0x1_4133_09d0, self.handlers.sights, object(listener), viewer.bits(), target.bits() => usize);
    }

    /// Adds somebody who wants to know when the player sleeps, waits or teleports, or removes them.
    pub fn register_player(&self, what: usize, listener: usize, is_wanted: bool) {
        let Handlers { sleep, wait, teleport, .. } = self.handlers;
        let (handler, add, remove) = [
            (sleep, 0x1_4135_3d60_usize, 0x1_4135_3d70_usize),
            (wait, 0x1_4147_fa40, 0x1_4147_fa50),
            (teleport, 0x1_4146_c160, 0x1_4146_c170),
        ][what];
        call!(if is_wanted { add } else { remove }, handler, object(listener) => usize);
    }

    pub fn tell_sleep(&self, begin: f32, end: f32, bed: Option<FormId>) {
        let times = u64::from(begin.to_bits()) | u64::from(end.to_bits()) << 32;
        let event = event(&[(0, times), (8, at(bed) as u64)]);
        send(0x1_4135_3d80, self.handlers.sleep, event);
    }

    pub fn tell_sleep_end(&self, was_interrupted: bool, bed: Option<FormId>) {
        let event = event(&[(0, was_interrupted.into()), (8, at(bed) as u64)]);
        send(0x1_4135_3e70, self.handlers.sleep, event);
    }

    pub fn tell_wait(&self, begin: f32, end: f32) {
        let times = u64::from(begin.to_bits()) | u64::from(end.to_bits()) << 32;
        send(0x1_4147_fa60, self.handlers.wait, event(&[(0, times)]));
    }

    pub fn tell_wait_end(&self, was_interrupted: bool) {
        send(0x1_4147_fb50, self.handlers.wait, event(&[(0, was_interrupted.into())]));
    }

    pub fn tell_teleport(&self) {
        call!(0x1_4146_c180, self.handlers.teleport => usize);
    }

    /// `numbers` are those for power attacks, sneaking, bashing and blocking, as the handler has them.
    #[expect(clippy::too_many_arguments, reason = "the original has as many")]
    pub fn register_hit(
        &self,
        is_wanted: bool,
        listener: usize,
        target: Handle,
        aggressor: Option<Handle>,
        source: Option<FormId>,
        projectile: Option<FormId>,
        numbers: [u32; 4],
        is_match: bool,
    ) {
        let function: usize = if is_wanted { 0x1_412e_ab50 } else { 0x1_412e_ac80 };
        let [power, sneak, bash, block] = numbers;
        // SAFETY: the signature of both.
        unsafe {
            type Register =
                unsafe extern "win64" fn(usize, usize, u64, u64, usize, usize, u32, u32, u32, u32, bool) -> usize;
            let function: Register = std::mem::transmute::<usize, _>(function);
            let (handler, listener) = (self.handlers.fights, object(listener));
            let (source, projectile) = (at(source), at(projectile));
            let (target, aggressor) = (target.bits(), bits(aggressor));
            function(handler, listener, target, aggressor, source, projectile, power, sneak, bash, block, is_match);
        }
    }

    pub fn unregister_hits(&self, listener: usize, target: Option<Handle>) {
        call!(0x1_412e_adb0, self.handlers.fights, object(listener), bits(target) => usize);
    }

    #[expect(clippy::too_many_arguments, reason = "a hit has as many parts")]
    pub fn tell_hit(
        &self,
        target: FormId,
        aggressor: Option<FormId>,
        source: Option<FormId>,
        projectile: Option<FormId>,
        flags: Option<u32>,
        material: &str,
    ) {
        let number = |form: Option<FormId>| u64::from(form.map_or(0, |form| form.0));
        let event = event(&[
            (0xc4, flags.unwrap_or(u32::MAX).into()),
            (0xe0, address(target) as u64),
            (0xe8, at(aggressor) as u64),
            (0xf0, make_text(material) as u64),
            (0xf8, number(source) | number(projectile) << 32),
            (0x100, flags.is_some().into()),
        ]);
        send(0x1_412e_b7a0, self.handlers.fights, event);
    }

    pub fn register_effect(
        &self,
        is_wanted: bool,
        listener: usize,
        target: Handle,
        caster: Option<Handle>,
        effect: Option<FormId>,
        is_match: bool,
    ) {
        let function: usize = if is_wanted { 0x1_412e_b070 } else { 0x1_412e_b150 };
        let (handler, effect) = (self.handlers.fights, at(effect));
        call!(function, handler, object(listener), target.bits(), bits(caster), effect, is_match => usize);
    }

    pub fn tell_effect(&self, target: FormId, caster: Option<FormId>, effect: Option<FormId>) {
        let number = effect.map_or(0, |form| form.0);
        let event = event(&[(0, address(target) as u64), (8, at(caster) as u64), (0x10, number.into())]);
        send(0x1_412e_bac0, self.handlers.fights, event);
    }

    pub fn register_radiation(&self, is_wanted: bool, listener: usize, target: Handle) {
        let function: usize = if is_wanted { 0x1_412e_b4b0 } else { 0x1_412e_b570 };
        // The second one takes the place of the handle.
        let handle = target.bits();
        call!(function, self.handlers.fights, object(listener), handle => usize);
    }

    pub fn tell_radiation(&self, target: FormId, is_ingested: bool) {
        let event = event(&[(0, address(target) as u64), (8, is_ingested.into())]);
        send(0x1_412e_bcd0, self.handlers.fights, event);
    }

    pub fn register_menu(&self, is_wanted: bool, listener: usize, menu: &str) {
        let function: usize = if is_wanted { 0x1_4133_6f50 } else { 0x1_4133_7010 };
        call!(function, self.handlers.menus, object(listener), name(menu) => usize);
    }

    pub fn tell_menu(&self, menu: &str, is_opening: bool) {
        let event = event(&[(0, make_text(menu) as u64), (8, is_opening.into())]);
        send(0x1_4133_7600, self.handlers.menus, event);
    }

    pub fn register_looks(&self, is_wanted: bool, listener: usize) {
        let function: usize = if is_wanted { 0x1_4133_71c0 } else { 0x1_4133_7270 };
        call!(function, self.handlers.menus, object(listener) => usize);
    }

    pub fn tell_looks(&self, flavor: u32) {
        send(0x1_4133_76c0, self.handlers.menus, event(&[(0, flavor.into())]));
    }

    pub fn register_tutorial(&self, is_wanted: bool, listener: usize, what: &str) {
        let function: usize = if is_wanted { 0x1_4133_7360 } else { 0x1_4133_7420 };
        call!(function, self.handlers.menus, object(listener), name(what) => usize);
    }

    pub fn tell_tutorial(&self, what: &str, message: Option<FormId>) {
        let event = event(&[(0, make_text(what) as u64), (8, at(message) as u64)]);
        send(0x1_4133_77a0, self.handlers.menus, event);
    }

    pub fn filter_items(&self, is_wanted: bool, listener: usize, filter: Option<FormId>) {
        let function: usize = if is_wanted { 0x1_4132_7160 } else { 0x1_4132_73c0 };
        call!(function, self.handlers.items, object(listener), at(filter) => usize);
    }

    pub fn clear_item_filters(&self, listener: usize) {
        call!(0x1_4132_7540, self.handlers.items, object(listener) => usize);
    }

    pub fn move_items(&self, base: FormId, count: i32, reference: u32, number: u16, from: u32, to: u32) {
        let pair = |low: u32, high: u32| u64::from(low) | u64::from(high) << 32;
        let event =
            event(&[(0, pair(from, to)), (8, pair(base.0, count as u32)), (0x10, pair(reference, number.into()))]);
        send(0x1_4132_7e20, self.handlers.items, event);
    }

    pub fn equip(&self, actor: FormId, base: FormId, reference: u32, number: u16, is_equipped: bool) {
        let event = event(&[
            (0, address(actor) as u64),
            (8, u64::from(base.0) | u64::from(reference) << 32),
            (0x10, u64::from(number) | u64::from(is_equipped) << 16),
        ]);
        send(0x1_4132_8570, self.handlers.items, event);
    }

    pub fn play(&self, reference: Option<FormId>, player: Option<FormId>, owner: u32, number: u16) {
        let event = event(&[
            (0, at(reference) as u64),
            (8, at(player) as u64),
            (0x10, u64::from(owner) | u64::from(number) << 32),
        ]);
        send(0x1_4132_7ad0, self.handlers.items, event);
    }

    pub fn speak(&self, player: FormId, reference: Option<FormId>, owner: u32, item: u16, text: &str, number: f32) {
        let event = event(&[
            (0, address(player) as u64),
            (8, make_text(text) as u64),
            (0x10, number.to_bits().into()),
            (0x18, at(reference) as u64),
            (0x20, u64::from(owner) | u64::from(item) << 32),
        ]);
        send(0x1_4132_7640, self.handlers.items, event);
    }

    pub fn register_animation(&self, is_wanted: bool, listener: usize, sender: FormId, what: &str) -> bool {
        let function: usize = if is_wanted { 0x1_412c_b290 } else { 0x1_412c_b380 };
        let wanted = event(&[(0, sender.0.into()), (8, make_text(what) as u64)]);
        let has_begun = call!(function, self.handlers.animations, wanted, object(listener) => bool);
        has_begun && is_wanted
    }

    pub fn wait_for_animations(&self, stack: u32, events: &[(FormId, &str)]) -> bool {
        let items = memory(events.len() * 0x10 + 0x10);
        for (place, (sender, what)) in events.iter().enumerate() {
            write(items, place * 0x10, sender.0);
            write(items, place * 0x10 + 8, make_text(what));
        }
        let (animations, machine) = (self.handlers.animations, self.original.machine);
        if events.len() == 1 {
            return call!(0x1_412c_af30, animations, items, machine, stack => bool);
        }
        let list = event(&[(0, items as u64), (8, events.len() as u64), (0x10, events.len() as u64)]);
        call!(0x1_412c_b080, animations, list, machine, stack => bool)
    }

    /// Lets the animations of a reference say something, if somebody listens to them.
    pub fn animate(&self, sender: FormId, what: &str) {
        /// Where a graph has the source of these events, and where that has the list of who listens.
        const SOURCE: usize = 0x68;
        const LISTENERS: usize = 8;

        let animations: usize = get(address(sender), ANIMATIONS);
        let source = get::<usize>(animations, 0x48) + SOURCE;
        if get::<u32>(source, LISTENERS + 0x10) == 0 {
            return;
        }
        let listener: usize = get(get(source, LISTENERS), 0);
        let event = event(&[(8, make_text(what) as u64)]);
        call!(0x1_412c_a100, listener, event, source => usize);
    }

    /// Gives a reference new animations, which nobody listens to.
    pub fn renew_animations(&self, reference: FormId) {
        make_animations(address(reference));
    }

    /// Says what a reference is made from.
    pub fn set_base(&self, reference: FormId, base: Option<FormId>) {
        const BASE: usize = 0xe0;
        write(address(reference), BASE, at(base));
    }

    pub fn wait_for_walk(&self, walk: u32, stack: u32) {
        assert!(call!(0x1_4133_fe70, self.handlers.walks, walk, self.original.machine, stack => bool));
    }

    pub fn end_walk(&self, walk: u32, has_arrived: bool) {
        let event = event(&[(0, u64::from(walk) | u64::from(has_arrived) << 32)]);
        send(0x1_4134_0540, self.handlers.walks, event);
    }

    pub fn wait_for_sound(&self, sound: u32, stack: u32) {
        let handle = event(&[(0, sound.into())]);
        assert!(call!(0x1_4135_5ba0, self.handlers.sounds, handle, stack, self.original.machine => bool));
    }

    pub fn end_sound(&self, sound: u32, was_played: bool) {
        call!(0x1_4135_65c0, sound, was_played => usize);
    }

    pub fn wait_for_story(&self, event: u32, stack: u32) {
        call!(0x1_4134_b360, self.handlers.quests, event, stack, self.original.machine => usize);
    }

    pub fn end_story(&self, number: u32, has_begun_quest: bool) {
        let event = event(&[(0, u64::from(number) | u64::from(has_begun_quest) << 32)]);
        send(0x1_4134_a290, self.handlers.quests, event);
    }

    pub fn wait_for_quest(&self, quest: FormId, stage: Option<u16>, stack: u32) {
        let machine = self.original.machine;
        let (has_stage, stage) = (stage.is_some(), stage.unwrap_or_default());
        call!(0x1_4134_b0d0, self.handlers.quests, quest.0, has_stage, stage, stack, machine => usize);
    }

    pub fn end_quest_wait(&self, quest: FormId, has_started: bool, has_failed: bool, is_stage_set: bool) {
        IS_STAGE_SET.set(is_stage_set);
        let flags = u64::from(has_started) << 32 | u64::from(has_failed) << 40;
        send(0x1_4134_9f00, self.handlers.quests, event(&[(0, u64::from(quest.0) | flags)]));
    }

    pub fn wait_for_stage(&self, quest: FormId, stage: u16, stack: u32) {
        let (quests, machine) = (self.handlers.quests, self.original.machine);
        assert!(call!(0x1_4134_98f0, quests, quest.0, stage, stack, machine => bool));
    }

    pub fn stop_waiting_for_stage(&self, quest: FormId, stage: u16, stack: u32) {
        call!(0x1_4134_9b80, self.handlers.quests, quest.0, stage, stack => usize);
    }

    pub fn end_stage_part(&self, quest: FormId, stage: u16, part: u8) {
        end_stage_part(self.handlers.quests, quest, stage, part);
    }

    /// Says which parts stages have.
    pub fn set_stages(&self, stages: Vec<(u16, Vec<u8>)>) {
        STAGES.set(stages);
    }
}

/// A `BSFixedString` as the port has it, for comparing.
pub fn plain(mut told: Vec<Told>) -> Vec<Told> {
    for told in &mut told {
        let (name, arguments) = match told {
            Told::Event(_, name, arguments) | Told::Related(_, name, arguments) => (name, arguments),
            Told::All { name, arguments, .. } => (name, arguments),
            Told::Return(..) | Told::Forgotten(_) => continue,
        };
        name.make_ascii_lowercase();
        for argument in arguments {
            match argument {
                Value::Object { class, .. } => *class = Name::new(&class.to_lowercase()),
                Value::Text(text) => *text = text.to_lowercase().into(),
                _ => {}
            }
        }
    }
    told
}
