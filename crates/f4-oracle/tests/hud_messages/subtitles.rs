//! `SubtitleManager`, with made-up people who stand anywhere and say something.

use std::{
    collections::HashMap,
    ffi::{CString, c_char, c_void},
    sync::{Arc, Mutex},
};

use f4_forms::FormId;
use f4_oracle::game::game;
use f4_ui::hud::subtitles::{Dialogue, Importance, Line, People, Presence, Reading, Subtitles};
use f4_world::ReferenceKey;
use proptest::{prelude::*, test_runner::TestRunner};
use slotmap::SlotMap;

use super::{
    cases,
    player::Replaced,
    world::{self, Address, Given, World, call, exact_name, get, lock, memory, set, text},
};

/// How many people there are. The first one is the player.
const COUNT: usize = 6;
/// The form ID of somebody under whose name others speak.
const ANSWERER: FormId = FormId(0x1234);

/// Somebody who can speak.
#[derive(Clone, Debug, Default)]
struct Somebody {
    place: [f32; 3],
    is_disabled: bool,
    is_deleted: bool,
    /// Whether the game does not know them any more.
    is_gone: bool,
    is_person: bool,
    /// Whether their name was changed.
    is_renamed: bool,
    world: usize,
}

/// What the game needs to know: where each is in memory, and who belongs to the player's scene.
#[derive(Default)]
struct Cast {
    people: Vec<Somebody>,
    /// The address of each, by its number.
    addresses: Vec<usize>,
    scene: Option<Vec<usize>>,
}

static CAST: Mutex<Cast> = Mutex::new(Cast { people: Vec::new(), addresses: Vec::new(), scene: None });

/// The handle of somebody: 0 is nobody.
fn handle(number: usize) -> u32 {
    number as u32 + 0x100
}

/// `BSPointerHandleManagerInterface::CreateHandle`
extern "win64" fn create_handle(result: *mut u32, somebody: usize) -> *mut u32 {
    let number = lock(&CAST).addresses.iter().position(|address| *address == somebody);
    // SAFETY: the game gives the place.
    unsafe { result.write(number.map_or(0, handle)) };
    result
}

/// `GetSmartPointer`, which counts one more user.
extern "win64" fn by_handle(wanted: *const u32, result: *mut Address) -> bool {
    /// Where things count who uses them.
    const USERS: usize = 0x28;
    // SAFETY: the game gives both.
    let wanted = unsafe { *wanted };
    let cast = lock(&CAST);
    let found = (0..cast.people.len()).find(|number| handle(*number) == wanted && !cast.people[*number].is_gone);
    let found = found.map_or(std::ptr::null_mut(), |number| cast.addresses[number] as Address);
    if !found.is_null() {
        set(found, USERS, get::<u32>(found, USERS) + 1);
    }
    // SAFETY: as above.
    unsafe { result.write(found) };
    !found.is_null()
}

/// `TESObjectREFR::GetWorldLocation`
extern "win64" fn world_location(somebody: usize, result: Address) -> Address {
    let cast = lock(&CAST);
    let number = cast.addresses.iter().position(|address| *address == somebody).unwrap();
    set(result, 0, cast.people[number].place);
    set(result, 0x10, cast.people[number].world);
    result
}

/// The number of somebody. Each name here says where it comes from, with this number.
fn number_of(somebody: usize) -> Option<usize> {
    lock(&CAST).addresses.iter().position(|address| *address == somebody)
}

fn kept_text(text: &str) -> *const c_char {
    CString::new(text).unwrap().into_raw()
}

/// `GetTextDisplayDataExtraData`, by the list that somebody has.
extern "win64" fn changed_name(list: usize) -> usize {
    lock(&CAST).people[list - 1].is_renamed.into()
}

/// `Actor::GetActorBase`, which is the same address here
extern "win64" fn base(somebody: usize) -> usize {
    somebody
}

/// `TESNPC::GetShortName`
extern "win64" fn short_name(somebody: usize) -> *const c_char {
    kept_text(&format!("short {}", number_of(somebody).unwrap()))
}

/// `TESObjectREFR::GetDisplayFullName`
extern "win64" fn shown_name(somebody: usize) -> *const c_char {
    kept_text(&format!("shown {}", number_of(somebody).unwrap()))
}

/// `TESFullName::GetFullName` of the answerer
extern "win64" fn answerer_name(_: Address) -> *const c_char {
    kept_text("answerer")
}

/// `TESTopicInfo::GetSpeaker`, which is part of the made-up record
extern "win64" fn answerer(topic: Address) -> Address {
    get(topic, 0)
}

/// `PlayerCharacter::GetCurrentScene`
extern "win64" fn current_scene(_: Address) -> usize {
    static SCENE: [u64; 64] = [0; 64];
    if lock(&CAST).scene.is_some() { SCENE.as_ptr() as usize } else { 0 }
}

/// `BGSScene::GetActors`
extern "win64" fn scene_actors(_: usize) -> Address {
    let actors: Vec<u32> = lock(&CAST).scene.iter().flatten().map(|number| *number as u32).collect();
    let list = memory(0x20);
    set(list, 0, memory(0x40));
    set(list, 0x8, actors.len() as u32);
    set(list, 0x10, actors.len() as u32);
    for (index, actor) in actors.iter().enumerate() {
        set(get(list, 0), index * 4, *actor);
    }
    list
}

/// `TESQuest::GetAliasedRef`, where each has an alias with its number
extern "win64" fn aliased(_: usize, result: *mut u32, alias: u32) -> *mut u32 {
    // SAFETY: the game gives the place.
    unsafe { result.write(handle(alias as usize)) };
    result
}

/// Something that happens.
#[derive(Clone, Debug)]
enum Step {
    /// Somebody says one of a few texts, with the number that the record of the answer has, if there is one. Then it can
    /// name somebody, too.
    Say {
        who: usize,
        text: &'static str,
        answer: Option<(u8, bool)>,
        is_for_player: bool,
    },
    Stop(usize),
    Clear,
    Change(usize, Somebody),
    /// Whether the player is in a dialogue, with whom, and who is in the player's scene.
    Talk {
        is_talking: bool,
        with: usize,
        scene: Option<Vec<usize>>,
    },
    Read(Reading),
}

fn any_step() -> impl Strategy<Value = Step> {
    let who = || 0..COUNT;
    let place = prop_oneof![
        3 => prop::array::uniform3(-1300.0..1300.0_f32),
        // As far away as others.
        1 => prop::sample::select(vec![[100.0, 0.0, 0.0], [0.0, 100.0, 0.0], [1500.0, 0.0, 0.0], [0.0; 3]]),
    ];
    let rare = || prop::bool::weighted(0.1);
    let somebody = (place, rare(), rare(), rare(), any::<bool>(), rare(), prop::sample::select(vec![0, 0, 0, 0, 8]));
    let somebody = somebody.prop_map(|(place, is_disabled, is_deleted, is_gone, is_person, is_renamed, world)| {
        Somebody { place, is_disabled, is_deleted, is_gone, is_person, is_renamed, world }
    });
    let text = prop::sample::select(vec!["Hello.", "Goodbye.", "War never changes.", " \t\r\n", ""]);
    let answer = prop::option::of((0..5_u8, any::<bool>()));
    let scene = prop::option::of(prop::collection::vec(who(), 0..4));
    let reading = (prop::bool::weighted(0.8), prop::bool::weighted(0.8), prop::sample::select(vec![1500.0, 400.0]));
    prop_oneof![
        8 => (who(), text, answer, any::<bool>())
            .prop_map(|(who, text, answer, is_for_player)| Step::Say { who, text, answer, is_for_player }),
        3 => who().prop_map(Step::Stop),
        1 => Just(Step::Clear),
        6 => (who(), somebody).prop_map(|(who, somebody)| Step::Change(who, somebody)),
        2 => (any::<bool>(), who(), scene)
            .prop_map(|(is_talking, with, scene)| Step::Talk { is_talking, with, scene }),
        1 => reading.prop_map(|(general, dialogue, farthest)| Step::Read(Reading { general, dialogue, farthest })),
    ]
}

/// The same people for ours.
struct Ours<'a> {
    people: &'a [Somebody],
    numbers: HashMap<ReferenceKey, usize>,
}

impl Ours<'_> {
    fn of(&self, speaker: ReferenceKey) -> (usize, &Somebody) {
        let number = self.numbers[&speaker];
        (number, &self.people[number])
    }
}

impl People for Ours<'_> {
    fn presence(&self, speaker: ReferenceKey) -> Presence {
        let (_, somebody) = self.of(speaker);
        if somebody.is_gone {
            return Presence::Unknown;
        }
        if somebody.is_disabled || somebody.is_deleted {
            return Presence::Absent;
        }
        let player = &self.people[0];
        if somebody.world != player.world {
            return Presence::At(f32::MAX);
        }
        let [x, y, z] = [0, 1, 2].map(|axis| (somebody.place[axis] - player.place[axis]).powi(2));
        Presence::At(y + x + z)
    }

    fn name_of_record(&self, person: FormId) -> Option<Arc<str>> {
        assert_eq!(person, ANSWERER);
        Some("answerer".into())
    }

    fn short_name(&self, speaker: ReferenceKey) -> Option<Arc<str>> {
        let (number, somebody) = self.of(speaker);
        (somebody.is_person && !somebody.is_renamed).then(|| format!("short {number}").into())
    }

    fn shown_name(&self, speaker: ReferenceKey) -> Arc<str> {
        format!("shown {}", self.of(speaker).0).into()
    }
}

/// Gives the game these settings, which it also finds by name.
fn set_reading(reading: &Reading) {
    // SAFETY: the values of the three settings.
    unsafe {
        *(0x1_4380_9e28 as *mut bool) = reading.general;
        *(0x1_4380_9e40 as *mut bool) = reading.dialogue;
        *(0x1_4380_9e58 as *mut f32) = reading.farthest;
    }
}

fn compare(steps: &[Step]) -> Result<(), TestCaseError> {
    /// Where the game has its `MenuTopicManager`, and the handle of the player.
    const TOPICS: usize = 0x1_458c_eb30;
    const PLAYER: usize = 0x1_45aa_4390;
    let mut world = World::new(Given::default());
    let table: Address = get(world.player, 0);
    set(table, 0x2e0, current_scene as *const c_void);
    let topics = memory(0x80);
    world.set_global(TOPICS, topics as u64);
    world.set_global(PLAYER, u64::from(handle(0)));

    let mut people = vec![Somebody::default(); COUNT];
    let addresses: Vec<Address> =
        (0..COUNT).map(|number| if number == 0 { world.player } else { memory(0x1000) }).collect();
    for (number, address) in addresses.iter().enumerate() {
        // The list with what is special about somebody only has a number here. Somebody uses each.
        set(*address, 0x100, number + 1);
        set(*address, 0x28, 1_u32);
    }
    *lock(&CAST) =
        Cast { people: people.clone(), addresses: addresses.iter().map(|it| *it as usize).collect(), scene: None };
    let (answerer, names) = (memory(0x200), memory(0x80));
    set(names, 0x40, answerer_name as *const c_void);
    set(answerer, 0x120, names);

    let manager = memory(0x80);
    call!(0x1_40d4_5dc0, (Address) -> Address, manager);
    let mut ours = Subtitles::default();
    let mut keys = SlotMap::<ReferenceKey, ()>::with_key();
    let keys: Vec<_> = (0..COUNT).map(|_| keys.insert(())).collect();
    let numbers: HashMap<_, _> = keys.iter().copied().enumerate().map(|(number, key)| (key, number)).collect();
    let mut reading = Reading { general: true, dialogue: true, ..Reading::default() };
    set_reading(&reading);
    let (mut is_talking, mut with, mut scene) = (false, 0, None::<Vec<usize>>);

    for step in steps {
        match step {
            Step::Say { who, text, answer, is_for_player } => {
                let topic = memory(0x80);
                if let Some((priority, has_name)) = answer {
                    set(topic, 0x42, *priority);
                    set(topic, 0, if *has_name { answerer } else { std::ptr::null_mut() });
                }
                let topic = if answer.is_some() { topic } else { std::ptr::null_mut() };
                let words = exact_name(text);
                call!(
                    0x1_412b_2f70,
                    (Address, Address, *const usize, Address, bool),
                    manager,
                    addresses[*who],
                    &words,
                    topic,
                    *is_for_player
                );
                let belongs = *who == 0 || scene.as_ref().map_or(*who == with, |scene| scene.contains(who));
                let dialogue = match (is_talking, belongs) {
                    (false, _) => Dialogue::None,
                    (true, true) => Dialogue::WithSpeaker,
                    (true, false) => Dialogue::WithOthers,
                };
                let line = Line {
                    speaker: keys[*who],
                    text: (*text).into(),
                    importance: Importance::of(answer.map(|(priority, _)| priority), *is_for_player),
                    named_after: answer.and_then(|(_, has_name)| has_name.then_some(ANSWERER)),
                };
                ours.add(line, dialogue, &reading);
            }
            Step::Stop(who) => {
                let was_shown = get::<u32>(manager, 0x20) == handle(*who);
                call!(0x1_412b_3220, (Address, Address), manager, addresses[*who]);
                let people = Ours { people: &people, numbers: numbers.clone() };
                prop_assert_eq!(ours.remove(keys[*who], &people), was_shown);
            }
            Step::Clear => {
                call!(0x1_412b_3310, (Address), manager);
                ours.clear();
            }
            Step::Change(who, somebody) => {
                let flags = u32::from(somebody.is_disabled) << 11 | u32::from(somebody.is_deleted) << 5;
                set(addresses[*who], 0x10, flags);
                set(addresses[*who], 0x1a, if somebody.is_person { 0x41_u8 } else { 0x40 });
                people[*who] = somebody.clone();
                lock(&CAST).people[*who] = somebody.clone();
            }
            Step::Talk { is_talking: talks, with: other, scene: actors } => {
                (is_talking, with) = (*talks, *other);
                scene.clone_from(actors);
                set(topics, 0x4c, is_talking);
                set(topics, 0x14, handle(with));
                lock(&CAST).scene.clone_from(actors);
            }
            Step::Read(other) => {
                reading = *other;
                set_reading(&reading);
            }
        }
        call!(0x1_412b_33e0, (Address), manager);
        ours.update(is_talking, &reading, &Ours { people: &people, numbers: numbers.clone() });
        let theirs = get::<bool>(manager, 0x40).then(|| [0x30, 0x38].map(|offset| text(get(manager, offset))));
        let shown = ours.shown().get().map(|shown| [shown.speaker.to_string(), shown.text.to_string()]);
        prop_assert_eq!(shown, theirs, "after {:?}", step);
    }
    Ok(())
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_subtitles_are_shown() {
    let mut game = game();
    let usual: Reading = game.settings(0);
    let _stand_ins = world::stand_ins(&mut game);
    // SAFETY: the signatures of the functions.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_4000_a8a0, create_handle as *const c_void),
                (0x1_4000_ab60, by_handle as *const _),
                (0x1_4000_ac90, by_handle as *const _),
                (0x1_4040_bcb0, world_location as *const _),
                (0x1_4008_92e0, changed_name as *const _),
                (0x1_40d7_02a0, base as *const _),
                (0x1_405b_40b0, short_name as *const _),
                (0x1_4040_b760, shown_name as *const _),
                (0x1_4062_21e0, answerer as *const _),
                (0x1_4058_cb40, scene_actors as *const _),
                (0x1_405d_cf60, aliased as *const _),
            ],
        )
    };
    let mut runner = TestRunner::new(cases(3000));
    let result = runner.run(&prop::collection::vec(any_step(), 1..40), |steps| compare(&steps));
    set_reading(&usual);
    result.unwrap_or_else(|failure| panic!("{failure}"));
}
