//! Made-up things that the player looks at, as the game and the port see them.

use std::{
    ffi::{CString, c_char, c_void},
    ptr,
    sync::Mutex,
};

use f4_core::random::Random;
use f4_oracle::game::Game;
use f4_ui::{
    hud::rollover::{
        command::{Errand, Words},
        sight::{Commanded, Condition, Found, Kind, Person, Player, Sight, Target, Weapon},
    },
    menus::prompt::choices::{Choice, Rollover, Slot},
};
use f4_world::{CommandKind, ReferenceKey};
use slotmap::SlotMap;

use super::{
    once_in, one_of,
    player::Replaced,
    world::{Address, Given, World, call, exact_name, get, lock, memory, set, text},
};

/// What the stand-ins answer. Texts of the game stay where they are for as long as somebody can read them.
#[derive(Clone, Debug, Default)]
struct Answers {
    target: usize,
    target_name: CString,
    companion_name: CString,
    text: CString,
    perk_text: CString,
    command_text: Option<CString>,
    choices: Vec<(CString, bool)>,
    is_forbidden: bool,
    is_silent_by_flag: bool,
    is_silent_by_label: bool,
    is_near: bool,
    is_usable_from_afar: bool,
    is_crime: bool,
    is_legendary: bool,
    is_tagged: bool,
    is_water: bool,
    is_projectile: bool,
    is_enemy: bool,
    does_favors: bool,
    needs_help: bool,
    is_commanded_robot: bool,
    companion: usize,
    npc: usize,
    weapon: usize,
    tagged_form: usize,
    is_in_pipboy: bool,
    is_riding: bool,
    wears_power_armor: bool,
    may_press: bool,
    may_use: bool,
}

static ANSWERS: Mutex<Option<Answers>> = Mutex::new(None);
/// What the game did to the keys: the number of the context, and whether it came.
static KEYS: Mutex<Vec<(u32, bool)>> = Mutex::new(Vec::new());
/// Which of the choices the game took.
static CHOSEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn answer<R>(ask: impl FnOnce(&Answers) -> R) -> R {
    ask(lock(&ANSWERS).as_ref().expect("somebody looks at something"))
}

/// Takes what the game did to the keys.
pub fn take_keys() -> Vec<(u32, bool)> {
    std::mem::take(&mut lock(&KEYS))
}

/// Takes which of the choices the game took.
pub fn take_chosen() -> Vec<u32> {
    std::mem::take(&mut lock(&CHOSEN))
}

/// Puts a text into a `BSStringT`.
fn put_text(into: Address, text: &CString) {
    call!(0x1_4004_4040, (Address, *const c_char, u32), into, text.as_ptr(), 0);
}

fn assert_target(reference: Address) {
    assert_eq!(answer(|answers| answers.target), reference as usize, "asked about something else");
}

/// Makes a function of the game that answers a question about what one looks at.
macro_rules! about_target {
    ($($name:ident: $field:ident),* $(,)?) => {$(
        extern "win64" fn $name(reference: Address) -> bool {
            assert_target(reference);
            answer(|answers| answers.$field)
        }
    )*};
}
about_target!(is_water: is_water, is_crime: is_crime, needs_help: needs_help, is_commanded_robot: is_commanded_robot);

/// Makes a function of the game that answers a question about what one looks at, which it gets after the player.
macro_rules! about_player_and_target {
    ($($name:ident: $field:ident),* $(,)?) => {$(
        extern "win64" fn $name(_: Address, reference: Address) -> bool {
            assert_target(reference);
            answer(|answers| answers.$field)
        }
    )*};
}
about_player_and_target!(is_near: is_near, is_usable_from_afar: is_usable_from_afar);

extern "win64" fn does_favors(reference: Address, _: bool) -> bool {
    assert_target(reference);
    answer(|answers| answers.does_favors)
}

extern "win64" fn is_enemy(reference: Address, _: Address) -> bool {
    assert_target(reference);
    answer(|answers| answers.is_enemy)
}

/// `AsProjectile`, whose result is only compared with nothing.
extern "win64" fn projectile(_: Address) -> usize {
    answer(|answers| usize::from(answers.is_projectile))
}

extern "win64" fn companion() -> usize {
    answer(|answers| answers.companion)
}

extern "win64" fn npc(_: Address) -> usize {
    answer(|answers| answers.npc)
}

extern "win64" fn is_in_pipboy(_: Address) -> bool {
    answer(|answers| answers.is_in_pipboy)
}

extern "win64" fn is_riding(_: Address) -> bool {
    answer(|answers| answers.is_riding)
}

extern "win64" fn wears_power_armor(_: Address) -> bool {
    answer(|answers| answers.wears_power_armor)
}

/// `BSInputEnableManager::UserEventEnabled`
extern "win64" fn may_press(_: Address, actions: u32) -> bool {
    use f4_platform::input::layers::Actions;
    assert_eq!(actions, (Actions::ACTIVATE | Actions::MENU).bits());
    answer(|answers| answers.may_press)
}

/// `BSInputEnableManager::OtherEventEnabled`
extern "win64" fn may_use(_: Address, features: u32) -> bool {
    assert_eq!(features, f4_platform::input::layers::Features::ACTIVATION.bits());
    answer(|answers| answers.may_use)
}

/// `TESObjectREFR::GetDisplayFullName`
extern "win64" fn name_of(reference: Address) -> *const c_char {
    answer(|answers| {
        let name = if reference as usize == answers.companion { &answers.companion_name } else { &answers.target_name };
        name.as_ptr()
    })
}

/// `TESObjectREFR::GetActivateText`
extern "win64" fn text_of(reference: Address, into: Address) -> bool {
    assert_target(reference);
    answer(|answers| put_text(into, &answers.text));
    true
}

/// `BGSEntryPoint::HandleEntryPoint`
extern "win64" fn ask_perks(place: u32, _: Address, _: Address, into: Address) {
    const FORBIDS: u32 = 0x4a;
    const CHANGES_TEXT: u32 = 0x51;
    answer(|answers| match place {
        FORBIDS => set(into, 0, f32::from(u8::from(answers.is_forbidden))),
        CHANGES_TEXT => put_text(into, &answers.perk_text),
        _ => panic!("nobody asks perks about {place:#x}"),
    });
}

/// `ExtraDataList::GetExtraFlag`
extern "win64" fn has_flag(_: Address, flag: u32) -> bool {
    assert_eq!(flag, 8);
    answer(|answers| answers.is_silent_by_flag)
}

/// The function of a thing that says whether it has a label.
extern "win64" fn has_label(_: Address, _: Address, _: Address) -> bool {
    answer(|answers| answers.is_silent_by_label)
}

/// `ExtraDataList::GetLegendaryMod`
extern "win64" fn legendary_part(_: Address) -> usize {
    answer(|answers| usize::from(answers.is_legendary))
}

/// `FavoritesManager::DoesItemProvideComponentForFavoritedItem`
extern "win64" fn is_tagged(_: Address, form: Address) -> bool {
    answer(|answers| {
        assert_eq!(answers.tagged_form, form as usize, "a plant counts as what grows on it");
        answers.is_tagged
    })
}

/// `AIProcess::GetGreetingInfo`
extern "win64" fn greeting(process: Address) -> Address {
    get(process, 8)
}

/// `Actor::GetCurrentWeapon`
extern "win64" fn weapon(_: Address, into: Address, _: Address) -> Address {
    set(into, 0, [answer(|answers| answers.weapon), 0]);
    into
}

/// `UIUtils::GetHUDTextForCommandOnTarget`, which has a test of its own.
extern "win64" fn text_of_command(_: u32, _: Address) -> *const c_char {
    answer(|answers| answers.command_text.as_ref().map_or(ptr::null(), |text| text.as_ptr()))
}

/// `MultiActivateManager::CopyOutButtonDataArray`
extern "win64" fn copy_choices(_: Address, into: Address) {
    answer(|answers| put_choices(into, &answers.choices));
}

/// Fills a list of the game with what buttons do.
pub fn put_choices(into: Address, choices: &[(CString, bool)]) {
    const ITEMS: usize = 8;
    const SIZE: usize = 0x20;
    const COUNT: usize = 0x88;
    for (place, (text, is_enabled)) in choices.iter().enumerate() {
        let item = into.wrapping_byte_add(ITEMS + place * SIZE);
        set(item, 0, [0_u64; SIZE / 8]);
        put_text(item, text);
        set(item, 0x1c, *is_enabled);
    }
    set(into, COUNT, choices.len() as u32);
}

/// `MultiActivateManager::OnButtonRelease`
extern "win64" fn choose(_: Address, place: u32) {
    lock(&CHOSEN).push(place);
}

extern "win64" fn add_keys(_: Address, context: u32) {
    lock(&KEYS).push((context, true));
}

extern "win64" fn remove_keys(_: Address, context: u32) -> bool {
    lock(&KEYS).push((context, false));
    true
}

extern "win64" fn nothing() -> usize {
    0
}

/// Lets the game ask the made-up world, until this is dropped.
pub fn stand_ins(game: &mut Game) -> Replaced {
    // SAFETY: the signatures of the functions, but for arguments and results that nobody looks at.
    unsafe {
        Replaced::new(
            game,
            [
                // `RegisterForCommandModeEnter`, `RegisterForCommandModeExit`, `RegisterForContainerChanged`, and two of
                // `UI::RegisterSink`
                (0x1_4043_5220, nothing as *const c_void),
                (0x1_4043_52e0, nothing as *const c_void),
                (0x1_4043_54a0, nothing as *const c_void),
                (0x1_405d_12a0, nothing as *const c_void),
                (0x1_40aa_5400, nothing as *const c_void),
                (0x1_40c1_ffd0, is_in_pipboy as *const c_void),
                (0x1_40eb_5ce0, companion as *const c_void),
                (0x1_40eb_71f0, is_near as *const c_void),
                (0x1_40eb_a720, is_usable_from_afar as *const c_void),
                (0x1_40da_74b0, does_favors as *const c_void),
                (0x1_40df_f960, is_enemy as *const c_void),
                (0x1_4002_4370, is_riding as *const c_void),
                (0x1_409c_c980, wears_power_armor as *const c_void),
                (0x1_41b2_0ce0, may_press as *const c_void),
                (0x1_41b2_0d70, may_use as *const c_void),
                (0x1_4040_b760, name_of as *const c_void),
                (0x1_4040_bb30, text_of as *const c_void),
                (0x1_4056_0d00, ask_perks as *const c_void),
                (0x1_4009_8530, has_flag as *const c_void),
                (0x1_4008_9f10, legendary_part as *const c_void),
                (0x1_4008_a430, nothing as *const c_void),
                (0x1_4127_07b0, is_tagged as *const c_void),
                (0x1_40e3_ab30, greeting as *const c_void),
                (0x1_40df_fd00, weapon as *const c_void),
                (0x1_412b_e630, text_of_command as *const c_void),
                (0x1_4041_0140, is_crime as *const c_void),
                (0x1_40ca_55d0, needs_help as *const c_void),
                (0x1_40ca_5690, is_commanded_robot as *const c_void),
                (0x1_40da_4320, npc as *const c_void),
                (0x1_40b7_b690, copy_choices as *const c_void),
                (0x1_40b7_b4d0, choose as *const c_void),
                (0x1_41b2_85a0, add_keys as *const c_void),
                (0x1_41b2_8690, remove_keys as *const c_void),
            ],
        )
    }
}

/// Where the game has the numbers of the robot, and whether its workbench is open.
const ROBOT: usize = 0x1_45a5_f970;
const IS_BUILDING: usize = 0x1_45a5_f8da;
/// Where it has the object of the Pip-Boy, and that of all answers in dialogue.
const PIPBOY: usize = 0x1_459d_9dd0;
const TOPICS: usize = 0x1_458c_eb30;
/// The label that keeps things from saying anything.
const SILENT_LABEL: usize = 0x1_459d_74b8;
/// Whether the menu for answers is open, in the object of all answers.
const IS_TALKING: usize = 0x4c;

/// The game's `HUDRolloverModel`, and the world around it.
pub struct Scene {
    pub model: Address,
    pub world: World,
    things: [Address; 2],
    table: Address,
    topics: Address,
    keys: [ReferenceKey; 2],
    _all_keys: SlotMap<ReferenceKey, ()>,
}

/// The numbers by which the game finds two things, and one of something that is gone.
const NUMBERS: [u32; 3] = [5, 6, 7];

/// What is different from one look to the next, as one sees it in both.
#[derive(Clone, Debug)]
pub struct Case {
    pub found: Found,
    pub target: Option<Target<'static>>,
    pub player: Player<'static>,
    pub buttons: Option<Rollover>,
    pub choices: Vec<Choice<()>>,
    pub door: Option<String>,
    pub is_companion_menu_open: bool,
    pub is_suppressed: bool,
    pub shows_contents: bool,
}

impl Case {
    pub fn sight<'a>(&'a self, words: &'a Words) -> Sight<'a, ()> {
        Sight {
            found: self.found,
            target: self.target.clone(),
            player: self.player.clone(),
            buttons: self.buttons,
            choices: &self.choices,
            door: self.door.as_deref(),
            is_companion_menu_open: self.is_companion_menu_open,
            is_suppressed: self.is_suppressed,
            shows_contents: self.shows_contents,
            words,
        }
    }
}

/// Where the game has the reference with a number, in a list whose items are 16 bytes long.
fn place_of(number: u32) -> Address {
    const HANDLES: usize = 0x1_438c_d030;
    (HANDLES + number as usize * 16) as Address
}

/// Lets the game find a reference by a number.
pub fn give_handle(reference: Address, number: u32) {
    const IS_USED: u32 = 1 << 26;
    const HAS_HANDLE: u32 = 1 << 10;
    /// Who counts references never gets to 0 here.
    const IN_USE: u32 = 0x100;
    set(reference, 0x28, number << 11 | HAS_HANDLE | IN_USE);
    let handle = place_of(number);
    set(handle, 0, IS_USED);
    set(handle, 8, reference.wrapping_byte_add(0x20));
}

impl Scene {
    pub fn new() -> Self {
        let mut world = World::new(Given::default());
        let model = memory(0x5b0);
        call!(0x1_40ab_6100, (Address) -> Address, model);
        let topics = memory(0x80);
        world.set_global(PIPBOY, memory(0x10) as u64);
        world.set_global(TOPICS, topics as u64);
        world.set_global(SILENT_LABEL, memory(0x30) as u64);
        // Both are between others, which are put back at the end.
        world.set_global(ROBOT, 0);
        world.set_global(IS_BUILDING, 0);
        let table = memory(0x800);
        set(table, 0x188, is_water as *const c_void);
        // `IsReference`, which is only asked for parts of things.
        set(table, 0x198, nothing as *const c_void);
        set(table, 0x5b0, projectile as *const c_void);
        let labels = memory(0x20);
        set(labels, 8, has_label as *const c_void);
        let things = NUMBERS[..2].iter().map(|number| {
            let thing = memory(0x600);
            set(thing, 0, table);
            set(thing, 0x50, labels);
            set(thing, 0x100, memory(0x30));
            give_handle(thing, *number);
            thing
        });
        let things = things.collect::<Vec<_>>().try_into().unwrap();
        // The last number is that of something that is gone. Another test may have given it to something.
        set(place_of(NUMBERS[2]), 0, [0_u64; 2]);
        let mut all_keys = SlotMap::with_key();
        let keys = [all_keys.insert(()), all_keys.insert(())];
        Self { model, world, things, table, topics, keys, _all_keys: all_keys }
    }

    /// Makes something up, tells it to the game, and gives it to the port.
    pub fn some(&mut self, random: &mut Random) -> Case {
        let words = Words::default();
        let mut answers = Answers::default();

        // What is in front of the player. Number 7 is something that is gone.
        let pick =
            |random: &mut Random| [0, 0, NUMBERS[0], NUMBERS[0], NUMBERS[1], NUMBERS[2]][random.below(6) as usize];
        let [hand, telekinesis, speech] = [(); 3].map(|()| pick(random));
        let is_known = !once_in(12, random);
        let is_for_player = once_in(2, random);
        let key = |number: u32| {
            let place = NUMBERS[..2].iter().position(|other| *other == number && is_known)?;
            Some(self.keys[place])
        };
        let found = Found {
            hand: key(hand),
            telekinesis: key(telekinesis),
            speech: key(speech),
            is_for_player: is_for_player && is_known,
        };
        self.set_event(0x3b0, 0x38, is_known, |value| {
            let numbers = [hand, 0, telekinesis, speech].map(|number| if number == 0 { 0 } else { number });
            set(value, 0, numbers);
            set(value, 0x28, is_for_player);
        });

        let mut player = self.some_player(&mut answers, random);
        let target = found.target().map(|key| {
            let place = self.keys.iter().position(|other| *other == key).unwrap();
            self.some_target(self.things[place], &player, &mut answers, random)
        });
        if let Some(target) = &target
            && let Some(person) = target.person.filter(|person| person.is_commanded)
        {
            // The one whom the player commands is the one they look at, with the same state and name.
            answers.companion = answers.target;
            answers.companion_name = answers.target_name.clone();
            player.commanded = Some(Commanded {
                name: target.name.clone(),
                is_down: person.condition == Condition::Down,
                talks_when_down: person.talks_when_down,
            });
        }
        let errand = target.as_ref().map(|target| &target.errand);
        answers.command_text = player
            .command
            .and_then(|command| words.of_command(command, errand))
            .map(|text| CString::new(&*text).unwrap());

        let buttons = once_in(3, random).then(|| one_of(&[Rollover::One, Rollover::Two], random));
        let number = match buttons {
            None | Some(Rollover::One) => 0_u32,
            Some(Rollover::Two) => 1,
        };
        self.set_event(0x458, 4, buttons.is_some(), |value| set(value, 0, number));
        // The game reads beyond the list if there are fewer.
        let choices: Vec<_> = [Slot::A, Slot::X]
            .into_iter()
            .map(|slot| Choice {
                slot,
                text: one_of(&["Hotwire", "Generator\nBlow up", "", "\nPet", "Dogmeat\n"], random).into(),
                is_enabled: once_in(2, random),
                source: (),
            })
            .collect();
        answers.choices =
            choices.iter().map(|choice| (CString::new(&*choice.text).unwrap(), choice.is_enabled)).collect();

        let door = self.some_door(random);
        let [is_companion_menu_open, is_suppressed, shows_contents] = [(); 3].map(|()| once_in(12, random));
        self.set_event(0x478, 1, once_in(2, random) || is_companion_menu_open, |value| {
            set(value, 0, is_companion_menu_open);
        });
        self.set_event(0x4c8, 1, once_in(2, random) || is_suppressed, |value| set(value, 0, is_suppressed));
        // Whether the small list shows something. What it shows does not matter.
        set(self.model, 0x380, shows_contents);

        *lock(&ANSWERS) = Some(answers);
        Case { found, target, player, buttons, choices, door, is_companion_menu_open, is_suppressed, shows_contents }
    }

    /// Writes what a `BSTValueEventSink` in the model knows, for a type of this size.
    fn set_event(&self, sink: usize, size: usize, is_known: bool, write: impl FnOnce(Address)) {
        write(self.model.wrapping_byte_add(sink + 8));
        set(self.model, sink + 8 + size, is_known);
    }

    /// The door that one passes without using it, and whether its model is there.
    fn some_door(&self, random: &mut Random) -> Option<String> {
        extern "win64" fn model(_: Address) -> usize {
            1
        }
        let has_model = !once_in(4, random);
        set(self.table, 0x460, if has_model { model as *const c_void } else { nothing as *const c_void });
        let is_known = once_in(3, random);
        let number = one_of(&NUMBERS, random);
        const NAME: &str = "Diamond City";
        // `AutoLoadDoorRolloverData` owns its name, which the game lets go of when the door is not there.
        if is_known {
            self.set_event(0x408, 0x10, true, |value| {
                set(value, 0, number);
                set(value, 8, exact_name(NAME));
            });
        } else {
            self.set_event(0x408, 0x10, false, |_| {});
        }
        (is_known && has_model && number != NUMBERS[2]).then(|| NAME.to_owned())
    }

    fn some_player(&mut self, answers: &mut Answers, random: &mut Random) -> Player<'static> {
        let player = self.world.player;
        let is_carrying = once_in(10, random);
        let has_telekinesis = once_in(3, random);
        set(player, 0xce8, one_of(if is_carrying { &[1_u32] } else { &[0, 2] }, random));
        // `ActorValue::QInstance` and the value for telekinesis.
        let all_values = call!(0x1_4006_b1f0, () -> Address,);
        let value: usize = get(all_values, 0x258);
        self.world.change(|given| _ = given.values.insert(value, (f32::from(u8::from(has_telekinesis)), 0.0)));

        let state = one_of(&[0_u32, 1, 2, 3, 4, 5], random);
        let gun = one_of(&[0_u32, 1, 2, 3, 4, 5, 6, 7, 8], random);
        set(player, 0x134, state << 1 | gun << 14);
        let is_aiming = matches!(gun, 6 | 8);
        let is_drawn = (1..=3).contains(&state);
        let kind = random.below(12) as u8;
        let has_scope = once_in(2, random);
        let has_weapon = !once_in(5, random);
        let weapon = memory(0x300);
        set(weapon, 0x2cf, kind);
        set(weapon, 0x2a8, u32::from(has_scope) << 21);
        answers.weapon = if has_weapon { weapon as usize } else { 0 };
        let weapon = if !is_drawn {
            Weapon::Holstered
        } else if !has_weapon {
            Weapon::Fists
        } else if kind < 7 {
            Weapon::Melee
        } else {
            Weapon::Gun { has_scope }
        };

        answers.is_in_pipboy = once_in(15, random);
        answers.is_riding = once_in(15, random);
        answers.wears_power_armor = once_in(4, random);
        answers.may_press = !once_in(4, random);
        answers.may_use = !once_in(10, random);

        let commanded = once_in(3, random).then(|| {
            let companion = memory(0x600);
            let (is_down, talks_when_down) = (once_in(2, random), once_in(2, random));
            let state = if is_down { 7_u32 } else { one_of(&[0, 6, 1], random) };
            set(companion, 0x130, state << 17);
            set(companion, 0x43c, u32::from(talks_when_down) << 9);
            answers.companion = companion as usize;
            let name = one_of(&["Piper", "Cait"], random);
            answers.companion_name = CString::new(name).unwrap();
            Commanded { name: name.into(), is_down, talks_when_down }
        });
        let number = random.below(14);
        let command = CommandKind::from_number(number);
        self.set_event(0x438, 4, true, |value| set(value, 0, number));
        let is_talking = once_in(6, random);
        set(self.topics, IS_TALKING, is_talking);

        let is_building = once_in(6, random);
        let robot = one_of(&[0, NUMBERS[0], NUMBERS[1], NUMBERS[2]], random);
        set(IS_BUILDING as Address, 0, is_building);
        set(ROBOT as Address, 0, robot);
        let robot = NUMBERS[..2].iter().position(|number| *number == robot).map(|place| self.keys[place]);
        Player {
            is_in_pipboy: answers.is_in_pipboy,
            is_carrying,
            has_telekinesis,
            is_aiming,
            is_riding: answers.is_riding,
            wears_power_armor: answers.wears_power_armor,
            may_press: answers.may_press,
            may_use: answers.may_use,
            is_talking,
            weapon,
            commanded,
            command,
            robot: robot.filter(|_| is_building),
        }
    }

    fn some_target(
        &self,
        thing: Address,
        player: &Player<'_>,
        answers: &mut Answers,
        random: &mut Random,
    ) -> Target<'static> {
        const PERSON: u8 = 0x41;
        const THING: u8 = 0x40;
        const MISC: u8 = 0x23;
        const PLANT: u8 = 0x29;
        const HOLOTAPE: u8 = 0x32;

        answers.target = thing as usize;
        let name = one_of(&["Chair", "Mine", ""], random);
        let text = one_of(
            &["Chair\nSit", "", "Locker\nUnlock\n[Easy]", "\nTake", "Mine\nDisarm", "Nick\npickpocket", "Sign"],
            random,
        );
        let perk_text = if once_in(6, random) { one_of(&["Robot\nHack", "Turret"], random) } else { "" };
        [answers.target_name, answers.text, answers.perk_text] =
            [name, text, perk_text].map(|text| CString::new(text).unwrap());

        let is_person = once_in(2, random);
        set(thing, 0x1a, if is_person { PERSON } else { THING });
        let kind = match random.below(8) {
            0 => Kind::Water,
            1 | 2 if !is_person => Kind::Holotape,
            3 => Kind::Projectile,
            _ => Kind::Other,
        };
        answers.is_water = kind == Kind::Water;
        answers.is_projectile = kind == Kind::Projectile;
        let form = memory(0x200);
        let is_plant = kind != Kind::Holotape && once_in(5, random);
        let of_form = if is_plant {
            PLANT
        } else if kind == Kind::Holotape {
            HOLOTAPE
        } else {
            MISC
        };
        set(form, 0x1a, of_form);
        let product = memory(0x20);
        set(form, 0x158, product);
        set(thing, 0xe0, form);
        answers.tagged_form = if is_plant { product } else { form } as usize;

        let is_destroyed = once_in(6, random);
        set(thing, 0x10, u32::from(is_destroyed) << 23);
        answers.is_forbidden = once_in(10, random);
        answers.is_silent_by_flag = once_in(12, random);
        answers.is_silent_by_label = once_in(12, random);
        answers.is_near = once_in(2, random);
        answers.is_usable_from_afar = once_in(5, random);
        answers.is_crime = once_in(3, random);
        answers.is_legendary = once_in(3, random);
        answers.is_tagged = once_in(3, random);

        let person = is_person.then(|| self.some_person(thing, player, answers, random));
        let has_container = once_in(3, random);
        Target {
            name: name.into(),
            text: text.into(),
            perk_text: perk_text.into(),
            kind,
            person,
            errand: Errand { has_container, is_crime: answers.is_crime, ..Errand::default() },
            is_forbidden: answers.is_forbidden,
            is_destroyed,
            is_silent: answers.is_silent_by_flag || answers.is_silent_by_label,
            is_near: answers.is_near,
            is_usable_from_afar: answers.is_usable_from_afar,
            is_legendary: answers.is_legendary,
            is_tagged: answers.is_tagged,
        }
    }

    fn some_person(&self, thing: Address, player: &Player<'_>, answers: &mut Answers, random: &mut Random) -> Person {
        let is_mount = once_in(8, random);
        let talks_when_down = once_in(2, random);
        set(thing, 0x43c, u32::from(is_mount) << 1 | u32::from(talks_when_down) << 9);
        let (state, condition) = one_of(
            &[
                (0_u32, Condition::Alive),
                (0, Condition::Alive),
                (6, Condition::Restrained),
                (7, Condition::Down),
                (2, Condition::Other),
                (8, Condition::Other),
            ],
            random,
        );
        // Bits beside those of the state must not matter.
        set(thing, 0x130, state << 17 | random.below(1 << 17));
        let is_inactive = once_in(5, random);
        let npc = memory(0x80);
        set(npc, 0x70, u32::from(is_inactive) << 23);
        answers.npc = npc as usize;

        // What somebody is about to say: an answer that begins by itself, or one of a quest's scene.
        let has_mind = !once_in(5, random);
        let process = memory(0x20);
        let (greeting, info, topic) = (memory(0x20), memory(0x50), memory(0x40));
        let [has_greeting, has_info, is_forced, has_topic, is_scene] = [(); 5].map(|()| once_in(2, random));
        set(process, 8, if has_greeting { greeting } else { ptr::null_mut() });
        set(greeting, 0x18, if has_info { info } else { ptr::null_mut() });
        set(info, 0x44, u8::from(is_forced));
        set(info, 0x20, if has_topic { topic } else { ptr::null_mut() });
        set(topic, 0x32, if is_scene { 0x17_u16 } else { 0x16 });
        set(thing, 0x300, if has_mind { process } else { ptr::null_mut() });
        let begins_to_talk = has_mind && has_greeting && has_info && (is_forced || has_topic && is_scene);

        answers.is_enemy = once_in(6, random);
        answers.does_favors = once_in(5, random);
        answers.needs_help = once_in(5, random);
        answers.is_commanded_robot = once_in(2, random);
        let is_commanded = player.commanded.is_some() && once_in(3, random);
        Person {
            condition,
            is_mount,
            is_inactive,
            has_mind,
            talks_when_down,
            is_enemy: answers.is_enemy,
            does_favors: answers.does_favors,
            needs_help: answers.needs_help,
            is_commanded,
            is_commanded_robot: answers.is_commanded_robot,
            begins_to_talk,
        }
    }
}

/// What a `ShowRolloverParameters` of the game says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub texts: [String; 3],
    /// Whether both buttons work, and whether it is a tape, legendary and looked for.
    pub flags: [bool; 5],
}

impl Scene {
    /// What the model tells the HUD, if it does.
    pub fn said(&self) -> Option<Said> {
        const PROMPT: usize = 0x518;
        let prompt = self.model.wrapping_byte_add(PROMPT);
        get::<bool>(prompt, 0x28)
            .then(|| Said { texts: [0, 8, 0x10].map(|offset| text(get(prompt, offset))), flags: get(prompt, 0x18) })
    }

    /// What one could use, by its number, whether that is a crime, and the number of the crosshair.
    pub fn others(&self) -> (Option<Option<ReferenceKey>>, Option<bool>, u32) {
        let known = |at: usize| get::<bool>(self.model, at);
        let number: u32 = get(self.model, 0x588);
        let thing = NUMBERS[..2].iter().position(|other| *other == number).map(|place| self.keys[place]);
        let is_crime = known(0x571).then(|| get::<bool>(self.model, 0x570));
        assert!(known(0x55c), "the crosshair is always for something");
        (known(0x58c).then_some(thing), is_crime, get(self.model, 0x558))
    }
}
