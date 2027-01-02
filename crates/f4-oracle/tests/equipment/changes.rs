//! Putting on and taking off, step by step.

use f4_core::random::Random;
use f4_forms::{FormId, Link, combat::EquipSlot};
use f4_gameplay::{
    equipment::{Deed, PutOn, TakeOff, Toggle},
    inventory::{Held, Marks, Stack},
};

use super::{
    Address, call, locked,
    person::{MANAGER, PROCESS, Person, some_things, with_game},
    read, rounds,
    stand_ins::{self, EATEN, comparable, take_deeds},
};

/// One thing that is done to somebody.
#[derive(Clone, Debug)]
pub enum Step {
    PutOn(PutOn),
    TakeOff(TakeOff),
    Empty {
        slot: Link<EquipSlot>,
        may_wait: bool,
        is_forced: bool,
    },
    Toggle {
        object: FormId,
        stack: usize,
        slot: Option<Link<EquipSlot>>,
        can_take_off: bool,
        is_forced: bool,
    },
    DoWaiting,
    PutOnWaiting,
    TakeAllOff,
    TakeEachOff,
    Obey {
        object: FormId,
        is_fixed: bool,
        is_heard: bool,
    },
    /// The model is there now, so that one sees what is worn.
    Show,
}

pub fn some_step(person: &Person<'_>, random: &mut Random) -> Step {
    let held = person.inventory.held();
    let held: &Held = &held[random.below(held.len() as u32) as usize];
    let (object, stacks) = (held.object(), held.stacks().len() as u32);
    let stack = random.below(stacks) as usize;
    let forms = person.forms();
    let own = held.stacks()[stack].particulars.assembly.as_ref();
    let choices: Vec<_> = f4_gameplay::equipment::slot_of(object, own, forms)
        .map_or_else(Vec::new, |slot| f4_forms::body::slots::base_slots(slot, forms));
    let mut is = |one_in: u32| random.below(one_in) == 0;
    let [may_wait, is_forced, is_heard, is_fixed] = [is(2), is(6), is(2), is(8)];
    let slot = (!choices.is_empty() && is(4)).then(|| choices[random.below(choices.len() as u32) as usize]);
    match random.below(24) {
        0..8 => {
            let count = if forms.ammo.get(object).is_some() { random.below(4) } else { 1 + random.below(2) };
            Step::PutOn(PutOn { object, stack, count, slot, may_wait, is_forced, is_heard, is_fixed })
        }
        8..12 => Step::TakeOff(TakeOff { slot, may_wait, is_forced, is_heard, ..TakeOff::new(object) }),
        12 | 13 => match choices.first() {
            Some(&slot) => Step::Empty { slot, may_wait, is_forced },
            None => Step::Show,
        },
        14..18 => Step::Toggle { object, stack, slot, can_take_off: !is_heard || is_fixed, is_forced },
        18 => Step::DoWaiting,
        19 => {
            if is_forced {
                Step::TakeAllOff
            } else {
                Step::PutOnWaiting
            }
        }
        20 => {
            if is_forced {
                Step::TakeEachOff
            } else {
                Step::Show
            }
        }
        21 => Step::Obey { object, is_fixed, is_heard },
        _ => Step::Show,
    }
}

pub fn do_here(person: &mut Person<'_>, step: &Step) -> bool {
    let seed = person.truth.seed;
    person.here(|dressing| {
        match step.clone() {
            Step::PutOn(wanted) => return dressing.put_on(&wanted),
            Step::TakeOff(wanted) => dressing.take_off(&wanted),
            Step::Empty { slot, may_wait, is_forced } => return dressing.empty(slot, may_wait, is_forced),
            Step::Toggle { object, stack, slot, can_take_off, is_forced } => {
                return dressing.toggle(Toggle { object, stack, slot, can_take_off, is_forced });
            }
            Step::DoWaiting => dressing.do_waiting(|waiting| stand_ins::is_ready(waiting.object(), seed)),
            Step::PutOnWaiting => dressing.put_on_waiting(),
            Step::TakeAllOff => dressing.take_all_off(),
            Step::TakeEachOff => dressing.take_each_off(),
            Step::Obey { object, is_fixed, is_heard } => dressing.obey_script(object, is_fixed, is_heard),
            Step::Show => {}
        }
        true
    })
}

pub fn do_there(person: &Person<'_>, step: &Step) -> bool {
    let (game, actor) = (person.game, person.actor);
    let form = |id: FormId| person.loaded.address(id);
    let slot_form = |slot: Option<Link<EquipSlot>>| slot.map_or(0, |slot| form(slot.id));
    // SAFETY: the tests put an object there.
    let manager = unsafe { *game.global::<Address>(MANAGER) };
    let process: Address = read(actor, PROCESS);
    match step.clone() {
        Step::PutOn(PutOn { object, stack, count, slot, may_wait, is_forced, is_heard, is_fixed }) => {
            return call!(
                game,
                0x1_40e1_bcd0,
                fn(Address, Address, &[Address; 2], u32, u32, Address, bool, bool, bool, bool, bool) -> bool,
                manager,
                actor,
                &[form(object), 0],
                stack as u32,
                count,
                slot_form(slot),
                may_wait,
                is_forced,
                is_heard,
                false,
                is_fixed,
            );
        }
        Step::TakeOff(TakeOff { object, count, slot, stack, may_wait, is_forced, is_heard, .. }) => {
            call!(
                game,
                0x1_40e1_c0b0,
                fn(Address, Address, &[Address; 2], u32, Address, u32, bool, bool, bool, bool, Address) -> bool,
                manager,
                actor,
                &[form(object), 0],
                count,
                slot_form(slot),
                stack.map_or(u32::MAX, |stack| stack as u32),
                may_wait,
                is_forced,
                is_heard,
                false,
                0,
            );
        }
        Step::Empty { slot, may_wait, is_forced } => {
            return call!(
                game,
                0x1_40e1_c390,
                fn(Address, Address, Address, bool, bool) -> bool,
                manager,
                actor,
                form(slot.id),
                may_wait,
                is_forced,
            );
        }
        Step::Toggle { object, stack, slot, can_take_off, is_forced } => {
            // `InventoryInterface::Handle::Handle`.
            let mut handle = 0_u32;
            let mut owner = 0_u32;
            call!(game, 0x1_4041_1410, fn(Address, &mut u32) -> Address, actor, &mut owner);
            call!(game, 0x1_401a_33e0, fn(&mut u32, &u32, Address) -> Address, &mut handle, &owner, form(object));
            return call!(
                game,
                0x1_40e1_c750,
                fn(Address, Address, &u32, u32, Address, bool, bool) -> bool,
                manager,
                actor,
                &handle,
                stack as u32,
                slot_form(slot),
                can_take_off,
                is_forced,
            );
        }
        Step::DoWaiting => call!(game, 0x1_40e7_08a0, fn(Address, Address), process, actor),
        Step::PutOnWaiting => call!(game, 0x1_40e7_0a60, fn(Address, Address), process, actor),
        Step::TakeAllOff => call!(game, 0x1_40d8_e5c0, fn(Address), actor),
        Step::TakeEachOff => call!(game, 0x1_40d8_e370, fn(Address), actor),
        Step::Obey { object, is_fixed, is_heard } => {
            call!(game, 0x1_40db_a020, fn(Address, Address, bool, bool), actor, form(object), is_fixed, !is_heard);
        }
        Step::Show => {}
    }
    true
}

/// Whether the game cannot tell things apart here that the port can: two stacks with the same parts that only differ in
/// being worn join when one comes off, and then the game does not find the one that it was told.
///
/// It also differs on purpose where ammunition that only stands for other things cannot be taken off, but goes with its
/// weapon: see `loses_fixed` in `leaving`.
pub fn is_confusing(person: &Person<'_>) -> bool {
    let is_fixed = |ammo: FormId| {
        let stacks = person.inventory.get(ammo).map_or(&[][..], Held::stacks);
        stacks.iter().any(|stack| stack.marks.contains(Marks::IS_FIXED))
    };
    if person.special.stand_ins.iter().flatten().any(|ammo| is_fixed(ammo.id)) {
        return true;
    }
    person.inventory.held().iter().any(|held| {
        let stacks = held.stacks();
        let is_same =
            |one: &Stack, other: &Stack| one.particulars.assembly.is_some() && one.particulars == other.particulars;
        stacks.iter().enumerate().any(|(place, one)| stacks[place + 1..].iter().any(|other| is_same(one, other)))
    })
}

/// Whether two stacks of one kind are worn, or ammunition that only stands for another one and is gone once its weapon is
/// put away. When the original takes all off, it goes on from a stack or a kind that can be gone by then, so that it
/// leaves others on, never ends, or reads memory that is used for something else.
pub fn cannot_take_each_off(person: &Person<'_>) -> bool {
    let is_stand_in = |held: &Held| person.special.stand_ins.iter().flatten().any(|ammo| ammo.id == held.object());
    person.inventory.held().iter().any(|held| {
        let worn = held.stacks().iter().filter(|stack| stack.is_worn()).count();
        worn > 1 || worn > 0 && is_stand_in(held)
    })
}

/// Fails at the first thing that both do not tell alike, and shows the kinds of what came before.
#[track_caller]
pub fn same_deeds(ours: &[Deed], theirs: &[Deed], at: &str) {
    let same = ours.iter().zip(theirs).take_while(|(ours, theirs)| ours == theirs).count();
    let short = |deeds: &[Deed]| {
        let short = |deed: &Deed| match deed {
            Deed::MagicBegins(object, _) => format!("MagicBegins({object})"),
            other => format!("{other:?}"),
        };
        deeds
            .iter()
            .skip(if std::env::var_os("F4_SEED").is_some() { 0 } else { same })
            .map(short)
            .collect::<Vec<_>>()
            .join("\n    ")
    };
    assert!(
        ours.len() == same && theirs.len() == same,
        "{at}\nafter {same} that are the same\n  ours:\n    {}\n  theirs:\n    {}",
        short(ours),
        short(theirs)
    );
}

/// Hundreds of people put on and take off what the owner's plugins have. Both tell the same in the same order, and have
/// the same in their lists, slots and queues after each step.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_things_are_put_on_and_off() {
    with_game(|loaded, game| {
        let mut told = 0;
        let first = std::env::var("F4_SEED").ok().and_then(|seed| seed.parse().ok());
        let seeds = first.map_or(0..rounds(250), |seed| seed..seed + 1);
        for seed in seeds {
            let random = &mut Random::new(seed);
            let mut person = Person::new(loaded, game, random);
            for (object, stack) in some_things(random, &loaded.forms) {
                person.add(object, stack);
            }
            person.state_here().assert_same(&person.state_there(), &format!("seed {seed}, at the start"));
            for number in 0..40 {
                if is_confusing(&person) {
                    break;
                }
                let step = some_step(&person, random);
                if matches!(step, Step::TakeEachOff) && cannot_take_each_off(&person) {
                    continue;
                }
                if matches!(step, Step::Show) {
                    person.show_worn();
                }
                let before =
                    first.map_or_else(String::new, |_| format!("\n{:?}\n{:?}", person.truth, person.state_here()));
                let result = [do_here(&mut person, &step), do_there(&person, &step)];
                let kind = |id| loaded.forms.type_of(id);
                let ours: Vec<_> = person.deeds.drain(..).map(|deed| comparable(deed, kind)).collect();
                let theirs: Vec<_> = take_deeds().into_iter().map(|deed| comparable(deed, kind)).collect();
                let at = format!("seed {seed}, step {number}: {step:?}{before}");
                same_deeds(&ours, &theirs, &at);
                assert_eq!(result[0], result[1], "{at}");
                assert_eq!(std::mem::take(&mut person.eaten), std::mem::take(&mut *locked(&EATEN)), "{at}");
                person.state_here().assert_same(&person.state_there(), &at);
                told += ours.len();
            }
        }
        println!("{told} deeds");
        assert!(first.is_some() || told > 20_000);
    });
}
