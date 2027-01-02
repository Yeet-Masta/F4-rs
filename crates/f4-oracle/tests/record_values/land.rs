//! Land.

use std::{array, cell, ffi::c_void};

use f4_formats::plugin::Tag;
use f4_forms::{
    Form, FormType, Link,
    land::{Land, Quarter},
    landscape::GroundTexture,
    world::World,
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare_one, compare_records, each_record, field,
    labels::{FUNCTIONS, make_labels},
    number_field, read, with_origin,
};

pub const SPECIAL: Special = Special::NONE;

thread_local! {
    /// How many shapes for collisions the last land had.
    static SHAPES: cell::Cell<usize> = const { cell::Cell::new(0) };
}

/// The middle between the lowest and the highest point for the game, which overlooks points that are higher than all
/// others if they are lower than those before them, such as the first one.
fn original_base(points: &[f32]) -> f32 {
    let [mut lowest, mut highest] = [f32::MAX, f32::MIN];
    for &point in points {
        if point < lowest {
            lowest = point;
        } else if point > highest {
            highest = point;
        }
    }
    (highest + lowest) * 0.5
}

#[test]
fn the_first_point_of_land_can_be_the_highest() {
    let mut changes = vec![0; Land::POINTS];
    (changes[0], changes[1], changes[Land::WIDTH]) = (5, -1_i8 as u8, -1_i8 as u8);
    let heights = [&[0; 4][..], &changes].concat();
    let data = [number_field(b"DATA", &[1]), field(Tag(*b"VHGT"), &heights)].concat();
    let heights = read::<Land>(131, &data, None).data.heights.unwrap();
    assert_eq!((heights.points[0], heights.base, original_base(&heights.points)), (40.0, 36.0, 32.0));
}

/// Compares land, and lets the game forget the details, which are large.
fn same_land(ours: &Form<Land>, theirs: &GameForm) {
    const CLEAR: usize = 0x1_4039_cfc0;
    const POINTS: usize = Quarter::POINTS;
    /// Bits that the game itself changes when it loads land.
    const NOT_IN_RECORDS: u32 = 0x408;
    let data = &ours.data;
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(data.flags, theirs.get::<u32>(0x28) & !NOT_IN_RECORDS);
        assert_eq!(data.collision.len(), SHAPES.take());
        let details = GameForm { address: theirs.get(0x40) };
        let heights = details.get::<[[f32; POINTS]; 4]>(0x20);
        let amounts = details.get::<[[[u8; Quarter::LAYERS]; POINTS]; 4]>(0x1230);
        let colors = details.get::<[[[u8; 3]; POINTS]; 4]>(0x4860);
        let normals = details.get::<[[[i8; 3]; POINTS]; 4]>(0x55ec);
        // Without heights, this is what the game says if there is no world.
        const LOWEST: f32 = -2048.0;
        let base = data.heights.as_ref().map_or(0.0, |heights| original_base(&heights.points));
        for (number, quarter) in data.quarters.iter().enumerate() {
            let points: [usize; POINTS] = array::from_fn(|point| Land::point(number, point));
            let ours = points.map(|place| data.heights.as_ref().map_or(LOWEST, |heights| heights.points[place] - base));
            assert!(ours.map(f32::to_bits) == heights[number].map(f32::to_bits), "heights of {number}");
            let ours = points.map(|place| data.normals.as_ref().map_or([0, 0, 127], |normals| normals[place]));
            assert!(ours == normals[number], "normals of {number}");
            let ours = points.map(|place| data.colors.as_ref().map_or([255; 3], |colors| colors[place]));
            assert!(ours == colors[number], "colors of {number}");
            let mut ours = [[0; Quarter::LAYERS]; POINTS];
            for (place, layer) in quarter.layers.iter().enumerate() {
                if let Some(layer) = layer {
                    ours.iter_mut().zip(*layer.amounts).for_each(|(point, amount)| point[place] = amount);
                }
            }
            assert!(ours == amounts[number], "amounts of {number}");
            let same = |link: Option<Link<GroundTexture>>, label: usize| {
                let id = if label == 0 { 0 } else { GameForm { address: label }.get::<u32>(0x14) };
                assert_eq!(link.map_or(0, |link| link.id.0 & 0xff_ffff), id);
            };
            same(quarter.texture, details.get(0x63c0 + number * 8));
            for (place, layer) in quarter.layers.iter().enumerate() {
                let texture = layer.as_ref().and_then(|layer| layer.texture);
                same(texture, details.get(0x63e0 + (number * Quarter::LAYERS + place) * 8));
            }
        }
        if data.heights.is_some() {
            assert_eq!(base.to_bits(), details.get::<u32>(0x6568));
        }
        game().function::<unsafe extern "win64" fn(usize)>(CLEAR)(theirs.address);
    }
}

/// Land such as the files do not have.
fn unusual_land() -> Vec<(u16, Vec<u8>)> {
    let part = |tag: &[u8; 4], value: &[u8]| field(Tag(*tag), value);
    let flags = |flags: u32| part(b"DATA", &flags.to_le_bytes());
    let ground = |tag, id: u32, quarter: u8, layer: u16| {
        part(tag, &[&id.to_le_bytes()[..], &[quarter, 9], &layer.to_le_bytes()].concat())
    };
    let amounts = |amounts: &[(u16, f32)]| {
        let amounts =
            amounts.iter().map(|(point, amount)| [&point.to_le_bytes()[..], &[7, 7], &amount.to_le_bytes()].concat());
        part(b"VTXT", &amounts.collect::<Vec<_>>().concat())
    };
    let heights = |first: f32, change: fn(usize) -> i8| {
        let changes = (0..Land::POINTS).map(|place| change(place) as u8).collect::<Vec<_>>();
        part(b"VHGT", &[&first.to_le_bytes()[..], &changes, &[1, 2, 3]].concat())
    };
    let bytes =
        |tag, step: usize| part(tag, &(0..Land::POINTS * 3).map(|place| (place * step) as u8).collect::<Vec<_>>());
    let strange = [0.0, 0.5, 1.0, 1.01, 50.0, 300.0, -1.0, 1e12, 1e25, f32::INFINITY, f32::NAN, 0.999];
    let strange: Vec<_> = strange
        .into_iter()
        .zip([0, 16, 17, 288, 289, 5, 6, 7, 8, 9, 10, 11])
        .map(|(amount, point)| (point, amount))
        .collect();
    vec![
        // Heights and colors with and without the bits for them.
        (131, [flags(1), heights(3.7, |_| 0), bytes(b"VNML", 7), bytes(b"VCLR", 3)].concat()),
        (131, [flags(2), heights(3.7, |_| 0), bytes(b"VNML", 7), bytes(b"VCLR", 3)].concat()),
        (131, [flags(0x40b), heights(-9.3, |_| -1), bytes(b"VNML", 5), bytes(b"VCLR", 11)].concat()),
        // The first point is the highest one.
        (131, [flags(1), heights(100.0, |place| if place == 0 { 5 } else { -1 })].concat()),
        (131, [flags(1), heights(-0.5, |place| (place % 7) as i8 - 3)].concat()),
        // Ground with strange amounts, twice for the same layer, and for the default ground.
        (
            131,
            [ground(b"ATXT", 7, 1, 11), amounts(&strange), ground(b"ATXT", 8, 1, 11), amounts(&[(3, 0.25)])].concat(),
        ),
        (
            131,
            [ground(b"ATXT", 0, 3, 0), amounts(&strange), ground(b"BTXT", 9, 2, 0xffff), ground(b"BTXT", 5, 0, 0)]
                .concat(),
        ),
        // Amounts without ground right before them.
        (131, [amounts(&strange), ground(b"ATXT", 7, 1, 1), amounts(&[(3, 0.25)]), amounts(&[(4, 0.25)])].concat()),
        (131, [part(b"MPCD", &[1, 2, 3]), part(b"MPCD", &[4])].concat()),
    ]
}

#[test]
#[ignore = "needs the game's executable and files"]
fn land_means_the_same() {
    extern "win64" fn yes() -> bool {
        true
    }
    extern "win64" fn no_place(_: *mut c_void, x: &mut i32, y: &mut i32) {
        [*x, *y] = [0; 2];
    }
    /// Stands in for what gives shapes to the physics engine.
    extern "win64" fn read_shape(_: *mut c_void, _: *mut c_void) {
        SHAPES.set(SHAPES.get() + 1);
    }
    /// Stands in for what loads the textures of the default ground.
    extern "win64" fn load_no_ground(_: *mut c_void, _: i32, _: *mut c_void) {}
    /// Stands in for what the game does with too many layers, which needs the ground itself.
    extern "win64" fn adjust(_: *mut c_void) {}

    make_labels();
    // The game only takes numbers of ground.
    let ground = game().load_form(GroundTexture::TAG, 131, &[]);
    // SAFETY: all forms begin with the address of their functions, by which the game tells their type.
    FUNCTIONS.set(unsafe { ground.get(0) });
    // SAFETY: the signatures are those of the original. Only land needs these: the first says that a cell is about to
    // be shown, and the second would look for the place of that cell.
    unsafe {
        game().replace(0x1_403b_e920, yes as *const c_void);
        game().replace(0x1_403b_1080, no_place as *const c_void);
        game().replace(0x1_4005_cb90, read_shape as *const c_void);
        game().replace(0x1_4039_ddc0, adjust as *const c_void);
        game().replace(0x1_403a_b460, load_no_ground as *const c_void);
    }
    for (version, data) in unusual_land() {
        compare_one(version, &data, same_land);
    }
    // The other test, for unread fields, only has what the port loads at the start.
    each_record(
        |tag| tag == World::TAG,
        |record| {
            if record.tag == Land::TAG {
                let unread = with_origin(|origin| Form::<Land>::read(record, origin, None).unwrap().1);
                assert_eq!(unread, []);
            }
        },
    );
    // Random heights would not be numbers.
    let texts = [b"ATXT", b"BTXT", b"MPCD", b"VHGT"];
    compare_records::<Land>(&texts, &[], false, same_land);
}
