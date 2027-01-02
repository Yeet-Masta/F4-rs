//! Things to carry: miscellaneous ones, keys, books and holotapes.

use f4_formats::plugin::Tag;
use f4_forms::{
    Any, Form, FormType, Link,
    item::{Book, Content, Holotape, ItemSounds, Key, MiscItem, Teaches},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare, field,
    labels::{make_labels, same_keywords},
    models::{same_destructible, same_model, same_swapped_model},
    raw, read, shown, text,
};

pub const SPECIAL: Special = Special { least_version, ..Special::NONE };

fn least_version(tag: Tag) -> u16 {
    match &tag.0 {
        b"BOOK" => 62,
        _ => 0,
    }
}

/// Compares an item with an object that has its last parts from `rest` on.
fn same_item(ours: &f4_forms::item::Item, theirs: &GameForm, rest: usize) {
    // SAFETY: the places and types are those of `TESObjectMISC` and `TESObjectBOOK`.
    unsafe {
        assert_eq!(shown(&ours.title), text(theirs, 0x70));
        same_swapped_model(&ours.model, theirs, 0x78);
        assert_eq!((ours.worth.price, ours.worth.weight.to_bits()), (theirs.get(0xd0), theirs.get(0xe0)));
        same_destructible(&ours.destructible, theirs, rest);
        let ItemSounds { pick_up, put_down } = ours.sounds;
        assert_eq!([raw(pick_up), raw(put_down)], theirs.get::<[u64; 2]>(rest + 0x30));
        same_keywords(&ours.keywords, theirs, rest + 0x40);
        assert_eq!(raw(ours.found_message), theirs.get::<u64>(rest + 0x68));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn items_mean_the_same() {
    make_labels();
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_misc = |ours: &MiscItem, theirs: &GameForm| unsafe {
        same_item(&ours.item, theirs, 0xe8);
        let components = GameForm { address: theirs.get(0x158) };
        let components = if components.address == 0 { Vec::new() } else { components.array::<[u64; 2]>(0) };
        let our_components: Vec<_> =
            ours.components.iter().map(|&(link, n)| [u64::from(link.id.0), n.into()]).collect();
        assert_eq!(our_components, components.iter().map(|&[link, n]| [link, n as u32 as u64]).collect::<Vec<_>>());
        let order = GameForm { address: theirs.get(0x160) };
        assert_eq!(ours.component_order.is_empty(), order.address == 0);
        for (place, &our_place) in ours.component_order.iter().enumerate() {
            // The game writes 0 over the last one if there are more of them than components.
            let is_last = place + 1 == ours.components.len();
            let theirs = order.get::<u8>(place);
            assert!(our_place == theirs || is_last && theirs == 0, "{place}: {our_place} {theirs}");
        }
    };
    let texts = [b"FULL", b"MODL", b"MODT", b"KSIZ", b"DMDL", b"DMDT", b"DSTA"];
    compare::<MiscItem>(&texts, &[b"MODC"], false, |ours, theirs| same_misc(&ours.data, theirs));
    compare::<Key>(&texts, &[b"FIMD"], false, |ours, theirs| same_misc(&ours.data.0, theirs));

    let texts = [b"FULL", b"MODL", b"MODT", b"KSIZ", b"DESC", b"CNAM"];
    compare::<Book>(&texts, &[b"MODC"], false, |ours, theirs| unsafe {
        let data = &ours.data;
        same_item(&data.item, theirs, 0x100);
        // The game keeps where a description is in the file, not the text.
        let (kind, link) = match data.teaches {
            Teaches::Nothing => (0, 0),
            Teaches::Spell(link) => (4, raw(link)),
            Teaches::Value(link) => (1, raw(link)),
            Teaches::Perk(link) => (16, raw(link)),
        };
        assert_eq!((data.flags, link), (theirs.get(0x170), theirs.get(0x178)));
        assert_eq!(data.flags & kind, kind);
        assert_eq!(data.text_offset, theirs.get::<[u32; 2]>(0x180));
        assert_eq!(raw(data.menu_model), theirs.get::<u64>(0x188));
    });

    let texts = [b"FULL", b"MODL", b"MODT", b"PNAM", b"DNAM"];
    let same_holotape = |ours: &Form<Holotape>, theirs: &GameForm| unsafe {
        let data = &ours.data;
        assert_eq!((data.worth.weight.to_bits(), data.worth.price), (theirs.get(0x70), theirs.get(0x80)));
        same_model(&data.model, theirs, 0x88);
        assert_eq!(shown(&data.title), text(theirs, 0xc0));
        let ItemSounds { pick_up, put_down } = data.sounds;
        assert_eq!([raw(pick_up), raw(put_down)], theirs.get::<[u64; 2]>(0xe0));
        // The game reads the last two as numbers of the first plugin. It never looks for their forms.
        let number = |link: Option<Link<Any>>| link.map_or(0, |link| u64::from(link.id.0 & 0xff_ffff));
        let (kind, link, file) = match &data.content {
            Content::Sound(sound) => (0, raw(*sound), ""),
            Content::Scene(scene) => (1, number(*scene), ""),
            Content::Program(file) => (2, 0, &**file),
            Content::Terminal(terminal) => (3, number(*terminal), ""),
            Content::Unknown(kind) => (*kind, 0, ""),
        };
        let their_link = theirs.get::<u64>(0xf8);
        let their_link = if matches!(kind, 1 | 3) { their_link & 0xff_ffff } else { their_link };
        assert_eq!((kind, link), (theirs.get(0x100), their_link));
        assert!(file.eq_ignore_ascii_case(&text(theirs, 0xf0)), "{file}");
    };
    compare::<Holotape>(&texts, &[], false, same_holotape);
    // Each kind with a number and a file.
    for kind in 0..6 {
        let data = [
            field(Tag(*b"DATA"), &[1; 8]),
            field(Tag(*b"DNAM"), &[kind]),
            field(Tag(*b"SNAM"), &[9, 9, 9, 0]),
            field(Tag(*b"PNAM"), b"Game.swf\0"),
        ];
        for data in [&data[..], &data[1..], &data[2..]].map(<[_]>::concat) {
            let theirs = game().load_form(Holotape::TAG, 131, &data);
            same_holotape(&read(131, &data, None), &theirs);
        }
    }
}
