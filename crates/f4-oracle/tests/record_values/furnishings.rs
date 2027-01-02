//! Doors, containers and movable statics, and what containers and idle markers have in them.

use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType,
    furnishing::{Container, Door, IdleAnimations, MovableStatic},
    item::{ContainedItem, Contents},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special,
    actor_values::same_properties,
    compare, field,
    labels::{make_labels, same_keywords},
    linked::number_of,
    models::{same_destructible, same_swapped_model},
    parts::same_object,
    raw, raw_all, read, shown, text,
};

pub const SPECIAL: Special = Special::NONE;

/// Compares the contents of something with those at an address of the game.
pub fn same_contents(ours: &Contents, address: usize) {
    let theirs = GameForm { address };
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let places = GameForm { address: theirs.get(8) };
        let items = (0..theirs.get::<u32>(0x10) as usize).map(|place| places.get::<usize>(place * 8));
        let mut items: Vec<_> = items
            .filter(|&address| address != 0)
            .map(|address| {
                let item = GameForm { address };
                let owner = GameForm { address: item.get(0x10) };
                let owner = (owner.address != 0).then(|| (owner.get(0), owner.get::<u32>(8), owner.get::<u32>(0x10)));
                (number_of(item.get(8)), item.get::<i32>(0), owner)
            })
            .collect();
        let owner = |item: &ContainedItem| {
            item.ownership.map(|owner| (raw(owner.owner), owner.condition, owner.health.to_bits()))
        };
        let our_items = ours.items.iter().map(|item| (raw(item.item), item.count, owner(item)));
        let mut ours: Vec<_> = our_items.collect();
        // If there are more items than the field before them says, the original puts the others in front.
        ours.sort();
        items.sort();
        assert_eq!(ours, items);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn furnishings_mean_the_same() {
    make_labels();
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let texts = [b"FULL", b"MODL", b"MODT", b"KSIZ", b"DMDL", b"DMDT", b"DSTA", b"ONAM", b"CNAM"];
    compare::<Door>(&texts, &[b"BNAM", b"TNAM", b"TNAM", b"MODC", b"STCP"], false, |ours, theirs| unsafe {
        same_object(ours, theirs);
        let data = &ours.data;
        assert_eq!(shown(&data.title), text(theirs, 0x70));
        same_swapped_model(&data.model, theirs, 0x78);
        same_destructible(&data.destructible, theirs, 0xb8);
        same_keywords(&data.keywords, theirs, 0xd0);
        assert_eq!(raw(data.terminal), theirs.get::<u64>(0xf8));
        assert_eq!([shown(&data.open_text), shown(&data.close_text)], [text(theirs, 0x108), text(theirs, 0x110)]);
        let sounds = [raw(data.open_sound), raw(data.close_sound), raw(data.loop_sound)];
        assert_eq!(sounds, theirs.get::<[u64; 3]>(0x118));
        assert_eq!(data.flags, theirs.get::<u8>(0x130));
        assert_eq!(raw_all(&data.destinations), theirs.array::<u64>(0x138));
    });

    let same_container = |ours: &Form<Container>, theirs: &GameForm| unsafe {
        same_object(ours, theirs);
        let data = &ours.data;
        same_contents(&data.contents, theirs.address + 0x68);
        assert_eq!(shown(&data.title), text(theirs, 0x88));
        same_swapped_model(&data.model, theirs, 0x90);
        assert_eq!((data.weight.to_bits(), data.flags), (theirs.get(0xd8), theirs.get(0x149)));
        same_destructible(&data.destructible, theirs, 0xe0);
        same_keywords(&data.keywords, theirs, 0xf8);
        assert_eq!(raw(data.location_type), theirs.get::<u64>(0x120));
        same_properties(&data.properties, theirs, 0x130);
        assert_eq!(raw(data.terminal), theirs.get::<u64>(0x140));
        let links = [raw(data.open_sound), raw(data.close_sound), raw(data.take_all_sound), raw(data.only)];
        assert_eq!(links, theirs.get::<[u64; 4]>(0x150));
    };
    let texts = [b"FULL", b"MODL", b"MODT", b"KSIZ", b"DMDL", b"DMDT", b"DSTA", b"COCT"];
    compare(&texts, &[b"MODC", b"STCP"], false, same_container);
    // Items with owners, of which the owner's containers have none.
    let item = |number: u8| field(Tag(*b"CNTO"), &[number, 0, 0, 0, 5, 0, 0, 0]);
    let owner = |number: u8| field(Tag(*b"COED"), &[number, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0x3f]);
    let data = [owner(1), item(2), owner(3), owner(4), item(5), item(6), owner(7)].concat();
    let theirs = game().load_form(Container::TAG, 131, &data);
    same_container(&read(131, &data, None), &theirs);

    let texts = [b"FULL", b"MODL", b"MODT", b"KSIZ", b"DMDL", b"DMDT", b"DSTA"];
    compare::<MovableStatic>(&texts, &[b"MODC", b"STCP"], false, |ours, theirs| unsafe {
        same_object(ours, theirs);
        let data = &ours.data;
        same_swapped_model(&data.model, theirs, 0x68);
        same_properties(&data.properties, theirs, 0xb0);
        same_destructible(&data.destructible, theirs, 0xe8);
        same_keywords(&data.keywords, theirs, 0xf8);
        assert_eq!((raw(data.sound), data.flags), (theirs.get(0x118), theirs.get(0x120)));
    });
}

/// Compares with a `BGSIdleCollection`.
pub fn same_idles(ours: &IdleAnimations, address: usize) {
    let theirs = GameForm { address };
    // SAFETY: the places and types are those of the original's class.
    unsafe {
        let count = theirs.get::<u8>(9);
        assert_eq!((ours.flags, ours.list.len()), (theirs.get(8), count.into()));
        let list = GameForm { address: theirs.get(0x10) };
        let list: Vec<u64> = (0..count).map(|place| list.get(usize::from(place) * 8)).collect();
        assert_eq!((raw_all(&ours.list), ours.wait.to_bits()), (list, theirs.get(0x18)));
    }
}
