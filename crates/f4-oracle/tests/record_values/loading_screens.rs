//! Loading screens, collections of statics and talking activators.

use std::collections::BTreeMap;

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{
    Form,
    activator::TalkingActivator,
    furnishing::{Placement, StaticCollection},
    message::{LoadingModel, LoadingScreen},
};
use f4_oracle::records::GameForm;

use crate::{
    Special, compare, compare_one,
    conditions::{conditions, same_conditions},
    field,
    labels::make_labels,
    linked, map_entries,
    models::{same_path, same_swapped_model},
    navigation::register_cells_and_doors,
    parts::same_object,
    raw, shown, text,
    usable::{USABLE_TEXTS, same_activator},
};

pub const SPECIAL: Special = Special::NONE;

fn same_loading_screen(ours: &Form<LoadingScreen>, theirs: &GameForm) {
    let ours = &ours.data;
    assert_eq!(shown(&ours.text), text(theirs, 0x30));
    same_conditions(&ours.conditions, &conditions(theirs, 0x20));
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let theirs = GameForm { address: theirs.get(0x28) };
        assert_eq!(ours.model.is_some(), theirs.address != 0);
        let Some(LoadingModel { object, rotation, camera_path, transform, zoom }) = &ours.model else { return };
        assert_eq!((raw(*object), *rotation), (theirs.get(0), theirs.get(8)));
        same_path(camera_path, &theirs, 0x18);
        assert_eq!((raw(*transform), zoom.map(f32::to_bits)), (theirs.get(0x40), theirs.get(0x48)));
    }
}

fn same_collection(ours: &Form<StaticCollection>, theirs: &GameForm) {
    let id = ours.id;
    let mut ours = ours.data.clone();
    if linked::is_linked() {
        // The plugin of the test has no name.
        ours.model.model.path = Some(StaticCollection::file("", id));
    }
    same_swapped_model(&ours.model, theirs, 0x68);
    // SAFETY: the places and types are those of the original's classes.
    let theirs: BTreeMap<u64, Vec<[u32; 7]>> = unsafe {
        let map: usize = theirs.get(0xa8);
        let entries = if map == 0 { Vec::new() } else { map_entries(map, 0x10) };
        let placements = |entry: &GameForm| {
            // The list has the items themselves and not their addresses, the last one first.
            let first = Some(GameForm { address: entry.get(8) });
            let nodes = std::iter::successors(first, |node| {
                Some(GameForm { address: node.get(0x20) }).filter(|node| node.address != 0)
            });
            let mut placements: Vec<[u32; 7]> = nodes.map(|node| node.get(0)).collect();
            placements.reverse();
            placements
        };
        entries.iter().map(|entry| (entry.get(0), placements(entry))).collect()
    };
    let ours = ours.objects.iter().map(|(object, placements)| {
        let placements = placements.iter().map(|Placement { position: [x, y, z], angles: [a, b, c], scale }| {
            [x, y, z, a, b, c, scale].map(|number| number.to_bits())
        });
        (raw(Some(*object)), placements.collect())
    });
    assert_eq!(ours.collect::<BTreeMap<_, _>>(), theirs);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn loading_screens_and_collections_mean_the_same() {
    let texts = [b"DESC", b"CTDA", b"CIS1", b"CIS2", b"MOD2"];
    compare::<LoadingScreen>(&texts, &[b"NNAM"], false, same_loading_screen);
    for data in [
        field(Tag(*b"MOD2"), b"Path.nif\0"),
        field(Tag(*b"MOD2"), b""),
        field(Tag(*b"ONAM"), &[1, 0, 2, 0]),
        field(Tag(*b"TNAM"), &[1; 4]),
        field(Tag(*b"ZNAM"), &[1; 8]),
    ] {
        compare_one(131, &data, same_loading_screen);
    }
    compare::<StaticCollection>(&[b"FULL", b"MODL", b"MODT"], &[b"MODD"], false, same_collection);
    let mut random = Random::new(1);
    for _ in 0..2000 {
        let mut data = Vec::new();
        for _ in 0..random.below(8) {
            data.extend(if random.below(2) == 0 {
                field(Tag(*b"ONAM"), &random.below(4).to_le_bytes())
            } else {
                let numbers = (0..random.below(20)).flat_map(|_| random.below(1000).to_le_bytes());
                field(Tag(*b"DATA"), &numbers.collect::<Vec<_>>())
            });
        }
        compare_one(131, &data, same_collection);
    }

    make_labels();
    register_cells_and_doors();
    // SAFETY: the places and types are those of the original's classes.
    compare::<TalkingActivator>(&USABLE_TEXTS, &[b"MODC"], false, |ours, theirs| unsafe {
        same_object(ours, theirs);
        same_activator(&ours.data.activator, theirs);
        assert_eq!(raw(ours.data.voice), theirs.get::<u64>(0x150));
    });
}
