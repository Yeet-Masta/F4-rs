//! `f4_gameplay::statistics` against the game: the same deeds give the same numbers and tell the same scripts.
//!
//! The game's own code counts, for events that the test gives it. What the events are about are stand-ins that only
//! have what that code looks at, such as kinds and flags. What it asks other parts of the game is answered here.

use std::{
    collections::BTreeMap,
    ffi::{CString, c_void},
    fs,
    path::Path,
    slice,
    sync::{
        LazyLock, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering::Relaxed},
    },
};

use f4_core::{crc::crc32, name::Name};
use f4_formats::{
    plugin::{self, Tag},
    save::Save,
    script::Script,
};
use f4_forms::{
    Any, FormId, Forms, Link,
    activator::{Activator, Furniture},
    equipment::WeaponKind,
    keyword::{Keyword, Keywords},
    load_order::{Found, LoadOrder},
    quest::Objective,
};
use f4_gameplay::statistics::{
    Category, Event, Labels, Stat, Statistics, Victim, Watcher,
    script::{self, Counting},
};
use f4_oracle::{
    data,
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_save::{FormNumbers, Part, PartContents, Reader, Writer};
use f4_script::{
    Call, Handle, Natives, NoScript, Request, StackId, Surroundings, Value,
    native::{Outcome, Severity},
};
use proptest::{collection::vec, prelude::*, sample::select};

/// Where the game keeps a form that says what something counts as.
#[derive(Clone, Copy, Debug)]
enum Place {
    /// In a `BGSDefaultObject` at this address, which has this name.
    Named(&'static str, usize),
    /// In the list of `BGSDefaultObjectManager`, which plugins fill by these letters.
    Listed(&'static [u8; 4], usize),
}
use Place::{Listed, Named};

/// A field of [`Labels`].
type Field = fn(&mut Labels) -> &mut Option<Link<Keyword>>;

const KEYWORDS: [(Place, Field); 16] = [
    (Named("LootableChestKeyword_DO", 0x1_458e_3a18), |labels| &mut labels.chest),
    (Named("FeaturedItem_DO", 0x1_459d_7410), |labels| &mut labels.featured_item),
    (Listed(b"FOIK", 388), |labels| &mut labels.food),
    (Listed(b"CHIK", 386), |labels| &mut labels.chem),
    (Named("KeywordStimpakObject_DO", 0x1_459d_cb58), |labels| &mut labels.stimpak),
    (Named("ActorTypeHuman_DO", 0x1_459d_b280), |labels| &mut labels.human),
    (Named("ActorTypeSynth_DO", 0x1_459d_b2b8), |labels| &mut labels.synth),
    (Listed(b"ANML", 260), |labels| &mut labels.animal),
    (Listed(b"BEEP", 262), |labels| &mut labels.robot),
    (Named("ActorTypeTurret_DO", 0x1_459d_b2f0), |labels| &mut labels.turret),
    (Named("ActorTypeCreatureDLC03_DO", 0x1_459d_b328), |labels| &mut labels.far_harbor_creature),
    (Named("ActorTypeCreatureNukaWorld_DO", 0x1_459d_b360), |labels| &mut labels.nuka_world_creature),
    (Named("WorkbenchCookingKeyword_DO", 0x1_458e_3428), |labels| &mut labels.cooking_station),
    (Named("WorkbenchChemlabKeyword_DO", 0x1_458e_3460), |labels| &mut labels.chemistry_station),
    (Named("CraftedItemDLC03_DO", 0x1_458e_2ed0), |labels| &mut labels.far_harbor_item),
    (Named("NukaColaRecipe_DO", 0x1_458e_2f08), |labels| &mut labels.nuka_cola_flavor),
];
const RAD_AWAY: Place = Named("RadAwayObject_DO", 0x1_459d_cc00);
const RAD_X: Place = Named("RadXObject_DO", 0x1_459d_cc38);
const FAR_HARBOR: Place = Named("WorldSpaceDLC03_DO", 0x1_459d_97a0);
const NUKA_COLA: Place = Named("NukaColaSpell_DO", 0x1_458d_0598);
const CAPS: Place = Listed(b"GOLD", 3);

impl Place {
    /// The address of the pointer to the form.
    fn pointer(self, game: &Game) -> *mut usize {
        /// Where a `BGSDefaultObject` has its form, and where `BGSDefaultObjectManager` has its list.
        const FORM: usize = 0x20;
        const LIST: usize = 0x20;
        match self {
            Named(_, address) => game.global(address + FORM),
            // SAFETY: `BGSDefaultObjectManager::QInstance`, which makes the object when it is first asked.
            Listed(_, place) => unsafe {
                let list = game.function::<unsafe extern "win64" fn() -> usize>(0x1_4006_b2a0)() + LIST;
                (list as *mut usize).add(place)
            },
        }
    }
}

/// The number of something that only its address stands for in the game.
fn form_of(address: usize) -> FormId {
    // All of them are made here, one after the other.
    FormId(u32::try_from(address - things().as_ptr().addr()).unwrap() + 1)
}

/// Things that the game only compares by their address: the keywords, and a few others.
fn things() -> &'static [u64; 32] {
    static THINGS: [u64; 32] = [0; 32];
    &THINGS
}

/// The address of one of the [`things`].
fn thing(place: usize) -> usize {
    (&raw const things()[place]).addr()
}

/// Which of the [`things`] are not keywords with a meaning.
const OTHER_KEYWORD: usize = 16;
const OTHER_FORM: usize = 17;
const FIRST_FORM: usize = 18;

/// How the game's questions about other parts are answered.
struct Answers {
    /// The reference that a handle is for.
    reference: AtomicUsize,
    /// The level of difficulty.
    difficulty: AtomicI32,
    /// How many caps the player has.
    caps: AtomicI32,
    /// Whether the victim is legendary.
    is_legendary: AtomicBool,
    /// Whether the Nuka-Cola works on the player.
    drank: AtomicBool,
}

static ANSWERS: Answers = Answers {
    reference: AtomicUsize::new(0),
    difficulty: AtomicI32::new(0),
    caps: AtomicI32::new(0),
    is_legendary: AtomicBool::new(false),
    drank: AtomicBool::new(false),
};

/// What scripts are told: which one, about what, and how much it is.
type Told = Vec<(usize, String, i32)>;

static TOLD: Mutex<Told> = Mutex::new(Vec::new());

fn told() -> MutexGuard<'static, Told> {
    TOLD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where keywords of a stand-in are, from its part that is asked for them: their number, and then their addresses.
const KEYWORDS_OF: usize = 0x1000;

/// Stands for `HasKeyword` of all kinds of forms.
unsafe extern "win64" fn has_keyword(form: *const u8, keyword: usize, _instance: *const c_void) -> bool {
    // SAFETY: only stand-ins have this function, and they have their keywords there.
    let keywords = unsafe {
        let count = form.add(KEYWORDS_OF).cast::<usize>();
        slice::from_raw_parts(count.add(1), *count)
    };
    keyword != 0 && keywords.contains(&keyword)
}

/// Stands for `IngredientItem::IsFood`.
unsafe extern "win64" fn is_food(form: *const u8) -> bool {
    // SAFETY: only stand-ins have this function.
    unsafe { *form.add(IS_FOOD) != 0 }
}

/// Where the stand-in for an ingredient says whether it is food.
const IS_FOOD: usize = 0x900;

/// Stands for the lookup of a reference by its handle.
unsafe extern "win64" fn look_up(_handle: *const u32, found: *mut usize) {
    // SAFETY: the game gives a place for the pointer.
    unsafe { *found = ANSWERS.reference.load(Relaxed) };
}

unsafe extern "win64" fn difficulty(_player: usize) -> i32 {
    ANSWERS.difficulty.load(Relaxed)
}

unsafe extern "win64" fn count_items(_owner: usize, item: usize) -> i32 {
    if item == thing(OTHER_FORM) { ANSWERS.caps.load(Relaxed) } else { -1 }
}

/// Stands for `BGSInventoryInterface::GetObjectA`. Number 1 is a cap, number 2 something else, and 0 nothing.
unsafe extern "win64" fn item(_interface: usize, id: *const u32) -> usize {
    // SAFETY: the game gives a pointer into the event.
    match unsafe { *id } {
        0 => 0,
        1 => thing(OTHER_FORM),
        _ => thing(OTHER_KEYWORD),
    }
}

unsafe extern "win64" fn is_legendary(_actor: usize) -> bool {
    ANSWERS.is_legendary.load(Relaxed)
}

unsafe extern "win64" fn is_target(_target: usize, _spell: usize) -> bool {
    ANSWERS.drank.load(Relaxed)
}

/// Stands for `BGSKeywordForm::GetFormAsKeywordForm`.
unsafe extern "win64" fn same_form(form: usize) -> usize {
    form
}

/// Stands for `TESObjectREFR_Events::SendTrackedStatsEvent`, which would tell all who registered: brings the event to
/// the one who tells scripts.
unsafe extern "win64" fn send(stat: *const usize, value: i32) {
    #[repr(C)]
    struct Changed {
        stat: usize,
        value: i32,
    }
    type ProcessEvent = unsafe extern "win64" fn(usize, *const Changed, usize) -> u32;
    const PROCESS_EVENT: usize = 0x1_4147_4ea0;

    // SAFETY: `TrackedStatsEventHandler::ProcessEvent`, for the one that the test made.
    unsafe {
        let changed = Changed { stat: *stat, value };
        let process: ProcessEvent = std::mem::transmute(PROCESS_EVENT);
        process(WATCHES.load(Relaxed), &raw const changed, 0);
    }
}

/// The game's `TrackedStatsEventHandler`.
static WATCHES: AtomicUsize = AtomicUsize::new(0);

/// Stands for `DispatchTrackedStatsEvent`, which would call the script.
unsafe extern "win64" fn tell(script: *const usize, stat: *const *const u8, value: i32, _machine: usize) {
    // SAFETY: the game gives pointers to both.
    let (script, stat) = unsafe { (*script, fixed_text(*stat)) };
    told().push((script, stat, value));
}

/// The text of a `BSFixedString`, which is a pointer to its head.
unsafe fn fixed_text(text: *const u8) -> String {
    const GET: usize = 0x1_401b_2e10;
    // SAFETY: the function that `Game::text` uses, which takes the address of such a pointer.
    unsafe {
        let get: unsafe extern "win64" fn(*const *const u8) -> *const i8 = std::mem::transmute(GET);
        std::ffi::CStr::from_ptr(get(&raw const text).cast()).to_str().unwrap().to_owned()
    }
}

/// All entries are functions of no importance, but for the one that answers about keywords.
fn functions(special: &[(usize, usize)]) -> usize {
    let mut table = vec![nothing as *const () as usize; 0x100];
    for &(place, function) in special {
        table[place] = function;
    }
    table.leak().as_ptr().addr()
}

/// The table of a stand-in that has keywords.
fn keyword_functions() -> usize {
    static TABLE: LazyLock<usize> = LazyLock::new(|| functions(&[(1, has_keyword as *const () as usize)]));
    *TABLE
}

/// A stand-in with keywords in the part at `offset`.
fn with_keywords(offset: usize, keywords: &[usize]) -> Box<Memory> {
    let mut form = Memory::new();
    form.set(offset, keyword_functions());
    form.set(offset + KEYWORDS_OF, keywords.len());
    for (place, &keyword) in keywords.iter().enumerate() {
        form.set(offset + KEYWORDS_OF + 8 * (place + 1), keyword);
    }
    form
}

/// The game with statistics, as after its start.
struct Original {
    game: MutexGuard<'static, Game>,
    player: Box<Memory>,
    /// Scripts that can register. The game only counts who holds them.
    scripts: Vec<Box<Memory>>,
}

/// How many scripts there are.
const SCRIPTS: usize = 5;

/// What the game's list of statistics has.
#[repr(C)]
struct Entry {
    name: usize,
    title: usize,
    value: i32,
    category: u32,
    is_shown_at_first: bool,
}

impl Original {
    fn new() -> Self {
        /// `TESObjectREFR::pPlayerRefr` and the pointer to the `PlayerCharacter`.
        const PLAYER: [usize; 2] = [0x1_459d_6fd0, 0x1_45aa_4388];
        /// The pointer to the `GameVM`, and where that has its machine.
        const GAME_VM: usize = 0x1_458d_3308;
        const MACHINE: usize = 0xb0;
        /// The pointer to an object that says whether saves are only counted and not written, which zeros deny.
        const SAVE_MANAGER: usize = 0x1_45a7_35c8;
        /// Where objects of the script machine and the machine count who holds them.
        const SCRIPT_HOLDERS: usize = 0x28;
        const MACHINE_HOLDERS: usize = 0x8;
        const MANY: u32 = 0x1000_0000;

        let stand_ins: [(usize, *const c_void); 10] = [
            (0x1_4000_ac90, look_up as *const c_void),
            (0x1_4043_7970, send as *const c_void),
            (0x1_4147_5080, tell as *const c_void),
            (0x1_40eb_06b0, difficulty as *const c_void),
            (0x1_403f_b480, count_items as *const c_void),
            (0x1_401a_3740, item as *const c_void),
            (0x1_40ca_5380, is_legendary as *const c_void),
            (0x1_40c6_b9b0, is_target as *const c_void),
            (0x1_4014_14d0, same_form as *const c_void),
            // `PlayerCharacter::OnMiscStatsLoaded`, which sets the difficulty.
            (0x1_40eb_07f0, nothing as *const c_void),
        ];
        let mut game = game();
        for (address, function) in stand_ins {
            // SAFETY: each has the signature of what it stands for.
            unsafe { game.replace(address, function) };
        }
        let player = Memory::new();
        let mut scripts: Vec<_> = (0..SCRIPTS).map(|_| Memory::new()).collect();
        scripts.iter_mut().for_each(|script| script.set(SCRIPT_HOLDERS, MANY));

        let (mut machine, mut game_vm) = (Memory::new(), Memory::new());
        machine.set(0, functions(&[]));
        machine.set(MACHINE_HOLDERS, MANY);
        game_vm.set(MACHINE, Box::leak(machine).address());
        let watches = Box::leak(Memory::new()).address();
        WATCHES.store(watches, Relaxed);
        told().clear();
        // SAFETY: these are pointers of the game, and functions without arguments: `MiscStatManager::KillSDM`,
        // `InitSDM` and `TESTrackedEvents::InstallStats`. The last one constructs a `TrackedStatsEventHandler`, for
        // which there is enough room.
        unsafe {
            PLAYER.into_iter().for_each(|place| *game.global(place) = player.address());
            *game.global(GAME_VM) = Box::leak(game_vm).address();
            *game.global(SAVE_MANAGER) = Box::leak(Memory::new()).address();
            for start in [0x1_401e_1130, 0x1_401e_1120, 0x1_401e_7180] {
                game.function::<unsafe extern "win64" fn()>(start)();
            }
            game.function::<unsafe extern "win64" fn(usize)>(0x1_4147_4910)(watches);
            for (place, (label, _)) in KEYWORDS.iter().enumerate() {
                *label.pointer(&game) = thing(place);
            }
            *CAPS.pointer(&game) = thing(OTHER_FORM);
            for (place, form) in [RAD_AWAY, RAD_X, FAR_HARBOR, NUKA_COLA].into_iter().enumerate() {
                *form.pointer(&game) = thing(FIRST_FORM + place);
            }
        }
        Self { game, player, scripts }
    }

    fn entries(&self) -> &[Entry] {
        const LIST: usize = 0x1_458d_e838;
        const COUNT: usize = 0x1_458d_e848;
        // SAFETY: the game's array of statistics.
        unsafe { slice::from_raw_parts(*self.game.global(LIST), *self.game.global::<u32>(COUNT) as usize) }
    }

    /// The names and values of all.
    fn numbers(&self) -> Vec<(String, i32)> {
        // SAFETY: the names are `BSFixedString`s.
        self.entries().iter().map(|entry| (unsafe { fixed_text(entry.name as *const u8) }, entry.value)).collect()
    }

    /// A `BSFixedString`, which is never freed.
    fn name(&self, text: &str) -> &'static usize {
        let text = CString::new(text).unwrap();
        let name = Box::leak(Box::new(0_usize));
        // SAFETY: the constructor of `BSFixedString`, which fills the pointer.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut usize, *const i8)>(0x1_41b4_1d40)(
                name,
                text.as_ptr().cast(),
            );
        }
        name
    }

    /// Gives an event to the one who counts it. That is an object of the game at this address.
    fn process(&self, counter: usize, event: &[u64; 3]) {
        type ProcessEvent = unsafe extern "win64" fn(usize, *const [u64; 3], usize) -> u32;
        // SAFETY: the second function of each is `ProcessEvent`, and the event has what it looks at.
        unsafe {
            let functions = *(counter as *const *const usize);
            self.game.function::<ProcessEvent>(*functions.add(1))(counter, event, 0);
        }
    }

    fn change(&self, name: &str, amount: i32) -> bool {
        type Query = unsafe extern "win64" fn(*const usize, *mut i32) -> bool;
        type Change = unsafe extern "win64" fn(*const usize, i32, bool) -> i32;
        let name = self.name(name);
        let mut value = 0;
        // SAFETY: `MiscStatManager::QueryStat` and `ModVal`.
        unsafe {
            let is_there = self.game.function::<Query>(0x1_401e_1440)(name, &raw mut value);
            self.game.function::<Change>(0x1_401e_1260)(name, amount, true);
            is_there
        }
    }

    /// What `HolotapeMenu` does with a score, and the Pip-Boy with one holotape.
    fn set_and_tell(&self, name: &str, value: i32, only_if_better: bool) {
        type Query = unsafe extern "win64" fn(*const usize, *mut i32) -> bool;
        type Set = unsafe extern "win64" fn(u32, *const usize, *const i8, i32, bool) -> bool;
        let (title, name) = (CString::new(name).unwrap(), self.name(name));
        // SAFETY: `MiscStatManager::QueryStat`, `SetStat` and `SendStatUpdateEvent`.
        unsafe {
            let mut old = 0;
            self.game.function::<Query>(0x1_401e_1440)(name, &raw mut old);
            if !only_if_better || value > old {
                self.game.function::<Set>(0x1_401e_14d0)(7, name, title.as_ptr().cast(), value, true);
                self.game.function::<unsafe extern "win64" fn(*const usize)>(0x1_401e_13e0)(name);
            }
        }
    }

    fn script(&self, place: usize) -> usize {
        self.scripts[place].address()
    }

    fn watch(&self, script: usize, stat: &str, threshold: i32) -> bool {
        type Register = unsafe extern "win64" fn(usize, *const usize, *const usize, i32) -> bool;
        // SAFETY: `TrackedStatsEventHandler::RegisterObjForEvent`, with a pointer to a pointer to the script.
        unsafe {
            let register = self.game.function::<Register>(0x1_4147_4c60);
            register(WATCHES.load(Relaxed), &self.script(script), self.name(stat), threshold)
        }
    }

    fn unwatch(&self, script: usize, stat: Option<&str>) {
        type Unregister = unsafe extern "win64" fn(usize, *const usize, *const usize);
        type UnregisterAll = unsafe extern "win64" fn(usize, *const usize);
        let (watches, script) = (WATCHES.load(Relaxed), self.script(script));
        // SAFETY: `UnregisterObjForEvent` and `UnregisterForAllStatEvents`, with pointers to a pointer to the script.
        unsafe {
            if let Some(stat) = stat {
                self.game.function::<Unregister>(0x1_4147_4d50)(watches, &raw const script, self.name(stat));
            } else {
                self.game.function::<UnregisterAll>(0x1_4147_4e00)(watches, &raw const script);
            }
        }
    }

    /// The block of a save.
    fn save(&self) -> Vec<u8> {
        /// Where a `BGSSaveGameBuffer` has its memory, how much that is, and how much is used.
        const MEMORY: usize = 0x08;
        const SIZE: usize = 0x10;
        const POSITION: usize = 0x14;
        let mut data = vec![0_u8; 0x10000];
        let mut buffer = Memory::new();
        buffer.set(MEMORY, data.as_mut_ptr());
        buffer.set(SIZE, data.len() as u32);
        // SAFETY: `MiscStatManager::SaveGame`.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_40d5_5870)(&raw mut *buffer) };
        data.truncate(buffer.get::<u32>(POSITION) as usize);
        data
    }

    fn revert(&self) {
        // SAFETY: `MiscStatManager::Revert`.
        unsafe { self.game.function::<unsafe extern "win64" fn()>(0x1_40d5_5840)() };
    }

    fn load(&self, data: &[u8]) {
        let mut buffer = Memory::new();
        buffer.set(0x08, data.as_ptr());
        // SAFETY: `MiscStatManager::LoadGame`, for a `BGSLoadGameBuffer` at the start of the data.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_40d5_58e0)(&raw mut *buffer) };
    }
}

/// Objects of the game that count one thing for each event, whatever the event says, and our event for it.
const PLAIN: [(usize, Event<'_>); 20] = [
    (0x1_4379_08b8, Event::LocationCleared),
    (0x1_4379_0750, Event::FusionCoreConsumed),
    (0x1_4379_0758, Event::FusionCoreEjected),
    (0x1_4379_0808, Event::MineDisarmed),
    (0x1_4379_0828, Event::CorpseEaten),
    (0x1_4379_07d0, Event::SpeechSucceeded),
    (0x1_4379_0858, Event::BobbleheadCollected),
    (0x1_4379_0840, Event::SandmanKill),
    (0x1_4379_08d0, Event::InvestmentMade),
    (0x1_4379_08e8, Event::Ricochet),
    (0x1_4379_0810, Event::MysteriousStranger),
    (0x1_4379_07f8, Event::ItemScrapped),
    (0x1_4379_0800, Event::ItemPlaced),
    (0x1_4379_08a0, Event::LockPicked),
    (0x1_4379_07e0, Event::TerminalHacked),
    (0x1_4379_0870, Event::Assault),
    (0x1_4379_0888, Event::Murder),
    // These two are for hours, and look at the first byte.
    (0x1_4379_07b0, Event::HourWaited),
    (0x1_4379_07b0, Event::HourSlept),
    // This one looks at whether there is a drug.
    (0x1_4379_0760, Event::Addicted),
];

/// Those that count only if it was the player, with the place of who it was in the event.
const BY_PLAYER: [(usize, usize, Event<'_>); 5] = [
    (0x1_4379_0788, 1, Event::PocketExploded),
    (0x1_4379_07a8, 0, Event::KilledByFatman),
    (0x1_4379_07c8, 0, Event::Disarmed),
    (0x1_4379_0730, 2, Event::Harvested),
    (0x1_4379_07a0, 0, Event::Trespass),
];

/// The kinds of weapons by the numbers of the game, which has -1 for none.
const WEAPONS: [Option<WeaponKind>; 13] = {
    use WeaponKind::{
        Bow, Dagger, Grenade, Gun, HandToHand, Mace, Mine, OneHandAxe, OneHandSword, Staff, TwoHandAxe, TwoHandSword,
    };
    [
        None,
        Some(HandToHand),
        Some(OneHandSword),
        Some(Dagger),
        Some(OneHandAxe),
        Some(Mace),
        Some(TwoHandSword),
        Some(TwoHandAxe),
        Some(Bow),
        Some(Staff),
        Some(Gun),
        Some(Grenade),
        Some(Mine),
    ]
};

/// Places of keywords among [`things`], each once and in any order.
type Labeled = Vec<usize>;

/// What somebody does, as the test makes it up.
#[derive(Clone, Debug)]
enum Deed {
    Plain(usize),
    /// Who it was: the player, somebody else or nobody.
    ByPlayer(usize, Option<bool>),
    LocationDiscovered {
        is_discovered: bool,
        cell: Option<(bool, Option<bool>)>,
    },
    DaysPassed {
        days: i32,
        difficulty: i32,
    },
    LevelIncreased {
        difficulty: i32,
    },
    CapsChanged {
        is_player: bool,
        item: u32,
        before: i32,
        after: i32,
        carried: i32,
    },
    JunkFound(i32),
    ItemsStolen(i32),
    ChestLooted {
        is_container: bool,
        was_looted: bool,
        keywords: Labeled,
    },
    BookRead(Labeled),
    Consumed {
        who: Option<bool>,
        which: usize,
        keywords: Labeled,
    },
    IngredientEaten {
        is_food: bool,
    },
    Quest {
        is_found: bool,
        kind: u8,
    },
    Objective {
        before: u32,
        after: u32,
        flags: u32,
        kind: u8,
    },
    Kill {
        who: Option<bool>,
        race: Labeled,
        keywords: Labeled,
        is_legendary: bool,
        drank: bool,
    },
    CriticalHit {
        is_sneaking: bool,
        weapon: Option<usize>,
    },
    ItemCrafted {
        workbench: Option<(u8, Labeled)>,
        product: Option<Labeled>,
    },
    Pickpocketed {
        who: Option<bool>,
        is_first: bool,
    },
}

fn keywords() -> impl Strategy<Value = Labeled> {
    let all: Vec<_> = (0..=OTHER_KEYWORD).collect();
    prop_oneof![
        3 => proptest::sample::subsequence(all.clone(), 0..4).prop_shuffle(),
        1 => proptest::sample::subsequence(all, 0..=OTHER_KEYWORD + 1).prop_shuffle(),
    ]
}

/// Mostly small numbers, and also those at the ends.
fn amount() -> impl Strategy<Value = i32> {
    prop_oneof![8 => 0..30, 1 => -30..0, 1 => select(vec![i32::MAX, i32::MIN, i32::MAX - 1]), 1 => any::<i32>()]
}

fn deed() -> impl Strategy<Value = Deed> {
    let who = || select(vec![Some(true), Some(true), Some(true), Some(false), None]);
    prop_oneof![
        4 => (0..PLAIN.len()).prop_map(Deed::Plain),
        2 => (0..BY_PLAYER.len(), who()).prop_map(|(place, who)| Deed::ByPlayer(place, who)),
        1 => (any::<bool>(), any::<Option<(bool, Option<bool>)>>())
            .prop_map(|(is_discovered, cell)| Deed::LocationDiscovered { is_discovered, cell }),
        1 => (amount(), 0..8).prop_map(|(days, difficulty)| Deed::DaysPassed { days, difficulty }),
        1 => (0..8).prop_map(|difficulty| Deed::LevelIncreased { difficulty }),
        2 => (any::<bool>(), 0..3_u32, amount(), amount(), amount()).prop_map(
            |(is_player, item, before, after, carried)| Deed::CapsChanged { is_player, item, before, after, carried }
        ),
        1 => amount().prop_map(Deed::JunkFound),
        1 => amount().prop_map(Deed::ItemsStolen),
        1 => (any::<bool>(), any::<bool>(), keywords()).prop_map(|(is_container, was_looted, keywords)| {
            Deed::ChestLooted { is_container, was_looted, keywords }
        }),
        1 => keywords().prop_map(Deed::BookRead),
        2 => (who(), 0..4_usize, keywords())
            .prop_map(|(who, which, keywords)| Deed::Consumed { who, which, keywords }),
        1 => any::<bool>().prop_map(|is_food| Deed::IngredientEaten { is_food }),
        2 => (any::<bool>(), 0..10_u8).prop_map(|(is_found, kind)| Deed::Quest { is_found, kind }),
        2 => (0..6_u32, 0..6_u32, 0..8_u32, 5..8_u8)
            .prop_map(|(before, after, flags, kind)| Deed::Objective { before, after, flags, kind }),
        3 => (who(), keywords(), keywords(), any::<bool>(), any::<bool>()).prop_map(
            |(who, race, keywords, is_legendary, drank)| Deed::Kill { who, race, keywords, is_legendary, drank }
        ),
        2 => (any::<bool>(), proptest::option::of(0..WEAPONS.len()))
            .prop_map(|(is_sneaking, weapon)| Deed::CriticalHit { is_sneaking, weapon }),
        2 => (proptest::option::of((0..12_u8, keywords())), proptest::option::of(keywords()))
            .prop_map(|(workbench, product)| Deed::ItemCrafted { workbench, product }),
        1 => (who(), any::<bool>()).prop_map(|(who, is_first)| Deed::Pickpocketed { who, is_first }),
    ]
}

fn addresses(keywords: &Labeled) -> Vec<usize> {
    keywords.iter().map(|&place| thing(place)).collect()
}

fn links(keywords: &Labeled) -> Vec<Link<Keyword>> {
    keywords.iter().map(|&place| Link::new(form_of(thing(place)))).collect()
}

/// Our labels, for the forms that the game has there.
fn labels() -> Labels {
    fn link<T>(place: usize) -> Option<Link<T>> {
        Some(Link::new(form_of(thing(FIRST_FORM + place))))
    }
    let mut labels = Labels { rad_away: link(0), rad_x: link(1), far_harbor: link(2), ..Labels::default() };
    for (place, (_, field)) in KEYWORDS.iter().enumerate() {
        *field(&mut labels) = Some(Link::new(form_of(thing(place))));
    }
    labels
}

/// The level of difficulty that is survival mode.
const SURVIVAL: i32 = 6;

impl Original {
    /// The address of who did something.
    fn who(&self, who: Option<bool>) -> u64 {
        who.map_or(0, |is_player| if is_player { self.player.address() as u64 } else { thing(OTHER_FORM) as u64 })
    }

    /// Lets the game count a deed.
    fn count(&mut self, deed: &Deed) {
        match deed {
            &Deed::Plain(place) => {
                let (counter, event) = PLAIN[place];
                self.process(counter, &[u64::from(event != Event::HourWaited), 0, 0]);
            }
            &Deed::ByPlayer(place, who) => {
                let (counter, field, _) = BY_PLAYER[place];
                let mut event = [thing(OTHER_FORM) as u64; 3];
                event[field] = self.who(who);
                self.process(counter, &event);
            }
            &Deed::LocationDiscovered { is_discovered, cell } => self.discover(is_discovered, cell),
            &Deed::DaysPassed { days, difficulty } => {
                ANSWERS.difficulty.store(difficulty, Relaxed);
                self.process(0x1_4379_07b8, &[u64::from(days as u32), 0, 0]);
            }
            &Deed::LevelIncreased { difficulty } => {
                ANSWERS.difficulty.store(difficulty, Relaxed);
                self.process(0x1_4379_0818, &[0; 3]);
            }
            &Deed::CapsChanged { is_player, item, before, after, carried } => {
                const PLAYER: u32 = 0x14;
                ANSWERS.caps.store(carried, Relaxed);
                self.player.set(0x14, PLAYER);
                let owner = if is_player { PLAYER } else { PLAYER + 1 };
                let pair = |low: u32, high: u32| u64::from(high) << 32 | u64::from(low);
                self.process(0x1_4379_0778, &[pair(owner, item), pair(after as u32, before as u32), 0]);
            }
            &Deed::JunkFound(count) => self.process(0x1_4379_0780, &[u64::from(count as u32), 0, 0]),
            &Deed::ItemsStolen(count) => self.process(0x1_4379_07e8, &[u64::from(count as u32), 0, 0]),
            Deed::ChestLooted { is_container, was_looted, keywords } => {
                let mut container = with_keywords(0x100, &addresses(keywords));
                container.set(0x1a, if *is_container { 0x1f_u8 } else { 0x20 });
                let mut chest = reference();
                chest.set(0x10, if *was_looted { IS_LOOTED } else { 0 });
                chest.set(0xe0, container.address());
                // A list of extra data in which nothing is.
                let extra = Memory::new();
                chest.set(0x100, extra.address());
                ANSWERS.reference.store(chest.address(), Relaxed);
                self.process(0x1_4379_0770, &[1, 0, 0]);
                let counts = *is_container && keywords.contains(&0);
                assert_eq!(chest.get::<u32>(0x10) == IS_LOOTED, *was_looted || counts);
            }
            Deed::BookRead(keywords) => {
                let book = with_keywords(0x148, &addresses(keywords));
                self.process(0x1_4379_0768, &[book.address() as u64, 0, 0]);
            }
            &Deed::Consumed { who, which, ref keywords } => self.consume(who, which, &addresses(keywords)),
            &Deed::IngredientEaten { is_food: is } => {
                let mut ingredient = Memory::new();
                ingredient.set(0, functions(&[(0x388 / 8, is_food as *const () as usize)]));
                ingredient.set(0x1a, 0x21_u8);
                ingredient.set(IS_FOOD, is);
                self.process(0x1_4379_0748, &[ingredient.address() as u64, self.who(Some(true)), 0]);
            }
            &Deed::Quest { is_found, kind } => {
                let quest = quest(kind);
                self.process(0x1_4379_0790, &[u64::from(is_found), quest.address() as u64, 0]);
            }
            &Deed::Objective { before, after, flags, kind } => {
                let (quest, mut objective) = (quest(kind), Memory::new());
                objective.set(0x08, quest.address());
                objective.set(0x20, flags);
                let states = u64::from(after) << 32 | u64::from(before);
                self.process(0x1_4379_0798, &[states, objective.address() as u64, 0]);
            }
            &Deed::Kill { who, ref race, ref keywords, is_legendary, drank } => {
                self.kill(who, &addresses(race), &addresses(keywords), is_legendary, drank);
            }
            &Deed::CriticalHit { is_sneaking, weapon } => {
                let mut form = Memory::new();
                form.set(0x2cf, weapon.map_or(0, |kind| kind as i8 - 1));
                let weapon = weapon.map_or(0, |_| form.address() as u64);
                self.process(0x1_4379_07c0, &[self.who(Some(true)), weapon, is_sneaking.into()]);
            }
            Deed::ItemCrafted { workbench, product } => {
                let furniture = workbench.as_ref().map(|(kind, keywords)| {
                    let mut furniture = with_keywords(0xd8, &addresses(keywords));
                    furniture.set(0x178, *kind);
                    furniture
                });
                // Keyword forms begin 8 bytes before the part that is asked.
                let product = product.as_ref().map(|keywords| with_keywords(8, &addresses(keywords)));
                let mut recipe = Memory::new();
                recipe.set(0x60, product.as_ref().map_or(0, |product| product.address()));
                let furniture = furniture.as_ref().map_or(0, |furniture| furniture.address());
                self.process(0x1_4379_07f0, &[furniture as u64, recipe.address() as u64, 0]);
            }
            &Deed::Pickpocketed { who, is_first } => {
                self.process(0x1_4379_07d8, &[self.who(who), thing(OTHER_FORM) as u64, is_first.into()]);
            }
        }
    }

    fn discover(&self, is_discovered: bool, cell: Option<(bool, Option<bool>)>) {
        let mut place = Memory::new();
        let mut marker = reference();
        if let Some((is_inside, world)) = cell {
            place.set(0x40, u8::from(is_inside));
            let far_harbor = FIRST_FORM + 2;
            let world = world.map_or(0, |is_far| thing(if is_far { far_harbor } else { OTHER_FORM }));
            place.set(0xc8, world);
            marker.set(0xb8, place.address());
        }
        ANSWERS.reference.store(marker.address(), Relaxed);
        self.process(0x1_4379_0820, &[1, 0, u64::from(is_discovered) << 32]);
    }

    fn consume(&self, who: Option<bool>, which: usize, keywords: &[usize]) {
        let mut item = with_keywords(0x80, keywords);
        item.set(0x1a, 0x30_u8);
        let counter = 0x1_4379_0748;
        let forms = [RAD_AWAY, RAD_X].map(|form| form.pointer(&self.game));
        // The form is known by its address, so for a moment the game's own is this one.
        let form = forms.get(which).copied();
        // SAFETY: pointers of the game to forms.
        let old = form.map(|form| unsafe { form.replace(item.address()) });
        self.process(counter, &[item.address() as u64, self.who(who), 0]);
        if let (Some(form), Some(old)) = (form, old) {
            // SAFETY: as above.
            unsafe { *form = old };
        }
    }

    fn kill(&self, who: Option<bool>, race: &[usize], keywords: &[usize], is_legendary: bool, drank: bool) {
        /// Where a race has its `BGSKeywordForm`, and where that has its keywords and their number.
        const RACE_KEYWORDS: usize = 0x78;
        ANSWERS.is_legendary.store(is_legendary, Relaxed);
        ANSWERS.drank.store(drank, Relaxed);
        let mut race_form = Memory::new();
        race_form.set(RACE_KEYWORDS, keyword_functions());
        race_form.set(RACE_KEYWORDS + 0x8, keyword_functions());
        race_form.set(RACE_KEYWORDS + 0x10, race.as_ptr());
        race_form.set(RACE_KEYWORDS + 0x18, race.len() as u32);
        let mut victim = with_keywords(0x50, keywords);
        victim.set(0x418, race_form.address());
        self.process(0x1_4379_0738, &[self.who(who), victim.address() as u64, 0]);
    }
}

/// The flag of a container that was looted.
const IS_LOOTED: u32 = 0x1_0000;

/// A stand-in for a reference that somebody holds.
fn reference() -> Box<Memory> {
    let mut reference = Memory::new();
    reference.set(0, functions(&[]));
    reference.set(0x28, 0x200_u32);
    reference
}

/// A stand-in for a quest of this kind.
fn quest(kind: u8) -> Box<Memory> {
    let mut quest = Memory::new();
    quest.set(0xf7, kind);
    quest
}

/// Lets ours count a deed. Whoever sends our events has to look first whether it was the player, and the like.
fn count(ours: &mut Statistics, deed: &Deed, requests: &mut Vec<Request>) {
    let labels = labels();
    let mut count = |event: Event<'_>| ours.count(event, &labels, requests);
    match deed {
        &Deed::Plain(place) => count(PLAIN[place].1),
        &Deed::ByPlayer(place, Some(true)) => count(BY_PLAYER[place].2),
        &Deed::LocationDiscovered { is_discovered: true, cell } => {
            let world = cell.filter(|(is_inside, _)| !is_inside).and_then(|(_, world)| world);
            let world = world.map(|is_far| thing(if is_far { FIRST_FORM + 2 } else { OTHER_FORM }));
            count(Event::LocationDiscovered { world: world.map(|world| Link::new(form_of(world))) });
        }
        &Deed::DaysPassed { days, difficulty } => {
            count(Event::DaysPassed { days, is_survival: difficulty == SURVIVAL });
        }
        &Deed::LevelIncreased { difficulty } => count(Event::LevelIncreased { is_survival: difficulty == SURVIVAL }),
        &Deed::CapsChanged { is_player: true, item: 1, before, after, carried } => {
            count(Event::CapsChanged { before, after, carried });
        }
        &Deed::JunkFound(number) => count(Event::JunkFound { count: number }),
        &Deed::ItemsStolen(number) => count(Event::ItemsStolen { count: number }),
        Deed::ChestLooted { is_container: true, was_looted: false, keywords } => {
            if labels.is_chest(&links(keywords)) {
                count(Event::ChestLooted);
            }
        }
        Deed::BookRead(keywords) => count(Event::BookRead { keywords: &links(keywords) }),
        &Deed::Consumed { who: Some(true), which, ref keywords } => {
            let item = [labels.rad_away, labels.rad_x].get(which).copied().flatten();
            let item = item.unwrap_or(Link::new(form_of(thing(OTHER_FORM))));
            count(Event::Consumed { item, keywords: &links(keywords) });
        }
        Deed::IngredientEaten { is_food: true } => count(Event::IngredientEaten),
        &Deed::Quest { is_found: false, kind } => count(Event::QuestCompleted { kind }),
        &Deed::Objective { before, after: 3, flags, kind } if before != 3 => {
            let objective = Objective { number: 10, flags, text: None, targets: Vec::new() };
            count(Event::ObjectiveCompleted { objective: &objective, kind });
        }
        &Deed::Kill { who: Some(true), ref race, ref keywords, is_legendary, drank } => count(Event::Kill(Victim {
            race: &links(race),
            keywords: &links(keywords),
            is_legendary,
            player_drank_nuka_cola: drank,
        })),
        &Deed::CriticalHit { is_sneaking, weapon } => {
            count(Event::CriticalHit { is_sneaking, weapon: weapon.and_then(|kind| WEAPONS[kind]) });
        }
        Deed::ItemCrafted { workbench, product } => {
            let furniture = workbench.as_ref().map(|(kind, keywords)| Furniture {
                activator: Activator { keywords: Keywords(links(keywords)), ..Activator::default() },
                workbench: *kind,
                ..Furniture::default()
            });
            let product = product.as_ref().map(links).unwrap_or_default();
            count(Event::ItemCrafted { workbench: furniture.as_ref(), product: &product });
        }
        &Deed::Pickpocketed { who: Some(true), is_first } => count(Event::Pickpocketed { is_first }),
        _ => {}
    }
}

/// Something that happens in a game.
#[derive(Clone, Debug)]
enum Step {
    Deed(Deed),
    /// A script adds to a number.
    Change(String, i32),
    /// A game on a holotape ends.
    Score(String, i32),
    /// The player hears the holotape that the game keeps an eye on.
    Holotape,
    Watch(usize, String, i32),
    Unwatch(usize, Option<String>),
    /// The game is saved, and this save is loaded again later.
    Save,
    Load,
}

/// A name of a statistic in any case, or one that there is not.
fn stat() -> impl Strategy<Value = String> {
    // Those that deeds change often are watched more often.
    let often = [Stat::QuestsCompleted, Stat::PeopleKilled, Stat::ItemsStolen, Stat::CapsFound, Stat::CriticalStrikes];
    let name = |stat: Stat| stat.name().to_owned();
    prop_oneof![
        4 => select(often.to_vec()).prop_map(name),
        4 => select(Stat::ALL.to_vec()).prop_map(name),
        1 => select(Stat::ALL.to_vec()).prop_map(|stat| stat.name().to_uppercase()),
        1 => select(vec!["HSModGame", "HSOtherGame", "Nothing", ""]).prop_map(str::to_owned),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    let script = || 0..SCRIPTS;
    let game = select(vec!["HSModGame", "HSOtherGame", "HSPipfall", "HSGrognak"]);
    prop_oneof![
        20 => deed().prop_map(Step::Deed),
        3 => (stat(), amount()).prop_map(|(stat, amount)| Step::Change(stat, amount)),
        1 => (game, amount()).prop_map(|(game, score)| Step::Score(game.to_owned(), score)),
        1 => Just(Step::Holotape),
        12 => (script(), stat(), amount()).prop_map(|(script, stat, least)| Step::Watch(script, stat, least)),
        1 => (script(), proptest::option::of(stat())).prop_map(|(script, stat)| Step::Unwatch(script, stat)),
        1 => Just(Step::Save),
        1 => Just(Step::Load),
    ]
}

/// The script with a number.
fn watcher(script: usize) -> Watcher {
    // Two of them are on the same thing.
    let handle = Handle::Form(FormId(0x800 + script as u32 / 2));
    Watcher { handle, class: Name::new(["ScriptA", "ScriptB"][script % 2]) }
}

/// What our requests tell, as the game's.
fn told_by(requests: Vec<Request>) -> Told {
    requests
        .into_iter()
        .map(|request| {
            let Request::Event(event) = request else { panic!("no event: {request:?}") };
            assert_eq!(event.name, Name::new("OnTrackedStatsEvent"));
            let is_told =
                |&script: &usize| watcher(script).handle == event.target && Some(watcher(script).class) == event.class;
            let script = (0..SCRIPTS).find(is_told).expect("one of the scripts");
            let [Value::Text(stat), Value::Integer(value)] = &event.arguments[..] else { panic!("{event:?}") };
            (script, stat.to_string(), *value)
        })
        .collect()
}

fn our_numbers(ours: &Statistics) -> Vec<(String, i32)> {
    ours.numbers().iter().map(|number| (number.name.to_string(), number.value)).collect()
}

fn our_save(ours: &Statistics) -> Vec<u8> {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    PartContents::Statistics(ours.saved()).write(&mut writer);
    writer.finish()
}

fn load_ours(ours: &mut Statistics, data: &[u8]) {
    let forms = FormNumbers::default();
    let saved = PartContents::read(Part::Statistics, Reader::new(data, &forms, 68)).unwrap();
    let PartContents::Statistics(saved) = saved else { panic!("another part") };
    ours.load(&saved);
}

/// Lets both do the same, and gives what they told.
fn play(step: &Step, original: &mut Original, ours: &mut Statistics, saved: &mut Vec<u8>) -> Told {
    let mut requests = Vec::new();
    match step {
        Step::Deed(deed) => {
            original.count(deed);
            count(ours, deed, &mut requests);
        }
        Step::Change(stat, amount) => {
            assert_eq!(ours.change_named(stat, *amount, &mut requests), original.change(stat, *amount));
        }
        Step::Score(game, score) => {
            original.set_and_tell(game, *score, true);
            ours.note_score(game, *score, &mut requests);
        }
        Step::Holotape => {
            original.set_and_tell("PlayedFutureRetroHolotape", 1, false);
            ours.note_future_retro_holotape(&mut requests);
        }
        Step::Watch(script, stat, least) => {
            let is_there = ours.watch(watcher(*script), stat, *least, &mut requests);
            assert_eq!(is_there, original.watch(*script, stat, *least));
        }
        Step::Unwatch(script, stat) => {
            original.unwatch(*script, stat.as_deref());
            match stat {
                Some(stat) => ours.unwatch(watcher(*script), stat),
                None => ours.unwatch_all(watcher(*script)),
            }
        }
        Step::Save => {
            *saved = original.save();
            assert!(our_save(ours) == *saved, "other bytes in the save");
        }
        Step::Load => {
            original.revert();
            ours.revert();
            assert_eq!(our_numbers(ours), original.numbers());
            if !saved.is_empty() {
                original.load(saved);
                load_ours(ours, saved);
            }
        }
    }
    told_by(requests)
}

/// Lets both do the same from the start of a game, and compares them after each step. Gives all that scripts were told.
fn compare(steps: &[Step]) -> Told {
    let mut original = Original::new();
    let (mut ours, mut saved) = (Statistics::default(), Vec::new());
    let scripts: Vec<_> = (0..SCRIPTS).map(|script| original.script(script)).collect();
    let number = |address| scripts.iter().position(|&script| script == address).unwrap();
    let mut all = Vec::new();
    for step in steps {
        let told_by_us = play(step, &mut original, &mut ours, &mut saved);
        let told: Told = told().drain(..).map(|(script, stat, value)| (number(script), stat, value)).collect();
        assert_eq!(told_by_us, told, "told after {step:?}");
        assert_eq!(our_numbers(&ours), original.numbers(), "numbers after {step:?}");
        all.extend(told);
    }
    all
}

/// Any series of events gives the same numbers after each step, and scripts hear the same in the same order.
#[test]
#[ignore = "needs the game's executable"]
fn the_same_deeds_give_the_same_numbers() {
    let config = ProptestConfig { cases: 400, failure_persistence: None, ..ProptestConfig::default() };
    proptest!(config, |(steps in vec(step(), 1..120))| {
        compare(&steps);
    });
}

/// Loading tells nobody that a number is large enough now, and adding nothing does not either. Anything else does.
#[test]
#[ignore = "needs the game's executable"]
fn adding_nothing_tells_nobody() {
    let change = |amount| Step::Change("Caps Found".to_owned(), amount);
    let watch = Step::Watch(0, "Caps Found".to_owned(), 5);
    let told = compare(&[change(9), Step::Save, change(-9), watch, Step::Load, change(0)]);
    assert_eq!(told, []);

    let watch = Step::Watch(0, "Caps Found".to_owned(), 5);
    let told = compare(&[change(9), Step::Save, change(-9), watch, Step::Load, change(0), change(-1)]);
    assert_eq!(told, [(0, "Caps Found".to_owned(), 8)]);
}

/// Who stops waiting leaves a gap that the last one takes, which changes who hears first.
#[test]
#[ignore = "needs the game's executable"]
fn the_last_takes_the_place_of_who_waits_no_longer() {
    let stat = || "Murders".to_owned();
    for everything in [false, true] {
        let mut steps: Vec<_> = (0..SCRIPTS).map(|script| Step::Watch(script, stat(), 1)).collect();
        steps.push(Step::Unwatch(1, (!everything).then(stat)));
        steps.push(Step::Change(stat(), 1));
        // Each who is told leaves a gap as well.
        assert_eq!(compare(&steps).iter().map(|&(script, ..)| script).collect::<Vec<_>>(), [0, 3, 2, 4]);
    }
}

/// Names, groups and titles are those of the game.
#[test]
#[ignore = "needs the game's executable"]
fn the_game_has_the_same_statistics() {
    /// The settings with titles, one after the other: each has a pointer to its text, and one to its name.
    const SETTINGS: usize = 0x1_436d_b038;
    const SETTINGS_COUNT: usize = 91;

    let original = Original::new();
    // SAFETY: an array of settings, all with texts that end with a zero byte.
    let settings: BTreeMap<_, _> =
        unsafe { slice::from_raw_parts(original.game.global::<[*const u8; 3]>(SETTINGS), SETTINGS_COUNT) }
            .iter()
            .map(|&[_, value, name]| unsafe { (f4_oracle::game::text(name), f4_oracle::game::text(value)) })
            .collect();
    assert_eq!(original.entries().len(), Stat::ALL.len());
    for (entry, &stat) in original.entries().iter().zip(Stat::ALL) {
        // SAFETY: both are `BSFixedString`s.
        let [name, title] = [entry.name, entry.title].map(|text| unsafe { fixed_text(text as *const u8) });
        assert_eq!(stat.name(), name);
        assert_eq!(entry.category, u32::from(stat.category().number()), "{name}");
        assert_eq!(!entry.is_shown_at_first, stat.is_secret_at_first(), "{name}");
        assert_eq!(stat.title_setting().is_none(), stat.category() == Category::Hidden);
        if let Some(setting) = stat.title_setting() {
            assert_eq!(settings.get(setting), Some(&title), "{name} by {setting}");
        }
    }

    // SAFETY: the table of `PipboyLogData` with the groups that it shows.
    let shown = unsafe { *original.game.global::<[u32; 5]>(0x1_42d2_a9d0) };
    assert_eq!(Category::SHOWN.map(|category| u32::from(category.number())), shown);
}

/// Saves of the owner: both read the same numbers, and both write the same bytes, which are those of the file.
#[test]
#[ignore = "needs the game's executable and saves"]
fn saves_have_the_same_numbers() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves");
    let mut files: Vec<_> = fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()).collect();
    files.retain(|path| path.extension().is_some_and(|extension| extension == "fos"));
    assert!(!files.is_empty(), "no saves");
    let original = Original::new();
    let mut most = 0;
    for file in files {
        let data = fs::read(&file).unwrap();
        let save = Save::read(&data).unwrap();
        let block = save.first.iter().find(|part| part.number == Part::Statistics.number()).unwrap().contents;

        let mut ours = Statistics::default();
        load_ours(&mut ours, block);
        original.revert();
        original.load(block);
        assert_eq!(our_numbers(&ours), original.numbers());
        // Not with `assert_eq`, which would print both.
        assert!(our_save(&ours) == block, "other bytes than in {}", file.display());
        assert!(original.save() == block, "the game writes other bytes than in {}", file.display());
        most = most.max(ours.numbers().iter().filter(|number| number.value != 0).count());
    }
    assert!(most >= 10, "only {most} numbers are not 0, which shows little");
}

/// Stands for the storage of a save's scripts.
#[repr(C)]
struct Storage {
    functions: usize,
    /// Says with zeros that there is no buffer between.
    fields: [usize; 7],
    data: Vec<u8>,
    position: usize,
}

/// Stands for `BSStorage::Read`.
unsafe extern "win64" fn read(storage: *mut Storage, size: u64, to: *mut u8) -> u32 {
    // SAFETY: the test gives the game a `Storage`, and the game has room for as much as it asks for.
    unsafe {
        let storage = &mut *storage;
        let Some(bytes) = storage.data[storage.position..].get(..size as usize) else { return 1 };
        to.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        storage.position += bytes.len();
    }
    0
}

/// Stands for `BSStorage::Write`.
unsafe extern "win64" fn write(storage: *mut Storage, size: u64, from: *const u8) -> u32 {
    // SAFETY: as for `read`.
    unsafe { (*storage).data.extend_from_slice(slice::from_raw_parts(from, size as usize)) };
    0
}

impl Storage {
    fn new(data: Vec<u8>) -> Self {
        static FUNCTIONS: LazyLock<usize> =
            LazyLock::new(|| functions(&[(4, read as *const () as usize), (5, write as *const () as usize)]));
        Self { functions: *FUNCTIONS, fields: [0; 7], data, position: 0 }
    }
}

/// Which scripts a save knows: their addresses, or 0 for those that are gone.
static SAVED_SCRIPTS: [AtomicUsize; SCRIPTS] = [const { AtomicUsize::new(0) }; SCRIPTS];

/// The number that a save has for the first script.
const FIRST_NUMBER: u64 = 0x1_0000_0007;

/// Stands for the question which number a script has in the save.
unsafe extern "win64" fn number_of(_interface: usize, script: usize) -> u64 {
    FIRST_NUMBER + SAVED_SCRIPTS.iter().position(|saved| saved.load(Relaxed) == script).unwrap() as u64
}

/// Stands for the question which script has a number.
unsafe extern "win64" fn script_with(_interface: usize, number: u64, script: *mut usize) -> bool {
    let address = SAVED_SCRIPTS[(number - FIRST_NUMBER) as usize].load(Relaxed);
    // SAFETY: the game gives a place for the pointer.
    unsafe { *script = address };
    address != 0
}

/// Who waits for which number in saved bytes, by the name of the number.
type Waiting = BTreeMap<String, Vec<(u64, i32)>>;

/// Reads them without the port. The order of the numbers is that of a hash table in the game.
fn waiting(data: &[u8]) -> Waiting {
    fn take<const N: usize>(data: &mut &[u8]) -> [u8; N] {
        *data.split_off(..N).unwrap().first_chunk().unwrap()
    }
    let mut data = data;
    let count = u32::from_le_bytes(take(&mut data));
    let waiting: Waiting = (0..count)
        .map(|_| {
            let length = u32::from_le_bytes(take(&mut data));
            let name = str::from_utf8(data.split_off(..length as usize).unwrap()).unwrap().to_owned();
            let count = u32::from_le_bytes(take(&mut data));
            let scripts =
                (0..count).map(|_| (u64::from_le_bytes(take(&mut data)), i32::from_le_bytes(take(&mut data))));
            (name, scripts.collect())
        })
        .collect();
    assert!(data.is_empty(), "{} bytes are left", data.len());
    assert_eq!(waiting.len(), count as usize);
    waiting
}

impl Original {
    fn interface() -> usize {
        static INTERFACE: LazyLock<usize> = LazyLock::new(|| {
            let functions = functions(&[
                (0x40 / 8, number_of as *const () as usize),
                (0x58 / 8, script_with as *const () as usize),
            ]);
            Box::leak(Box::new(functions)) as *const usize as usize
        });
        *INTERFACE
    }

    /// Sets which scripts a save knows.
    fn know(&self, is_there: impl Fn(usize) -> bool) {
        for (script, saved) in SAVED_SCRIPTS.iter().enumerate() {
            saved.store(if is_there(script) { self.script(script) } else { 0 }, Relaxed);
        }
    }

    fn save_watches(&self) -> Vec<u8> {
        type Save = unsafe extern "win64" fn(usize, usize, usize, *mut Storage) -> bool;
        let mut storage = Storage::new(Vec::new());
        // SAFETY: `TrackedStatsEventHandler::SaveGame`.
        unsafe {
            let save = self.game.function::<Save>(0x1_4147_4ad0);
            assert!(save(WATCHES.load(Relaxed), Self::interface(), Self::interface(), &raw mut storage));
        }
        storage.data
    }

    /// Forgets who waits, and loads it. Gives whether that worked, and whether all scripts were there.
    fn load_watches(&self, data: &[u8], version: u16) -> (bool, bool) {
        type Load = unsafe extern "win64" fn(usize, usize, usize, u16, *mut Storage, *mut bool) -> bool;
        let mut storage = Storage::new(data.to_vec());
        let mut has_all = true;
        // SAFETY: `TrackedStatsEventHandler::DropAllRunningData` and `LoadGame`.
        let is_loaded = unsafe {
            let watches = WATCHES.load(Relaxed);
            self.game.function::<unsafe extern "win64" fn(usize)>(0x1_4147_4a30)(watches);
            let interface = Self::interface();
            let load = self.game.function::<Load>(0x1_4147_4b60);
            load(watches, interface, interface, version, &raw mut storage, &raw mut has_all)
        };
        assert_eq!(storage.position, data.len(), "the game leaves something");
        (is_loaded, has_all)
    }
}

fn save_our_watches(ours: &Statistics) -> Vec<u8> {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    let number = |script| FIRST_NUMBER + (0..SCRIPTS).position(|other| watcher(other) == script).unwrap() as u64;
    ours.save_watches(&mut writer, number);
    writer.finish()
}

fn load_our_watches(
    ours: &mut Statistics,
    data: &[u8],
    version: u16,
    is_there: impl Fn(usize) -> bool,
) -> f4_formats::Result<Vec<u64>> {
    let forms = FormNumbers::default();
    let mut reader = Reader::new(data, &forms, 68);
    let script = |number: u64| {
        let script = (number - FIRST_NUMBER) as usize;
        is_there(script).then(|| watcher(script))
    };
    ours.forget_watches();
    let gone = ours.load_watches(&mut reader, version, script)?;
    reader.finish()?;
    Ok(gone)
}

/// Who waits for what is in saves as in the game, and each reads what the other wrote. Some scripts can be gone.
#[test]
#[ignore = "needs the game's executable"]
fn scripts_wait_on_after_loading() {
    /// The version of the original, which begins to have names with 12.
    const VERSIONS: [u16; 2] = [12, 17];

    let config = ProptestConfig { cases: 500, failure_persistence: None, ..ProptestConfig::default() };
    let watch = (0..SCRIPTS, stat(), 1..50);
    proptest!(config, |(watches in vec(watch, 0..30), gone: u8, version in select(VERSIONS.to_vec()))| {
        let original = Original::new();
        let (mut ours, mut requests) = (Statistics::default(), Vec::new());
        for (script, stat, least) in watches {
            original.watch(script, &stat, least);
            ours.watch(watcher(script), &stat, least, &mut requests);
        }
        original.know(|_| true);
        let (by_us, by_game) = (save_our_watches(&ours), original.save_watches());
        prop_assert_eq!(waiting(&by_us), waiting(&by_game));

        // One of four scripts is gone.
        let is_there = |script: usize| gone >> script & 1 == 0 || gone >> 5 != 0;
        original.know(is_there);
        let (is_loaded, has_all) = original.load_watches(&by_us, version);
        let gone = load_our_watches(&mut ours, &by_game, version, is_there).unwrap();
        prop_assert!(is_loaded);
        prop_assert_eq!(gone.is_empty(), has_all);
        original.know(|_| true);
        prop_assert_eq!(waiting(&save_our_watches(&ours)), waiting(&original.save_watches()));
    });
}

/// Saves of old versions only have a list of scripts, which nobody needs any more.
#[test]
#[ignore = "needs the game's executable"]
fn old_versions_have_only_scripts() {
    let original = Original::new();
    let mut ours = Statistics::default();
    let data = [&3_u32.to_le_bytes()[..], &[7; 24]].concat();
    for version in [0, 11] {
        assert_eq!(original.load_watches(&data, version), (true, true));
        assert!(load_our_watches(&mut ours, &data, version, |_| true).unwrap().is_empty());
        assert_eq!(waiting(&save_our_watches(&ours)), waiting(&original.save_watches()));
    }
}

/// The names of default objects, and the letters in plugins for those in the list, are those of the game.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn labels_are_the_default_objects_of_the_game() {
    /// Where a `BGSDefaultObject` has its name, and where `BGSDefaultObjectManager` has its list.
    const NAME: usize = 0x30;
    const LIST: usize = 0x20;

    let forms = forms();
    let mut labels = Labels::find(&forms);
    let game = game();
    let list = forms.default_object_lists.iter().next().expect("the list of default objects");
    let record: Vec<_> = list
        .data
        .forms
        .iter()
        .flat_map(|(letters, form)| [*letters, form.map_or(0, |form| form.id.0).to_le_bytes()])
        .collect();
    let record = [&b"DNAM"[..], &(4 * record.len() as u16).to_le_bytes(), record.as_flattened()].concat();
    let loaded = game.load_form(Tag(*b"DOBJ"), 131, &record);

    let in_game = |place| match place {
        Named(name, address) => {
            // SAFETY: a `BGSDefaultObject` has its name there.
            assert_eq!(unsafe { game.text(address + NAME) }, name);
            let form = forms.named(Name::new(name)).expect("a default object that a plugin defines");
            forms.default_objects.get(form).unwrap().data.form.map(|form| form.id)
        }
        Listed(letters, place) => {
            // SAFETY: the game keeps the number of a form in the place of a pointer until it looks for all of them.
            let id = unsafe { loaded.get::<u32>(LIST + 8 * place) };
            assert_eq!(list.data.forms[letters], Some(Link::<Any>::new(FormId(id))));
            Some(FormId(id))
        }
    };
    for (place, field) in KEYWORDS {
        let label = field(&mut labels).map(|label| label.id);
        assert!(label.is_some(), "{place:?}");
        assert_eq!(label, in_game(place), "{place:?}");
    }
    assert_eq!(labels.rad_away.map(|item| item.id), in_game(RAD_AWAY));
    assert_eq!(labels.rad_x.map(|item| item.id), in_game(RAD_X));
    assert_eq!(labels.far_harbor.map(|world| world.id), in_game(FAR_HARBOR));
    assert!(in_game(NUKA_COLA).is_some());
}

/// The forms of the game and the two add-ons that have statistics of their own.
fn forms() -> Forms {
    const PLUGINS: [&str; 3] = ["Fallout4.esm", "DLCCoast.esm", "DLCNukaWorld.esm"];

    let contents = PLUGINS.map(|name| fs::read(data::folder().join(name)).unwrap());
    let found = PLUGINS.iter().zip(&contents).map(|(&name, data)| Found {
        name: name.to_owned(),
        written: std::time::SystemTime::UNIX_EPOCH,
        header: plugin::read(data).unwrap().0,
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let mut forms = Forms::default();
    for plugin in order.plugins() {
        let place = PLUGINS.iter().position(|&name| name == plugin.name).unwrap();
        forms.load(plugin, &contents[place], None).unwrap();
    }
    forms
}

/// Conditions find a number by the checksum of its name, which is what the game's own search finds.
#[test]
#[ignore = "needs the game's executable"]
fn conditions_find_the_same_numbers() {
    /// `MiscStatManager::FindStatByCRC`, as far as its `Visit` looks at it.
    #[repr(C)]
    struct Search {
        functions: usize,
        name: usize,
        checksum: u32,
    }
    type Visit = unsafe extern "win64" fn(*mut Search, *const usize) -> u32;

    let original = Original::new();
    let (mut ours, mut requests) = (Statistics::default(), Vec::new());
    for (place, &stat) in Stat::ALL.iter().enumerate() {
        ours.change(stat, place as i32 + 1, &mut requests);
        let checksum = crc32(0, stat.name().bytes());
        // The game goes on while this is 1.
        let found = original.entries().iter().position(|entry| {
            let mut search = Search { functions: 0, name: *original.name(""), checksum };
            // SAFETY: the function compares the checksum of the name, and keeps the name.
            unsafe { original.game.function::<Visit>(0x1_401e_1590)(&raw mut search, &raw const entry.name) != 1 }
        });
        assert_eq!(found, Some(place));
        assert_eq!(ours.with_checksum(checksum), Some(place as i32 + 1));
    }
    assert_eq!(ours.with_checksum(crc32(0, *b"caps found")), None);
}

/// Complaints of the game to scripts: the script, how bad it is, and the text.
static COMPLAINTS: Mutex<Vec<(u32, u32, String)>> = Mutex::new(Vec::new());

/// Stands for `IVirtualMachine::ReportError`. The message has its text in second place.
unsafe extern "win64" fn complain(_machine: usize, message: *const [*const u8; 2], stack: u32, severity: u32) {
    // SAFETY: the two functions of the game only make messages of this kind.
    let text = unsafe { f4_oracle::game::text((*message)[1]) };
    COMPLAINTS.lock().unwrap_or_else(PoisonError::into_inner).push((stack, severity, text));
}

/// Stands for the game, as far as the functions for scripts need it.
#[derive(Default)]
struct Engine {
    statistics: Statistics,
    requests: Vec<Request>,
}

impl Counting for Engine {
    fn statistics(&mut self) -> (&mut Statistics, &mut Vec<Request>) {
        (&mut self.statistics, &mut self.requests)
    }
}

/// Neither function works on a thing, and there is no script.
impl Surroundings for Engine {
    fn script(&mut self, _: Name) -> Result<Script, NoScript> {
        Err(NoScript::Missing)
    }

    fn describe(&self, _: Option<Handle>) -> String {
        String::new()
    }

    fn is_kind(&self, _: Handle, _: Name) -> Option<bool> {
        None
    }
}

/// `Game.IncrementStat` and `Game.QueryStat` give the same and complain with the same words.
#[test]
#[ignore = "needs the game's executable"]
fn functions_for_scripts_do_the_same() {
    const STACK: u32 = 41;
    type Increment = unsafe extern "win64" fn(*const usize, u32, usize, *const usize, i32);
    type Query = unsafe extern "win64" fn(*const usize, u32, usize, *const usize) -> i32;

    let original = Original::new();
    let machine = functions(&[(0x1e0 / 8, complain as *const () as usize)]);
    let mut natives = Natives::<Engine>::default();
    script::add_to(&mut natives);
    let (mut engine, mut complaints) = (Engine::default(), Vec::new());
    COMPLAINTS.lock().unwrap_or_else(PoisonError::into_inner).clear();

    let calls = ["Caps Found", "caps found", "Game Difficulty", "survival denied", "Nothing", "", "HSPipfall"];
    for (name, amount) in calls.into_iter().zip([5, -7, 3, i32::MAX, 1, 1, 0]) {
        // SAFETY: `GameScript::st_Game_IncrementStat` and `st_Game_QueryStat`, which only use the machine to complain.
        let theirs = unsafe {
            let text = original.name(name);
            original.game.function::<Increment>(0x1_413c_1750)(&raw const machine, STACK, 0, text, amount);
            original.game.function::<Query>(0x1_413c_1c80)(&raw const machine, STACK, 0, text)
        };
        let mut call = |function, arguments| {
            let native = natives.get(Name::new("Game"), Name::new(function)).expect("one of ours");
            let mut call = Call::new(StackId(STACK), &mut complaints);
            native.call(&mut call, &mut engine, None, arguments).unwrap()
        };
        let text = || Value::Text(name.into());
        call("IncrementStat", vec![text(), Value::Integer(amount)]);
        assert_eq!(call("QueryStat", vec![text()]), Outcome::Done(Value::Integer(theirs)), "{name}");
    }
    assert_eq!(our_numbers(&engine.statistics), original.numbers());
    let ours: Vec<_> = complaints
        .into_iter()
        .map(|complaint| {
            assert_eq!(complaint.severity, Severity::Error);
            const ERROR: u32 = 2;
            (complaint.stack.0, ERROR, complaint.text)
        })
        .collect();
    assert_eq!(ours.len(), 6);
    assert_eq!(ours, *COMPLAINTS.lock().unwrap_or_else(PoisonError::into_inner));
}
