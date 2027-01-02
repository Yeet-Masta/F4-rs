//! Which animations somebody walks with, by records that are made here.

use f4_formats::plugin::Header;
use f4_forms::{
    FormId, Forms, Link,
    keyword::Keywords,
    load_order::{Plugin, Slot},
    person::Person,
};

use super::{field, record, top_group};
use crate::body::{Body, NoBody, movement};

const WALKER: u32 = 0x900;
const GUEST: u32 = 0x901;
const STONE: u32 = 0x902;
const SCARED: u32 = 0xa00;
const SWIMMER: u32 = 0xa01;

/// A set of animations for who has these labels.
fn set(graph: &str, labels: &[u32], [role, flags]: [u16; 2]) -> Vec<u8> {
    let labels = labels.iter().map(|label| field(b"SAKD", &label.to_le_bytes()));
    let text = |text: &str| [text.as_bytes(), &[0]].concat();
    let end = [role, flags].map(u16::to_le_bytes);
    let fields = [
        field(b"SGNM", &text(graph)),
        field(b"SAPT", &text("Near")),
        field(b"SAPT", &text("Far")),
        field(b"SRAF", end.as_flattened()),
    ];
    labels.chain(fields).collect::<Vec<_>>().concat()
}

fn forms() -> Forms {
    const MOVEMENT: u16 = 0;
    const WEAPON: u16 = 1;
    const FIRST_PERSON: u16 = 1;
    let sets = [
        set("Weapon", &[], [WEAPON, 0]),
        set("Eyes", &[SCARED], [MOVEMENT, FIRST_PERSON]),
        set("Usual", &[], [MOVEMENT, 0]),
        set("Scared", &[SCARED], [MOVEMENT, 0]),
        set("Wet", &[SCARED, SWIMMER], [MOVEMENT, 0]),
    ];
    let races = [
        record(b"RACE", WALKER, &sets),
        // It has what the other one has, and nothing of its own.
        record(b"RACE", GUEST, &[field(b"SRAC", &WALKER.to_le_bytes()), set("Own", &[], [MOVEMENT, 0])]),
        record(b"RACE", STONE, &[]),
    ];
    let contents = [
        record(b"TES4", 0, &[]),
        top_group(b"KYWD", &[record(b"KYWD", SCARED, &[]), record(b"KYWD", SWIMMER, &[])]),
        top_group(b"RACE", &races),
    ];
    let header = Header { master: true, ..Header::default() };
    let plugin = Plugin { name: "Made.esm".to_owned(), header, slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &contents.concat(), None).unwrap();
    forms
}

#[test]
fn labels_decide_how_somebody_walks() {
    let forms = forms();
    let graph = |race, labels: &[u32]| {
        let labels = labels.iter().map(|&label| Link::new(FormId(label))).collect();
        let race = Some(Link::new(FormId(race)));
        let set = movement::of(&Person { race, keywords: Keywords(labels), ..Person::default() }, &forms)?;
        assert_eq!(set.folders, ["Near", "Far"]);
        Some(set.behavior.to_string())
    };
    for race in [WALKER, GUEST] {
        assert_eq!(graph(race, &[]).as_deref(), Some("Usual"));
        assert_eq!(graph(race, &[SCARED]).as_deref(), Some("Scared"));
        assert_eq!(graph(race, &[SWIMMER, SCARED]).as_deref(), Some("Wet"));
    }
    assert_eq!(graph(STONE, &[SCARED]), None);
}

#[test]
fn a_game_without_files_says_that_nobody_is_there() {
    let play = super::Play::at(2000.0);
    assert!(matches!(play.game.body, Err(NoBody::Unknown)), "{:?}", play.game.body.as_ref().map(Body::pose));
}
