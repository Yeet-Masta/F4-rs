//! Parts of heads, messages and idle markers.

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{Form, FormType, furnishing::IdleMarker, head::HeadPart, message::Message};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare, compare_one,
    conditions::{conditions, same_conditions},
    field,
    furnishings::same_idles,
    labels::{make_labels, same_keywords},
    linked, list,
    models::{same_model, same_path, same_swapped_model},
    raw, raw_all, read, shown, text,
};

pub const SPECIAL: Special = Special::NONE;

fn same_head_part(ours: &Form<HeadPart>, theirs: &GameForm) {
    let ours = &ours.data;
    assert_eq!(shown(&ours.title), text(theirs, 0x28));
    same_swapped_model(&ours.model, theirs, 0x30);
    // SAFETY: the places and types are those of `BGSHeadPart`.
    unsafe {
        assert_eq!((ours.flags, ours.kind), (theirs.get(0x70), theirs.get(0x74)));
        assert_eq!(raw_all(&ours.extra_parts), theirs.array::<u64>(0x78));
        assert_eq!(raw(ours.textures), theirs.get::<u64>(0x90));
        assert_eq!([raw(ours.color), raw(ours.races)], theirs.get::<[u64; 2]>(0x158));
    }
    for (place, shape) in ours.shapes.iter().enumerate() {
        same_path(shape, theirs, 0xd0 + place * 0x30);
    }
    same_conditions(&ours.conditions, &conditions(theirs, 0x168));
}

fn same_message(ours: &Form<Message>, theirs: &GameForm) {
    let ours = &ours.data;
    let texts = [&ours.title, &ours.short_title, &ours.film].map(shown);
    assert_eq!(texts, [text(theirs, 0x28), text(theirs, 0x70), text(theirs, 0x68)]);
    // SAFETY: the places and types are those of `BGSMessage`.
    unsafe {
        assert_eq!(ours.text.is_some(), theirs.get::<u32>(0x3c) != 0);
        assert_eq!([raw(ours.icon), raw(ours.quest)], theirs.get::<[u64; 2]>(0x48));
        assert_eq!([ours.flags, ours.time], theirs.get::<[u32; 2]>(0x78));
    }
    let buttons = list(theirs, 0x58);
    assert_eq!(ours.buttons.len(), buttons.len());
    for (ours, theirs) in ours.buttons.iter().zip(&buttons) {
        assert_eq!(ours.text, text(theirs, 0));
        same_conditions(&ours.conditions, &conditions(theirs, 8));
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn head_parts_messages_and_markers_mean_the_same() {
    let texts = [b"FULL", b"MODL", b"MODT", b"NAM0", b"NAM1", b"CTDA", b"CIS1", b"CIS2"];
    compare::<HeadPart>(&texts, &[b"MODS", b"MODC", b"MODD", b"CNAM"], false, same_head_part);
    // The number of the last shape is forgotten when another record replaces the form.
    let shape = field(Tag(*b"NAM1"), b"Shape.tri\0");
    let data = [&field(Tag(*b"NAM0"), &[2, 0, 0, 0])[..], &shape].concat();
    let theirs = game().load_form(HeadPart::TAG, 131, &data);
    let ours = read(131, &data, None);
    same_head_part(&ours, &theirs);
    game().load_form_again(&theirs, HeadPart::TAG, 131, &shape);
    same_head_part(&read(131, &shape, Some(&ours)), &theirs);
    let texts = [b"FULL", b"DESC", b"NNAM", b"SNAM", b"ITXT", b"CTDA", b"CIS1", b"CIS2"];
    compare::<Message>(&texts, &[], false, same_message);
    // SAFETY, for all of these: the places and types are those of the original's classes.
    let same_marker = |ours: &Form<IdleMarker>, theirs: &GameForm| unsafe {
        let mut ours = ours.data.clone();
        if linked::is_linked() {
            // Only the setting `bLoadMarkers` shows it, so the port does without.
            ours.model.path.get_or_insert_with(|| "marker_idle.nif".to_owned());
        }
        same_keywords(&ours.keywords, theirs, 0x68);
        same_model(&ours.model, theirs, 0x88);
        same_idles(&ours.animations, theirs.address + 0xb8);
        assert_eq!([raw(ours.archetype), raw(ours.flavor)], theirs.get::<[u64; 2]>(0xd8));
    };
    make_labels();
    let texts = [b"MODL", b"MODT", b"KSIZ", b"KWDA", b"IDLC"];
    compare::<IdleMarker>(&texts, &[b"PNAM"], false, same_marker);
    let mut random = Random::new(1);
    for _ in 0..2000 {
        let mut data = Vec::new();
        for _ in 0..random.below(5) {
            let count = random.below(3);
            let animations: Vec<u8> = (0..count).flat_map(|_| random.below(1000).to_le_bytes()).collect();
            data.extend(match random.below(3) {
                0 => field(Tag(*b"IDLC"), &[count as u8]),
                1 => field(Tag(*b"IDLC"), &(count + random.below(2) * 0x100).to_le_bytes()),
                _ => field(Tag(*b"IDLA"), &animations),
            });
        }
        compare_one(131, &data, same_marker);
    }
}
