//! What becomes of things when that on which they stood is gone.

use f4_core::random::Random;
use f4_gameplay::settlement::placing::{Fall, Footing, Item, Kind, Loose, Purpose, Rules, Unsupported, wait_to_fall};
use glam::Vec3;

use crate::{
    frames::{handle, look},
    grounds::{Both, begins_inside, surround},
    items::{self, has_same_sides, vary},
    original::{Object, array, call, read, room, write},
    stage::{known, prepare},
    world::{MISSING, PARTS, load},
};

/// Where the game keeps what will fall, and which things of the world can be scrapped.
mod at {
    pub const WAITING: usize = 0x1_458e_0798;
    pub const SCRAP: usize = 0x1_436d_bd78;
    pub const SIZE: usize = 0x0c;
    pub const END: usize = 0x18;
    pub const TABLE: usize = 0x28;
}

/// Lets the game know which base can be scrapped.
fn set_scrap(base: Option<u32>) {
    const NEXT: usize = 8;
    let end = room(0x10);
    let table = room(0x10);
    if let Some(base) = base {
        write(table, 0, base);
        write(table, NEXT, end);
    }
    write(at::SCRAP, at::SIZE, 1_u32);
    write(at::SCRAP, at::END, end);
    write(at::SCRAP, at::TABLE, table);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn what_has_lost_its_support_has_the_same_fate() {
    const BASE: usize = 0xe0;
    const ID: usize = 0x14;
    const KIND: usize = 0x1a;
    let mut parts = load(&PARTS[..2]);
    let game = prepare();
    let mut seen = [0; 5];
    for case in 0..16 {
        let is = |bit: u32| case & 1 << bit != 0;
        let mut both = Both::new(&game);
        parts[0].traits.stacks_when_snapped = is(2);
        both.add(&parts[1], Vec3::ZERO, 0.0, false);
        both.add(&parts[0], Vec3::Z * 100.0, 0.0, false);
        let thing = both.placed[1].reference;
        let base: Object = read(thing, BASE);
        if is(0) {
            write(base, KIND, MISSING);
        }
        write(base, ID, 0x900 + case);
        set_scrap(is(1).then_some(0x900 + case));
        if is(3) {
            both.stage.set_buildable(thing);
        }
        both.stage.link(thing, both.placed[0].reference, known::STANDS_ON);
        both.stage.take_fates();
        write(at::WAITING, 0x10, 0_u32);
        call!(&game, 0x1_4020_e870, fn(Object, Object), both.stage.view, thing);
        let ours =
            Unsupported { is_carryable: is(0), is_scrap: is(1), stacks_when_snapped: is(2), is_built: is(3) }.fate();
        let waiting: Vec<u32> = array(at::WAITING, 0);
        let theirs = match both.stage.take_fates()[..] {
            [] if waiting.is_empty() => Loose::Free,
            [] => {
                assert_eq!(waiting, [handle(&both.stage, thing)]);
                Loose::Falls
            }
            [(other, fate)] => {
                assert_eq!(other, thing);
                fate
            }
            _ => panic!("more than one thing happened"),
        };
        assert_eq!(ours, theirs, "{case}");
        assert_eq!(both.stage.linked(thing, known::STANDS_ON), 0);
        seen[ours as usize] += 1;
    }
    set_scrap(None);
    write(at::WAITING, 0x10, 0_u32);
    assert!(seen.iter().all(|&count| count > 0), "{seen:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn things_fall_to_the_same_places() {
    let mut random = Random::new(13);
    let parts = load(&PARTS);
    let game = prepare();
    let rules: Rules = game.settings(0);
    let (mut different, mut stored, mut fallen, mut linked, mut inside, mut others) = (0, 0, 0, 0, 0, Vec::new());
    for scene in 0..120 {
        let mut both = Both::new(&game);
        surround(&mut both, &parts, &mut random);
        both.look(look(Vec3::new(0.0, -500.0, 200.0), 0.0, 0.0));
        let mut what = Vec::new();
        for _ in 0..4 {
            let mut one = parts[random.below(parts.len() as u32) as usize].clone();
            if random.below(2) == 0 {
                // Only what is no part of a building belongs to what it stands on.
                one.remove_points();
            }
            vary(&mut one, &mut random);
            if random.below(2) == 0 {
                one.traits.hangs = false;
                one.set_facing(None);
            }
            one.kind = if random.below(5) == 0 { Kind::Plant } else { Kind::Solid { is_stackable: true } };
            let place =
                Vec3::new(random.signed_unit() * 100.0, random.signed_unit() * 100.0, random.between(30.0, 400.0));
            both.add(&one, place, random.between(0.0, 6.0), false);
            what.push(one);
        }
        for (number, thing) in both.ours.things.iter_mut().enumerate() {
            if random.below(3) > 0 {
                both.stage.set_buildable(both.placed[number].reference);
                thing.is_buildable = true;
            }
        }
        let first = both.placed.len() - what.len();
        write(at::WAITING, 0x10, 0_u32);
        let mut waiting = Vec::new();
        for _ in 0..6 {
            let thing = first + random.below(what.len() as u32) as usize;
            // The game adds a thing again if it is there already, and lets it fall twice.
            if !waiting.iter().any(|(other, _)| *other == thing) {
                call!(&game, 0x1_4020_e5d0, fn(Object), both.placed[thing].reference);
            }
            wait_to_fall(&mut waiting, thing, both.placed[thing].place().z);
        }
        let order: Vec<u32> = array(at::WAITING, 0);
        let ours: Vec<u32> =
            waiting.iter().map(|(thing, _)| handle(&both.stage, both.placed[*thing].reference)).collect();
        assert_eq!(ours, order, "{scene}");
        let before: Vec<_> = both.placed.iter().map(crate::stage::Placed::transform).collect();
        let data: Vec<_> = both.placed.iter().map(|placed| items::take(&both.stage, placed)).collect();
        both.stage.take_fates();
        call!(&game, 0x1_4020_fc00, fn(Object), both.stage.view);
        let fates = both.stage.take_fates();
        for (thing, _) in waiting {
            let what = &what[thing - first];
            let points = what.points();
            let item = Item::new(&what.when_taken(&points, before[thing]), &rules);
            if !has_same_sides(&item, data[thing]) {
                different += 1;
                continue;
            }
            let placed = &both.placed[thing];
            let on = both.number(both.stage.linked(placed.reference, known::STANDS_ON));
            let ours = Fall::of(&both.ours, thing, &item, &before[thing], what.kind == Kind::Plant, &rules);
            let is_stored = fates.contains(&(placed.reference, Loose::Stored));
            let is_same = match ours {
                Fall::Stored => is_stored,
                Fall::To { place, on: own } => !is_stored && place.abs_diff_eq(placed.place(), 0.3) && own == on,
            };
            stored += usize::from(is_stored);
            fallen += usize::from(placed.place() != before[thing].translation);
            linked += usize::from(on.is_some());
            if !is_same {
                let purpose = Purpose::Fall(thing);
                let footing = Footing::find(&both.ours, &item, &before[thing], purpose, f32::MAX, &rules);
                if begins_inside(&both, &item, &before[thing], &footing, true, 0.0) {
                    inside += 1;
                } else {
                    others.push(format!(
                        "{scene} {}: {ours:?}, theirs {is_stored} {} {on:?}",
                        what.name,
                        placed.place()
                    ));
                }
            }
        }
    }
    println!(
        "{different} different, {stored} stored, {fallen} fallen, {linked} linked, {inside} inside, {} others",
        others.len()
    );
    others.iter().take(8).for_each(|other| println!("{other}"));
    assert!(stored > 20 && fallen > 50 && linked > 5);
    assert!(others.len() * 40 <= fallen, "{} others", others.len());
}
