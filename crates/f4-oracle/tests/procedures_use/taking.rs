//! To get an object.

use std::{collections::BTreeMap, ffi::c_void};

use f4_ai::packages::{
    inputs::Value,
    places::{Area, Around, Kind, Surroundings},
    rules::flags::Flags,
    targets::found::Access,
    tree::{
        Outcome,
        use_object::taking::{Order, Taker, Taking},
    },
};
use f4_core::random::Random;
use f4_forms::{Any, Link, faction::Faction};
use f4_world::ReferenceKey;

use super::{
    activation::{self, Both, OBJECTS, forget_all, habits, make_up, next_frame, nothing, save_ways_as_numbers},
    stage::{
        Choose, Did, LAST, ME, Ours, TestTarget, Theirs, class, form, game_with_stage, given, inputs, key, link,
        number, number_of, object, part, process, read, room, same_bytes, take_theirs, theirs, write,
    },
};

const INIT: usize = 0x1_406c_1b60;
const PROCESS: usize = 0x1_406c_1d80;
const STOP: usize = 0x1_406c_25a0;
const NEW: usize = 0x1_406c_24f0;
const SAVE: usize = 0x1_406c_2a60;
const LOAD: usize = 0x1_406c_2b90;

/// The factions here, and how many there are.
const FACTIONS: u32 = 0x700;
const COUNT: u32 = 6;

/// Who something belongs to.
#[derive(Clone, Debug)]
enum Owner {
    Person(Vec<u32>),
    Faction(u32),
    /// Somebody who is neither.
    Other,
}

/// The facts of this test.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// The factions of the person, with the rank. Those who have left one have a rank below zero.
    own: Vec<(u32, i8)>,
    owners: BTreeMap<u32, Owner>,
    /// What one faction is to another one, as the records have it.
    relations: BTreeMap<(u32, u32), u32>,
    /// Whether they always sneak, as both sides say.
    pub sneaks: bool,
    pub stance: u32,
    pub swims: bool,
    pub rides: bool,
    /// How far they are with getting in or out of something.
    pub step: u32,
}

pub const SNEAKS: u32 = 1;
const ALWAYS_SNEAKS: u32 = 1 << 30;
const SWIMS: u32 = 0x400;

impl Taker for Ours {
    fn area_at(&self, reference: ReferenceKey) -> Option<Area> {
        let nearness = &self.stage.activation.nearness;
        let presence = self.presence(reference)?;
        let size = if presence.kind == Kind::Actor { presence.radius } else { 0.0 };
        Some(Area::Around(Around::new(reference, presence.kind, nearness.least + size, nearness)))
    }
    fn factions(&self) -> Vec<Link<Faction>> {
        self.stage.taking.own.iter().filter(|&&(_, rank)| rank >= 0).filter_map(|&(faction, _)| link(faction)).collect()
    }
    fn factions_of_owner(&self, thing: ReferenceKey) -> Option<Vec<Link<Faction>>> {
        Some(match self.stage.taking.owners.get(&number(thing))? {
            Owner::Person(factions) => factions.iter().filter_map(|&faction| link(faction)).collect(),
            Owner::Faction(faction) => link(*faction).into_iter().collect(),
            Owner::Other => Vec::new(),
        })
    }
    fn are_friends(&self, faction: Link<Faction>, other: Link<Faction>) -> bool {
        matches!(self.stage.taking.relations.get(&(faction.id.0, other.id.0)), Some(2 | 3))
    }
    fn attack(&mut self, who: ReferenceKey) {
        self.did(Did::Attack(number(who)));
    }
}

fn owner<R>(thing: usize, action: impl FnOnce(Option<&Owner>) -> R) -> R {
    theirs(|stage| action(stage.taking.owners.get(&number_of(thing))))
}

unsafe extern "win64" fn has_owner(thing: usize) -> bool {
    owner(thing, |owner| owner.is_some())
}

/// Puts factions where a person's record has them.
///
/// # Safety
///
/// The record must have room for them.
unsafe fn write_factions(record: usize, factions: impl IntoIterator<Item = (u32, i8)>) {
    let items = room(0x10 * COUNT as usize);
    let mut count = 0_u32;
    for (faction, rank) in factions {
        // SAFETY: there is so much room, as nobody is in more factions than there are.
        unsafe {
            write(items, 0x10 * count as usize, form(faction));
            write(items, 0x10 * count as usize + 8, rank);
        }
        count += 1;
    }
    // SAFETY: the caller vouches for it.
    unsafe {
        write(record, 0xb8, items);
        write(record, 0xc8, count);
    }
}

unsafe extern "win64" fn owning_person(thing: usize) -> usize {
    const RECORD: u32 = 0x7f0;
    owner(thing, |owner| match owner {
        Some(Owner::Person(factions)) => {
            // SAFETY: a form has so much room.
            unsafe { write_factions(form(RECORD), factions.iter().map(|&faction| (faction, 0))) };
            form(RECORD)
        }
        _ => 0,
    })
}

unsafe extern "win64" fn owning_faction(thing: usize) -> usize {
    let owner = owner(thing, |owner| owner.cloned());
    match owner {
        Some(Owner::Faction(faction)) => form(faction),
        Some(Owner::Person(_) | Owner::Other) => 0,
        // SAFETY: the signature is the same. Only searches ask for this without an owner here.
        None => unsafe { super::search::faction(thing) },
    }
}

/// The reactions are a part of the faction that has them.
unsafe extern "win64" fn relation(reactions: usize, other: usize) -> u32 {
    let pair = (number_of(reactions - 0x30), number_of(other));
    theirs(|stage| stage.taking.relations.get(&pair).copied()).unwrap_or(0)
}

const OWN_RECORD: u32 = 0x7f1;

unsafe extern "win64" fn own_record(who: usize) -> usize {
    assert_eq!(number_of(who), ME);
    form(OWN_RECORD)
}

unsafe extern "win64" fn rides(_: usize) -> bool {
    theirs(|stage| stage.taking.rides)
}

unsafe extern "win64" fn attack(_: usize, who: usize, target: usize, _: usize) -> bool {
    assert_eq!(number_of(who), ME);
    theirs(|stage| stage.did.push(Did::Attack(number_of(target))));
    true
}

pub fn replaced() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_4047_f0b0, has_owner as _),
        (0x1_4047_ed60, owning_person as _),
        (0x1_4047_ed80, owning_faction as _),
        (0x1_4016_5ba0, relation as _),
        (0x1_40d7_02a0, own_record as _),
        (0x1_4009_6db0, nothing as _),
        (0x1_4009_3a10, nothing as _),
        (0x1_4002_4370, rides as _),
        (0x1_40e3_b430, attack as _),
    ]
}

/// Puts the facts into the objects of the game, for what it reads without asking anybody.
pub fn show(facts: &Facts) {
    // SAFETY: the person has their state at these places, and a form has room for its factions.
    unsafe {
        let state: u32 = read(object(ME), part::STATE);
        let sneaks = if facts.sneaks { ALWAYS_SNEAKS } else { 0 };
        write(object(ME), part::STATE, state | sneaks | if facts.swims { SWIMS } else { 0 });
        write(object(ME), part::WEAPON, facts.stance << 11 | facts.step << 18);
        write_factions(form(OWN_RECORD), facts.own.iter().copied());
    }
}

fn make_up_factions(random: &mut Random) -> Vec<u32> {
    (FACTIONS..FACTIONS + COUNT).filter(|_| random.one_in(3)).collect()
}

fn make_up_owners(random: &mut Random, facts: &mut Facts) {
    facts.own =
        make_up_factions(random).into_iter().map(|faction| (faction, if random.one_in(4) { -1 } else { 1 })).collect();
    facts.owners.clear();
    for number in 1..=LAST {
        if random.one_in(3) {
            continue;
        }
        let owner = match random.below(5) {
            0 | 1 => Owner::Person(make_up_factions(random)),
            2 | 3 => Owner::Faction(FACTIONS + random.below(COUNT)),
            _ => Owner::Other,
        };
        facts.owners.insert(number, owner);
    }
    facts.relations.clear();
    for pair in 0..COUNT * COUNT {
        if random.one_in(3) {
            facts.relations.insert((FACTIONS + pair / COUNT, FACTIONS + pair % COUNT), random.below(4));
        }
    }
}

fn next_state(random: &mut Random, facts: &mut Facts) {
    facts.stance = if random.one_in(5) { random.below(8) } else { SNEAKS };
    facts.swims = random.one_in(6);
    facts.rides = random.one_in(6);
    facts.step = if random.one_in(2) { random.below(4) } else { 0 };
}

/// Compares what both remember.
fn compare(ours: &Taking<u32>, state: usize, about: &str) {
    // SAFETY: the state has its parts at these places.
    unsafe {
        let remaining: u32 = read(state, 8);
        assert_eq!(ours.remaining, (remaining != 0x7fff_ffff).then_some(remaining), "{about}");
        assert_eq!(ours.reference.map_or(0, number), read::<u32>(state, 0xc), "{about}");
        assert_eq!(ours.access as u32, read::<u32>(state, 0x10), "{about}");
        assert_eq!(ours.object.map_or(0, |object| object.id.0), number_of(read(state, 0x18)), "{about}");
        let activation: usize = read(state, 0x20);
        assert_eq!(ours.activation.is_some(), activation != 0, "{about}");
        if let Some(ours) = &ours.activation {
            Both { state: activation }.compare(ours, about);
        }
    }
}

#[test]
#[ignore = "needs private/kit"]
fn objects_are_taken_alike() {
    let seeds: u32 = if std::env::var_os("F4_ALL_USES").is_some() { 400_000 } else { 12_000 };
    let game = game_with_stage();
    let [mut finished, mut failed, mut attacks, mut uses, mut sneaks, mut second] = [0; 6];
    for seed in 1..seeds {
        forget_all();
        let habits = habits(&game, seed % 500 + 1);
        let random = &mut Random::new(seed);
        let mut ours = Ours::new(game.random(seed));
        let (wanted, _) = random.one_of(&OBJECTS);
        let kind = random.one_of(&[Kind::Object, Kind::Object, Kind::Object, Kind::Actor, Kind::Furniture]);
        make_up(random, &mut ours.stage, wanted, kind);
        make_up_owners(random, &mut ours.stage.taking);
        ours.stage.activation.nearness = habits.nearness;
        ours.stage.is_list = !random.one_in(4);
        let count = if ours.stage.is_list { random.below(6) } else { 1 };
        ours.stage.targets = (0..count)
            .map(|_| TestTarget {
                number: random.index_between(1, LAST + 1),
                object: if random.one_in(20) { 0 } else { wanted },
                count: random.integer_between(1, 4),
                access: random.one_of(&[
                    Access::Own,
                    Access::Free,
                    Access::Free,
                    Access::FreeInside,
                    Access::Theft,
                    Access::Theft,
                    Access::TheftInside,
                    Access::TheftWorn,
                    Access::Unknown,
                ]),
            })
            .collect();

        let state = room(0x80);
        // SAFETY: the signature is that of the original, and there is so much room.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(NEW)(state) };
        let mut taking = Taking::default();
        compare(&taking, state, "new");
        let their_side = Theirs::new(state, &[0]);
        // SAFETY: the procedure begins with its table of functions.
        unsafe { write(their_side.procedure, 0, class(&[(0x48, INIT as *const c_void)])) };
        let mut switch = || random.maybe(|random| Value::Bool(!random.one_in(3)));
        let switches = [(2, switch()), (3, switch()), (4, switch())];
        let wanted_count = random.maybe(|random| Value::Int(random.integer_between(-1, 7)));
        let values = inputs(switches.into_iter().chain([(1, wanted_count)]));
        their_side.set_inputs(&values);
        let order = Order::from(given(&values));
        for frame in 0..20 {
            if random.one_in(8) {
                make_up(random, &mut ours.stage, wanted, kind);
            }
            let own_way = taking.activation.as_ref().and_then(|activation| activation.way);
            next_frame(random, &mut ours.stage, own_way);
            next_state(random, &mut ours.stage.taking);
            ours.manner.flags.set(Flags::HAS_SPEED, ours.stage.activation.has_speed);
            let seconds = random.between(0.0, 0.6);
            let about = format!("seed {seed}, frame {frame}, {order:?}, {taking:?} {:?}", ours.stage);
            let before = taking.remaining;
            let their_outcome = their_side.go_on(&game, PROCESS, &ours.stage, seconds);
            let outcome = taking.go_on(&order, &habits, seconds, &mut ours);
            let did = std::mem::take(&mut ours.stage.did);
            assert_eq!(did, take_theirs(), "{about}");
            assert_eq!(outcome, their_outcome, "{about}");
            compare(&taking, state, &about);
            // SAFETY: the person has their state there.
            let their_state: u32 = unsafe { read(object(ME), part::STATE) };
            assert_eq!(ours.stage.taking.sneaks, their_state & ALWAYS_SNEAKS != 0, "{about}");

            finished += u32::from(outcome == Outcome::Succeeded);
            failed += u32::from(outcome == Outcome::Failed);
            for did in did {
                attacks += u32::from(matches!(did, Did::Attack(_)));
                uses += u32::from(matches!(did, Did::Activate { .. }));
            }
            sneaks += u32::from(ours.stage.taking.sneaks);
            second += u32::from(before.is_some() && before != taking.remaining);
            if outcome != Outcome::Continues {
                break;
            }
        }
        // SAFETY: the signature is that of the original, which takes what packages share, and the switch is there.
        let their_state: u32 = unsafe {
            game.function::<unsafe extern "win64" fn(usize, usize)>(STOP)(state, their_side.shared);
            read(object(ME), part::STATE)
        };
        taking.stop(&mut ours);
        assert_eq!(ours.stage.taking.sneaks, their_state & ALWAYS_SNEAKS != 0, "seed {seed}");
    }
    let seen = format!("{finished} {failed} {attacks} {uses} {sneaks} {second}");
    assert!(finished > seeds / 10 && failed > seeds / 10 && attacks > 100 && uses > 1000, "{seen}");
    assert!(sneaks > seeds / 10 && second > seeds / 50, "{seen}");
}

#[test]
#[ignore = "needs private/kit"]
fn saves_have_the_same_taking() {
    let mut game = game_with_stage();
    save_ways_as_numbers(&mut game);
    let _ = process();
    let random = &mut Random::new(4);
    for _ in 0..200 {
        let reference = random.maybe(|random| key(random.index_between(2, LAST + 1)));
        let taking = Taking {
            remaining: random.maybe(|random| random.below(9)),
            reference,
            access: random.one_of(&[Access::Own, Access::Free, Access::Theft, Access::TheftWorn]),
            object: random.maybe(|_| link::<Any>(OBJECTS[1].0)).flatten(),
            activation: random.maybe(|random| {
                let mut activation = activation::remembered(random);
                activation.goal = f4_ai::packages::tree::use_object::activation::Goal::Only(reference);
                activation
            }),
        };
        same_bytes(
            &mut game,
            0.0,
            (LOAD, SAVE),
            |writer, world| taking.save(world, writer),
            |reader, world| Taking::load(world, reader),
            |loaded| assert_eq!(*loaded, taking),
        );
    }
}
