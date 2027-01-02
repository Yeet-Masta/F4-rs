//! Whose health is shown: `HUDTargetHealthModel`.

use std::{
    ffi::{c_char, c_void},
    ptr,
    sync::{LazyLock, Mutex},
};

use f4_oracle::game::game;
use f4_ui::hud::{
    meters::{
        EnemyHealth,
        target::{AimTarget, Chooser, Choosing, LookTarget, People, Person, PlannedHealth, Situation, VatsTarget},
    },
    values::{Fact, Knows},
};
use f4_world::ReferenceKey;
use glam::Vec3;
use proptest::prelude::*;
use slotmap::SlotMap;

use super::{
    player::Replaced,
    run,
    world::{Address, Given, World, call, get, lock, memory, name, set, stand_ins, text},
};

/// Somebody, or something if they are not `is_person`.
#[derive(Clone, Debug)]
struct Somebody {
    is_person: bool,
    person: Person,
}

/// How many there are. One more number stands for somebody who is gone.
const PEOPLE: usize = 4;

#[derive(Clone, Debug)]
enum Step {
    Vats(Option<usize>),
    Aim(Option<usize>),
    Look(Option<usize>),
    Planned(Option<f32>),
    Change(usize, Somebody),
    Turn(f32),
    /// So many milliseconds pass.
    Wait(u64),
}

fn any_somebody() -> impl Strategy<Value = Somebody> {
    let often = || prop::bool::weighted(0.8);
    let rarely = || prop::bool::weighted(0.25);
    let offset = prop_oneof![
        8 => (-500.0..500.0_f32, -500.0..500.0_f32, -50.0..50.0_f32).prop_map(|(x, y, z)| Vec3::new(x, y, z)),
        1 => prop::sample::select(vec![Vec3::ZERO, Vec3::Z * 30.0, Vec3::X * 9.0, Vec3::Y * -9.0]),
    ];
    let health = prop_oneof![0.0..=1.2_f32, prop::sample::select(vec![0.0, 0.001, 1.0, -0.1])];
    let numbers = (health, prop::sample::select(vec![1_u16, 9, 14, 15, 16, 40]), offset);
    let fight = (rarely(), any::<bool>(), often(), rarely());
    let roles = (rarely(), often(), any::<bool>(), rarely(), rarely(), rarely());
    let person = (prop::sample::select(vec!["Raider 1", "Dog 3", "Ghoul 2"]), numbers, fight, roles).prop_map(
        |(name, (health, level, offset), (is_dead, is_hostile, fights_player, is_legendary), roles)| {
            let (is_speaker, scene_has_player, is_down, is_teammate, is_commanded, does_favors) = roles;
            Person {
                name: name.into(),
                health,
                level,
                offset,
                is_dead,
                is_hostile,
                fights_player,
                is_speaker,
                scene_has_player,
                is_legendary,
                is_down,
                is_teammate,
                is_commanded,
                does_favors,
            }
        },
    );
    (often(), person).prop_map(|(is_person, person)| Somebody { is_person, person })
}

fn any_step() -> impl Strategy<Value = Step> {
    let who = || prop::option::weighted(0.7, 0..=PEOPLE);
    prop_oneof![
        1 => who().prop_map(Step::Vats),
        3 => who().prop_map(Step::Aim),
        2 => who().prop_map(Step::Look),
        1 => prop::option::weighted(0.7, 0.0..100.0_f32).prop_map(Step::Planned),
        3 => (0..PEOPLE, any_somebody()).prop_map(|(number, somebody)| Step::Change(number, somebody)),
        1 => (-7.0..7.0_f32).prop_map(Step::Turn),
        4 => prop::sample::select(vec![0_u64, 33, 400, 1999, 2000]).prop_map(Step::Wait),
    ]
}

/// What the game asks. Each has the address of their object, in the order of their numbers.
struct Crowd {
    objects: Vec<Address>,
    people: Vec<Somebody>,
}

// SAFETY: only the test that has the game uses it.
unsafe impl Send for Crowd {}

static CROWD: LazyLock<Mutex<Crowd>> = LazyLock::new(|| {
    let (table, counted) = (memory(0x800), memory(0x20));
    set(table, 0x600, is_dead as *const c_void);
    set(table, 0x2e0, scene_of as *const c_void);
    let objects = (0..PEOPLE).map(|_| {
        let object = memory(0x500);
        set(object, 0, table);
        // Who counts the users. One is left, so that nobody is ever destroyed.
        set(object, 0x20, counted);
        set(object, 0x28, 1_u32);
        object
    });
    Mutex::new(Crowd { objects: objects.collect(), people: Vec::new() })
});

fn about<T>(object: Address, answer: impl FnOnce(&Somebody) -> T) -> T {
    let crowd = lock(&CROWD);
    let number = crowd.objects.iter().position(|other| *other == object).expect("somebody that we made");
    answer(&crowd.people[number])
}

/// `BSPointerHandleManagerInterface<TESObjectREFR>::GetSmartPointer`. Our handles are the numbers, from 1.
///
/// # Safety
///
/// Only for the game.
unsafe extern "win64" fn resolve(handle: *const u32, found: *mut Address) -> bool {
    // SAFETY: the game gives a handle.
    let number = (unsafe { *handle } as usize).wrapping_sub(1);
    let object = lock(&CROWD).objects.get(number).copied().unwrap_or(ptr::null_mut());
    if !object.is_null() {
        set(object, 0x28, get::<u32>(object, 0x28) + 1);
    }
    // SAFETY: and a place for the object.
    unsafe { *found = object };
    !object.is_null()
}

/// `Actor::IsDead`, where essential people count as dead as well.
extern "win64" fn is_dead(actor: Address, _: bool) -> bool {
    about(actor, |somebody| somebody.person.is_dead)
}

/// `Actor::GetCurrentScene`
extern "win64" fn scene_of(actor: Address) -> Address {
    /// `kPlayerDialogue`
    const HAS_PLAYER: u32 = 1 << 5;
    let scene = memory(0xc0);
    set(scene, 0xb8, if about(actor, |somebody| somebody.person.scene_has_player) { HAS_PLAYER } else { !HAS_PLAYER });
    scene
}

extern "win64" fn does_favors(actor: Address, _: bool) -> bool {
    about(actor, |somebody| somebody.person.does_favors)
}

extern "win64" fn is_hostile(actor: Address, _: Address) -> bool {
    about(actor, |somebody| somebody.person.is_hostile)
}

extern "win64" fn fights(actor: Address, _: Address) -> bool {
    about(actor, |somebody| somebody.person.fights_player)
}

extern "win64" fn is_legendary(actor: Address) -> bool {
    about(actor, |somebody| somebody.person.is_legendary)
}

extern "win64" fn health(actor: Address, _: Address) -> f32 {
    about(actor, |somebody| somebody.person.health)
}

const PLAYER_LEVEL: u16 = 5;

extern "win64" fn level(actor: Address) -> u16 {
    if lock(&CROWD).objects.contains(&actor) { about(actor, |somebody| somebody.person.level) } else { PLAYER_LEVEL }
}

extern "win64" fn title(actor: Address) -> *const c_char {
    about(actor, |somebody| match &*somebody.person.name {
        "Raider 1" => c"Raider 1",
        "Dog 3" => c"Dog 3",
        "Ghoul 2" => c"Ghoul 2",
        other => panic!("{other} has no name here"),
    })
    .as_ptr()
}

/// `PlayerCharacter::GetActorDoingPlayerCommand`
extern "win64" fn told_what_to_do() -> Address {
    let crowd = lock(&CROWD);
    let number = crowd.people.iter().position(|somebody| somebody.person.is_commanded);
    number.map_or(ptr::null_mut(), |number| crowd.objects[number])
}

/// Our side.
#[derive(Default)]
struct Ours {
    keys: Vec<ReferenceKey>,
    people: Vec<Somebody>,
    vats: Fact<VatsTarget>,
    aim: Fact<AimTarget>,
    look: Fact<LookTarget>,
    planned: Fact<PlannedHealth>,
}

impl Ours {
    fn somebody(&self, key: ReferenceKey) -> Option<&Somebody> {
        self.people.get(self.keys.iter().position(|other| *other == key)?)
    }
}

macro_rules! knows {
    ($($type:ty: $field:ident),*) => {$(
        impl Knows<$type> for Ours {
            fn fact(&self) -> &Fact<$type> {
                &self.$field
            }
        }
    )*};
}
knows!(VatsTarget: vats, AimTarget: aim, LookTarget: look, PlannedHealth: planned);

impl People for Ours {
    fn exists(&self, key: ReferenceKey) -> bool {
        self.somebody(key).is_some()
    }

    fn person(&self, key: ReferenceKey) -> Option<Person> {
        self.somebody(key).filter(|somebody| somebody.is_person).map(|somebody| somebody.person.clone())
    }
}

/// Tells or clears a fact, and gives the event of the game for it.
fn tell<T>(fact: &mut Fact<T>, value: Option<T>, bits: Option<u32>) -> Address {
    match value {
        Some(value) => fact.tell(value),
        None => fact.clear(),
    }
    let event = memory(0x10);
    set(event, 0, bits.unwrap_or_default());
    set(event, 4, bits.is_some());
    event
}

/// What the model shows, which is in its `BSTValueEventSource`.
fn shown(model: Address) -> Option<EnemyHealth> {
    get::<bool>(model, 0xc8).then(|| {
        let [warns, is_legendary, is_strong] = get(model, 0xc0);
        let [percent, percent_behind] = get(model, 0xb8);
        EnemyHealth { name: text(get(model, 0xb0)).into(), percent, percent_behind, warns, is_legendary, is_strong }
    })
}

/// Puts somebody where the game looks.
fn place(object: Address, somebody: &Somebody) {
    const TEAMMATE: u32 = 1 << 26;
    /// The part of the flags for how somebody lives, and its number for those who lie on the ground and cannot die.
    const LIFE: u32 = 0x1e_0000;
    const DOWN: u32 = 0xe_0000;
    // `kACHR` and `kREFR`
    set(object, 0x1a, if somebody.is_person { 0x41_u8 } else { 0x40 });
    set(object, 0x2d0, if somebody.person.is_teammate { TEAMMATE } else { !TEAMMATE });
    set(object, 0x130, if somebody.person.is_down { DOWN | !LIFE } else { LIFE });
    set(object, 0xd0, somebody.person.offset.extend(0.0).to_array());
}

/// Somebody who fights against the player.
fn fighter() -> Somebody {
    let person = Person {
        name: "Raider 1".into(),
        health: 0.5,
        level: 1,
        offset: Vec3::Y,
        is_dead: false,
        is_hostile: true,
        fights_player: true,
        is_speaker: false,
        scene_has_player: false,
        is_legendary: false,
        is_down: false,
        is_teammate: false,
        is_commanded: false,
        does_favors: false,
    };
    Somebody { is_person: true, person }
}

/// Series for what is rare by chance.
fn chosen_steps() -> [Vec<Step>; 2] {
    [
        // The player aims at somebody before V.A.T.S. ends, and then at somebody who is gone.
        vec![Step::Vats(Some(0)), Step::Aim(Some(3)), Step::Vats(None), Step::Aim(Some(PEOPLE)), Step::Wait(2000)],
        // Somebody stays for just their time after the player stops aiming.
        vec![Step::Aim(Some(1)), Step::Wait(5000), Step::Aim(None), Step::Wait(1999), Step::Wait(1)],
    ]
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_enemy_is_shown() {
    const CAMERA: usize = 0x1_458c_eb28;
    const SPEECH: usize = 0x1_458c_eb30;

    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    // SAFETY: the signatures of the functions.
    let _replaced = unsafe {
        Replaced::new(
            &mut game,
            [
                (0x1_4000_ab60, resolve as *const c_void),
                (0x1_4000_ac90, resolve as *const _),
                (0x1_40da_74b0, does_favors as *const _),
                (0x1_40d9_1080, is_hostile as *const _),
                (0x1_40df_f960, fights as *const _),
                (0x1_40ca_5380, is_legendary as *const _),
                (0x1_40d7_a100, health as *const _),
                (0x1_40d7_9e90, level as *const _),
                (0x1_4040_b760, title as *const _),
                (0x1_40eb_5ce0, told_what_to_do as *const _),
            ],
        )
    };
    for text in ["Raider 1", "Dog 3", "Ghoul 2"] {
        name(text);
    }
    let people = prop::collection::vec(any_somebody(), PEOPLE);
    let values = (people, prop::collection::vec(any_step(), 1..60), prop_oneof![2 => Just(0), 1 => any::<u32>()]);
    let compare = |(people, steps, seed): (Vec<Somebody>, Vec<Step>, u32)| {
        let choosing: Choosing = game.settings(seed);
        let mut world = World::new(Given::default());
        let (camera, speech) = (memory(0x1a0), memory(0x20));
        world.set_global(CAMERA, camera as u64);
        world.set_global(SPEECH, speech as u64);
        let mut keys = SlotMap::<ReferenceKey, ()>::with_key();
        // The last one is for somebody who is gone.
        let keys: Vec<_> = (0..=PEOPLE).map(|_| keys.insert(())).collect();
        let mut ours = Ours { keys: keys.clone(), people, ..Ours::default() };
        let model = memory(0xd8);
        call!(0x1_40a5_7bd0, (Address) -> Address, model);
        let (mut chooser, mut situation) =
            (Chooser::default(), Situation { player_level: PLAYER_LEVEL, ..Situation::default() });
        for step in [Step::Vats(None), Step::Aim(None), Step::Look(None), Step::Planned(None)].into_iter().chain(steps)
        {
            let receive = |offset: usize, function: usize, event: Address| {
                call!(function, (Address, Address), model.wrapping_byte_add(offset), event);
            };
            let handle = |who: Option<usize>| who.map(|number| number as u32 + 1);
            let key = |who: Option<usize>| who.map(|number| keys[number]);
            match &step {
                Step::Vats(who) => {
                    receive(0, 0x1_40a5_f530, tell(&mut ours.vats, key(*who).map(VatsTarget), handle(*who)));
                }
                Step::Aim(who) => {
                    receive(0x20, 0x1_40a5_f490, tell(&mut ours.aim, key(*who).map(AimTarget), handle(*who)));
                }
                Step::Look(who) => {
                    receive(0x40, 0x1_40a5_f3f0, tell(&mut ours.look, key(*who).map(LookTarget), handle(*who)));
                }
                Step::Planned(health) => {
                    let event = tell(&mut ours.planned, health.map(PlannedHealth), health.map(f32::to_bits));
                    receive(0x60, 0x1_40a5_f5d0, event);
                }
                Step::Change(number, somebody) => ours.people[*number] = somebody.clone(),
                Step::Turn(heading) => situation.camera = *heading,
                Step::Wait(milliseconds) => situation.now += milliseconds,
            }
            // Only one can speak, and only one can be told what to do: the first.
            let speaker = ours.people.iter().position(|somebody| somebody.person.is_speaker);
            let told = ours.people.iter().position(|somebody| somebody.person.is_commanded);
            for (number, Somebody { person, .. }) in ours.people.iter_mut().enumerate() {
                (person.is_speaker, person.is_commanded) = (speaker == Some(number), told == Some(number));
            }
            {
                let mut crowd = lock(&CROWD);
                crowd.people.clone_from(&ours.people);
                for (object, somebody) in crowd.objects.iter().zip(&ours.people) {
                    place(*object, somebody);
                }
            }
            set(camera, 0x194, situation.camera);
            set(speech, 0x14, handle(speaker).unwrap_or(u32::MAX));
            world.set_time(situation.now, 0.0);

            chooser.update(&ours, &situation, &choosing);
            call!(0x1_40ad_9b30, (Address), model);
            prop_assert_eq!(chooser.shown.get().cloned(), shown(model), "after {:?}", step);
        }
        call!(0x1_40a5_9c40, (Address), model);
        Ok(())
    };
    for steps in chosen_steps() {
        let people = vec![fighter(); PEOPLE];
        compare((people, steps, 0)).unwrap_or_else(|failure| panic!("{failure}"));
    }
    run(3000, &values, compare);
    let _: Choosing = game.settings(0);
}
