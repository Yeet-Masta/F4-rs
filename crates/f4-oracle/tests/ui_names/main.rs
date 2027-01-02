//! Names, modes, markers and keys of `f4_ui` against the game's own functions.

mod keys;
mod markers;
mod remapping;

use std::{
    ffi::{CStr, CString, c_char, c_void},
    slice,
};

use f4_core::{name::Name, random::Random};
use f4_oracle::game::{Game, game};
use f4_ui::{
    controls::Known,
    hud::{
        markers::Kind,
        modes::{Mode, Part, Shown, shows_cockpit},
    },
    names::{BenchUse, GameMenu, News, Pauses, Word, Workbench},
};

type Address = *mut c_void;

/// Calls the game's function at an address.
///
/// It is `unsafe` in the same way as what it calls: the signature has to be right, and so have the arguments.
macro_rules! call {
    ($game:expr, $address:expr, ($($type:ty),*) $(-> $result:ty)?, $($argument:expr),* $(,)?) => {{
        let game: &f4_oracle::game::Game = &$game;
        // SAFETY: the signatures in these files are those of the decompilation, and were compared with the machine code.
        // Objects are alive: the tests hold what they give to the game.
        unsafe { game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    }};
}
use call;

/// Memory for an object of the game, which is never freed, as others refer to it.
fn memory(size: usize) -> Address {
    Box::leak(vec![0u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().cast()
}

/// Writes a value into an object of the game.
fn set<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the objects here come from `memory`, and the tests know their size.
    unsafe { object.byte_add(offset).cast::<T>().write(value) };
}

/// Reads a value from an object of the game.
fn get<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `set`.
    unsafe { object.byte_add(offset).cast::<T>().read() }
}

/// A name of the game with this text. The spelling that came first counts.
fn name(game: &Game, text: &str) -> usize {
    let text = CString::new(text).unwrap();
    let mut made = 0usize;
    call!(game, 0x1_41b4_1d40, (*mut usize, *const c_char) -> Address, &mut made, text.as_ptr());
    made
}

/// The text of a name of the game.
fn text(game: &Game, name: *const usize) -> String {
    let text = call!(game, 0x1_41b4_1fe0, (*const usize) -> *const c_char, name);
    // SAFETY: names end with a zero.
    unsafe { CStr::from_ptr(text) }.to_str().unwrap().to_owned()
}

/// Compares every name of a table, and checks that the table has all of ours.
fn compare_names<T: Copy + PartialEq + std::fmt::Debug>(
    table: &[(usize, T)],
    all: &[T],
    text_of: impl Fn(T) -> &'static str,
) {
    let game = game();
    for &(address, ours) in table {
        assert_eq!(text(&game, call!(game, address, () -> *const usize,)), text_of(ours), "{address:x}");
    }
    for one in all {
        assert!(table.iter().any(|(_, other)| other == one), "{one:?} is not compared");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn menus_have_the_same_names() {
    compare_names(MENUS, GameMenu::ALL, GameMenu::text);
    compare_names(WORDS, Word::ALL, Word::text);
    for menu in GameMenu::ALL {
        assert_eq!(GameMenu::find(Name::new(&menu.text().to_lowercase())), Some(*menu));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn modes_have_the_same_names() {
    compare_names(MODES, Mode::ALL, Mode::text);
    let game = game();
    for number in 0..6 {
        let theirs = text(&game, call!(game, 0x1_40a4_f4a0, (u32) -> *const usize, number));
        assert_eq!(Mode::of_beginning(number).text(), theirs, "{number}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn actions_have_the_same_names() {
    compare_names(ACTIONS, Known::ALL, Known::text);
}

#[test]
#[ignore = "needs the game's executable"]
fn markers_have_the_same_names() {
    // Two kinds have the name of another one.
    let all: Vec<_> =
        Kind::ALL.iter().copied().filter(|kind| !matches!(kind, Kind::OtherDoor | Kind::OtherQuest)).collect();
    compare_names(KINDS, &all, Kind::text);
}

/// An array of the game.
#[repr(C)]
struct Array {
    items: *const usize,
    room: u64,
    count: u32,
}

/// What a part of the HUD is made with.
#[repr(C)]
#[derive(Clone, Copy)]
struct ModeRules {
    modes: *const usize,
    count: u32,
    cockpit: u32,
}

/// Where the game gives the rules of each part.
const PARTS: &[(usize, Part)] = &[
    (0x1_40a4_f520, Part::HealthMeter),
    (0x1_40a4_f570, Part::ActionPointsMeter),
    (0x1_40a4_f5c0, Part::ActiveEffects),
    (0x1_40a4_f600, Part::Ammunition),
    (0x1_40a4_f650, Part::Compass),
    (0x1_40a4_f6a0, Part::CriticalMeter),
    (0x1_40a4_f6e0, Part::Crosshair),
    (0x1_40a4_f720, Part::Other),
    (0x1_40a4_f760, Part::DirectionalHits),
    (0x1_40a4_f7a0, Part::EnemyHealthMeter),
    (0x1_40a4_f7e0, Part::ExperienceMeter),
    (0x1_40a4_f820, Part::Explosives),
    (0x1_40a4_f860, Part::ExplosiveAmmunition),
    (0x1_40a4_f8a0, Part::FloatingQuestMarkers),
    (0x1_40a4_f8e0, Part::Flashlight),
    (0x1_40a4_f930, Part::HitIndicator),
    (0x1_40a4_f970, Part::LocationText),
    (0x1_40a4_f9b0, Part::Messages),
    (0x1_40a4_f9f0, Part::PowerArmorCockpit),
    (0x1_40a4_fa40, Part::QuestUpdates),
    (0x1_40a4_fa80, Part::PerkVaultBoy),
    (0x1_40a4_fac0, Part::RadiationMeter),
    (0x1_40a4_fb10, Part::ActivatePrompt),
    (0x1_40a4_fb50, Part::StealthMeter),
    (0x1_40a4_fb90, Part::Subtitles),
    (0x1_40a4_fbd0, Part::TutorialText),
    (0x1_40a4_fc10, Part::VaultBoyCondition),
];

#[test]
#[ignore = "needs the game's executable"]
fn parts_are_shown_in_the_same_modes() {
    /// Where a part knows whether it can be shown.
    const CAN_BE_VISIBLE: usize = 0x1c;

    let game = game();
    for part in Part::ALL {
        assert!(PARTS.iter().any(|(_, other)| other == part), "{part:?} is not compared");
    }
    let names: Vec<_> = Mode::ALL.iter().map(|mode| name(&game, mode.text())).collect();
    let parts: Vec<_> = PARTS
        .iter()
        .map(|&(address, part)| {
            let rules = call!(game, address, () -> *const ModeRules,);
            // SAFETY: the game gives the address of its own rules, with the modes behind another one.
            let modes = unsafe { slice::from_raw_parts((*rules).modes, (*rules).count as usize) };
            for (mode, name) in Mode::ALL.iter().zip(&names) {
                assert_eq!(part.shown().modes.contains(mode), modes.contains(name), "{part:?} in {mode:?}");
            }
            let object = memory(0x20);
            call!(game, 0x1_40a4_eef0, (Address, *const ModeRules) -> Address, object, rules);
            (part, object)
        })
        .collect();

    let mut random = Random::new(7);
    let mut seen = [0; 2];
    for round in 0..20_000 {
        // First each mode alone, then up to six of them, some of which matter more than others.
        let open: Vec<_> = if round <= Mode::ALL.len() {
            Mode::ALL.get(round).copied().into_iter().collect()
        } else {
            (0..random.below(6))
                .map(|_| match random.below(6) {
                    0 => Mode::PowerArmor,
                    1 => Mode::DialogueCamera,
                    _ => Mode::ALL[random.below(Mode::ALL.len() as u32) as usize],
                })
                .collect()
        };
        let items: Vec<_> = open.iter().map(|mode| names[*mode as usize]).collect();
        let array = Array { items: items.as_ptr(), room: items.len() as u64, count: items.len() as u32 };
        assert_eq!(shows_cockpit(&open), call!(game, 0x1_40a4_f110, (*const Array) -> bool, &array), "{open:?}");
        let top = call!(game, 0x1_40a4_ee40, (*const Array) -> *const usize, &array);
        assert_eq!(Mode::top(&open).text(), text(&game, top));
        for &(part, object) in &parts {
            call!(game, 0x1_40a4_f390, (Address, *const Array), object, &array);
            let Shown { modes, cockpit } = part.shown();
            let is_shown = Shown { modes, cockpit }.is_shown(&open);
            assert_eq!(is_shown, get::<bool>(object, CAN_BE_VISIBLE), "{part:?} with {open:?}");
            seen[usize::from(is_shown)] += 1;
        }
    }
    assert!(seen.iter().all(|count| *count > 10_000), "{seen:?}");
}

/// What the game does when somebody uses a workbench.
mod bench {
    use std::cell::{Cell, RefCell};

    use super::{Address, c_char, c_void};

    #[derive(Default)]
    pub struct Bench {
        pub is_bench: Cell<bool>,
        pub user: Cell<u32>,
        pub weapons: Cell<bool>,
        pub armor: Cell<bool>,
        /// Whether the player has pieces of power armor, and whether the workbench has.
        pub power_armor: Cell<[bool; 2]>,
        pub open: Cell<usize>,
        pub got: RefCell<Vec<(u32, usize)>>,
    }
    thread_local! {
        pub static BENCH: Bench = Bench::default();
    }
    /// The number of the player.
    pub const PLAYER: u32 = 20;
    /// What [`Bench::got`] has for a message in the corner, and for the choice of a robot.
    pub const MESSAGE: u32 = 100;
    pub const ROBOTS: u32 = 101;

    pub unsafe extern "win64" fn is_furniture(_: Address) -> bool {
        true
    }
    pub unsafe extern "win64" fn is_bench(_: Address, _: Address) -> bool {
        BENCH.with(|bench| bench.is_bench.get())
    }
    pub unsafe extern "win64" fn user(_: Address, result: *mut u32, _: u32, _: bool) -> *mut u32 {
        // SAFETY: the game has room for the number.
        unsafe { result.write(BENCH.with(|bench| bench.user.get())) };
        result
    }
    pub unsafe extern "win64" fn handle(_: Address, result: *mut u32) -> *mut u32 {
        // SAFETY: as above.
        unsafe { result.write(PLAYER) };
        result
    }
    pub unsafe extern "win64" fn has_armor(owner: Address, is_power_armor: bool, bench: Address) -> bool {
        BENCH.with(|it| if is_power_armor { it.power_armor.get()[usize::from(owner == bench)] } else { it.armor.get() })
    }
    pub unsafe extern "win64" fn has_weapons(_: Address) -> bool {
        BENCH.with(|bench| bench.weapons.get())
    }
    pub unsafe extern "win64" fn message_with_data(menu: *const usize, kind: u32, _: Address) {
        // SAFETY: a name of the game.
        BENCH.with(|bench| bench.got.borrow_mut().push((kind, unsafe { *menu })));
    }
    pub unsafe extern "win64" fn message(_: Address, menu: *const usize, kind: u32) {
        // SAFETY: a name of the game.
        BENCH.with(|bench| bench.got.borrow_mut().push((kind, unsafe { *menu })));
    }
    pub unsafe extern "win64" fn corner(text: *const c_char, _: *const c_char, _: bool, _: bool) {
        BENCH.with(|bench| bench.got.borrow_mut().push((MESSAGE, text as usize)));
    }
    pub unsafe extern "win64" fn is_open(_: Address, menu: *const usize) -> bool {
        // SAFETY: a name of the game.
        BENCH.with(|bench| bench.open.get() == unsafe { *menu })
    }
    /// The list of robots. It is called with the list that the game then wants to show.
    pub unsafe extern "win64" fn list_robots(_: Address, _: Address) {
        BENCH.with(|bench| bench.got.borrow_mut().push((ROBOTS, 0)));
    }

    /// Where the game has what these stand for.
    pub const REPLACED: [(usize, *const c_void); 10] = [
        (0x1_4047_c9a0, is_furniture as *const c_void),
        (0x1_4031_51f0, is_bench as *const c_void),
        (0x1_4047_bd90, user as *const c_void),
        (0x1_4041_1410, handle as *const c_void),
        (0x1_412c_22d0, has_armor as *const c_void),
        (0x1_412c_2160, has_weapons as *const c_void),
        (0x1_4204_fc80, message_with_data as *const c_void),
        (0x1_40ae_1e90, corner as *const c_void),
        (0x1_412c_4ab0, list_robots as *const c_void),
        (0x1_4204_cb90, message as *const c_void),
    ];
}

#[test]
#[ignore = "needs the game's executable"]
fn workbenches_open_the_same_menus() {
    use bench::{BENCH, MESSAGE, PLAYER, REPLACED, ROBOTS};

    /// Opening and closing, as numbers of messages.
    const SHOW: u32 = 1;
    const HIDE: u32 = 3;
    /// Where the game has the texts of the settings that say why nothing opens.
    const REFUSALS: [(&str, usize); 3] = [
        ("sModMenuNoArmorToMod", 0x1_4373_2c38),
        ("sModMenuNoWeaponsToMod", 0x1_4373_2c50),
        ("sModMenuNoPowerArmorToMod", 0x1_4373_2c68),
    ];

    let mut game = game();
    for (address, function) in REPLACED {
        // SAFETY: the signatures are those of the originals.
        unsafe { game.replace(address, function) };
    }
    replace_is_open(&mut game);

    let (reference, base) = (memory(0x200), memory(0x200));
    set(reference, 0xe0, base);
    for case in 0..12 * 2 * 2 * 32 {
        let (number, rest) = ((case % 12) as u8, case / 12);
        let bit = |place: u32| rest >> place & 1 == 1;
        set(base, 0x178, number);
        BENCH.with(|bench| {
            bench.is_bench.set(bit(0));
            bench.user.set(if bit(1) { PLAYER } else { 0 });
            bench.weapons.set(bit(2));
            bench.armor.set(bit(3));
            bench.power_armor.set([bit(4), bit(5)]);
            bench.got.borrow_mut().clear();
        });
        call!(game, 0x1_412c_0e20, (Address), reference);
        let theirs = BENCH.with(|bench| bench.got.take());

        let ours = Workbench::from_number(number).filter(|_| bit(0)).map(|bench| {
            let has = match bench {
                Workbench::Weapons => bit(2),
                Workbench::Armor => bit(3),
                Workbench::PowerArmor => bit(4) || bit(5),
                Workbench::Cooking | Workbench::Robots => false,
            };
            match bench.when_used(has) {
                BenchUse::Opens(menu) => (SHOW, name(&game, menu.text())),
                BenchUse::Refuses(setting) => {
                    let (_, place) = REFUSALS.iter().find(|(name, _)| *name == setting).unwrap();
                    // SAFETY: the value of a setting.
                    (MESSAGE, unsafe { *game.global::<usize>(*place) })
                }
                BenchUse::ChoosesRobot => (ROBOTS, 0),
            }
        });
        assert_eq!(Vec::from_iter(ours), theirs, "{number} {rest:b}");
    }

    // Somebody else uses it.
    BENCH.with(|bench| bench.user.set(PLAYER + 1));
    call!(game, 0x1_412c_0e20, (Address), reference);
    assert_eq!(BENCH.with(|bench| bench.got.take()), []);

    for menu in GameMenu::ALL {
        BENCH.with(|bench| bench.open.set(name(&game, menu.text())));
        call!(game, 0x1_412c_0e20, (Address), std::ptr::null_mut());
        let ours = Workbench::menu_to_close(|other| other == *menu).map(|menu| (HIDE, name(&game, menu.text())));
        assert_eq!(Vec::from_iter(ours), BENCH.with(|bench| bench.got.take()), "{menu:?}");
    }
}

/// Lets the game ask this program which menus are open: [`keys`], or [`bench`] while that has something.
fn replace_is_open(game: &mut Game) {
    unsafe extern "win64" fn is_open(stack: Address, menu: *const usize) -> bool {
        // SAFETY: the game passes what it would pass to its own function.
        unsafe { bench::is_open(stack, menu) || keys::is_open(stack, menu) }
    }
    // SAFETY: the signature of `UI::GetMenuOpen`.
    unsafe { game.replace(0x1_4204_2160, is_open as *const c_void) };
}

#[test]
#[ignore = "needs the game's executable"]
fn news_sound_the_same() {
    /// Where the game has the names of news, and the texts for their headings.
    const STARTED: usize = 0x1_45a6_0bc8;
    const COMPLETED: usize = 0x1_45a6_0bd0;
    const FAILED: usize = 0x1_45a6_0bd8;
    const OBJECTIVE: usize = 0x1_45a6_0be0;
    const HEADINGS: [(&str, usize); 4] = [
        ("sHUDStarted", 0x1_4372_fde8),
        ("sHUDCompleted", 0x1_4372_fe00),
        ("sHUDFailed", 0x1_4372_fe18),
        ("sDiscoveredText", 0x1_4372_f110),
    ];
    /// Where the record of a quest has its group.
    const GROUP: usize = 0xf7;
    /// Where a place on the map has its kind.
    const KIND: usize = 0x12;

    let game = game();
    let quests = (0..8).map(|group| (STARTED + 8, News::QuestCompleted(group), group));
    let places = (0..100).map(|kind| (0, News::PlaceFound(Kind::from_number(kind)), kind as u8));
    let others = [(STARTED, News::QuestStarted, 0), (FAILED, News::QuestFailed, 0), (OBJECTIVE, News::Objective, 0)];
    assert_eq!(COMPLETED, STARTED + 8);
    for (seed, (kind, ours, number)) in quests.chain(places).chain(others).enumerate() {
        let pauses: Pauses = game.settings(seed as u32);
        let (event, quest, objective, place, made) =
            (memory(0x80), memory(0x400), memory(0x40), memory(0x40), memory(0x80));
        let message = if kind == 0 {
            name(&game, "HDT_LOCATION_DISCOVERED")
        } else {
            // SAFETY: a name of the game.
            unsafe { *game.global(kind) }
        };
        set(event, 0, message);
        set(event, 0x8, name(&game, "A title"));
        set(event, 0x10, quest);
        set(event, 0x18, objective);
        set(event, 0x20, place);
        set(quest, GROUP, number);
        set(place, KIND, u16::from(number));
        call!(game, 0x1_40b3_7bc0, (Address, Address) -> Address, made, event);

        let heading: usize = get(made, 0x8);
        let theirs = text(&game, &heading);
        let expected = ours.heading().map_or(String::new(), |setting| {
            let (_, place) = HEADINGS.iter().find(|(name, _)| *name == setting).unwrap();
            // SAFETY: the value of a setting, which is a text that ends with a zero.
            unsafe { CStr::from_ptr(*game.global::<*const c_char>(*place)) }.to_str().unwrap().to_owned()
        });
        assert_eq!(theirs, expected, "{ours:?}");
        let sound: usize = get(made, 0x10);
        assert_eq!(text(&game, &sound), ours.sound().unwrap_or_default(), "{ours:?}");
        let [start, end]: [i64; 2] = get(made, 0x40);
        // The original adds the setting without its sign.
        assert_eq!(end - start, i64::from(ours.pause(&pauses).cast_unsigned()), "{ours:?}");
    }
}

/// Where the game gives the name of each.
const MENUS: &[(usize, GameMenu)] = &[
    (0x1_4204_a830, GameMenu::Barter),
    (0x1_4204_a890, GameMenu::Book),
    (0x1_4204_a950, GameMenu::ButtonBar),
    (0x1_4204_aad0, GameMenu::Console),
    (0x1_4204_ab30, GameMenu::ConsoleNative),
    (0x1_4204_ab90, GameMenu::Container),
    (0x1_4204_abf0, GameMenu::Cooking),
    (0x1_4204_ac50, GameMenu::Crafting),
    (0x1_4204_acb0, GameMenu::CreationClub),
    (0x1_4204_ad10, GameMenu::Credits),
    (0x1_4204_ad70, GameMenu::Cursor),
    (0x1_4204_add0, GameMenu::DebugText),
    (0x1_4204_af50, GameMenu::Dialogue),
    (0x1_4204_b0d0, GameMenu::ExamineConfirm),
    (0x1_4204_b130, GameMenu::Examine),
    (0x1_4204_b1f0, GameMenu::Fader),
    (0x1_4204_b250, GameMenu::Favorites),
    (0x1_4204_b370, GameMenu::Generic),
    (0x1_4204_b4f0, GameMenu::Hud),
    (0x1_4204_b550, GameMenu::Inventory),
    (0x1_4204_b670, GameMenu::LevelUp),
    (0x1_4204_b6d0, GameMenu::Loading),
    (0x1_4204_b7f0, GameMenu::Lockpicking),
    (0x1_4204_b8b0, GameMenu::Looks),
    (0x1_4204_b970, GameMenu::Main),
    (0x1_4204_b9d0, GameMenu::Map),
    (0x1_4204_ba90, GameMenu::MessageBox),
    (0x1_4204_baf0, GameMenu::MultiActivate),
    (0x1_4204_bc10, GameMenu::Pause),
    (0x1_4204_bcd0, GameMenu::PipboyHolotape),
    (0x1_4204_bd30, GameMenu::Pipboy),
    (0x1_4204_bd90, GameMenu::PipboyOpeningSequence),
    (0x1_4204_bdf0, GameMenu::PlayBink),
    (0x1_4204_be50, GameMenu::PowerArmorHud),
    (0x1_4204_beb0, GameMenu::PowerArmorMod),
    (0x1_4204_bfd0, GameMenu::Prompt),
    (0x1_4204_c0f0, GameMenu::RaceSex),
    (0x1_4204_c1b0, GameMenu::Scope),
    (0x1_4204_c270, GameMenu::SitWait),
    (0x1_4204_c2d0, GameMenu::SleepWait),
    (0x1_4204_c3f0, GameMenu::Special),
    (0x1_4204_c450, GameMenu::Stats),
    (0x1_4204_c4b0, GameMenu::StreamingInstall),
    (0x1_4204_c510, GameMenu::TerminalHolotape),
    (0x1_4204_c570, GameMenu::Terminal),
    (0x1_4204_c6f0, GameMenu::TitleSequence),
    (0x1_4204_c7b0, GameMenu::Tutorial),
    (0x1_4204_c810, GameMenu::Tween),
    (0x1_4204_c870, GameMenu::Vats),
    (0x1_4204_c8d0, GameMenu::Vertibird),
    (0x1_4204_c930, GameMenu::Vignette),
    (0x1_4204_c9f0, GameMenu::WorkshopCaravan),
    (0x1_4204_ca50, GameMenu::Workshop),
    (0x1_40be_db80, GameMenu::RobotMod),
];

/// Where the game gives the name of each.
const WORDS: &[(usize, Word)] = &[
    (0x1_4204_aa70, Word::ClosingAllMenus),
    (0x1_4204_ae30, Word::DialogueHideButtons),
    (0x1_4204_ae90, Word::DialogueInDialogueCamera),
    (0x1_4204_aef0, Word::DialogueLookingAtSpeaker),
    (0x1_4204_afb0, Word::DialogueSetButtonText),
    (0x1_4204_b010, Word::DialogueShowButtons),
    (0x1_4204_b190, Word::ExamineMenuItem3D),
    (0x1_4204_b2b0, Word::FlatScreenModel),
    (0x1_4204_b490, Word::HudScreenModel),
    (0x1_4204_b5b0, Word::JournalSettingsSaved),
    (0x1_4204_b790, Word::LoadingMenuNewLocation),
    (0x1_4204_b850, Word::LockpickingMenu3D),
    (0x1_4204_bb50, Word::NoMenu),
    (0x1_4204_bbb0, Word::OnPipboyOpening),
    (0x1_4204_bc70, Word::PauseMenuBackOutFromLoadGame),
    (0x1_4204_c150, Word::RefreshMenu),
    (0x1_4204_c210, Word::ShowJournal),
    (0x1_4204_c330, Word::SoundMenuCancel),
    (0x1_4204_c5d0, Word::TerminalRenderOverride),
    (0x1_4204_c750, Word::TopMenu),
    (0x1_4204_c990, Word::VoiceHolotape),
    (0x1_4204_cab0, Word::BackgroundScreenModel),
];

/// Where the game gives the name of each.
const MODES: &[(usize, Mode)] = &[
    (0x1_40a4_fcc0, Mode::All),
    (0x1_40a4_fc60, Mode::ActivateType),
    (0x1_40a4_fd20, Mode::AutoVanity),
    (0x1_40a4_fd80, Mode::Book),
    (0x1_40a4_fde0, Mode::CharGenInit),
    (0x1_40a4_fe40, Mode::CharGenWalkingToVault),
    (0x1_40a4_fea0, Mode::Container),
    (0x1_40a4_ff00, Mode::DialogueCamera),
    (0x1_40a4_ff60, Mode::Dialogue),
    (0x1_40a5_0020, Mode::FurnitureEnterExit),
    (0x1_40a5_0080, Mode::Holotape),
    (0x1_40a5_00e0, Mode::InsideMemory),
    (0x1_40a5_0140, Mode::Inspect),
    (0x1_40a5_01a0, Mode::IronSights),
    (0x1_40a5_0200, Mode::Loading),
    (0x1_40a5_0260, Mode::Lockpicking),
    (0x1_40a5_02c0, Mode::Looks),
    (0x1_40a5_0320, Mode::Message),
    (0x1_40a5_0380, Mode::MovementDisabled),
    (0x1_40a5_0440, Mode::Pause),
    (0x1_40a5_04a0, Mode::Pipboy),
    (0x1_40a5_0500, Mode::PowerArmor),
    (0x1_40a5_0560, Mode::Scope),
    (0x1_40a5_05c0, Mode::SitWait),
    (0x1_40a5_0620, Mode::SleepWait),
    (0x1_40a5_0680, Mode::Special),
    (0x1_40a5_06e0, Mode::Terminal),
    (0x1_40a5_0740, Mode::Vats),
    (0x1_40a5_07a0, Mode::VatsPlayback),
    (0x1_40a5_0800, Mode::Vertibird),
    (0x1_40a5_0860, Mode::Workshop),
    (0x1_40a5_08c0, Mode::WorkshopCaravan),
    (0x1_40a5_0920, Mode::EndingVideo),
    (0x1_40a5_0980, Mode::Invalid),
];

/// Where the game gives the name of each.
const KINDS: &[(usize, Kind)] = &[
    (0x1_40a3_98c0, Kind::Cave),
    (0x1_40a3_9920, Kind::City),
    (0x1_40a3_9980, Kind::DiamondCity),
    (0x1_40a3_99e0, Kind::Encampment),
    (0x1_40a3_9a40, Kind::Factory),
    (0x1_40a3_9aa0, Kind::Monument),
    (0x1_40a3_9b00, Kind::Metro),
    (0x1_40a3_9b60, Kind::MilitaryBase),
    (0x1_40a3_9bc0, Kind::Landmark),
    (0x1_40a3_9c20, Kind::Office),
    (0x1_40a3_9c80, Kind::TownRuins),
    (0x1_40a3_9ce0, Kind::UrbanRuins),
    (0x1_40a3_9d40, Kind::SanctuaryHills),
    (0x1_40a3_9da0, Kind::Settlement),
    (0x1_40a3_9e00, Kind::Sewer),
    (0x1_40a3_9e60, Kind::Vault),
    (0x1_40a3_9ec0, Kind::Airfield),
    (0x1_40a3_9f20, Kind::BunkerHill),
    (0x1_40a3_9f80, Kind::Camper),
    (0x1_40a3_9fe0, Kind::Car),
    (0x1_40a3_a040, Kind::Church),
    (0x1_40a3_a0a0, Kind::CountryClub),
    (0x1_40a3_a100, Kind::CustomHouse),
    (0x1_40a3_a160, Kind::DriveIn),
    (0x1_40a3_a1c0, Kind::ElevatedHighway),
    (0x1_40a3_a220, Kind::FaneuilHall),
    (0x1_40a3_a280, Kind::Farm),
    (0x1_40a3_a2e0, Kind::FillingStation),
    (0x1_40a3_a340, Kind::Forested),
    (0x1_40a3_a3a0, Kind::Goodneighbor),
    (0x1_40a3_a400, Kind::Graveyard),
    (0x1_40a3_a460, Kind::Hospital),
    (0x1_40a3_a4c0, Kind::IndustrialDome),
    (0x1_40a3_a520, Kind::IndustrialStacks),
    (0x1_40a3_a580, Kind::Institute),
    (0x1_40a3_a5e0, Kind::IrishPride),
    (0x1_40a3_a640, Kind::Junkyard),
    (0x1_40a3_a6a0, Kind::Observatory),
    (0x1_40a3_a700, Kind::Mechanist),
    (0x1_40a3_a760, Kind::RaiderSettlement),
    (0x1_40a3_a7c0, Kind::VassalSettlement),
    (0x1_40a3_a820, Kind::PotentialVassalSettlement),
    (0x1_40a3_a880, Kind::Pier),
    (0x1_40a3_a8e0, Kind::PondLake),
    (0x1_40a3_a940, Kind::Quarry),
    (0x1_40a3_a9a0, Kind::RadioactiveArea),
    (0x1_40a3_aa00, Kind::RadioTower),
    (0x1_40a3_aa60, Kind::Salem),
    (0x1_40a3_aac0, Kind::School),
    (0x1_40a3_ab20, Kind::Shipwreck),
    (0x1_40a3_ab80, Kind::Submarine),
    (0x1_40a3_abe0, Kind::SwanPond),
    (0x1_40a3_ac40, Kind::SynthHead),
    (0x1_40a3_aca0, Kind::Town),
    (0x1_40a3_ad00, Kind::BrotherhoodOfSteel),
    (0x1_40a3_ad60, Kind::Brownstone),
    (0x1_40a3_adc0, Kind::Bunker),
    (0x1_40a3_ae20, Kind::Castle),
    (0x1_40a3_ae80, Kind::Skyscraper),
    (0x1_40a3_aee0, Kind::Libertalia),
    (0x1_40a3_af40, Kind::LowRise),
    (0x1_40a3_b000, Kind::PoliceStation),
    (0x1_40a3_b060, Kind::Prydwen),
    (0x1_40a3_b0c0, Kind::RailroadFaction),
    (0x1_40a3_b120, Kind::Railroad),
    (0x1_40a3_b180, Kind::Satellite),
    (0x1_40a3_b1e0, Kind::Sentinel),
    (0x1_40a3_b240, Kind::UssConstitution),
    (0x1_40a3_b2a0, Kind::Door),
    (0x1_40a3_b300, Kind::Quest),
    (0x1_40a3_b360, Kind::PlayerSet),
    (0x1_40a3_b3c0, Kind::Player),
    (0x1_40a3_b420, Kind::PowerArmor),
    (0x1_40a3_b480, Kind::Dogmeat),
    (0x1_40a3_b4e0, Kind::Companion),
    (0x1_40a3_b540, Kind::BottlingPlant),
    (0x1_40a3_b5a0, Kind::Galactic),
    (0x1_40a3_b600, Kind::Hub),
    (0x1_40a3_b6c0, Kind::Monorail),
    (0x1_40a3_b720, Kind::Rides),
    (0x1_40a3_b780, Kind::Safari),
    (0x1_40a3_b7e0, Kind::WildWest),
    (0x1_40a3_b840, Kind::PointOfInterest),
    (0x1_40a3_b8a0, Kind::Disciples),
    (0x1_40a3_b900, Kind::Pack),
    (0x1_40a3_b960, Kind::Operators),
    (0x1_40a3_afa0, Kind::Minutemen),
    (0x1_40a3_b660, Kind::KiddieKingdom),
];

/// Where the game gives the name of each.
const ACTIONS: &[(usize, Known)] = &[
    (0x1_412a_c150, Known::CameraPath),
    (0x1_412a_c1d0, Known::Console),
    (0x1_412a_c230, Known::ConsoleToggles),
    (0x1_412a_c300, Known::Land),
    (0x1_412a_c370, Known::PageDown),
    (0x1_412a_c3d0, Known::PageUp),
    (0x1_412a_c430, Known::Pause),
    (0x1_412a_c4a0, Known::Quickload),
    (0x1_412a_c500, Known::Quicksave),
    (0x1_40b1_7460, Known::Accept),
    (0x1_40a8_eae0, Known::Activate),
    (0x1_4083_d480, Known::Back),
    (0x1_40b0_3dc0, Known::Cancel),
    (0x1_40be_7d00, Known::Cursor),
    (0x1_40b4_5210, Known::Down),
    (0x1_4083_d4f0, Known::Forward),
    (0x1_40b4_5330, Known::KeyDown),
    (0x1_40b4_5450, Known::KeyUp),
    (0x1_40b4_54d0, Known::Left),
    (0x1_40b1_74e0, Known::LeftStick),
    (0x1_40b3_b970, Known::Pipboy),
    (0x1_40b9_7d40, Known::QuickData),
    (0x1_40b9_7da0, Known::QuickInventory),
    (0x1_40b9_7e00, Known::QuickMap),
    (0x1_40b9_7e60, Known::QuickRadio),
    (0x1_40b9_7ec0, Known::QuickStats),
    (0x1_40b4_5540, Known::Right),
    (0x1_4083_d6b0, Known::StrafeLeft),
    (0x1_4083_d710, Known::StrafeRight),
    (0x1_40b4_55d0, Known::Up),
    (0x1_4129_bd70, Known::Vats),
    (0x1_40b3_b9e0, Known::ZoomIn),
    (0x1_40b3_ba40, Known::ZoomOut),
    (0x1_40be_7c80, Known::Click),
    (0x1_412a_c560, Known::Screenshot),
];
