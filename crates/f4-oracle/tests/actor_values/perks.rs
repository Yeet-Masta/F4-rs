//! Giving and taking perks of the owner's plugins, and what their entries make of numbers.

use std::{ffi::c_void, sync::Mutex};

use f4_ai::{
    perks::{PerkResult, Perks, Place, RankChange, change_number},
    values::{Rules, Values},
};
use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, Forms, Link,
    perk::{Operand, Perk, PerkChange, PerkEffect, PerkEntry, PerkOperation},
};
use f4_oracle::{
    game::{Game, game},
    numbers::{number, same},
};
use f4_save::{
    FormNumbers, Reader,
    actor::{self as saved, PerkRank, TemporaryPerk},
};
use proptest::{prelude::*, sample::Index};

use crate::{
    actor::{self, Made, World, world},
    buffer::{self, Saving},
    changes::{Infos, tuning},
    plugins::{self, PLUGINS},
};

/// What the game did with perks.
#[derive(Debug, Default)]
struct Done {
    changes: Vec<RankChange>,
    results: Vec<PerkResult>,
}

static DONE: Mutex<Done> = Mutex::new(Done { changes: Vec::new(), results: Vec::new() });

fn done() -> std::sync::MutexGuard<'static, Done> {
    DONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn number_of(form: usize) -> FormId {
    // SAFETY: the game gives a form, which has its number there.
    FormId(unsafe { *((form + 0x14) as *const u32) })
}

extern "win64" fn queue(_: usize, _actor: usize, perk: usize, from: u8, to: u8) {
    done().changes.push(RankChange { perk: Link::new(number_of(perk)), from, to });
}

// Links of records stay numbers, so that is what these get.
extern "win64" fn gains(_: usize, ability: usize) -> bool {
    done().results.push(PerkResult::Gains(Link::new(FormId(ability as u32))));
    true
}

extern "win64" fn loses(_: usize, ability: usize) -> bool {
    done().results.push(PerkResult::Loses(Link::new(FormId(ability as u32))));
    true
}

extern "win64" fn starts(_: usize, _: usize, _: bool) -> bool {
    true
}

extern "win64" fn set_stage(quest: usize, stage: u16) -> bool {
    done().results.push(PerkResult::Quest(Link::new(FormId(quest as u32)), stage));
    true
}

extern "win64" fn nothing() {}

fn prepare(game: &mut Game) {
    let functions: [(usize, *const c_void); 9] = [
        (0x1_40d5_da50, queue as *const c_void),
        (0x1_40e1_0890, gains as *const c_void),
        (0x1_40e1_0a60, loses as *const c_void),
        (0x1_405d_70c0, starts as *const c_void),
        (0x1_405d_71e0, set_stage as *const c_void),
        // Who listens to perks, and what the actor forgets when they change.
        (0x1_4057_3990, nothing as *const c_void),
        (0x1_4057_3c90, nothing as *const c_void),
        (0x1_4056_2b90, nothing as *const c_void),
        (0x1_40da_66d0, nothing as *const c_void),
    ];
    for (address, function) in functions {
        // SAFETY: the stand-ins take the arguments of the originals that they look at.
        unsafe { game.replace(address, function) };
    }
    *done() = Done::default();
}

/// The entries that wait to be asked at each place, as perk and place in the list of its entries.
type Waiting = Vec<Vec<(FormId, usize)>>;

fn waiting_there(made: &Made, perks: &[(FormId, usize)]) -> Waiting {
    const PLACES: usize = 158;
    const LISTS: usize = 0x400;
    const ENTRIES: usize = 0x68;

    // SAFETY: lists of pointers, each with their number at 0x10.
    let list = |address: usize| unsafe {
        let count = *((address + 0x10) as *const u32) as usize;
        let items = *(address as *const *const usize);
        if count == 0 { Vec::new() } else { std::slice::from_raw_parts(items, count).to_vec() }
    };
    let entries: Vec<_> = perks.iter().map(|&(id, address)| (id, list(address + ENTRIES))).collect();
    let find = |entry: usize| {
        let mut all = entries.iter().filter_map(|(id, list)| Some((*id, list.iter().position(|it| *it == entry)?)));
        all.next().expect("an entry of one of the perks")
    };
    // SAFETY: `MiddleHighProcessData` has a pointer to the lists there.
    match unsafe { *((made.middle_high + LISTS) as *const usize) } {
        0 => vec![Vec::new(); PLACES],
        lists => (0..PLACES).map(|place| list(lists + place * 0x18).into_iter().map(find).collect()).collect(),
    }
}

fn waiting_here(perks: &Perks, few: &[Link<Perk>]) -> Waiting {
    let forms = &PLUGINS.forms;
    let find = |entry: &PerkChange| {
        let is_it = |it: &PerkEffect| matches!(it, PerkEffect::Change(it) if std::ptr::eq(it, entry));
        let place = |perk: &Link<Perk>| {
            let entries = &forms.get(*perk).unwrap().data.entries;
            Some((perk.id, entries.iter().position(|it| is_it(&it.effect))?))
        };
        few.iter().find_map(place).expect("an entry of one of the perks")
    };
    (0..158).map(|place| perks.at(forms, Place(place)).map(find).collect()).collect()
}

/// What a perk did at once in the game, with the numbers that forms have here.
fn results_of(perk: FormId) -> Vec<PerkResult> {
    let here = |number| PLUGINS.linked_by(perk, number);
    let results = std::mem::take(&mut done().results).into_iter();
    let numbered = results.map(|result| match result {
        PerkResult::Gains(ability) => PerkResult::Gains(Link::new(here(ability.id))),
        PerkResult::Loses(ability) => PerkResult::Loses(Link::new(here(ability.id))),
        PerkResult::Quest(quest, stage) => PerkResult::Quest(Link::new(here(quest.id)), stage),
    });
    numbered.collect()
}

/// Lets the game apply what it has queued.
fn apply_there(game: &Game, made: &Made) -> Vec<PerkResult> {
    let changes = std::mem::take(&mut done().changes);
    let apply = |RankChange { perk, from, to }| {
        let address = plugins::form(game, Tag(*b"PERK"), perk.id).unwrap();
        // SAFETY: the signature of `BGSPerk::ApplyPerk`.
        unsafe {
            type Apply = unsafe extern "win64" fn(usize, usize, u8, u8);
            game.function::<Apply>(0x1_4057_1090)(address, made.actor, from, to);
        }
        results_of(perk.id)
    };
    changes.into_iter().flat_map(apply).collect()
}

/// Lets the game apply the perks of the record.
fn apply_recorded_there(game: &Game, made: &Made) -> Vec<PerkResult> {
    // SAFETY: the signature of `AIProcess::ApplyPerksFromBase`.
    unsafe {
        game.function::<unsafe extern "win64" fn(usize, usize)>(0x140e79a30)(made.process, made.actor);
    }
    apply_there(game, made)
}

fn apply_all_here(perks: &mut Perks) -> Vec<PerkResult> {
    let changes = perks.apply_all_again();
    changes.into_iter().flat_map(|change| perks.apply(&PLUGINS.forms, change)).collect()
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn people_have_their_perks() {
    let mut game = game();
    actor::prepare(&mut game);
    prepare(&mut game);
    let (mut compared, mut most) = (0, 0);
    for link in plugins::links(&PLUGINS.forms.people) {
        let person = &PLUGINS.forms.get(link).unwrap().data;
        let there = |&(perk, rank): &(Option<Link<Perk>>, u8)| {
            let perk = perk?;
            Some(((perk, rank), plugins::form(&game, Tag(*b"PERK"), perk.id)?))
        };
        let all: Option<Vec<_>> = person.perks.iter().map(there).collect();
        let Some(all) = all.filter(|all| !all.is_empty()) else { continue };

        let made = Made::new(&game);
        made.set_recorded_perks(&all.iter().map(|&((_, rank), address)| (address, rank)).collect::<Vec<_>>());
        let mut perks = Perks::new(all.iter().map(|&(perk, _)| perk));
        assert_eq!(apply_all_here(&mut perks), apply_recorded_there(&game, &made), "{link:?}");
        let (few, addresses): (Vec<_>, Vec<_>) =
            all.iter().map(|&((perk, _), address)| (perk, (perk.id, address))).unzip();
        let here = waiting_here(&perks, &few);
        assert_eq!(here, waiting_there(&made, &addresses), "{link:?}");
        compared += 1;
        most = most.max(here.iter().map(Vec::len).max().unwrap_or(0));
    }
    Made::new(&game).set_recorded_perks(&[]);
    println!("{compared} people with perks, at most {most} entries at one place");
    assert!(compared > 100 && most > 2, "{compared}, {most}");
}

/// Reads the perks that the game saved.
fn read(data: &[u8]) -> saved::Perks {
    let numbers = FormNumbers::default();
    let mut reader = Reader::new(data, &numbers, 68);
    let ranks =
        (0..reader.count().unwrap()).map(|_| PerkRank { perk: reader.form().unwrap(), rank: reader.read().unwrap() });
    let ranks = ranks.collect();
    let permanent = (0..reader.count().unwrap()).map(|_| reader.form().unwrap()).collect();
    let temporary = (0..reader.count().unwrap())
        .map(|_| TemporaryPerk { perk: reader.form().unwrap(), givers: reader.read().unwrap() })
        .collect();
    reader.finish().unwrap();
    saved::Perks { ranks, permanent, temporary }
}

#[derive(Clone, Copy, Debug)]
enum Act {
    Add(Option<u8>),
    AddTemporary,
    Remove,
    RemoveTemporary,
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        3 => proptest::option::of(1u8..6).prop_map(Act::Add),
        2 => Just(Act::AddTemporary),
        1 => Just(Act::Remove),
        2 => Just(Act::RemoveTemporary),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2_000, ..ProptestConfig::default() })]

    #[test]
    #[ignore = "needs the game's executable and plugins"]
    fn ranks_come_and_go(
        few in proptest::array::uniform3(any::<Index>()),
        recorded in 0u8..3,
        acts in proptest::collection::vec((0usize..3, act()), 1..20),
    ) {
        /// Where an `Actor` has its `Perks`, and its base the perks of its record.
        const PERKS: usize = 0x420;

        let mut game = game();
        actor::prepare(&mut game);
        buffer::prepare(&game);
        prepare(&mut game);
        let forms = &PLUGINS.forms;
        // The game writes higher numbers as places in a list of the save, which is not there.
        let all: Vec<_> = plugins::links(&forms.perks).into_iter().filter(|perk| perk.id.0 < 0x40_0000).collect();
        // Mostly those with more than one rank, or with something that happens at once.
        let special: Vec<_> = all.iter().copied().filter(|&perk| {
            let perk = &forms.get(perk).unwrap().data;
            perk.ranks > 1 || perk.entries.iter().any(|entry| !matches!(entry.effect, PerkEffect::Change(_)))
        }).collect();
        prop_assert!(special.len() > 20, "{}", special.len());
        let few = [*few[0].get(&special), *few[1].get(&special), *few[2].get(&all)];
        let addresses = few.map(|perk| (perk.id, plugins::form(&game, Tag(*b"PERK"), perk.id).unwrap()));

        let made = Made::new(&game);
        let mut original = [0usize; 3];
        // SAFETY: an `Actor` has a pointer to its `Perks` there, which are three pointers.
        unsafe { *((made.actor + PERKS) as *mut *mut [usize; 3]) = &raw mut original };
        let recorded = (recorded > 0).then_some((few[0], recorded));
        let mut perks = Perks::new(recorded);
        made.set_recorded_perks(&recorded.map(|(_, rank)| (addresses[0].1, rank)).into_iter().collect::<Vec<_>>());
        prop_assert_eq!(apply_all_here(&mut perks), apply_recorded_there(&game, &made));

        for (which, act) in acts {
            let (perk, address) = (few[which], addresses[which].1);
            let this = &raw mut original;
            // SAFETY: the signatures of `AddPerk`, `AddTemporaryPerk` and `DoRemovePerk` of `Perks`.
            unsafe {
                type Add = unsafe extern "win64" fn(*mut [usize; 3], usize, usize, u8);
                type Remove = unsafe extern "win64" fn(*mut [usize; 3], usize, usize, bool);
                let add: Add = game.function(0x1409c8a00);
                let add_temporary: Add = game.function(0x1409c8b80);
                let remove: Remove = game.function(0x1409c8e50);
                match act {
                    Act::Add(rank) => add(this, made.actor, address, rank.unwrap_or(0)),
                    Act::AddTemporary => add_temporary(this, made.actor, address, 0),
                    Act::Remove => remove(this, made.actor, address, false),
                    Act::RemoveTemporary => remove(this, made.actor, address, true),
                }
            }
            let change = match act {
                Act::Add(rank) => Ok(perks.add(forms, perk, rank)),
                Act::AddTemporary => Ok(perks.add_temporary(forms, perk)),
                Act::Remove => Err(perks.remove(forms, perk)),
                Act::RemoveTemporary => Err(perks.remove_temporary(forms, perk)),
            };
            let mut there = results_of(perk.id);
            let here = match change {
                Ok(change) => {
                    prop_assert_eq!(&change.into_iter().collect::<Vec<_>>(), &done().changes);
                    there.extend(apply_there(&game, &made));
                    change.map_or_else(Vec::new, |change| perks.apply(forms, change))
                }
                Err(results) => results,
            };
            prop_assert_eq!(here, there, "{:?}", act);

            for (perk, (_, address)) in few.into_iter().zip(addresses) {
                // SAFETY: the signature of `Actor::GetPerkRank`.
                let rank = unsafe {
                    game.function::<unsafe extern "win64" fn(usize, usize) -> u32>(0x140da6600)(made.actor, address)
                };
                prop_assert_eq!(u32::from(perks.rank(perk)), rank);
            }
            prop_assert_eq!(waiting_here(&perks, &few), waiting_there(&made, &addresses));
            let mut saving = Saving::new();
            // SAFETY: the signature of `Perks::SaveGame`.
            unsafe { game.function::<unsafe extern "win64" fn(*mut [usize; 3], &mut Saving)>(0x1409c9020)(this, &mut saving) };
            let saved = perks.saved();
            prop_assert_eq!(&saved, &read(saving.written()));

            let mut loaded = Perks::from_saved(&saved, forms, recorded);
            for change in loaded.apply_all_again() {
                let _again = loaded.apply(forms, change);
            }
            prop_assert_eq!(few.map(|perk| loaded.rank(perk)), few.map(|perk| perks.rank(perk)));
        }
    }
}

/// What can be done with an operand. Few entries of the plugins do the rarer things.
fn operations(operand: Option<&Operand>) -> &'static [PerkOperation] {
    match operand {
        Some(Operand::Number(_)) => &[PerkOperation::Set, PerkOperation::Add, PerkOperation::Multiply],
        Some(Operand::Range(..)) => &[PerkOperation::AddRange],
        Some(Operand::ActorValue(..)) => &[
            PerkOperation::AddActorValueTimes,
            PerkOperation::SetToActorValueTimes,
            PerkOperation::MultiplyByActorValueTimes,
            PerkOperation::MultiplyByOnePlusActorValueTimes,
        ],
        None => &[PerkOperation::MakePositive, PerkOperation::MakeNegative],
        Some(_) => &[],
    }
}

/// Lets the game change a number by an entry, or by nothing that it needs for that.
fn change_number_there(game: &Game, actor: usize, operation: PerkOperation, entry: Option<usize>, start: f32) -> f32 {
    const FUNCTION_DATA: usize = 0x18;
    const ARGUMENTS: u8 = 1;
    type Execute = unsafe extern "win64" fn(u32, usize, u32, u8, &[*mut f32; 1], usize);

    let mut number = start;
    // SAFETY: the signature of `BGSEntryPointFunction::ExecuteFunction`, and the place of its data in an entry.
    unsafe {
        let data = entry.map_or(0, |entry| *((entry + FUNCTION_DATA) as *const usize));
        let execute: Execute = game.function(0x1_4056_13f0);
        execute(operation as u32, actor, 0, ARGUMENTS, &[&raw mut number], data);
    }
    number
}

/// The entries that the game has of a perk.
fn entries_there(perk: usize, count: usize) -> Vec<usize> {
    const ENTRIES: usize = 0x68;
    // SAFETY: a `BGSPerk` has a list of pointers there, whose length is known from the record.
    (0..count).map(|index| unsafe { *(*((perk + ENTRIES) as *const *const usize)).add(index) }).collect()
}

/// Lets an entry of the game look at this value.
fn set_value(entry: usize, value: usize) {
    const FUNCTION_DATA: usize = 0x18;
    const ACTOR_VALUE: usize = 0x18;
    // SAFETY: the data of an entry that looks at a value has a pointer to it there. Before, it is still a number.
    unsafe { *((*((entry + FUNCTION_DATA) as *const usize) + ACTOR_VALUE) as *mut usize) = value };
}

proptest! {
    #[test]
    #[ignore = "needs the game's executable and plugins"]
    fn entries_change_numbers(seed: u32, recorded in 0.0f32..50.0, start in number()) {
        let mut game = game();
        actor::prepare(&mut game);
        prepare(&mut game);
        let made = Made::new(&game);
        world().recorded = recorded;
        let world: World = world().clone();
        let infos = Infos::new(&game);
        // The values are those that the game itself defines, as it has no others here.
        let forms = Forms::default();
        let rules = Rules::new(&forms, tuning(&game, 1));
        let (mut values, mut consequences) = (Values::default(), Vec::new());
        let mut values = rules.values(&mut values, &world, &mut consequences);
        let mut compare = |change: &PerkChange, entry| {
            for &operation in operations(change.operand.as_ref()) {
                let change = PerkChange { operation: Some(operation), ..change.clone() };
                let ours = change_number(&change, start, |value| values.now(value), &mut Random::new(seed));
                game.random(seed);
                let original = change_number_there(&game, made.actor, operation, entry, start);
                prop_assert!(same(ours, original), "{change:?}: {ours} here, {original} in the game");
            }
            Ok(())
        };
        compare(&PerkChange { place: 0, operation: None, conditions: Vec::new(), operand: None, id: 0 }, None)?;

        // Few perks look at actor values, so half of the time it is one of those.
        let looks = |entry: &PerkEntry| {
            matches!(&entry.effect, PerkEffect::Change(PerkChange { operand: Some(Operand::ActorValue(..)), .. }))
        };
        let entries_of = |perk: Link<Perk>| &PLUGINS.forms.get(perk).unwrap().data.entries;
        let (looking, others): (Vec<_>, Vec<_>) =
            plugins::links(&PLUGINS.forms.perks).into_iter().partition(|&perk| entries_of(perk).iter().any(looks));
        prop_assert!(!looking.is_empty());
        let all = if seed.is_multiple_of(2) { looking } else { others };
        let mut random = Random::new(seed);
        let perk = all[random.below(all.len() as u32) as usize];
        // All of them look at values of plugins. One of the game stands for those.
        let known: Vec<_> = infos.all().collect();
        let value = known[random.below(known.len() as u32) as usize];

        let there = entries_there(plugins::form(&game, Tag(*b"PERK"), perk.id).unwrap(), entries_of(perk).len());
        for (entry, there) in entries_of(perk).iter().zip(there) {
            let PerkEffect::Change(change) = &entry.effect else { continue };
            let mut change = change.clone();
            if let Some(Operand::ActorValue(link, _)) = &mut change.operand {
                *link = Some(value);
                set_value(there, infos.of(value));
            }
            compare(&change, Some(there))?;
        }
    }
}
