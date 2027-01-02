//! Dropping, losing and picking up things, and being disarmed.

use f4_core::random::Random;
use f4_forms::{
    FormId, FormType,
    equipment::{Ammo, Weapon},
};
use f4_gameplay::{
    equipment::{
        Deed, InUse, Place, Waiting,
        letting_go::{Giving, Leaving, can_pick_up},
    },
    inventory::{Marks, Particulars, moving::Dropped},
};
use f4_world::ownership::{Owner, Who};

use super::{
    Address, call,
    changes::{self, do_here, do_there, is_confusing, same_deeds, some_step, wears_two_of_a_kind},
    locked,
    person::{ByNumber, Person, items, some_things, with_game},
    read, rounds,
    stand_ins::{self, DROPPED, EATEN, LYING, comparable, id_of, take_deeds},
    write, zeros,
};

/// Somebody lets go of something, or gets something.
#[derive(Clone, Debug)]
enum Step {
    Drop { leaving: Leaving, parts: Particulars },
    Lose(Leaving),
    PickUp(FormId),
    BeDisarmed,
}

/// `TESObjectREFR::RemoveItemData`.
#[repr(C)]
struct Removal {
    stacks: Stacks,
    object: Address,
    count: u32,
    reason: u32,
    other: Address,
    place: Address,
    angle: Address,
}

/// A `BSTSmallArray` with four numbers in it.
#[repr(C)]
#[derive(Clone, Copy)]
struct Stacks {
    capacity: u32,
    unused: u32,
    places: [u32; 4],
    size: u32,
}

impl Stacks {
    fn of(stack: Option<usize>) -> Self {
        const IS_HERE: u32 = 1 << 31;
        let places = [stack.map_or(0, |stack| stack as u32), 0, 0, 0];
        Self { capacity: 4 | IS_HERE, unused: 0, places, size: stack.is_some().into() }
    }
}

/// The parts of something that is in use, or else of a stack of it.
fn parts_of(person: &Person<'_>, object: FormId, stack: usize) -> Particulars {
    let in_use = person.gear.in_use.iter().flatten().find(|item| item.object == object);
    let own = || person.inventory.get(object)?.stacks().get(stack)?.particulars.assembly.clone();
    Particulars { assembly: in_use.map_or_else(own, |item| item.assembly.clone()), ..Particulars::default() }
}

fn some_leaving(person: &Person<'_>, random: &mut Random) -> Option<Step> {
    let held = person.inventory.held();
    if held.is_empty() {
        return None;
    }
    let in_use: Vec<FormId> =
        person.gear.in_use.iter().flatten().flat_map(|item| [Some(item.object), item.ammo]).flatten().collect();
    let held = match in_use.get(random.below(5) as usize).and_then(|object| person.inventory.get(*object)) {
        Some(held) => held,
        None => &held[random.below(held.len() as u32) as usize],
    };
    let object = held.object();
    let most = if random.below(3) == 0 { 8 } else { 2 };
    let count = 1 + random.below(most);
    let stack = (random.below(2) == 0).then(|| random.below(held.stacks().len() as u32) as usize);
    let leaving = Leaving { object, count, stack };
    Some(match random.below(10) {
        // Only the player chooses a stack.
        0..4 if !person.is_player() => {
            Step::Drop { leaving: Leaving { stack: None, ..leaving }, parts: parts_of(person, object, 0) }
        }
        0..4 => Step::Drop { leaving, parts: Particulars::default() },
        4 | 5 => Step::Lose(leaving),
        6 => Step::PickUp(object),
        _ => Step::BeDisarmed,
    })
}

fn here(person: &mut Person<'_>, step: &Step, giving: &Giving) -> Vec<Dropped> {
    let (seed, is_player, is_on_property) = (person.truth.seed, person.is_player(), person.truth.is_on_property);
    let (judge, forms) = (ByNumber(seed), person.forms());
    let mut dropped = Vec::new();
    person.here(|dressing| match step.clone() {
        Step::Drop { leaving, .. } if is_player => dropped = dressing.player_drops(leaving, &judge),
        Step::Drop { leaving, parts } => dropped = dressing.drop(leaving, &parts, is_on_property, giving, &judge),
        Step::Lose(leaving) => dressing.lose(leaving, &judge, |inventory, holder, removal, exchange| {
            inventory.discard(holder, removal, exchange);
        }),
        Step::PickUp(object) if is_player && !can_pick_up(object, None, forms) => {}
        Step::PickUp(object) => dressing.use_picked_up(object, &judge),
        Step::BeDisarmed => {
            dressing.disarm(|dressing, item: &InUse| {
                let leaving = Leaving { object: item.object, count: 1, stack: None };
                let parts = Particulars { assembly: item.assembly.clone(), ..Particulars::default() };
                let now = if is_player {
                    dressing.player_drops(leaving, &judge)
                } else {
                    dressing.drop(leaving, &parts, is_on_property, giving, &judge)
                };
                let is_there = !now.is_empty();
                dropped.extend(now);
                is_there
            });
        }
    });
    dropped
}

/// What the game calls the thing that is meant: its form, and what its parts make of it.
fn meant(person: &Person<'_>, object: FormId, parts: &Particulars) -> [Address; 2] {
    let Some(item) = person.item(object).filter(|_| parts.assembly.is_some()) else {
        return [person.loaded.address(object), 0];
    };
    let held = person.inventory.get(object).unwrap();
    let stack = held.stacks().iter().position(|stack| stack.particulars.assembly == parts.assembly).unwrap_or(0);
    let mut place: Address = read(item, 8);
    for _ in 0..stack {
        place = read(place, 0x10);
    }
    // `ExtraDataList::GetInstanceData`.
    let made = call!(person.game, 0x1_4008_a430, fn(Address) -> Address, read(place, 0x18));
    [person.loaded.address(object), made]
}

fn there(person: &Person<'_>, step: &Step, meant: [Address; 2]) {
    let (game, actor) = (person.game, person.actor);
    let mut handle = 0_u32;
    match step {
        Step::Drop { leaving: Leaving { count, stack, .. }, .. } => {
            let stacks = Stacks::of(*stack);
            let stacks = if stack.is_some() { &raw const stacks } else { std::ptr::null() };
            let function = if person.is_player() { PLAYER_DROPS } else { DROP };
            type Drop = unsafe extern "win64" fn(
                Address,
                &mut u32,
                &[Address; 2],
                *const Stacks,
                u32,
                Address,
                Address,
            ) -> Address;
            // SAFETY: both have this signature.
            unsafe { game.function::<Drop>(function)(actor, &mut handle, &meant, stacks, *count, 0, 0) };
        }
        Step::Lose(Leaving { object, count, stack }) => {
            let form = person.loaded.address(*object);
            let mut removal = Removal {
                stacks: Stacks::of(*stack),
                object: form,
                count: *count,
                reason: 0,
                other: 0,
                place: 0,
                angle: 0,
            };
            call!(
                game,
                0x1_40da_dd90,
                fn(Address, &mut u32, &mut Removal) -> Address,
                actor,
                &mut handle,
                &mut removal
            );
        }
        Step::PickUp(object) => {
            let lying = zeros(0x200);
            write(lying, 0, read::<Address>(*locked(&LYING), 0));
            write(lying, 0x50, read::<Address>(*locked(&LYING), 0));
            write(lying, 0xe0, person.loaded.address(*object));
            write(lying, 0x100, call!(game, 0x1_4008_0750, fn(Address) -> Address, zeros(0x28)));
            if person.is_player() {
                call!(game, 0x1_40ea_6bb0, fn(Address, Address, u32, bool), actor, lying, 1, false);
            } else {
                call!(game, 0x1_40d8_f620, fn(Address, Address, u32, bool), actor, lying, 1, false);
            }
        }
        Step::BeDisarmed => {
            call!(game, 0x1_40d8_fd20, fn(Address, Address) -> bool, actor, zeros(0x1000));
        }
    }
}
/// `Actor::DropObject` and `PlayerCharacter::DropObject`.
const DROP: usize = 0x1_40d8_ee10;
const PLAYER_DROPS: usize = 0x1_40e9_eca0;

/// Where data of a weapon has its shots.
const ROUNDS: usize = 0x18;

/// Lets the weapons in the game have the shots that the port is told.
fn set_rounds(person: &Person<'_>) {
    for item in person.in_use_there().filter(|item| read::<Address>(*item, 0x20) != 0) {
        let place: u32 = read(item, 0x18);
        write(read::<Address>(item, 0x20), ROUNDS, stand_ins::rounds_at(place, person.truth.seed));
    }
}

/// The shots in the weapons, by their place and what they are.
fn rounds_there(person: &Person<'_>) -> Vec<(u32, FormId, u32)> {
    let weapons = person.in_use_there().filter(|item| read::<Address>(*item, 0x20) != 0);
    weapons.map(|item| (read(item, 0x18), id_of(read(item, 0)), read(read(item, 0x20), ROUNDS))).collect()
}

fn owners_here(person: &Person<'_>) -> Vec<Option<FormId>> {
    let stacks = person.inventory.held().iter().flat_map(|held| held.stacks());
    let base = |owner: Owner| match owner.who {
        Who::Base(base) => base.id,
        Who::Actor(actor) => actor,
    };
    stacks.map(|stack| stack.particulars.ownership.owner.map(base)).collect()
}

fn owners_there(person: &Person<'_>) -> Vec<Option<FormId>> {
    const OWNER: u8 = 0x21;
    let mut owners = Vec::new();
    for item in items(person.list()) {
        let mut stack: Address = read(item, 8);
        while stack != 0 {
            owners.push(stand_ins::extra_of(read(stack, 0x18), OWNER).map(|owner| id_of(read(owner, 0x18))));
            stack = read(stack, 0x10);
        }
    }
    owners
}

/// Whether something leaves somebody who wears it and cannot take it off. The original lets it go without taking it off,
/// so that its magic goes on and the slot stays used.
fn loses_fixed(person: &Person<'_>, step: &Step) -> bool {
    let is_fixed = |object| {
        let stacks = person.inventory.get(object).map_or(&[][..], |held| held.stacks());
        stacks.iter().any(|stack| stack.marks.contains(Marks::IS_FIXED))
    };
    match step {
        Step::Drop { leaving, .. } | Step::Lose(leaving) => is_fixed(leaving.object),
        Step::BeDisarmed => person.gear.in_use.iter().flatten().any(|item| is_fixed(item.object)),
        Step::PickUp(_) => false,
    }
}

/// Whether a stack in the game has no extra data any more, as happens when a part of it gets an owner or is put on. The
/// next time that stacks are compared, the game crashes.
fn has_lost_data(person: &Person<'_>) -> bool {
    items(person.list()).any(|item| {
        let mut stack: Address = read(item, 8);
        while stack != 0 {
            if read::<Address>(stack, 0x18) == 0 {
                return true;
            }
            stack = read(stack, 0x10);
        }
        false
    })
}

/// Whether the next step can crash the game: a stack has no extra data, or one that waits to be put on is gone by now.
fn is_about_to_crash(person: &Person<'_>) -> bool {
    let is_gone = |waiting: &Waiting| match waiting {
        Waiting::On(on) => person
            .inventory
            .get(on.object)
            .is_none_or(|held| held.stacks().get(on.stack).is_none_or(|one| one.count < on.count)),
        Waiting::Off(_) => false,
    };
    has_lost_data(person) || person.gear.waiting.iter().any(is_gone)
}

/// Lets the game take things away from somebody with its own functions, and drop weapons with those.
fn use_own_functions(person: &Person<'_>) {
    const REMOVE: usize = 0x368;
    const DROP_OBJECT: usize = 0x758;
    let table: Address = read(person.actor, 0);
    write(table, REMOVE, 0x1_40da_dd90_usize);
    write(table, DROP_OBJECT, if person.is_player() { PLAYER_DROPS } else { DROP });
}

/// Hundreds of people drop, lose and pick up what they wear and hold, and lose their weapons to blows. The same comes off
/// in the same order, the same lies in the world, and the rest is the same after each step.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_changes_when_things_leave() {
    with_game(|loaded, game| {
        let forms = &loaded.forms;
        let giving: Giving = game.settings(0);
        let first = std::env::var("F4_SEED").ok().and_then(|seed| seed.parse().ok());
        let seeds = first.map_or(0..rounds(300), |seed| seed..seed + 1);
        let (mut fallen, mut disarmed, mut limited) = (0, 0, 0);
        for seed in seeds {
            let random = &mut Random::new(seed);
            let mut person = Person::new(loaded, game, random);
            use_own_functions(&person);
            for (object, stack) in some_things(random, forms) {
                person.add(object, stack);
            }
            for number in 0..30 {
                if is_confusing(&person) || person.inventory.is_empty() || is_about_to_crash(&person) {
                    break;
                }
                if number < 8 || random.below(3) == 0 {
                    let step = some_step(&person, random);
                    if matches!(step, changes::Step::TakeEachOff) && wears_two_of_a_kind(&person) {
                        continue;
                    }
                    do_here(&mut person, &step);
                    do_there(&person, &step);
                    person.deeds.clear();
                    take_deeds();
                    person.eaten.clear();
                    locked(&EATEN).clear();
                    person
                        .state_here()
                        .assert_same(&person.state_there(), &format!("seed {seed}, step {number}: {step:?}"));
                    continue;
                }
                let Some(step) = some_leaving(&person, random) else { break };
                if loses_fixed(&person, &step) {
                    continue;
                }
                let at = format!("seed {seed}, step {number}: {step:?}\n{:?}\n{:?}", person.truth, person.state_here());
                set_rounds(&person);
                locked(&DROPPED).clear();
                let before = rounds_there(&person);
                let meant = match &step {
                    Step::Drop { leaving, parts } => meant(&person, leaving.object, parts),
                    _ => [0, 0],
                };
                let dropped = here(&mut person, &step, &giving);
                there(&person, &step, meant);
                let kind = |id| forms.type_of(id);
                let told = std::mem::take(&mut person.deeds);
                let is_set = |deed: &Deed| matches!(deed, Deed::RoundsSet(..));
                let set: Vec<_> = told.iter().filter(|deed| is_set(deed)).cloned().collect();
                let ours: Vec<_> =
                    told.into_iter().filter(|deed| !is_set(deed)).map(|deed| comparable(deed, kind)).collect();
                let theirs: Vec<_> = take_deeds().into_iter().map(|deed| comparable(deed, kind)).collect();
                same_deeds(&ours, &theirs, &at);
                person.state_here().assert_same(&person.state_there(), &at);
                assert_eq!(owners_here(&person), owners_there(&person), "{at}");
                for (place, weapon, rounds) in rounds_there(&person) {
                    let last = set.iter().rev().find_map(|deed| match deed {
                        Deed::RoundsSet(at, rounds) if *at == Place(place) => Some(*rounds),
                        _ => None,
                    });
                    let was = before.iter().find(|(at, was, _)| *at == place && *was == weapon).map(|before| before.2);
                    // A weapon that was loaded anew gets its shots from elsewhere.
                    let expected = last.or(was);
                    assert!(expected == Some(rounds) || rounds == 0 && last.is_none(), "{at}: {rounds}, {expected:?}");
                }
                let mut ours: Vec<_> =
                    dropped.iter().map(|one| (one.object, one.count, one.particulars.item.rounds)).collect();
                const SHOTS: u8 = 0x6a;
                let mut theirs: Vec<_> = std::mem::take(&mut *locked(&DROPPED))
                    .into_iter()
                    .map(|(object, count, extra)| {
                        (object, count, stand_ins::extra_of(extra, SHOTS).map(|shots| read::<u32>(shots, 0x18)))
                    })
                    .collect();
                // Once the first weapon fell, the next one can have been loaded anew, which the port is not told here.
                if matches!(step, Step::BeDisarmed) && before.len() > 1 {
                    for (ours, theirs) in ours.iter_mut().zip(&mut theirs) {
                        (ours.2, theirs.2) = (None, None);
                    }
                }
                assert_eq!(ours, theirs, "{at}");
                let kinds = [Weapon::TAG, Ammo::TAG];
                fallen +=
                    dropped.iter().filter(|one| kind(one.object).is_some_and(|kind| kinds.contains(&kind))).count();
                disarmed += usize::from(!theirs.is_empty() && matches!(step, Step::BeDisarmed));
                limited += set.len();
            }
        }
        println!("{fallen} fallen, {disarmed} disarmed, {limited} limited");
        assert!(first.is_some() || fallen > 500 && disarmed > 15 && limited > 50);
    });
}
