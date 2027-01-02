//! The menu itself: the game's one and the port's tell their movies the same, and do the same deeds.

use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_void},
    rc::Rc,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::{formulas::stealing::Loot, name::Name, random::Random};
use f4_forms::{FormId, Forms};
use f4_oracle::game::Game;
use f4_platform::input::controls::Context;
use f4_ui::{
    items::{
        KnownForms, Thing,
        card::{Numbers, Ratings},
        list::Entry,
    },
    menu::{Action, Depth, Features, Menu, MenuKind, Menus, Reach},
    menus::container::{
        self, Companion, Container, Deed, Ending, EquipCheck, Exchange, Host, Load, Opening, Purse, Side, TakingAll,
        View, Wish,
    },
    movie::{Calls, Input, Movie, Object as MovieObject, Value},
    stack::{Change, Player as MoviePlayer, Stack, Surroundings},
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    Address, call,
    lists::{CONTAINER, HAS_GRENADE, IS_INVULNERABLE, PLAYER, Situation, entries_there, fill, with_references},
    loaded::Loaded,
    locked,
    moves::{
        DEEDS, IS_DEAD, IS_FRAME, LYING, PICKS, UPDATES, World, id_of, make_up, usual_core, without_repeated_clothes,
    },
    player::{
        Both, FEELS_WEIGHT, HAS_PERK_TO_PLANT, IS_IN_POWER_ARMOR, Player, can_steal_worn, dress, is_wanted,
        known_owners, mixed, owner_allows,
    },
    read, rounds,
    values::{Raw, Store, THEIRS, Tree},
    write, zeros,
};

/// The form of each entry of a list, and its stacks.
type Entries = Vec<(FormId, Vec<u16>)>;

/// The game's menu, while it is open.
static MENU: AtomicUsize = AtomicUsize::new(0);
/// What its two lists have.
static ENTRIES: Mutex<[Entries; 2]> = Mutex::new([Vec::new(), Vec::new()]);

// What is made up, for both.
static IS_DETECTED: AtomicBool = AtomicBool::new(false);
/// Whether the form of somebody has a name.
static HAS_NAME: AtomicBool = AtomicBool::new(false);
/// What is true of the lid: 1 if it is open, 2 while it opens.
static LID: AtomicU32 = AtomicU32::new(0);
/// For numbers that differ from round to round.
static SEED: AtomicU32 = AtomicU32::new(0);

/// Where a menu has its lists, and in a list, where the entries are.
const LISTS: [usize; 2] = [0x1a0, 0x220];
const ITEMS: usize = 0x60;
const SIDES: [Side; 2] = [Side::Player, Side::Container];

fn log(text: impl Into<String>) {
    locked(&THEIRS).log.push(text.into());
}

/// Tells the game's menu what changed in one of its lists.
pub fn hear(interface: Address, event: &[u32; 2]) {
    /// Where a menu has what listens to its lists.
    const LISTENER: usize = 0xe0;
    let menu = MENU.load(Relaxed);
    if menu != 0 && LISTS.iter().any(|list| menu + list == interface) {
        let hear = HEAR.load(Relaxed);
        // SAFETY: this is `ContainerMenuBase::ProcessEvent`, and the menu is one.
        unsafe {
            let hear: unsafe extern "win64" fn(Address, &[u32; 2], Address) -> u32 =
                std::mem::transmute(std::ptr::with_exposed_provenance::<c_void>(hear));
            hear(menu + LISTENER, event, interface);
        }
    }
}
static HEAR: AtomicUsize = AtomicUsize::new(0);

/// An entry as the log shows it, by the address that the game has for it.
fn entry_at(address: Address) -> Option<(Side, FormId, Vec<u16>)> {
    let menu = MENU.load(Relaxed);
    SIDES.into_iter().zip(LISTS).zip(&*locked(&ENTRIES)).find_map(|((side, list), entries)| {
        let first: Address = read(menu, list + ITEMS);
        let place = address.checked_sub(first)? / 0x20;
        let (object, stacks) = entries.get(place)?;
        Some((side, *object, stacks.clone()))
    })
}

fn about(what: &str, side: Side, object: FormId, stack: u16) -> String {
    format!("{what} {side:?} {object} {stack}")
}

fn log_entry(what: &str, address: Address) {
    if let Some((side, object, stacks)) = entry_at(address) {
        log(about(what, side, object, stacks[0]));
    }
}

unsafe extern "win64" fn play(sound: *const c_char) {
    // SAFETY: the game gives a name.
    log(format!("play {}", unsafe { CStr::from_ptr(sound) }.to_str().unwrap()));
}

/// The text of a `BSFixedString`.
fn text(name: Address) -> String {
    const HEAD: usize = 0x18;
    // SAFETY: the text comes after the head, and ends with a zero byte.
    unsafe { f4_oracle::game::text(std::ptr::with_exposed_provenance(read::<Address>(name, 0) + HEAD)) }.to_owned()
}

extern "win64" fn teach(_: Address, event: Address) {
    log(format!("teach {}", text(event)));
}

extern "win64" fn add_dropped(_: Address) {
    log("show what was dropped");
}

extern "win64" fn add_core(_: Address) {
    log("show the core");
}

extern "win64" fn hide_temporary(_: Address) {
    log("hide them");
}

extern "win64" fn set_color(_: Address, warns: bool) {
    log(format!("warning {warns}"));
}

extern "win64" fn ask_short_name(_: Address) -> *const c_char {
    if HAS_NAME.load(Relaxed) { c"Rex".as_ptr() } else { c"".as_ptr() }
}

fn number(about: u32, most: u32) -> u32 {
    mixed(&[SEED.load(Relaxed), about]) % most
}

fn load_there() -> Load {
    Load { now: number(1, 300) as f32, most: number(2, 320) as f32 }
}

extern "win64" fn weight_there(_: Address) -> f32 {
    load_there().now
}

extern "win64" fn most_there(_: Address) -> f32 {
    load_there().most
}

fn purse_of(side: Side) -> Purse {
    let caps = number(3 + side as u32, 5000);
    match side {
        Side::Player => Purse { weight: number(5, 9000) as f32 / 16.0, most: number(6, 9000) as f32 / 16.0, caps },
        Side::Container => Purse { caps, ..Purse::default() },
    }
}

extern "win64" fn encumbrance(_: Address, weight: &mut f32, most: &mut f32) {
    Purse { weight: *weight, most: *most, .. } = purse_of(Side::Player);
}

extern "win64" fn caps(reference: Address) -> u32 {
    let is_player = read::<u32>(reference, 0x28) >> 11 == PLAYER;
    purse_of(if is_player { Side::Player } else { Side::Container }).caps
}

fn chance_for(object: FormId, value: u32, weight: f32, is_given: bool) -> i32 {
    (mixed(&[object.0, value, weight.to_bits(), is_given.into()]) % 100) as i32
}

extern "win64" fn chance(
    _: f32,
    _: f32,
    value: u32,
    weight: f32,
    _: Address,
    _: Address,
    object: Address,
    is_given: bool,
) -> i32 {
    chance_for(id_of(object), value, weight, is_given)
}

fn can_use(object: FormId) -> bool {
    !mixed(&[object.0, 7]).is_multiple_of(4)
}

extern "win64" fn can_use_weapon(_: Address, weapon: &Address, _: bool) -> bool {
    can_use(id_of(*weapon))
}

extern "win64" fn can_wear_armor(armor: Address, _: Address) -> bool {
    can_use(id_of(armor))
}

/// `Actor::GetNPC`, for somebody whose form has a race.
extern "win64" fn form_of_person(_: Address) -> Address {
    static FORM: AtomicUsize = AtomicUsize::new(0);
    const RACE: usize = 0x1b8;
    if FORM.load(Relaxed) == 0 {
        let form = zeros(0x200);
        write(form, RACE, 1_usize);
        FORM.store(form, Relaxed);
    }
    FORM.load(Relaxed)
}

/// What the game says about wearing something: 0 that it works, 5 that it stays as it is, and others why it does not.
fn check_of(object: FormId, stack: u16) -> u32 {
    [0, 0, 5, 1, 2][(mixed(&[object.0, stack.into()]) % 5) as usize]
}

extern "win64" fn check_equip(_: Address, _: Address, entry: Address, _: u32) -> u32 {
    entry_at(entry).map_or(9, |(_, object, stacks)| check_of(object, stacks[0]))
}

extern "win64" fn toggle(_: Address, _: Address, entry: Address) {
    log_entry("toggle", entry);
}

extern "win64" fn redraw_list(_: Address, _: Address, _: u32, _: Address) {
    log("refresh");
}

extern "win64" fn show_alone(_: Address, entry: Address) {
    log_entry("inspect", entry);
}

extern "win64" fn show_model(_: Address, entry: Address) {
    log_entry("model", entry);
}

extern "win64" fn ask() {
    log("ask");
}

extern "win64" fn detection() -> i32 {
    if IS_DETECTED.load(Relaxed) { 30 } else { -5 }
}

extern "win64" fn lid(_: Address) -> u32 {
    LID.load(Relaxed)
}

extern "win64" fn use_container(_: Address, _: Address) {
    log("close the lid");
}

extern "win64" fn raise_alarm(_: Address, _: Address, _: Address, _: u32, value: u32) {
    log(format!("alarm {value}"));
    super::quick::note_alarm(value);
}

extern "win64" fn count_loaded(_: Address) {
    log("count what is loaded");
}

extern "win64" fn usual_state() -> u32 {
    2
}

extern "win64" fn pause() {
    log("pause");
}

extern "win64" fn nothing() -> usize {
    0
}

/// Lets the game find what only this test needs.
pub fn prepare(game: &mut Game) {
    let functions: [(usize, *const c_void); 40] = [
        (0x1_4211_0390, note_function as *const c_void),
        (0x1_412b_e320, play as *const c_void),
        // Sending a `TutorialEvent`.
        (0x1_40b1_4510, teach as *const c_void),
        // `ContainerMenu::AddTempDroppedItems`, `AddTempFusionCore` and `RemoveTempItems`.
        (0x1_4126_5a80, add_dropped as *const c_void),
        (0x1_4126_5b00, add_core as *const c_void),
        (0x1_4126_5c00, hide_temporary as *const c_void),
        // `BSGFxShaderFXTarget::SetToHUDColor` and `SetBackgroundEnabled`.
        (0x1_420f_1d40, set_color as *const c_void),
        (0x1_420f_1d10, nothing as *const c_void),
        // `TESNPC::GetShortName`.
        (0x1_405b_40b0, ask_short_name as *const c_void),
        // What somebody carries and can carry, and `PlayerCharacter::GetInventoryEncumbrance`, `GetGoldAmount`.
        (0x1_4040_0470, weight_there as *const c_void),
        (0x1_40d8_71f0, most_there as *const c_void),
        (0x1_40e9_a4c0, encumbrance as *const c_void),
        (0x1_403f_a8d0, caps as *const c_void),
        (0x1_4065_d360, chance as *const c_void),
        // `Actor::CanUseWeapon` and `GetNPC`, `TESObjectARMO::UseArmor`, and `ActorEquipManager::CanEquip` and
        // `ToggleEquipItem`.
        (0x1_40d8_eb70, can_use_weapon as *const c_void),
        (0x1_40da_4320, form_of_person as *const c_void),
        (0x1_4033_2db0, can_wear_armor as *const c_void),
        (0x1_40e1_cd00, check_equip as *const c_void),
        (0x1_40e1_c750, toggle as *const c_void),
        (0x1_40e1_2c50, nothing as *const c_void),
        // `UIMessageQueue::AddMessage` with what changed in an inventory.
        (0x1_40af_f8e0, redraw_list as *const c_void),
        // `ExamineMenu::ShowInspectMenu`.
        (0x1_40b1_9a90, show_alone as *const c_void),
        // `Inventory3DManager`: drawing or not, how far the last one was turned, and another thing.
        (0x1_4128_b720, nothing as *const c_void),
        (0x1_4128_b670, nothing as *const c_void),
        (0x1_4128_be80, nothing as *const c_void),
        (0x1_4128_a810, show_model as *const c_void),
        // `MessageMenuManager::Create`.
        (0x1_412a_d190, ask as *const c_void),
        // `Actor::RequestDetectionLevel`.
        (0x1_40da_a580, detection as *const c_void),
        // `BGSOpenCloseForm::GetOpenState` and `HandleActivate`.
        (0x1_4014_39b0, lid as *const c_void),
        (0x1_4014_2c10, use_container as *const c_void),
        // `Actor::StealAlarm`, and `PlayerCharacter::UpdateLoadedAmmoRefCount`.
        (0x1_40d8_28f0, raise_alarm as *const c_void),
        (0x1_40eb_a8c0, count_loaded as *const c_void),
        // Whether what somebody wears keeps the core of their armor, their package, and the state of the armor.
        (0x1_4040_0050, nothing as *const c_void),
        (0x1_40da_8e60, nothing as *const c_void),
        (0x1_4009_9c90, usual_state as *const c_void),
        // `UI::UpdateMenuMode`.
        (0x1_4204_40d0, pause as *const c_void),
        // Whether what the player wears changed, and the picture of them.
        (0x1_40e7_49a0, nothing as *const c_void),
        (0x1_41ba_3c40, nothing as *const c_void),
        // Listening to a list: the test does that itself.
        (0x1_40b1_0680, nothing as *const c_void),
        // `IMenu::ProcessMessage`.
        (0x1_4210_ee50, nothing as *const c_void),
    ];
    for (address, function) in functions {
        // SAFETY: the signatures are those of the originals, or nothing is read of them. All tests here want the same.
        unsafe { game.replace(address, function) };
    }
    HEAR.store(game.global::<u8>(0x1_40b0_ab50).expose_provenance(), Relaxed);
}

/// A function that a movie calls, with its arguments.
type Call = (&'static str, Vec<Value>);

/// The player's screen, which shows the values of a [`Store`]. Its movie calls what the test wants.
#[derive(Clone, Default)]
struct Screen {
    store: Rc<RefCell<Store>>,
    menu: Option<MovieObject>,
    call: Rc<RefCell<Option<Call>>>,
    answer: Rc<RefCell<Value>>,
}

impl MoviePlayer for Screen {
    fn open(&mut self, file: &str) -> Option<Box<dyn Movie>> {
        let screen = if file == "ContainerMenu" { self.clone() } else { Self::default() };
        Some(Box::new(screen))
    }
}

impl Movie for Screen {
    fn variable(&mut self, _: &str) -> Value {
        self.menu.clone().map_or(Value::Undefined, Value::Object)
    }

    fn member(&mut self, object: &MovieObject, name: &str) -> Value {
        Movie::member(&mut *self.store.borrow_mut(), object, name)
    }

    fn set_member(&mut self, object: &MovieObject, name: &str, value: Value) {
        Movie::set_member(&mut *self.store.borrow_mut(), object, name, value);
    }

    fn create_object(&mut self, class: Option<&str>) -> Value {
        self.store.borrow_mut().create_object(class)
    }

    fn create_array(&mut self, values: &[Value]) -> Value {
        self.store.borrow_mut().create_array(values)
    }

    fn create_function(&mut self, _: &str) -> Value {
        Value::Undefined
    }

    fn elements(&mut self, array: &MovieObject) -> Vec<Value> {
        self.store.borrow_mut().elements(array)
    }

    fn invoke(&mut self, object: &MovieObject, function: &str, arguments: &[Value], game: &mut dyn Calls) -> Value {
        self.store.borrow_mut().invoke(object, function, arguments, game)
    }

    fn input(&mut self, _: Input, _: &mut dyn Calls) {}

    fn advance(&mut self, _: f32, game: &mut dyn Calls) {
        let call = self.call.take();
        if let Some((function, arguments)) = call {
            let answer = game.call(self, function, &arguments);
            self.answer.replace(answer);
        }
    }

    fn resize(&mut self, _: [u32; 2]) {}
}

/// The rest of the game for the port.
struct Engine<'a> {
    forms: &'a Forms,
    known: KnownForms,
    /// What the player has, and what is in the container.
    both: [Both; 2],
    container: Container<'a>,
    companion: Option<Companion>,
    opening: Opening,
    is_in_jail: bool,
    least_ratio: f32,
    messages: Vec<Message>,
    changes: [Option<Vec<FormId>>; 2],
    store: Rc<RefCell<Store>>,
    deeds: Vec<Deed>,
    picks: Vec<(FormId, u32, bool)>,
}

impl Engine<'_> {
    fn log(&self, text: impl Into<String>) {
        self.store.borrow_mut().log.push(text.into());
    }

    fn log_entry(&self, what: &str, side: Side, entry: &Entry) {
        self.log(about(what, side, entry.object, entry.stacks[0]));
    }

    fn exchange(&self) -> World<'_> {
        World { both: &self.both[1], deeds: Vec::new(), picks: Vec::new() }
    }
}

impl Surroundings for Engine<'_> {
    fn messages(&mut self) -> &mut Vec<Message> {
        &mut self.messages
    }

    fn add_keys(&mut self, _: Context) {}

    fn remove_keys(&mut self, _: Context) -> bool {
        false
    }

    fn has_button_for(&self, _: Name) -> bool {
        true
    }

    fn uses_gamepad(&self) -> bool {
        false
    }

    fn tell(&mut self, _: Change) {}
}

impl Host for Engine<'_> {
    fn look<R>(&self, action: impl FnOnce(&View<'_>) -> R) -> R {
        let forms = self.forms;
        let [own, inside] = [0, 1].map(|side| self.both[side].things(forms));
        let particulars = |side: Side, thing: &Thing<'_>| {
            let mut held = self.both[side as usize].ours.held().iter();
            let held = held.find(|held| held.object() == thing.object.id()).unwrap();
            held.stacks()[usize::from(thing.stack)].particulars.clone()
        };
        action(&View {
            own: &own,
            inside: &inside,
            judge: &Player { forms, own: &self.both[0].ours },
            forms,
            known: &self.known,
            container: self.container,
            companion: self.companion,
            load: load_there(),
            is_in_jail: self.is_in_jail,
            is_detected: self.container.is_actor && IS_DETECTED.load(Relaxed),
            can_plant: HAS_PERK_TO_PLANT.load(Relaxed) && !IS_INVULNERABLE.load(Relaxed) && !HAS_GRENADE.load(Relaxed),
            can_steal_worn: &|thing| can_steal_worn(thing.object.id()),
            looks_same: &|side, one, other| particulars(side, one).looks_like(&particulars(side, other), forms),
            is_stolen: &|thing, price| !owner_allows(self.both[1].owner(thing), price),
            is_tagged: &is_wanted,
            one_cap: "Bottle Cap",
            at_most: "Max %s",
            ratings: &Ratings::default(),
            numbers: &Numbers::default(),
        })
    }

    fn trade<R>(&mut self, action: impl FnOnce(&View<'_>, &mut dyn Exchange) -> R) -> R {
        let mut world = self.exchange();
        let result = self.look(|view| action(view, &mut world));
        let World { deeds, picks, .. } = world;
        self.deeds.extend(deeds);
        self.picks.extend(picks);
        result
    }

    fn opening(&self) -> Opening {
        self.opening.clone()
    }

    fn taking_all(&self) -> TakingAll {
        let mut settings = TakingAll::default();
        f4_core::settings::Settings::visit(&mut settings, &mut |_, name, value| {
            if let ("fPackratRatio:Interface", f4_core::settings::Value::Float(ratio)) = (name, value) {
                *ratio = self.least_ratio;
            }
        });
        settings
    }

    fn send(&mut self, message: Message) {
        match message.kind {
            // The game does this where it makes the menu and throws it away.
            _ if *message.menu == *"VignetteMenu" => {}
            MessageKind::Hide => self.deeds.push(Deed::Close),
            MessageKind::InventoryUpdate => self.log("refresh"),
            other => panic!("nobody sends {other:?}"),
        }
    }

    fn play(&mut self, sound: &str) {
        self.log(format!("play {sound}"));
    }

    fn teach(&mut self, event: &'static str) {
        self.log(format!("teach {event}"));
    }

    fn set_shown(&mut self, _: bool) {}

    fn colors(&self) -> f4_ui::objects::color::GameColors {
        Default::default()
    }

    fn set_warning(&mut self, warns: bool) {
        self.log(format!("warning {warns}"));
    }

    fn show_dropped(&mut self) {
        self.log("show what was dropped");
    }

    fn show_core(&mut self) {
        if self.container.is_actor && IS_IN_POWER_ARMOR.load(Relaxed) {
            self.log("show the core");
        }
    }

    fn hide_temporary(&mut self) {
        self.log("hide them");
    }

    fn is_lid_opening(&self) -> bool {
        LID.load(Relaxed) == 2
    }

    fn end(&mut self, ending: Ending) {
        match ending {
            Ending::CloseLid if LID.load(Relaxed) == 1 => self.log("close the lid"),
            Ending::CloseLid => {}
            Ending::RaiseAlarm(value) => self.log(format!("alarm {value}")),
            Ending::CountLoaded => self.log("count what is loaded"),
        }
    }

    fn take_changes(&mut self, side: Side) -> Option<Vec<FormId>> {
        self.changes[side as usize].take()
    }

    fn purse(&self, side: Side) -> Purse {
        purse_of(side)
    }

    fn plain_weight(&self, object: FormId) -> f32 {
        let carried = f4_gameplay::inventory::worth::Carried::find(self.forms, object).unwrap();
        carried.weight(None, &f4_gameplay::inventory::worth::WeightRules::default(), self.forms)
    }

    fn pickpocket_chance(&self, wish: Wish<'_>, loot: Loot) -> i32 {
        chance_for(wish.entry.object, loot.value, loot.weight, wish.from == Side::Player)
    }

    fn can_use(&self, _: Side, object: FormId) -> bool {
        can_use(object)
    }

    fn check_equip(&self, _: Side, entry: &Entry) -> EquipCheck {
        match check_of(entry.object, entry.stacks[0]) {
            0 => EquipCheck::Possible,
            5 => EquipCheck::Fixed,
            _ => EquipCheck::Impossible,
        }
    }

    fn toggle(&mut self, side: Side, entry: &Entry) {
        self.log_entry("toggle", side, entry);
        self.deeds.push(Deed::Redraw(false));
    }

    fn show_model(&mut self, side: Side, entry: &Entry) {
        self.log_entry("model", side, entry);
    }

    fn inspect(&mut self, side: Side, entry: &Entry) {
        self.log_entry("inspect", side, entry);
    }

    fn inspect_new(&mut self, object: FormId) -> bool {
        self.deeds.push(Deed::Inspect(object));
        false
    }

    fn ask_to_take_all(&mut self) {
        self.log("ask");
    }
}

/// Stands for the menu that shows a single thing.
struct Examine;

impl Menu<Engine<'static>> for Examine {
    fn call(&mut self, _: &str, _: &[Value], _: &mut Reach<'_, Engine<'static>>) -> Value {
        Value::Undefined
    }
}

/// Both halves of the test.
struct Pair<'g> {
    game: &'g Game,
    loaded: &'static Loaded,
    container: Address,
    /// The game's menu, and the root of its movie.
    menu: Address,
    root: usize,
    stack: Stack<Engine<'static>>,
    menus: Menus<Engine<'static>>,
    engine: Engine<'static>,
    screen: Screen,
}

/// A message of the game with something that belongs to it.
fn message_there(kind: u32, data: Address) -> Address {
    extern "win64" fn data_of(message: Address) -> Address {
        read(message, 0x20)
    }
    static TABLE: [extern "win64" fn(Address) -> Address; 3] = [data_of; 3];
    let message = zeros(0x28);
    write(message, 0, TABLE.as_ptr());
    write(message, 0x10, kind);
    write(message, 0x20, data);
    message
}

impl Pair<'_> {
    /// Gives the game's menu a message, one of `UIMT_…`.
    fn tell_theirs(&self, kind: u32, data: Address) {
        call!(self.game, 0x1_4126_38c0, fn(Address, Address) -> u32, self.menu, message_there(kind, data));
    }

    fn tell_ours(&mut self, menu: &str, kind: MessageKind, payload: Payload) {
        self.engine.messages.push(Message { menu: Name::new(menu), kind, payload });
        self.stack.process(&self.menus, &mut self.screen, &mut self.engine);
    }

    /// Lets both movies call a function, and compares what they get.
    fn call(&mut self, function: &'static str, arguments: &[Tree]) {
        let number = locked(&FUNCTIONS).iter().find(|(name, _)| name == function).unwrap().1;
        let theirs: Vec<Raw> = arguments.iter().map(Raw::of).collect();
        let result = Raw::NOTHING;
        let about = zeros(0x38);
        write(about, 0, &raw const result);
        write(about, 0x20, theirs.as_ptr());
        write(about, 0x28, theirs.len() as u32);
        write(about, 0x30, number);
        call!(self.game, 0x1_40b0_a3a0, fn(Address, Address), self.menu, about);
        let result: Raw = read((&raw const result).expose_provenance(), 0);

        let value = |tree: &Tree| match tree {
            Tree::Bool(value) => Value::Bool(*value),
            Tree::Signed(value) => Value::Integer(*value),
            Tree::Unsigned(value) => Value::Unsigned(*value),
            Tree::Text(text) => Value::Text(text.as_str().into()),
            other => panic!("nobody gives {other:?}"),
        };
        self.screen.call.replace(Some((function, arguments.iter().map(value).collect())));
        self.stack.advance(0.1, &self.menus, &mut self.engine);
        let ours = Store::simple(self.screen.answer.take());
        assert_eq!(ours, result.tree(), "{function} {arguments:?}");
    }

    fn press(&mut self, button: &str) {
        let (text, name) = (CString::new(button).unwrap(), zeros(8));
        call!(self.game, 0x1_41b4_1d40, fn(Address, *const c_char) -> Address, name, text.as_ptr());
        let is_taken = call!(self.game, 0x1_4126_40b0, fn(Address, Address) -> bool, self.menu, name);
        let action = Action { name: Name::new(button), value: 0.0, held: 0.2, is_forbidden: false };
        assert_eq!(self.stack.act(&action, &self.menus, &mut self.engine), is_taken, "{button}");
    }

    /// Notes what is in the game's lists, by which it says later what it means.
    fn note_entries(&self) {
        for (place, entries) in locked(&ENTRIES).iter_mut().enumerate() {
            *entries = entries_there(self.menu + LISTS[place], &self.engine.both[place], self.game);
        }
    }

    /// Whether nothing differs: the movies with all that is in them, what they were told, and the deeds.
    fn compare(&mut self, about: &str) {
        /// Where somebody has a mark that they have to choose their clothes.
        const CLOTHES: usize = 0x440;
        let mut theirs = std::mem::take(&mut locked(&THEIRS).log);
        // The game draws two things in this color, which are one here.
        if let Some(place) = theirs.iter().position(|line| line.starts_with("warning")) {
            theirs.remove(place);
        }
        let ours = std::mem::take(&mut self.screen.store.borrow_mut().log);
        assert_eq!(ours, theirs, "{about}");

        // The port looks at special things behind all else, as the menu does that.
        let sorted = |deeds: Vec<Deed>| {
            let mut deeds = without_repeated_clothes(deeds);
            deeds.sort_by_key(|deed| matches!(deed, Deed::Inspect(_)));
            deeds.sort_by_key(|deed| matches!(deed, Deed::Close));
            deeds
        };
        let mut theirs = std::mem::take(&mut *locked(&DEEDS));
        if read::<u32>(self.container, CLOTHES) != 0 {
            write(self.container, CLOTHES, 0_u32);
            theirs.push(Deed::ChooseClothes);
        }
        assert_eq!(sorted(std::mem::take(&mut self.engine.deeds)), sorted(theirs), "{about}");
        assert_eq!(std::mem::take(&mut self.engine.picks), std::mem::take(&mut *locked(&PICKS)), "{about}");

        let root = self.screen.menu.as_ref().unwrap().number();
        let (Tree::Object(ours), Tree::Object(mut theirs)) =
            (self.screen.store.borrow().object(root), locked(&THEIRS).object(self.root as u64))
        else {
            unreachable!()
        };
        // No movie has this, as the name is wrong. The right one gets its value right behind it.
        theirs.remove("PlayerHasJunk");
        for (name, theirs) in &theirs {
            if let (Some(Tree::List(ours)), Tree::List(theirs)) = (ours.get(name), theirs) {
                for (place, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
                    assert_eq!(ours, theirs, "{about}: {name} {place}");
                }
                assert_eq!(ours.len(), theirs.len(), "{about}: {name}");
            }
            assert_eq!(ours.get(name), Some(theirs), "{about}: {name}");
        }
        assert_eq!(ours.len(), theirs.len(), "{about}");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_menu_tells_its_movie_the_same() {
    /// Where the game has what opens menus, which is only asked whether the game is paused.
    const ALL_MENUS: usize = 0x1_458d_0898;
    with_references(|loaded, game, player, container| {
        FEELS_WEIGHT.store(true, Relaxed);
        note_functions(game);
        // SAFETY: the game has a pointer there.
        unsafe { *game.global::<Address>(ALL_MENUS) = zeros(0x400) };
        let mut steps = std::collections::BTreeMap::new();
        for round in 0..rounds(200) {
            let random = &mut Random::new(round);
            one_menu(round, random, (loaded, game), [player, container], &mut steps);
        }
        MENU.store(0, Relaxed);
        // SAFETY: as above.
        unsafe { *game.global::<Address>(ALL_MENUS) = 0 };
        println!("{steps:?}");
        assert!(steps.len() == STEPS && steps.values().all(|count| *count >= 10));
    });
}

/// The functions that the game gives a movie, with the numbers by which its menu knows them.
static FUNCTIONS: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());

/// `SWFToCodeFunctionHandler::MapCodeMethodToASFunction`.
unsafe extern "win64" fn note_function(_: Address, name: *const c_char, number: u64) {
    // SAFETY: the game gives a name.
    let name = unsafe { CStr::from_ptr(name) }.to_str().unwrap();
    locked(&FUNCTIONS).push((name.to_owned(), number));
}

/// Asks the game for its functions.
fn note_functions(game: &Game) {
    locked(&FUNCTIONS).clear();
    call!(game, 0x1_40b0_a880, fn(Address), zeros(0x440));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_movie_can_call_the_same() {
    with_references(|_, game, _, _| {
        note_functions(game);
        let ours = container::kind::<Engine<'static>>().functions;
        let theirs = locked(&FUNCTIONS);
        assert_eq!(ours, theirs.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>());
    });
}

/// How many different things happen to a menu.
const STEPS: usize = 21;

/// The game's menu with a movie, and the port's with the same things.
fn open_both<'g>(
    round: u32,
    random: &mut Random,
    (loaded, game): (&'static Loaded, &'g Game),
    [player, container]: [Address; 2],
) -> Pair<'g> {
    /// The table of functions of `ContainerMenu`.
    const TABLE: usize = 0x1_42d8_6418;
    const FLAGS: u32 = 0x801_a509;
    let forms = &loaded.forms;
    let situation = Situation::some(random, container, player);
    let is_actor = read::<u8>(container, 0x1a) == 0x41;
    SEED.store(round, Relaxed);
    make_up(random);
    for switch in [&IS_DETECTED, &HAS_NAME] {
        switch.store(random.below(2) == 0, Relaxed);
    }
    LYING.store(0, Relaxed);
    let waits_for_lid = random.below(3) == 0;
    LID.store(if waits_for_lid { 2 } else { 0 }, Relaxed);

    let mut own = dress(player, random, loaded, game);
    fill(&mut own, 1 + random.below(6), true, random, loaded, game);
    write(own.theirs, 0x74, PLAYER);
    write(player, 0xe0, loaded.address(known_owners(1)[0]));
    let mut inside = Both::new(game);
    let count = random.below(16);
    fill(&mut inside, count, is_actor, random, loaded, game);
    write(inside.theirs, 0x74, CONTAINER);
    write(container, 0xf8, inside.theirs);
    let (base, is_person) = (zeros(0x200), random.below(2) == 0);
    write(base, 0x1a, if is_person { 0x2d_u8 } else { 0x1f });
    write(container, 0xe0, base);
    // The container has actor values as the player has.
    write(container, 0x58, read::<Address>(player, 0x58));

    let menu = zeros(0x440);
    write(menu, 0, game.global::<u8>(TABLE));
    write(menu, 0x58, FLAGS);
    for (place, list) in LISTS.into_iter().enumerate() {
        write(menu, list + 0x58, if place == 0 { PLAYER } else { 0 });
    }
    write(menu, 0x42d, true);
    let root = locked(&THEIRS).menu();
    write(menu, 0x20, Raw::of_object(root));
    locked(&THEIRS).log.clear();
    locked(&DEEDS).clear();
    locked(&PICKS).clear();
    MENU.store(menu, Relaxed);

    let mut screen = Screen::default();
    let ours = screen.store.borrow_mut().menu();
    screen.menu = Some(MovieObject::new(ours as u64));
    let name = if is_person && !HAS_NAME.load(Relaxed) { c"" } else { c"Dogmeat" };
    let engine = Engine {
        forms,
        known: KnownForms::find(forms),
        both: [own, inside],
        container: Container {
            only: None,
            is_power_armor: IS_FRAME.load(Relaxed),
            is_actor,
            is_dead: IS_DEAD.load(Relaxed),
            usual_core: Some(usual_core(forms)),
        },
        companion: is_actor.then_some(situation.clothes),
        opening: Opening { mode: situation.mode, name: Some(name.to_str().unwrap().into()), waits_for_lid },
        is_in_jail: situation.is_in_jail,
        least_ratio: [f32::MAX, 5.0][random.below(2) as usize],
        messages: Vec::new(),
        changes: [None, None],
        store: Rc::clone(&screen.store),
        deeds: Vec::new(),
        picks: Vec::new(),
    };
    // SAFETY: `fPackratRatio:Interface` has its value there.
    unsafe { *game.global::<f32>(0x1_4380_5cb8) = engine.least_ratio };
    let mut menus = Menus::default();
    menus.add(Name::new("ContainerMenu"), container::kind());
    let none: [&str; 0] = [];
    let examine = |_: &mut Engine<'static>| Box::new(Examine) as Box<dyn Menu<Engine<'static>>>;
    menus.add(
        Name::new("ExamineMenu"),
        MenuKind::new("ExamineMenu", "root1", Depth::Standard, Features::empty(), none, examine),
    );
    let mut pair = Pair { game, loaded, container, menu, root, stack: Stack::default(), menus, engine, screen };

    let opening = zeros(0x28);
    write(opening, 0x18, CONTAINER);
    write(opening, 0x1c, situation.mode as u32);
    write(opening, 0x20, waits_for_lid);
    pair.tell_theirs(1, opening);
    pair.tell_ours("ContainerMenu", MessageKind::Show, Payload::None);
    pair
}

fn one_menu(
    round: u32,
    random: &mut Random,
    (loaded, game): (&'static Loaded, &Game),
    both: [Address; 2],
    steps: &mut std::collections::BTreeMap<String, u32>,
) {
    let mut pair = open_both(round, random, (loaded, game), both);
    pair.compare(&format!("{round}: open"));
    let mode = pair.engine.opening.mode;
    pair.call("onIntroAnimComplete", &[]);
    for _ in 0..25 {
        pair.note_entries();
        let step = random.below(STEPS as u32);
        let side = random.below(2) as usize;
        let count = locked(&ENTRIES)[side].len() as i32;
        let place = random.below(count as u32 + 2) as i32 - 1;
        let chosen = [Tree::Signed(place), Tree::Bool(side == 1)];
        UPDATES.store(0, Relaxed);
        let name = one_step(&mut pair, step, chosen, random);
        *steps.entry(name.clone()).or_default() += 1;
        if UPDATES.load(Relaxed) > 0 {
            locked(&THEIRS).log.push("refresh".to_owned());
        }
        pair.compare(&format!("{round} {mode:?}: {name} {place} {side}"));
    }
    // Until the end, the game stops if it waited for the lid.
    LID.store(random.below(2), Relaxed);
    pair.tell_theirs(0, 0);
    let pauses =
        |pair: &Pair<'_>| pair.stack.behavior(Name::new("ContainerMenu")).unwrap().features.contains(Features::PAUSES);
    let waited = !pauses(&pair);
    pair.tell_ours("ContainerMenu", MessageKind::Update, Payload::None);
    assert!(pauses(&pair));
    assert_eq!(std::mem::take(&mut locked(&THEIRS).log), vec!["pause"; usize::from(waited)]);
    pair.tell_theirs(3, 0);
    pair.tell_ours("ContainerMenu", MessageKind::Hide, Payload::None);
    pair.compare(&format!("{round} {mode:?}: close"));
}

/// Does something with both, and says what.
fn one_step(pair: &mut Pair<'_>, step: u32, chosen: [Tree; 2], random: &mut Random) -> String {
    let [place, is_inside] = chosen.clone();
    let amount = |random: &mut Random| match random.below(3) {
        0 => Tree::Signed(random.below(7) as i32),
        _ => Tree::Unsigned(random.below(7)),
    };
    // A tab that shows weight has both ways of numbers, as movies do.
    let tab = Tree::Unsigned(random.below(8));
    let (name, arguments) = match step {
        0 => ("PlaySound", vec![Tree::Text("UIMenuOK".to_owned())]),
        1 | 2 => ("transferItem", vec![place, amount(random), is_inside]),
        3 => ("show3D", chosen.into()),
        4 => ("exitMenu", vec![]),
        5 => ("takeAllItems", vec![]),
        6 => ("getItemValue", chosen.into()),
        7 => {
            let amount = Tree::Signed(random.below(7) as i32 - 1);
            ("updateItemPickpocketInfo", vec![place, is_inside, amount])
        }
        8 => ("getSelectedItemEquippable", chosen.into()),
        9 => ("getSelectedItemEquipped", chosen.into()),
        10 => ("toggleSelectedItemEquipped", chosen.into()),
        11 => ("confirmInvest", vec![]),
        12 => ("sendXButton", vec![]),
        13 => ("sendYButton", vec![]),
        14 => ("updateSortButtonLabel", vec![is_inside, tab]),
        15 => ("sortItems", vec![is_inside, tab, Tree::Bool(random.below(2) == 0)]),
        16 => {
            inspect(pair, place, is_inside);
            return "inspectItem".to_owned();
        }
        17 => {
            let buttons = ["Cancel", "XButton", "YButton", "L3", "R3", "Accept"];
            let button = buttons[random.below(buttons.len() as u32) as usize];
            pair.press(button);
            return "a button".to_owned();
        }
        18 => {
            answer(pair, random.below(2) == 0);
            return "an answer".to_owned();
        }
        _ => {
            update(pair, step == 19, random);
            return if step == 19 { "some changed" } else { "all changed" }.to_owned();
        }
    };
    pair.call(name, &arguments);
    if step == 2 { "transferItem again".to_owned() } else { name.to_owned() }
}

/// Lets the player look at a single thing, until they have seen enough.
fn inspect(pair: &mut Pair<'_>, place: Tree, is_inside: Tree) {
    let value = |tree: &Tree| match *tree {
        Tree::Signed(value) => Value::Integer(value),
        Tree::Bool(value) => Value::Bool(value),
        _ => panic!("a place and a side"),
    };
    let theirs = MovieObject::new(pair.root as u64);
    let ours = pair.screen.menu.clone().unwrap();
    for (name, tree) in [("containerIsSelected", is_inside), ("selectedIndex", place)] {
        Movie::set_member(&mut *locked(&THEIRS), &theirs, name, value(&tree));
        Movie::set_member(&mut pair.screen, &ours, name, value(&tree));
    }
    let count = locked(&THEIRS).log.len();
    pair.call("inspectItem", &[]);
    if locked(&THEIRS).log.len() > count {
        call!(pair.game, 0x1_40b0_be70, fn(Address, bool), pair.menu, false);
        for kind in [MessageKind::Show, MessageKind::Hide] {
            pair.tell_ours("ExamineMenu", kind, Payload::None);
            pair.stack.advance(0.1, &pair.menus, &mut pair.engine);
        }
    }
}

/// Answers whether everything is to be taken.
fn answer(pair: &mut Pair<'_>, takes_all: bool) {
    call!(pair.game, 0x1_40b0_ae40, fn(Address, bool), pair.menu, false);
    if takes_all {
        call!(pair.game, 0x1_4126_6150, fn(Address), pair.menu);
    }
    pair.tell_ours("ContainerMenu", MessageKind::Custom, Payload::Bool(takes_all));
}

/// Says that things changed, as the game does it: first some kinds, one after the other, and then that this was all.
fn update(pair: &mut Pair<'_>, only_some: bool, random: &mut Random) {
    const UPDATE: u32 = 7;
    /// Where a list says that it has to be made anew.
    const IS_STALE: usize = 0x78;
    let wanted = random.below(3);
    for (place, number) in [PLAYER, CONTAINER].into_iter().enumerate() {
        let is_stale = read::<bool>(pair.menu, LISTS[place] + IS_STALE);
        if !is_stale && wanted != 2 && wanted != place as u32 {
            continue;
        }
        let mut changed = Vec::new();
        if only_some {
            let held = pair.engine.both[place].ours.held();
            changed = held.iter().map(|held| held.object()).filter(|_| random.below(4) == 0).collect();
        }
        for object in changed.iter().map(Some).chain([None]) {
            let data = zeros(0x28);
            write(data, 0x18, number);
            write(data, 0x20, object.map_or(0, |object| pair.loaded.address(*object)));
            pair.tell_theirs(UPDATE, data);
        }
        pair.engine.changes[place] = Some(changed);
    }
    pair.tell_ours("ContainerMenu", MessageKind::InventoryUpdate, Payload::None);
}
