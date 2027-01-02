//! Worlds and cells of plugins that are made here, byte by byte.

use f4_formats::plugin::Header;
use f4_forms::{
    FormId, Forms, Link,
    cell::Cell,
    load_order::{Plugin, Slot},
    world::World,
};
use glam::{Vec2, Vec3};

use super::{
    FlightWish, Worldspace,
    cell::{
        CellNow,
        LandShown::{Hidden, Yes},
    },
    large::{LargeReferences, Overlap},
};
use crate::cell::CellState;

fn head(tag: &[u8; 4], size: usize, numbers: [u32; 4]) -> Vec<u8> {
    let numbers = numbers.into_iter().flat_map(u32::to_le_bytes);
    tag.iter().copied().chain((size as u32).to_le_bytes()).chain(numbers).collect()
}

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat()
}

fn numbers(tag: &[u8; 4], numbers: &[u32]) -> Vec<u8> {
    field(tag, &numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>())
}

fn floats(tag: &[u8; 4], values: &[f32]) -> Vec<u8> {
    numbers(tag, &values.iter().map(|value| value.to_bits()).collect::<Vec<_>>())
}

fn record(tag: &[u8; 4], id: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    const VERSION: u32 = 131;
    let data = fields.concat();
    [head(tag, data.len(), [0, id, 0, VERSION]), data].concat()
}

/// A group with records, of a type or of a world.
fn group(label: u32, kind: u32, records: &[Vec<u8>]) -> Vec<u8> {
    const HEAD: usize = 24;
    let records = records.concat();
    [head(b"GRUP", HEAD + records.len(), [label, kind, 0, 0]), records].concat()
}

const OUTER: u32 = 0x800;
const INNER: u32 = 0x801;
const SQUARE: u32 = 0x810;
const ROOM: u32 = 0x820;

/// A world that takes its land and its map from another one, with one square of land, and a room.
fn forms() -> Forms {
    const TAKES_LAND_AND_MAP: [u8; 2] = [0b101, 0];
    let outer = record(
        b"WRLD",
        OUTER,
        &[floats(b"DNAM", &[-700.0, 50.0]), field(b"ICON", b"outer.dds\0"), field(b"DATA", &[0])],
    );
    let bounds = [floats(b"NAM0", &[-8192.0, -8192.0]), floats(b"NAM9", &[8192.0, 16_384.0])].concat();
    let inner = record(
        b"WRLD",
        INNER,
        &[
            numbers(b"WNAM", &[OUTER]),
            field(b"PNAM", &TAKES_LAND_AND_MAP),
            floats(b"DNAM", &[1.0, 2.0]),
            floats(b"ONAM", &[2.0, 10.0, 20.0, 30.0]),
            bounds,
        ],
    );
    // Nothing is higher than 100 there, but for one part that is the third to the east and the first to the north.
    let mut steps = vec![0; 32 * 32];
    steps[2 * 32] = 3;
    let heights = [&100.0_f32.to_le_bytes()[..], &steps].concat();
    let square = record(
        b"CELL",
        SQUARE,
        &[field(b"DATA", &[2, 0]), numbers(b"XCLC", &[1, 0xffff_ffff, 0b10_0001]), field(b"MHDT", &heights)],
    );
    let room = record(b"CELL", ROOM, &[field(b"EDID", b"Vault\0"), field(b"DATA", &[3, 0])]);
    let data = [
        head(b"TES4", 0, [1, 0, 0, 131]),
        group(u32::from_le_bytes(*b"WRLD"), 0, &[outer, inner, group(INNER, 1, &[square])]),
        group(u32::from_le_bytes(*b"CELL"), 0, &[room]),
    ];
    let plugin =
        Plugin { name: "worlds.esm".into(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &data.concat(), None).unwrap();
    forms
}

fn world(id: u32, forms: &Forms) -> Worldspace<'_> {
    Worldspace::new(Link::<World>::new(FormId(id)), forms).unwrap()
}

#[test]
fn worlds_take_from_their_parents_what_they_say() {
    let forms = forms();
    let [outer, inner] = [OUTER, INNER].map(|id| world(id, &forms));
    assert_eq!((inner.land_height(), inner.water_height(), inner.map_image()), (-700.0, 50.0, Some("outer.dds")));
    // No world says which water it has.
    assert_eq!(inner.water(), Link::new(FormId(0x18)));
    let both = [OUTER, INNER].map(|id| Link::new(FormId(id)));
    assert_eq!([outer.on_same_map(), inner.on_same_map()], [both, both]);
}

#[test]
fn places_go_to_the_map_and_back() {
    let forms = forms();
    let inner = world(INNER, &forms);
    // Twice as far from the middle, which is 4096 units to the north, and moved.
    let on_map = inner.to_map(Vec3::new(100.0, 4196.0, 5.0));
    assert_eq!(on_map, Vec3::new(210.0, 4316.0, 40.0));
    assert_eq!(inner.from_map(on_map), Vec3::new(100.0, 4196.0, 5.0));
    assert_eq!(inner.corners(), [[-2, -2], [2, 4]]);
}

#[test]
fn one_flies_above_everything_around() {
    let forms = forms();
    let inner = world(INNER, &forms);
    let heights = [[4400.0, -4000.0], [4400.0, -3900.0], [9000.0, 0.0]].map(|place| inner.highest_at(place.into()));
    assert_eq!(heights, [Some(484.0), Some(100.0), None]);

    let place = Vec3::new(4600.0, -3700.0, 0.0);
    let height = |radius| inner.flight_height(place, radius, |_| None);
    assert_eq!((height(1.0).height, height(300.0).height), (100.0, 484.0));
    assert!(height(300.0).is_known && !height(600.0).is_known);
    assert_eq!(inner.flight_height(place, 1.0, |_| Some(900.0)).height, 900.0);

    let wish = FlightWish { radius: 10.0, distance: [0.0, 200.0], ceiling: 120.0 };
    let places = inner.flight_places(place, &wish, |_| None);
    assert!(places.len() > 4 && places.iter().all(|place| place.z == 110.0), "{places:?}");
    let lowest = FlightWish { ceiling: 110.0, ..wish };
    assert_eq!(inner.flight_places(place, &lowest, |_| None), places);
    let low = FlightWish { ceiling: 109.0, ..wish };
    assert_eq!(inner.flight_places(place, &low, |_| None), []);
}

#[test]
fn a_cell_knows_what_is_hidden_and_how_far_it_is() {
    let forms = forms();
    let cell = CellNow::new(forms.cells.get(FormId(SQUARE)).unwrap(), None, &forms);
    assert_eq!((cell.name(), cell.water_height()), ("Wilderness", Some(50.0)));
    assert_eq!(cell.description(), "'Wilderness' (00000810) (1, -1) in WorldSpace '' (00000801)");
    assert_eq!([0, 1, 2, 3].map(|quarter| cell.land_shown(quarter)), [Hidden, Yes, Yes, Yes]);
    assert_eq!(cell.land_shown_at(Vec2::new(4100.0, -4000.0)), Hidden);
    // 100 to the east; the original has -4196 for this one. Then 30 and 40 to the south-west, and inside.
    let places = [[8292.0, -9.0], [4066.0, -4136.0], [5000.0, -9.0]];
    assert_eq!(places.map(|place| cell.distance(place.into())), [100.0, 50.0, 0.0]);
    assert_eq!(places.map(|place| cell.contains(place.into())), [false, false, true]);

    let room = forms.cells.get(FormId(ROOM)).unwrap();
    let now = CellNow::new(room, None, &forms);
    assert_eq!((now.description(), now.water_height()), ("'Vault' (00000820)".to_owned(), None));
}

#[test]
fn travel_has_to_be_allowed_in_rooms_and_forbidden_elsewhere() {
    let forms = forms();
    for (id, usual) in [(ROOM, false), (SQUARE, true)] {
        let form = forms.cells.get(FormId(id)).unwrap();
        let mut state = CellState::new(&form.data);
        assert_eq!(CellNow::new(form, Some(&state), &forms).allows_travel(), usual);
        state.set_travel(!usual);
        assert_eq!(CellNow::new(form, Some(&state), &forms).allows_travel(), !usual);
        state.set_travel(usual);
        assert_eq!(state.flags & !Cell::HAS_WATER, CellState::new(&form.data).flags & !Cell::HAS_WATER);
    }
}

#[test]
fn a_bridge_is_there_while_one_of_its_squares_is() {
    let forms = forms();
    let bridge = FormId(0x900);
    let (world, here) = (Link::<World>::new(FormId(INNER)), [1, -1]);
    let mut large = LargeReferences::new(&forms);
    // Its middle is in a square without a record, which nobody asks about.
    large.add(bridge, world, Vec2::new(4000.0, -100.0), 200.0, &forms);
    let overlap = Overlap { reference: bridge, home: [0, -1] };
    assert_eq!((large.reaching((world, here)), large.reaching((world, [0, -1]))), (&[overlap][..], &[][..]));

    let is_shown = |large: &LargeReferences, is_near, is_joined| large.is_shown(bridge, |_| is_near, |_| is_joined);
    assert!(!is_shown(&large, true, false));
    assert_eq!(large.hold((world, here), &forms), [overlap]);
    assert_eq!(large.hold((world, here), &forms), []);
    assert!(is_shown(&large, true, false) && !is_shown(&large, false, false) && !is_shown(&large, true, true));
    assert_eq!(large.let_go((world, here)), [bridge]);
    assert_eq!(large.let_go((world, here)), []);
    assert!(!is_shown(&large, true, false));
}
