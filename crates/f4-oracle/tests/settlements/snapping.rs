//! Where parts of buildings snap to each other.

use std::{
    f32::consts::TAU,
    ffi::{CString, c_void},
    sync::Mutex,
};

use f4_core::maths::{
    rotation::{AngleOrder, from_angles, to_angles},
    transform::Transform,
};
use f4_gameplay::settlement::snapping::{Matches, Point, Search, Side, Steps, closest_side, names_fit, snap_to_grid};
use f4_oracle::{game::Game, numbers::many_cases};
use glam::{EulerRot, Mat3, Quat, Vec3};
use proptest::prelude::*;

use crate::original::{Object, alone, array, call, id_of, make_thing, read, room, with_stand_in, world, write};

/// Names of points, some of which fit, and all that mean something else.
fn name() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => "P-(Wall|Floor)(-(Dif|Dif2)[0-2]?)?",
        2 => prop::sample::select(vec!["P-WS-Snap", "P-WS-Input", "P-WS-Output"]).prop_map(str::to_owned),
        1 => prop::sample::select(vec!["", "P-WS-Origin", "P-WS-Rotation", "P-WS-SinkMax", "P-WS-AutoPlace", "p-AttachLight", "P-"])
            .prop_map(str::to_owned),
    ]
}

/// Shared strings keep the case of the first one. So no other test may have names with the same letters.
fn name_in_any_case() -> impl Strategy<Value = String> {
    prop_oneof![name(), "P-(Roof|roof)(-(Dif|dif|dif2)[0-2]?){0,2}"]
}

/// Places that lie on each other now and then.
fn place() -> impl Strategy<Value = Vec3> {
    let near = prop_oneof![(-2_i32..3).prop_map(|step| step as f32 * 8.0), -20.0_f32..20.0];
    [near.clone(), near.clone(), near].prop_map(Vec3::from_array)
}

fn angle() -> impl Strategy<Value = f32> {
    -3.0_f32..3.0
}

/// Ways to turn something that are not about to tip over, where the game gets angles wrong.
fn angles() -> impl Strategy<Value = Vec3> {
    (-1.4_f32..1.4, angle(), angle()).prop_map(|(x, y, z)| Vec3::new(x, y, z))
}

fn rotation() -> impl Strategy<Value = Quat> {
    (angle(), -1.4_f32..1.4, angle()).prop_map(|(z, x, y)| Quat::from_euler(EulerRot::ZXY, z, x, y))
}

fn transform() -> impl Strategy<Value = Transform> {
    (angles(), place(), prop_oneof![Just(1.0_f32), 0.5_f32..2.0]).prop_map(|(angles, translation, scale)| Transform {
        rotation: from_angles(AngleOrder::Zxy, angles),
        translation,
        scale,
    })
}

/// Points of a thing, now and then all of them twice.
fn points() -> impl Strategy<Value = Vec<Named>> {
    (prop::collection::vec(point(), 0..5), any::<bool>()).prop_map(|(mut points, twice)| {
        if twice {
            points.extend_from_within(..);
        }
        points
    })
}

/// A point with its name.
type Named = (String, Vec3, Quat);

fn point() -> impl Strategy<Value = Named> {
    (name(), place(), rotation())
}

fn ours((name, place, rotation): &Named) -> Point<'_> {
    Point { node: "", name, place: *place, rotation: *rotation }
}

/// A shared string of the game.
fn string(game: &Game, text: &str) -> Object {
    let text = CString::new(text).unwrap();
    let place = room(0x10);
    call!(game, 0x1_41b4_1d40, fn(Object, *const i8) -> Object, place, text.as_ptr());
    read(place, 0)
}

/// Where a point of the game has its parts.
const NAME: usize = 0x10;

/// A point of the game, and a pointer to it.
fn theirs(game: &Game, (name, place, rotation): &Named) -> Object {
    let point = room(0x40);
    // Nobody ever frees it.
    write(point, 0, 1000_u32);
    write(point, NAME, string(game, name));
    write(point, 0x18, [rotation.w, rotation.x, rotation.y, rotation.z]);
    write(point, 0x28, place.to_array());
    let pointer = room(0x10);
    write(pointer, 0, point);
    pointer
}

fn write_transform(to: Object, transform: &Transform) {
    for (place, axis) in transform.rotation.to_cols_array_2d().into_iter().enumerate() {
        write(to, place * 0x10, axis);
    }
    write(to, 0x30, transform.translation.to_array());
    write(to, 0x3c, transform.scale);
}

fn read_rotation(from: Object) -> Mat3 {
    Mat3::from_cols_array_2d(&[0, 0x10, 0x20].map(|place| read(from, place)))
}

/// What is not in view, and where something has snapped already.
static UNUSABLE: Mutex<[Vec<Vec3>; 2]> = Mutex::new([Vec::new(), Vec::new()]);

fn is_in(list: usize, place: [f32; 3]) -> bool {
    UNUSABLE.lock().unwrap()[list].iter().any(|other| other.distance(Vec3::from_array(place)) < 1e-2)
}

extern "win64" fn is_in_view(place: &[f32; 3], _: Object, _: f32) -> bool {
    !is_in(0, *place)
}

extern "win64" fn no_camera() -> Object {
    0
}

/// Says that something else than a reference is there, or nothing.
extern "win64" fn snapped_reference(_: Object, place: &[f32; 3], _: Object, status: Object, _: f32) -> Object {
    const IS_TAKEN: u32 = 3;
    write(status, 0, if is_in(1, *place) { IS_TAKEN } else { 0 });
    0
}

fn close(a: f32, b: f32, most: f32) -> bool {
    (a - b).abs() <= most
}

/// Whether two rotations are the same but for the last digits. The game has an approximation of square roots.
fn same_rotation(a: Mat3, b: Mat3) -> bool {
    a.abs_diff_eq(b, 2e-3)
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_names_fit(a in name_in_any_case(), b in name_in_any_case()) {
        let game = alone();
        let (place_a, place_b) = (room(0x10), room(0x10));
        write(place_a, 0, string(&game, &a));
        write(place_b, 0, string(&game, &b));
        // Shared strings ignore case, so the game can have another spelling.
        let [a, b] = [place_a, place_b].map(|place| {
            // SAFETY: there is a shared string.
            unsafe { game.text(place) }
        });
        let fits = call!(game, 0x1_401f_ec90, fn(Object, Object) -> bool, place_a, place_b);
        prop_assert_eq!(names_fit(&a, &b), fits, "{} {}", a, b);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_points_are_for_parts(
        point in point(),
        node in prop::sample::select(vec!["WorkshopConnectPoints", "Root", ""]),
    ) {
        /// Where a point of the game has the name of its node.
        const NODE: usize = 8;
        let game = alone();
        let theirs = theirs(&game, &point);
        write(read(theirs, 0), NODE, string(&game, node));
        let is_valid = call!(game, 0x1_401f_c4e0, fn(Object) -> bool, theirs);
        prop_assert_eq!(Point { node, ..ours(&point) }.is_for_parts(), is_valid);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn wires_go_to_the_same_side(
        points in prop::collection::vec(point(), 0..6),
        transform in transform(),
        contact in place(),
        taken in 0_u32..3,
    ) {
        /// What the game looks for, and finds: the place of each in a list of pointers.
        const FORM_TYPE: usize = 0x1a;
        let game = alone();
        let thing = make_thing(&game, f4_forms::FormId(0x0100_0100), 0);
        prop_assert_eq!(read::<u8>(thing, FORM_TYPE), 0x40);
        let place = room(0x50);
        write_transform(place, &transform);
        let (mut has_side, mut closest, owner) = (false, f32::MAX, thing);
        let (mut found, mut side) = (false, 9_u32);
        let contact_there = contact.to_array();
        let search: [Object; 9] = [
            (&raw mut has_side).expose_provenance(),
            (&raw const owner).expose_provenance(),
            (&raw const owner).expose_provenance(),
            place,
            (&raw const contact_there).expose_provenance(),
            (&raw mut closest).expose_provenance(),
            (&raw const taken).expose_provenance(),
            (&raw mut found).expose_provenance(),
            (&raw mut side).expose_provenance(),
        ];
        for point in &points {
            call!(game, 0x1_4020_0590, fn(&[Object; 9], Object) -> u32, &search, theirs(&game, point));
        }
        let points: Vec<_> = points.iter().map(ours).collect();
        prop_assert_eq!(points.iter().any(|point| point.wire_side().is_some()), has_side);
        let taken = [Side::Any, Side::Input, Side::Output][taken as usize];
        let ours = closest_side(&points, &transform, contact, taken);
        prop_assert_eq!(ours.map(|side| side as u32), found.then_some(side));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn parts_snap_to_the_same_points(
        own in point(),
        own_transform in transform(),
        things in prop::collection::vec((transform(), points()), 1..4),
        reach in 5.0_f32..40.0,
        heading in angle(),
        unusable in prop::collection::vec((0_usize..3, 0_usize..5, 0_usize..2), 0..5),
    ) {
        /// Where the game's collector has what it looks for, and what it found.
        const OWN_TRANSFORM: usize = 0x400;
        const OWN_PLACE: usize = 0x408;
        const OTHERS: usize = 0x420;
        const BEST: usize = 0x440;
        const OWN_POINT: usize = 0x560;
        const REACH: usize = 0x578;
        const HEADING: usize = 0x57c;
        let mut game = alone();
        let place = own_transform.point(own.1);
        let collector = room(0x600);
        let transform_there = room(0x50);
        write_transform(transform_there, &own_transform);
        write(collector, OWN_TRANSFORM, transform_there);
        write(collector, OWN_PLACE, place.to_array());
        write(collector, OWN_POINT, read::<Object>(theirs(&game, &own), 0));
        write(collector, REACH, reach * reach);
        write(collector, HEADING, heading);
        call!(game, 0x1_4023_6160, fn(Object) -> Object, collector + BEST);
        call!(game, 0x1_4023_3df0, fn(Object) -> Object, collector + OTHERS);
        *UNUSABLE.lock().unwrap() = [Vec::new(), Vec::new()];
        for (thing, point, list) in unusable {
            if let Some((transform, points)) = things.get(thing)
                && let Some(point) = points.get(point)
            {
                UNUSABLE.lock().unwrap()[list].push(transform.point(point.1));
            }
        }
        let search = Search { name: &own.0, place, reach, heading };
        let mut matches = Matches::default();
        // SAFETY: the signatures are those of the originals.
        unsafe {
            game.replace(0x1_40d3_c6b0, no_camera as *const c_void);
            game.replace(0x1_401f_ee00, snapped_reference as *const c_void);
        }
        with_stand_in(&mut game, 0x1_401c_f680, is_in_view as *const c_void, |game| {
            for (number, (transform, points)) in things.iter().enumerate() {
                let id = f4_forms::FormId(0x0100_0800 + number as u32);
                let thing = make_thing(game, id, 0);
                let there = room(0x50);
                write_transform(there, transform);
                let (mut fitting, mut rejected) = (0_u32, 0_u32);
                let visitor: [Object; 5] = [
                    there,
                    collector,
                    (&raw mut fitting).expose_provenance(),
                    (&raw const thing).expose_provenance(),
                    (&raw mut rejected).expose_provenance(),
                ];
                for point in points {
                    call!(game, 0x1_4021_42b0, fn(&[Object; 5], Object) -> u32, &visitor, theirs(game, point));
                }
                let can_use = |place: Vec3| !is_in(0, place.to_array()) && !is_in(1, place.to_array());
                let tally = matches.look_at(&search, id, transform, points.iter().map(ours), can_use);
                assert_eq!([tally.fitting, tally.rejected], [fitting as usize, rejected as usize]);
            }
        });
        let same = |ours: &f4_gameplay::settlement::snapping::Match<'_, f4_forms::FormId>, theirs: Object| {
            let mut handle = 0_u32;
            let thing = world().forms[&ours.thing.0];
            call!(game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, thing, &mut handle);
            assert_eq!((handle, id_of(thing)), (read(theirs, 0), ours.thing));
            let name: Object = read(read(theirs, 0x10), NAME);
            assert_eq!(string(&game, ours.point.name), name);
            assert!(same_rotation(ours.rotation, read_rotation(theirs + 0x20)));
            assert!(ours.place.abs_diff_eq(Vec3::from_array(read(theirs, 0x50)), 1e-3));
            assert!(close(ours.distance_squared, read(theirs, 0x60), 1e-2), "{ours:?}");
            let (angle, turn) = (read::<f32>(theirs, 0x64), TAU);
            let away = (ours.turned_away - angle).abs() % turn;
            assert!(away < 1e-2 || turn - away < 1e-2, "{ours:?} {angle}");
        };
        let distance: f32 = read(collector, BEST + 0x60);
        prop_assert_eq!(matches.best.is_some(), distance < f32::MAX);
        if let Some(best) = &matches.best {
            same(best, collector + BEST);
        }
        let others = array::<Object>(collector, OTHERS);
        prop_assert_eq!(matches.others.len(), others.len());
        matches.others.iter().zip(others).for_each(|(ours, theirs)| same(ours, theirs));
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn grids_are_the_same(
        seed in 0_u32..20,
        grid in transform(),
        place in (-500.0_f32..500.0, -500.0_f32..500.0, -500.0_f32..500.0),
        heading in angle(),
        stays_down: bool,
    ) {
        let game = alone();
        let steps: Steps = game.settings(seed);
        // Steps that are tiny round to whatever the last digit says.
        prop_assume!([steps.across, steps.up, steps.degrees].iter().all(|step| *step <= 0.0 || *step > 1.0));
        let grid = Transform { scale: 1.0, rotation: Mat3::from_rotation_z(heading), ..grid };
        let (place, angles) = (Vec3::from(place), Vec3::new(0.1, 0.2, heading * 0.7));
        let there = room(0x50);
        write_transform(there, &grid);
        let (mut their_place, mut their_angles) = (place.to_array(), angles.to_array());
        let snap = 0x1_4020_9c20;
        call!(game, snap, fn(Object, &mut [f32; 3], &mut [f32; 3], bool), there, &mut their_place, &mut their_angles, stays_down);
        let (ours, our_angles) = snap_to_grid(&grid, place, angles, stays_down, &steps);
        let there = from_angles(AngleOrder::Zxy, Vec3::from_array(their_angles));
        let same = ours.abs_diff_eq(Vec3::from_array(their_place), 0.05)
            && same_rotation(from_angles(AngleOrder::Zxy, our_angles), there);
        // In the middle between two steps, the last digit decides.
        let item = grid.inverse().point(place);
        let is_between = |value: f32, step: f32| {
            let step = if step > 0.0 { step } else { 1.0 };
            ((value / step).rem_euclid(1.0) - 0.5).abs() < 2e-3
        };
        let turned = grid.rotation.transpose() * from_angles(AngleOrder::Zxy, angles);
        let turned = to_angles(AngleOrder::Zxy, &turned).z.rem_euclid(TAU).to_degrees();
        // The same goes for where a full turn ends.
        let is_close_call = is_between(item.x, steps.across)
            || is_between(item.y, steps.across)
            || is_between(item.z, steps.up)
            || is_between(turned, steps.degrees)
            || !(0.01..359.99).contains(&turned);
        prop_assert!(same || is_close_call, "{ours} {our_angles}, in the game {their_place:?} {their_angles:?}");
    }
}
