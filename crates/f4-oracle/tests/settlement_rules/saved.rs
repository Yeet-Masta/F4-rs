//! What saves say about settlements.

use std::{collections::BTreeSet, env, fs, path::Path};

use f4_core::random::Random;
use f4_formats::save::Save;
use f4_forms::{FormId, placed::PowerLink};
use f4_gameplay::settlement::{
    power::{Thing, Things},
    saved::{restore, save},
};
use f4_oracle::game::Game;
use f4_save::{
    ChangedForm, FormNumbers, LongList, Reader,
    extra::{Extra, PowerGrid, Scrapped, Wire, Workshop},
};

use crate::{
    original::{Object, Tape, call, empty_save, known, known_form, loaded_save, make_thing, room, saved_numbers, tape},
    stage::{WORKSHOP, add_settlement, alone, link},
};

/// Nothing of the settlement is in the world. Saves with sums can be read without.
struct Nothing;

impl Things for Nothing {
    fn thing(&self, _: FormId) -> Option<Thing> {
        None
    }

    fn power_links(&self, _: FormId) -> &[PowerLink] {
        &[]
    }
}

/// The numbers in the order in which the game has them in a save.
fn numbers(workshop: &Workshop) -> Vec<u32> {
    let mut numbers = vec![workshop.grids.0.len() as u32];
    for grid in &workshop.grids.0 {
        numbers.push(grid.wires.0.len() as u32);
        numbers.extend(grid.wires.0.iter().flat_map(|wire| [wire.ends[0].0, wire.ends[1].0, wire.wire.0]));
        numbers.extend([grid.capacity.to_bits(), grid.load.to_bits(), grid.powered.len() as u32]);
        numbers.extend(grid.powered.iter().map(|id| id.0));
    }
    numbers.push(workshop.scrapped.0.len() as u32);
    numbers.extend(workshop.scrapped.0.iter().flat_map(|stored| [stored.base.0, stored.count]));
    numbers
}

/// Lets the game read this into the data of a workbench.
fn load(game: &Game, workshop: &Workshop, data: Object) {
    *tape() = Tape { numbers: numbers(workshop), place: 0 };
    call!(game, 0x1_401f_8020, fn(usize, usize), data, loaded_save());
    let all = tape().numbers.len();
    assert_eq!(tape().place, all, "the game did not read everything");
    call!(game, 0x1_401f_8300, fn(usize), data);
}

/// Lets the game read this and write it again.
fn through_the_game(game: &Game, workshop: &Workshop) -> Vec<u32> {
    let data = room(0x58);
    call!(game, 0x1_400a_9190, fn(usize) -> usize, data);
    load(game, workshop, data);
    let save = empty_save();
    call!(game, 0x1_401f_7ef0, fn(usize, usize), data, save);
    saved_numbers(save)
}

fn assert_same(game: &Game, workshop: &Workshop) {
    let (network, stored) = restore(workshop, &Nothing);
    assert_eq!(numbers(&save(&network, &stored)), through_the_game(game, workshop), "{workshop:?}");
}

/// A settlement with some grids and some things that are stored.
fn made_up(random: &mut Random) -> Workshop {
    let mut next = 0;
    let grids = (0..random.below(4)).map(|number| {
        let thing = |random: &mut Random| FormId(0x0100_0800 + number * 0x100 + random.below(12));
        let wires = (0..1 + random.below(10)).map(|_| {
            next += 1;
            let wire = if random.below(4) == 0 { FormId(0) } else { FormId(0x0100_4000 + next) };
            Wire { ends: [thing(random), thing(random)], wire }
        });
        let wires: Vec<_> = wires.filter(|wire| wire.ends[0] != wire.ends[1]).collect();
        let mut powered: Vec<_> = (0..random.below(5)).map(|_| thing(random)).collect();
        powered.sort_unstable();
        powered.dedup();
        PowerGrid {
            wires: LongList(wires),
            capacity: random.below(40) as f32 * 0.5,
            load: random.below(40) as f32 * 0.5,
            powered,
        }
    });
    let grids = LongList(grids.collect());
    let scrapped = (0..random.below(6)).map(|base| Scrapped { base: FormId(0x900 + base), count: random.below(9) });
    Workshop { grids, scrapped: LongList(scrapped.collect()) }
}

#[test]
#[ignore = "needs the game's executable"]
fn settlements_come_out_of_saves_the_same() {
    let game = alone();
    for seed in 1..=500 {
        assert_same(&game, &made_up(&mut Random::new(seed)));
    }
}

#[test]
#[ignore = "needs the game's executable and saves"]
fn settlements_of_real_saves_stay_the_same() {
    let folder = env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), Into::into);
    let files = fs::read_dir(folder).unwrap().map(|file| file.unwrap().path());
    let game = alone();
    let (mut settlements, mut lines, mut stored) = (0, 0, 0);
    for path in files.filter(|path| path.extension().is_some_and(|extension| extension == "fos")) {
        let data = fs::read(&path).unwrap();
        let contents = Save::read(&data).unwrap();
        let ids = FormNumbers::new(contents.form_numbers.iter().copied().map(FormId).collect());
        for form in contents.changed_forms.iter().filter(|form| form.kind.tag().0 == *b"REFR") {
            let id = Reader::new(&form.form, &ids, form.layout).form().unwrap();
            let data = form.unpack().unwrap();
            let reader = Reader::new(&data, &ids, form.layout);
            let ChangedForm::Object(object) = ChangedForm::read(form.kind, id, form.changes, reader).unwrap() else {
                continue;
            };
            for extra in object.reference.extra.iter().flatten() {
                if let Extra::Workshop(workshop) = extra {
                    settlements += 1;
                    lines += workshop.grids.0.iter().map(|grid| grid.wires.0.len()).sum::<usize>();
                    stored += workshop.scrapped.0.len();
                    assert_same(&game, workshop);
                }
            }
        }
    }
    println!("{settlements} settlements, {lines} lines, {stored} kinds of stored things");
    assert!(settlements > 0, "no save has a settlement");
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_share_a_grid() {
    /// `HaveSharedPowerGrid` and `IsPowered`.
    const SHARE: usize = 0x1_401f_3ca0;
    const IS_POWERED: usize = 0x1_401f_2f60;
    let game = alone();
    let (mut shared, mut powered) = (0, 0);
    for seed in 1..=200 {
        let workshop = made_up(&mut Random::new(seed));
        let workbench = make_thing(&game, WORKSHOP, 0);
        load(&game, &workshop, add_settlement(&game, workbench));
        let (network, _) = restore(&workshop, &Nothing);
        let wires = workshop.grids.0.iter().flat_map(|grid| &grid.wires.0);
        let ids: BTreeSet<_> = wires.flat_map(|wire| wire.ends).chain([FormId(0x0100_2000)]).collect();
        let things: Vec<_> = ids.into_iter().map(|id| (id, make_thing(&game, id, 0))).collect();
        for &(_, thing) in &things {
            link(&game, thing, workbench, known_form(known::ITEM));
        }
        for &(id, thing) in &things {
            let has_power = network.is_powered(id, &Nothing);
            assert_eq!(has_power, call!(game, IS_POWERED, fn(Object) -> bool, thing), "{seed}: {id}");
            powered += usize::from(has_power);
            for &(other, second) in &things {
                let ours = network.share_grid(id, other);
                let theirs = call!(game, SHARE, fn(Object, Object) -> bool, thing, second);
                assert_eq!(ours, theirs, "{seed}: {id} and {other}");
                shared += usize::from(ours);
            }
        }
    }
    assert!(shared > 1_000 && powered > 100, "{shared} pairs share a grid, {powered} things have power");
}
