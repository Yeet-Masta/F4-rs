//! All groups together: who joins whom, what is asked of all, their saves, and the music.

use std::{
    collections::HashMap,
    ffi::c_void,
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_ai::combat::{
    board::keys,
    controller::{
        Battle, Duel, Fights, Group, GroupId, Joining, Loaded, Music, MusicSettings, Saved, Search, SearchSettings,
        TrackChange,
    },
};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{
    ActorKey,
    time::{TimeStamp, Timer},
};
use proptest::prelude::*;
use slotmap::{Key, KeyData};

use super::{
    saves::{Loading, NEWEST, Names, Saving, cases, prepare},
    stage::{Actor, Object, replaced, set_player, set_time},
};

const PEOPLE: usize = 6;
/// Who the player is.
const PLAYER: usize = 0;

fn actor(who: usize) -> ActorKey {
    KeyData::from_ffi((1 << 32) | (who as u64 + 1)).into()
}

fn who(actor: ActorKey) -> usize {
    (actor.data().as_ffi() as u32 - 1) as usize
}

/// The simplest group: nobody is in it twice, and nobody fights those of their own.
#[derive(Clone, Debug, Default, PartialEq)]
struct Gang {
    members: Vec<ActorKey>,
    targets: Vec<ActorKey>,
}

impl Group for Gang {
    fn new(_: GroupId) -> Self {
        Self::default()
    }
    fn members(&self) -> impl Iterator<Item = ActorKey> {
        self.members.iter().copied()
    }
    fn targets(&self) -> impl Iterator<Item = ActorKey> {
        self.targets.iter().copied()
    }
    fn add_member(&mut self, actor: ActorKey) -> bool {
        let is_new = !self.members.contains(&actor) && !self.targets.contains(&actor);
        if is_new {
            self.members.push(actor);
        }
        is_new
    }
    fn remove_member(&mut self, actor: ActorKey) {
        self.members.retain(|&member| member != actor);
    }
    fn add_target(&mut self, actor: ActorKey) -> bool {
        let is_new = !self.members.contains(&actor) && !self.targets.contains(&actor);
        if is_new {
            self.targets.push(actor);
        }
        is_new
    }
    fn remove_target(&mut self, actor: ActorKey) {
        self.targets.retain(|&target| target != actor);
    }
}

/// The same as the game has it: a group has lists of entries that begin with a handle.
mod their_group {
    pub const ID: usize = 0;
    pub const TARGETS: (usize, usize, usize) = (0x8, 0x18, 0xd0);
    pub const MEMBERS: (usize, usize, usize) = (0x20, 0x30, 0x18);
    pub const SEARCHING: usize = 0x98;
    pub const MUSIC: usize = 0x11c;
}

unsafe fn at<T>(address: usize) -> *mut T {
    ptr::with_exposed_provenance_mut(address)
}

/// Handles in one list of a group.
unsafe fn listed(group: usize, (list, count, size): (usize, usize, usize)) -> Vec<u32> {
    // SAFETY: a group that `make_group` made.
    unsafe {
        let (list, count) = (*at::<usize>(group + list), *at::<u32>(group + count));
        (0..count as usize).map(|index| *at::<u32>(list + index * size)).collect()
    }
}

unsafe fn relist(group: usize, (list, count, size): (usize, usize, usize), handles: &[u32]) {
    // SAFETY: as above. There is room for everybody.
    unsafe {
        *at::<u32>(group + count) = handles.len() as u32;
        let list = *at::<usize>(group + list);
        handles.iter().enumerate().for_each(|(index, &handle)| *at::<u32>(list + index * size) = handle);
    }
}

unsafe extern "win64" fn make_group(group: usize, id: u32) -> usize {
    // SAFETY: the game gives memory for a group.
    unsafe {
        at::<u8>(group).write_bytes(0, 0x128);
        *at::<u32>(group + their_group::ID) = id;
        for (list, _, size) in [their_group::TARGETS, their_group::MEMBERS] {
            let room: &'static mut [u64] = vec![0; (PEOPLE + 1) * size / 8].leak();
            *at::<usize>(group + list) = room.as_ptr().expose_provenance();
        }
    }
    group
}

/// The handle of somebody.
unsafe fn handle(actor: usize) -> u32 {
    // SAFETY: an actor of the test, which has its handle in there.
    unsafe { *at::<u32>(actor + 0x28) >> 11 }
}

unsafe extern "win64" fn add_member(group: usize, actor: usize) -> bool {
    // SAFETY: a group and an actor of the test, as in all of these.
    unsafe {
        let mut members = listed(group, their_group::MEMBERS);
        let is_new = !members.contains(&handle(actor)) && !is_target(group, actor);
        if is_new {
            members.push(handle(actor));
            relist(group, their_group::MEMBERS, &members);
        }
        is_new
    }
}
unsafe extern "win64" fn is_member(group: usize, actor: usize) -> bool {
    // SAFETY: as above.
    unsafe { listed(group, their_group::MEMBERS).contains(&handle(actor)) }
}
unsafe extern "win64" fn remove_member(group: usize, actor: usize) {
    // SAFETY: as above.
    unsafe {
        let mut members = listed(group, their_group::MEMBERS);
        members.retain(|&member| member != handle(actor));
        relist(group, their_group::MEMBERS, &members);
    }
}
unsafe extern "win64" fn remove_all(group: usize) {
    // SAFETY: as above.
    unsafe { relist(group, their_group::MEMBERS, &[]) };
}
unsafe extern "win64" fn add_target(group: usize, actor: usize) -> bool {
    // SAFETY: as above.
    unsafe {
        let mut targets = listed(group, their_group::TARGETS);
        let is_new = !targets.contains(&handle(actor)) && !is_member(group, actor);
        if is_new {
            targets.push(handle(actor));
            relist(group, their_group::TARGETS, &targets);
        }
        is_new
    }
}
unsafe extern "win64" fn remove_target(group: usize, actor: usize) {
    // SAFETY: as above.
    unsafe {
        let mut targets = listed(group, their_group::TARGETS);
        targets.retain(|&target| target != handle(actor));
        relist(group, their_group::TARGETS, &targets);
    }
}
unsafe extern "win64" fn copy_targets(group: usize, from: usize) {
    // SAFETY: as above.
    unsafe { relist(group, their_group::TARGETS, &listed(from, their_group::TARGETS)) };
}
unsafe extern "win64" fn is_target(group: usize, actor: usize) -> bool {
    // SAFETY: as above.
    unsafe { listed(group, their_group::TARGETS).contains(&handle(actor)) }
}
extern "win64" fn yes() -> bool {
    true
}
extern "win64" fn nothing() {}

/// The group of each person, and what is asked about pairs of people.
#[derive(Default)]
struct Script {
    people: Vec<usize>,
    groups: HashMap<usize, usize>,
    seed: u32,
    music: Option<Scene>,
    changes: Vec<u32>,
}

static SCRIPT: Mutex<Option<Script>> = Mutex::new(None);

fn script<R>(action: impl FnOnce(&mut Script) -> R) -> R {
    action(SCRIPT.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

/// Some answer that only depends on who is meant and what is asked.
fn is_so(seed: u32, one: usize, other: usize, question: u32) -> bool {
    Random::new(seed ^ (one * 64 + other * 8) as u32 ^ question << 16).below(3) == 0
}

fn asked(one: usize, other: usize, question: u32) -> bool {
    script(|script| {
        let place = |address: usize| script.people.iter().position(|&person| person == address).unwrap();
        is_so(script.seed, place(one), place(other), question)
    })
}

extern "win64" fn can_attack(one: usize, other: usize) -> bool {
    !asked(one, other, 1)
}
extern "win64" fn should_help(one: usize, other: usize) -> bool {
    asked(one, other, 2)
}
extern "win64" fn should_attack(one: usize, other: usize) -> bool {
    asked(one, other, 3)
}
extern "win64" fn group_of(actor: usize) -> usize {
    script(|script| script.groups.get(&actor).copied().unwrap_or(0))
}
/// Where somebody has their controller, and where that has the group.
const CONTROLLER: usize = 0x328;
const CONTROLLER_GROUP: usize = 0x40;

unsafe extern "win64" fn set_group(actor: usize, group: usize) {
    script(|script| script.groups.insert(actor, group));
    // SAFETY: an actor of the test, and the controller that the game made for them.
    unsafe {
        let controller = *at::<usize>(actor + CONTROLLER);
        if controller != 0 {
            *at::<usize>(controller + CONTROLLER_GROUP) = group;
        }
    }
}
/// Only the group is in it.
unsafe extern "win64" fn make_fighter(fighter: usize, actor: usize, group: usize) -> usize {
    // SAFETY: the game gives memory for a controller.
    unsafe {
        *at::<usize>(fighter + CONTROLLER_GROUP) = group;
        set_group(actor, group);
    }
    fighter
}

const MANAGER: usize = 0x1_459d_9dc8;

fn stand_ins() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_4102_5660, make_group as *const c_void),
        (0x1_4102_5910, nothing as _),
        (0x1_4102_6550, add_member as _),
        (0x1_4102_67e0, is_member as _),
        (0x1_4102_6770, remove_member as _),
        (0x1_4102_6bf0, remove_all as _),
        (0x1_4102_5d50, add_target as _),
        (0x1_4102_5f10, remove_target as _),
        (0x1_4102_64d0, copy_targets as _),
        (0x1_4102_5f90, is_target as _),
        (0x1_4102_6dc0, yes as _),
        (0x1_4102_6d20, nothing as _),
        (0x1_40d9_0600, can_attack as _),
        (0x1_40d9_0cc0, should_help as _),
        (0x1_40d9_06e0, should_attack as _),
        (0x1_4089_c630, make_fighter as _),
        (0x1_4108_56b0, nothing as _),
    ]
}

/// The manager of the game, with nobody in it.
struct Manager {
    it: Object,
    _near: Object,
    _board: Object,
}

impl Manager {
    fn new(game: &Game) -> Self {
        /// Where the end of each list in a hash table points to.
        const END: usize = 0x1_4378_9d2c;
        let (mut it, mut near, board) = (Object::new(0x60), Object::new(0x40), Object::new(0x50));
        near.set(0x8 + 0x10, END);
        it.set(0x1e, 1_u16);
        it.set(0x20, near.address());
        it.set(0x28, board.address());
        it.set(0x40, f32::MIN);
        it.set(0x44, [f32::MIN; 4]);
        it.set(0x58, 1_u32);
        // SAFETY: the constructor of a board, and a pointer of the game.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize)>(0x1_4100_1430)(board.address());
            *game.global::<usize>(MANAGER) = it.address();
        }
        Self { it, _near: near, _board: board }
    }

    /// The addresses of its groups in their order.
    fn groups(&self) -> Vec<usize> {
        let (list, count) = (self.it.get::<usize>(0x10), self.it.get::<u16>(0x1a));
        // SAFETY: the list of the game.
        (0..count as usize).map(|index| unsafe { *at::<usize>(list + index * 8) }).filter(|&group| group != 0).collect()
    }
}

/// Numbers, members and targets of all groups.
type Seen = Vec<(u32, Vec<usize>, Vec<usize>)>;

fn seen(fights: &Fights<Gang>) -> Seen {
    let people = |actors: &[ActorKey]| actors.iter().map(|&actor| who(actor)).collect();
    fights.groups().map(|(id, gang)| (id.0, people(&gang.members), people(&gang.targets))).collect()
}

fn seen_by_game(manager: &Manager) -> Seen {
    let people = |handles: Vec<u32>| handles.into_iter().map(|handle| handle as usize - 1).collect();
    let see = |group: usize| {
        // SAFETY: a group of the game.
        unsafe {
            let id = *at::<u32>(group + their_group::ID);
            (id, people(listed(group, their_group::MEMBERS)), people(listed(group, their_group::TARGETS)))
        }
    };
    manager.groups().into_iter().map(see).collect()
}

proptest! {
    #![proptest_config(cases(1_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn people_join_the_same_groups(seed: u32, steps in 1_usize..25) {
        type Two = unsafe extern "win64" fn(usize, usize) -> usize;
        type Attack = unsafe extern "win64" fn(usize, usize, usize) -> bool;

        let mut game = game();
        let mut random = Random::new(seed);
        let mut people: [Actor; PEOPLE] = std::array::from_fn(|index| Actor::new(&game, index as u32 + 1));
        for (index, person) in people.iter_mut().enumerate() {
            person.functions[0x790 / 8] = group_of as *const c_void;
            person.functions[0x798 / 8] = set_group as *const c_void;
            person.actor.set(0x2d0, u32::from(is_so(seed, index, index, 4)) << 26);
        }
        let addresses: Vec<_> = people.iter().map(Actor::address).collect();
        set_player(&game, addresses[PLAYER]);
        script(|script| *script = Script { people: addresses.clone(), seed, ..Script::default() });
        let manager = Manager::new(&game);
        let it = manager.it.address();
        let mut fights = Fights::<Gang>::default();
        let mut groups: [Option<GroupId>; PEOPLE] = [None; PEOPLE];
        let pointer = ptr::from_ref(&*game);

        for step in 0..steps {
            let one = random.below(PEOPLE as u32) as usize;
            let other = (one + 1 + random.below(PEOPLE as u32 - 1) as usize) % PEOPLE;
            let pick = random.below(9);
            // SAFETY: the methods of `CombatManager` that the steps are named after, and stand-ins for groups.
            unsafe {
                replaced(&mut game, &stand_ins(), || {
                    let game = &*pointer;
                    match pick {
                        0..4 => {
                            // AddCombatant.
                            let did = game.function::<Attack>(0x1_4108_4ba0)(it, addresses[one], addresses[other]);
                            let joining = fights.attack(actor(one), groups[one], actor(other), !is_so(seed, one, other, 1));
                            if let Joining::Begins(id) = joining {
                                groups[one] = Some(id);
                            }
                            prop_assert_eq!(joining != Joining::Refused, did);
                        }
                        4 | 5 => if let Some(id) = groups[other] {
                            // AddGroupMember.
                            let did = game.function::<Attack>(0x1_4108_4ca0)(it, addresses[one], group_of(addresses[other]));
                            let joining = fights.join(actor(one), groups[one], id);
                            if let Joining::Begins(id) = joining {
                                groups[one] = Some(id);
                            }
                            prop_assert_eq!(joining != Joining::Refused, did);
                        },
                        6 => if one != PLAYER && groups[one].is_some() && groups[one] == groups[PLAYER] {
                            // SplitPlayerCombatGroup. Its caller gives the fighter their new group.
                            let group = game.function::<Two>(0x1_4108_6ff0)(it, addresses[one]);
                            set_group(addresses[one], group);
                            let is_companion = |actor| is_so(seed, who(actor), who(actor), 4);
                            let old = groups[PLAYER].unwrap();
                            let [own, players] = fights.split(old, actor(one), actor(PLAYER), is_companion);
                            for (person, group) in groups.iter_mut().enumerate() {
                                let is_in = |id| fights.group(id).is_some_and(|gang| gang.is_member(actor(person)));
                                if *group == Some(old) {
                                    *group = [own, players, old].into_iter().find(|&id| is_in(id));
                                }
                            }
                        },
                        7 => {
                            // StopCombatWithActor.
                            game.function::<Two>(0x1_4108_4dc0)(it, addresses[one]);
                            fights.make_peace_with(actor(one));
                        }
                        _ => {
                            // Somebody goes away, and UpdateMainThread takes empty groups away.
                            if let Some(id) = groups[one].take() {
                                remove_member(group_of(addresses[one]), addresses[one]);
                                fights.group_mut(id).unwrap().remove_member(actor(one));
                                set_group(addresses[one], 0);
                            }
                            // Nobody has a fighter any more then, so that they can begin again.
                            *at::<usize>(addresses[one] + CONTROLLER) = 0;
                            game.function::<unsafe extern "win64" fn(usize, bool)>(0x1_4108_4740)(it, true);
                            fights.clean_up(|gang| gang.members.is_empty());
                        }
                    }
                    Ok(())
                })?;
            }
            prop_assert_eq!(seen(&fights), seen_by_game(&manager), "{}: {}", step, pick);
            for (person, id) in groups.iter().enumerate() {
                let group = group_of(addresses[person]);
                // SAFETY: a group of the game.
                let theirs = (group != 0).then(|| unsafe { *at::<u32>(group) });
                prop_assert_eq!(id.map(|id| id.0), theirs, "{}: {}", step, pick);
            }

            // SAFETY: CountCombatants and GetWanttoHelpGroup.
            let (count, helps) = unsafe {
                replaced(&mut game, &stand_ins(), || {
                    let game = &*pointer;
                    (
                        game.function::<unsafe extern "win64" fn(usize, usize) -> u32>(0x1_4108_4ef0)(it, addresses[one]),
                        game.function::<Attack>(0x1_4108_5150)(it, addresses[one], addresses[other]),
                    )
                })
            };
            prop_assert_eq!(fights.count_against(actor(one)), count as usize);
            let would = |question| move |actor| is_so(seed, one, who(actor), question);
            prop_assert_eq!(fights.wants_to_help(actor(other), groups[other], would(2), would(3)), helps);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn hiding_from_everybody(seed: u32, count in 0_usize..5) {
        type Ask = unsafe extern "win64" fn(usize, usize) -> f32;
        unsafe extern "win64" fn is_lost(group: usize, _actor: usize) -> bool {
            // SAFETY: a group that was made below.
            unsafe { *at::<bool>(group + 8) }
        }
        unsafe extern "win64" fn known_since(group: usize, _actor: usize) -> f32 {
            // SAFETY: as above.
            unsafe { *at::<f32>(group + 0xc) }
        }
        let mut game = game();
        let settings: SearchSettings = game.settings(0);
        let clock = set_time(&game, 30.0);
        let mut random = Random::new(seed);
        let searches: Vec<_> = (0..count).map(|_| (random.below(3) == 0, random.between(0.0, 20.0))).collect();
        let groups: Vec<_> = searches
            .iter()
            .map(|&(is_lost, seconds)| {
                let mut group = Object::new(0x20);
                group.set(8, is_lost);
                group.set(0xc, seconds);
                group
            })
            .collect();
        let list: Vec<_> = groups.iter().map(Object::address).collect();
        let mut manager = Object::new(0x60);
        manager.set(0x10, list.as_ptr());
        manager.set(0x1a, count as u16);
        let pointer = ptr::from_ref(&*game);
        let stand_ins = [(0x1_4102_83a0, is_lost as *const c_void), (0x1_4102_8510, known_since as _), (0x1_4102_86a0, known_since as _)];
        // SAFETY: GetTargetLostPercentage and GetStealthPoints.
        let expected = unsafe {
            replaced(&mut game, &stand_ins, || {
                [0x1_4108_4f90, 0x1_4108_5040].map(|address| (*pointer).function::<Ask>(address)(manager.address(), 0))
            })
        };
        let all = searches.iter().map(|&(is_lost, seconds)| Search { is_lost, known_at: TimeStamp::from_now(-seconds, clock) });
        let part = settings.lost_part(all, clock);
        prop_assert!((part - expected[0]).abs() < 1e-6, "{} {}", part, expected[0]);
        prop_assert_eq!(settings.points(searches.iter().map(|&(_, points)| points)), expected[1]);
    }

    /// Everything that belongs to all fights, with groups of which only a number is saved.
    #[test]
    #[ignore = "needs the game's executable"]
    fn fights_in_saves(seed: u32, count in 0_usize..5, version in prop_oneof![Just(23_u8), Just(NEWEST)]) {
        type Two = unsafe extern "win64" fn(usize, usize);
        unsafe extern "win64" fn save_group(group: usize, buffer: *mut Saving) {
            // SAFETY: what the game gives.
            unsafe { (*buffer).push(&(*at::<u32>(group) ^ 0xffff).to_le_bytes()) };
        }
        unsafe extern "win64" fn load_group(group: usize, buffer: *mut Loading<'_>) {
            // SAFETY: as above.
            unsafe { assert_eq!(u32::from_le_bytes((*buffer).take()), *at::<u32>(group) ^ 0xffff) };
        }
        let mut game = game();
        prepare(&mut game);
        let clock = set_time(&game, 30.0);
        let mut random = Random::new(seed);
        let mut fights = Fights::<Gang>::default();
        let ids: Vec<_> = (0..count).map(|_| fights.create()).collect();
        // Some are gone, so that not all places are taken.
        let gone: Vec<_> = ids.into_iter().filter(|_| random.below(3) == 0).collect();
        for (id, gang) in fights.groups_mut() {
            if !gone.contains(&id) {
                gang.members.push(actor(0));
            }
        }
        fights.clean_up(|gang| gang.members.is_empty());
        fights.board.set(keys::SAY_SEARCHING, Timer::start(random.unit(), clock));
        let is_playing = random.below(2) == 0;
        fights.music.update(|_| is_playing, &MusicSettings::default(), clock);

        let mut forms = FormNumbers::default();
        let mut writer = Writer::new(&mut forms);
        let saved = &mut Saved::default();
        // The simplest way to have an older version: without what it does not have.
        if version < NEWEST {
            fights.board = f4_ai::combat::board::Board::default();
        }
        let ids: HashMap<_, _> = fights.groups().map(|(id, gang)| (ptr::from_ref(gang), id)).collect();
        fights.save(&Names, saved, clock, &mut writer, |gang, _, writer| {
            writer.bytes((ids[&ptr::from_ref(gang)].0 ^ 0xffff).to_le_bytes());
        }, |_| {});
        let mut ours = writer.finish();
        if version < NEWEST {
            // A board without values: no count, no flags. Three times follow it: the start, and two timers.
            const MUSIC: usize = 20;
            let end = ours.len() - MUSIC;
            ours.drain(end - 5..end);
        }

        let manager = Manager::new(&game);
        let mut buffer = Loading::new(&ours, version);
        let mut theirs = Saving::new();
        let pointer = ptr::from_ref(&*game);
        let stand_ins = [
            (0x1_4102_5660, make_group as *const c_void), (0x1_4102_ef20, save_group as _), (0x1_4102_f4a0, load_group as _),
            (0x1_410a_93f0, nothing as _), (0x1_410a_9450, nothing as _), (0x1_408c_1650, nothing as _),
            (0x1_408c_1790, nothing as _), (0x1_4082_fd60, nothing as _), (0x1_4248_6d40, nothing as _),
        ];
        // SAFETY: `LoadGame` and `SaveGame` of `CombatManager`.
        unsafe {
            replaced(&mut game, &stand_ins, || {
                let game = &*pointer;
                game.function::<Two>(0x1_4108_66a0)(manager.it.address(), ptr::from_mut(&mut buffer) as usize);
                game.function::<Two>(0x1_4108_6350)(manager.it.address(), ptr::from_mut(&mut theirs) as usize);
            });
        }
        prop_assert_eq!(buffer.position as usize, ours.len());
        if version == NEWEST {
            prop_assert_eq!(theirs.written(), &ours[..]);
        }

        let read = |data: &[u8], version| {
            let mut reader = Reader::new(data, &forms, version);
            let fights = Fights::<Gang>::load(&mut Names, &mut Loaded::default(), clock, &mut reader, |_, _, _, reader| {
                reader.read::<u32>().map(|_| ())
            }, |_| Ok(())).unwrap();
            reader.finish().unwrap();
            fights
        };
        for again in [read(theirs.written(), NEWEST), read(&ours, version)] {
            let ids = |fights: &Fights<Gang>| fights.groups().map(|(id, _)| id).collect::<Vec<_>>();
            prop_assert_eq!(ids(&again), ids(&fights));
            prop_assert_eq!(&again.board, &fights.board);
            prop_assert_eq!(again.music, fights.music);
        }
    }
}

/// A group as far as the music is concerned.
#[derive(Clone, Copy, Debug)]
struct Band {
    is_searching: bool,
    has_targets: bool,
    flees: bool,
    hunts_player: bool,
    has_lost_player: bool,
    is_worth_music: bool,
    distance: f32,
    is_noticed: bool,
    /// Health, strength, and what the player does, with everybody and with those who are noticed.
    duels: [[f32; 3]; 2],
}

/// The groups that the game finds, by address.
#[derive(Default)]
struct Scene(HashMap<usize, Band>);

impl Battle for &Band {
    fn is_open(&self) -> bool {
        !self.is_searching && self.has_targets && !self.flees
    }
    fn hunts_player(&self) -> bool {
        self.hunts_player
    }
    fn has_lost_player(&self) -> bool {
        self.has_lost_player
    }
    fn is_worth_music(&self) -> bool {
        self.is_worth_music
    }
    fn is_near_player(&self, radius: f32) -> bool {
        self.distance < radius
    }
    fn is_noticed_by_player(&self) -> bool {
        self.is_noticed
    }
    fn duel(&self, only_noticed: bool) -> Duel {
        let [health, strength, player] = self.duels[usize::from(only_noticed)];
        let mut duel = Duel::default();
        duel.add(health, strength, player);
        duel
    }
}

fn band(group: usize) -> Band {
    script(|script| script.music.as_ref().unwrap().0[&group])
}

mod music {
    use super::{at, band, script};

    pub extern "win64" fn flees(group: usize) -> bool {
        band(group).flees
    }
    pub extern "win64" fn hunts(group: usize) -> bool {
        band(group).hunts_player
    }
    pub extern "win64" fn has_lost(group: usize) -> bool {
        band(group).has_lost_player
    }
    pub extern "win64" fn is_near(group: usize, _player: usize, radius: f32) -> usize {
        usize::from(band(group).distance < radius)
    }
    /// Goes through all members as long as the player has not noticed one. Says whether that is so to the end.
    pub extern "win64" fn is_unnoticed(group: usize) -> u32 {
        u32::from(!band(group).is_noticed)
    }
    /// Adds up members: whether only those count who are noticed, then health, strength, and the player's.
    pub unsafe extern "win64" fn add_up(group: usize, sums: *const [usize; 4]) -> u32 {
        // SAFETY: the game gives the places of the four.
        unsafe {
            let [only_noticed, health, strength, player] = *sums;
            let duel = band(group).duels[usize::from(*at::<bool>(only_noticed))];
            *at::<f32>(health) += duel[0];
            *at::<f32>(strength) += duel[1];
            *at::<f32>(player) += duel[2] * duel[0];
        }
        1
    }
    pub unsafe extern "win64" fn change(event: *const [u32; 4]) {
        // SAFETY: an event has the music, and then what to do with it.
        let message = unsafe { (*event)[2] };
        script(|script| script.changes.push(message));
    }
    pub extern "win64" fn should_play() -> bool {
        script(|script| script.seed != 0)
    }
}

proptest! {
    #![proptest_config(cases(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn which_fights_deserve_music(seed: u32, count in 0_usize..5, is_playing: bool) {
        let mut game = game();
        let settings: MusicSettings = game.settings(0);
        let mut random = Random::new(seed);
        let bands: Vec<_> = (0..count)
            .map(|_| {
                let mut coin = |one_in| random.below(one_in) == 0;
                let [is_searching, has_no_targets, flees] = [coin(6), coin(6), coin(6)];
                let [hunts_player, has_lost_player, no_music, is_noticed] = [coin(3), coin(3), coin(4), coin(2)];
                let distance = random.between(0.0, 4500.0);
                let mut duel = || {
 let player = if random.below(2) == 0 { random.below(5) as f32 * 20.0 } else { random.between(0.0, 90.0) };
 [random.below(3) as f32 * 50.0, random.below(3) as f32 * 20.0, player]
 };
                Band {
                    is_searching, has_targets: !has_no_targets, flees, hunts_player, has_lost_player,
                    is_worth_music: !no_music, distance, is_noticed, duels: [duel(), duel()],
                }
            })
            .collect();
        let groups: Vec<_> = bands
            .iter()
            .map(|band| {
                let mut group = Object::new(0x130);
                group.set(their_group::SEARCHING, u32::from(band.is_searching));
                group.set(their_group::TARGETS.1, u32::from(band.has_targets));
                group.set(their_group::MUSIC, u8::from(band.is_worth_music));
                group
            })
            .collect();
        let list: Vec<_> = groups.iter().map(Object::address).collect();
        script(|script| {
            *script = Script::default();
            script.music = Some(Scene(list.iter().copied().zip(bands.iter().copied()).collect()));
        });
        let player = Actor::new(&game, 1);
        set_player(&game, player.address());
        let mut manager = Object::new(0x60);
        manager.set(0x10, list.as_ptr());
        manager.set(0x1a, count as u16);
        manager.set(0x40, if is_playing { 1.0 } else { f32::MIN });
        let stand_ins = [
            (0x1_4102_b670, music::flees as *const c_void), (0x1_4102_5f90, music::hunts as _), (0x1_4102_83a0, music::has_lost as _),
            (0x1_4108_8010, music::add_up as _), (0x1_4102_9f20, music::is_near as _), (0x1_4108_7f40, music::is_unnoticed as _),
        ];
        let pointer = ptr::from_ref(&*game);
        // SAFETY: ShouldPlayCombatMusic.
        let expected = unsafe {
            replaced(&mut game, &stand_ins, || {
                (*pointer).function::<unsafe extern "win64" fn(usize) -> bool>(0x1_4108_5810)(manager.address())
            })
        };
        prop_assert_eq!(settings.should_play(&bands, is_playing), expected, "{:?}", bands);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn music_starts_and_stops(seed: u32, steps in 1_usize..40) {
        const START: u32 = 0;
        /// The game's loading and saving, whose flags say whether it is at work.
        const LOADING: usize = 0x1_45a7_3360;
        static NOTHING: [u64; 0x100] = [0; 0x100];

        let mut game = game();
        prepare(&mut game);
        let settings: MusicSettings = game.settings(0);
        let mut random = Random::new(seed);
        let manager = Manager::new(&game);
        let mut ours = Music::default();
        script(|script| *script = Script::default());
        let pointer = ptr::from_ref(&*game);
        let stand_ins = [
            (0x1_4108_5810, music::should_play as *const c_void), (0x1_4082_fd60, nothing as _), (0x1_4248_6d40, music::change as _),
        ];
        let mut now = 1.0;
        for step in 0..steps {
            now += random.between(0.0, 3.0);
            let clock = set_time(&game, now);
            let should_play = random.below(3) == 0;
            script(|script| script.seed = should_play.into());
            // SAFETY: UpdateCombatMusic. It asks whether a save is being loaded.
            unsafe {
                *game.global::<*const u64>(LOADING) = (&raw const NOTHING).cast();
                replaced(&mut game, &stand_ins, || {
                    (*pointer).function::<unsafe extern "win64" fn(usize)>(0x1_4108_56b0)(manager.it.address());
                });
            }
            let change = ours.update(|_| should_play, &settings, clock);
            let changes = script(|script| std::mem::take(&mut script.changes));
            let expected: Vec<_> = change.map(|change| if change == TrackChange::Start { START } else { 1 }).into_iter().collect();
            prop_assert_eq!(expected, changes, "{}", step);
            prop_assert_eq!(ours.is_playing(), manager.it.get::<f32>(0x40) != f32::MIN);
        }
    }

    /// One member of a group against the player.
    #[test]
    #[ignore = "needs the game's executable"]
    fn strength_against_the_player(seed: u32) {
        static NUMBERS: Mutex<[f32; 3]> = Mutex::new([0.0; 3]);
        extern "win64" fn health() -> f32 {
            NUMBERS.lock().unwrap_or_else(PoisonError::into_inner)[0]
        }
        extern "win64" fn strength(one: usize, _other: usize) -> f32 {
            NUMBERS.lock().unwrap_or_else(PoisonError::into_inner)[if one == 1 { 1 } else { 2 }]
        }
        extern "win64" fn no() -> bool {
            false
        }
        let mut game = game();
        set_player(&game, 2);
        let mut random = Random::new(seed);
        let (mut ours, mut sums) = (Duel::default(), [0.0_f32; 3]);
        let everybody = false;
        let pointer = ptr::from_ref(&*game);
        for _ in 0..3 {
            let numbers = [random.between(0.0, 500.0), random.between(0.0, 90.0), random.between(0.0, 90.0)];
            *NUMBERS.lock().unwrap_or_else(PoisonError::into_inner) = numbers;
            let places = [
                ptr::from_ref(&everybody) as usize, &raw mut sums[0] as usize, &raw mut sums[1] as usize, &raw mut sums[2] as usize,
            ];
            let stand_ins = [(0x1_40d9_7220, no as *const c_void), (0x1_4047_e560, health as _), (0x1_40df_ea20, strength as _)];
            // SAFETY: what CalculatePlayerCombatStrength does for each member.
            unsafe {
                replaced(&mut game, &stand_ins, || {
                    (*pointer).function::<unsafe extern "win64" fn(&[usize; 4], usize) -> u32>(0x1_4108_74c0)(&places, 1);
                });
            }
            ours.add(numbers[0], numbers[1], numbers[2]);
        }
        prop_assert_eq!(format!("{ours:?}"), format!("Duel {{ health: {:?}, group: {:?}, player: {:?} }}", sums[0], sums[1], sums[2]));
    }
}
