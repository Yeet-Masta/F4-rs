//! Cover by hand: one edge of 200 units along x. Who hides there stands south of it and faces north.

use f4_forms::{
    FormId, Link,
    navigation::Navigation,
    navmesh::{Cover, NavMesh},
};
use f4_world::ActorKey;
use glam::Vec3;

use super::{
    CoverPlace, CoverSettings, Edge, Free, Heights, Kind, MeshEdge, Offset, PlaceFlags, Reservations, Seeker, Side,
    Stretch, StretchFlags, Wishes, edges::Pieces, height_in_steps, place::Spots, stretches::stretches,
};
use crate::combat::formulas::Range;

/// Another piece of the same edge to the left and to the right.
const MORE_LEFT: u32 = 1;
const MORE_RIGHT: u32 = 1 << 1;
/// One looks past an end from 8 units beyond it.
const SEES_LEFT: u32 = 1 << 14;
const SEES_RIGHT: u32 = 1 << 17;

fn mesh_form() -> Link<Navigation> {
    Link::new(FormId(0x12_3456))
}

fn mesh(covers: &[([u16; 2], u32)]) -> NavMesh {
    NavMesh {
        vertices: vec![[0.0; 3], [200.0, 0.0, 0.0]],
        covers: covers.iter().map(|&(vertices, data)| Cover { vertices, data }).collect(),
        ..NavMesh::default()
    }
}

/// Somebody of 32 units in radius who leans past ends, 45 units to the side.
fn seeker(wishes: Wishes) -> Seeker {
    let any = Range { min: 0.0, max: 5000.0 };
    Seeker {
        actor: ActorKey::default(),
        wishes: wishes | Wishes::CAN_LEAN,
        liked: any,
        possible: any,
        radius: 32.0,
        high_reach: Some(45.0),
        low_reach: Some(45.0),
        speed: 100.0,
        heights: Heights {
            least: 40,
            very_low: 56,
            low: 64,
            low_narrow: 56,
            mid: 96,
            high: 120,
            standing: 128,
            crouched: 80,
        },
        place: Vec3::new(100.0, -300.0, 0.0),
        threat: Vec3::new(150.0, 500.0, 0.0),
        aims_at: Vec3::new(150.0, 500.0, 60.0),
        other_threats: Vec::new(),
    }
}

fn found(mesh: &NavMesh, seeker: &Seeker) -> Option<(Edge, Vec<Stretch>)> {
    let ends = [Vec3::ZERO, Vec3::X * 200.0];
    let place = MeshEdge { mesh: mesh_form(), triangle: Some((0, 0)), ends, piece: 0 };
    stretches(seeker, Pieces(mesh), &place, &CoverSettings::default())
}

#[test]
fn heights_go_up_to_the_next_step() {
    // 1.75 of 8 units do not count for what has to be hidden, and 2 do.
    assert_eq!([33.75, 34.0].map(|height| height_in_steps(height, true)), [32, 40]);
    assert_eq!([39.9, 2000.0, -1.0, f32::MAX].map(|height| height_in_steps(height, false)), [32, 248, 255, 255]);
}

#[test]
fn one_edge_is_cover_of_several_kinds() {
    let wall = mesh(&[([0, 1], 128 | SEES_LEFT | SEES_RIGHT)]);
    let (edge, kinds) = found(&wall, &seeker(Wishes::SHOOT)).unwrap();
    assert_eq!((edge.length, edge.back, edge.along), (200.0, -Vec3::Y, Vec3::X));
    assert_eq!((edge.key(), edge.heading()), (0x3456_0000, 0.0));
    let flags = StretchFlags::USES_LEFT | StretchFlags::USES_RIGHT;
    let high =
        Stretch { kind: Kind::High, heights: [128; 2], flags, ends: [0.0, 200.0], sight: [Some(-8.0), Some(208.0)] };
    // Somebody can also stay low and lean out.
    assert_eq!(kinds, [high, Stretch { kind: Kind::Mid, ..high }]);
    // Who neither shoots nor looks has no use for its ends.
    let (_, kinds) = found(&wall, &seeker(Wishes::USE_MIDDLE)).unwrap();
    assert!(kinds.iter().all(|stretch| stretch.flags.is_empty()));
}

#[test]
fn pieces_of_an_edge_differ() {
    // The first quarter is a gap, then half of it is low, and the last quarter is high.
    let quarter = |part: u16| (65535_u32 * u32::from(part) / 4) as u16;
    let pieces = mesh(&[
        ([0, quarter(1)], MORE_RIGHT),
        ([quarter(1), quarter(3)], 72 | MORE_LEFT | MORE_RIGHT),
        ([quarter(3), 1], 128 | MORE_LEFT | SEES_RIGHT),
    ]);
    let (edge, kinds) = found(&pieces, &seeker(Wishes::SHOOT)).unwrap();
    assert_eq!(edge.pieces, [0, 2]);
    let kinds: Vec<_> =
        kinds.iter().map(|stretch| (stretch.kind, stretch.heights, stretch.ends.map(f32::round))).collect();
    let high = (Kind::High, [128; 2], [150.0, 200.0]);
    assert_eq!(kinds, [(Kind::Low, [72; 2], [50.0, 150.0]), (Kind::Mid, [72, 128], [50.0, 200.0]), high]);
}

#[test]
fn offsets_know_their_side() {
    for (side, is_at_end) in [(Side::Left, true), (Side::Left, false), (Side::Right, true), (Side::Right, false)] {
        let offset = Offset::new(150.0, side, is_at_end);
        assert_eq!((offset.side(), offset.is_at_end()), (side, is_at_end));
        assert!((offset.along() - 150.0).abs() < 1e-4);
    }
}

#[test]
fn nobody_takes_cover_that_somebody_has() {
    let settings = CoverSettings::default();
    let low = mesh(&[([0, 1], 72)]);
    let seeker = Seeker { radius: 24.0, ..seeker(Wishes::SHOOT | Wishes::ALL_PLACES) };
    let (edge, kinds) = found(&low, &seeker).unwrap();
    let mut taken = Reservations::default();
    // Each needs 48 and 24 more to both sides, so two of them fit.
    let places = taken.free_places(&edge, &kinds[0], &seeker, 0.0, &settings);
    assert_eq!(places.iter().map(|place| place.along().round()).collect::<Vec<_>>(), [50.0, 150.0]);
    // The enemy is at 150, and straight ahead counts as right.
    assert!(places.iter().all(|place| place.side() == Side::Right));

    let spots = Spots { hides_at: Vec3::ZERO, attacks_from: Vec3::ZERO, attack_offset: None };
    let meshes = f4_navigation::Meshes::default();
    let place = CoverPlace::found(&seeker, &edge, &kinds[0], places[0], &spots, false, &meshes);
    let key = taken.add(place, seeker.width(), &settings).unwrap();
    assert!(taken.add(place, seeker.width(), &settings).is_none());
    assert!(taken.place(key).unwrap().flags.contains(PlaceFlags::IS_RESERVED));
    // From 50 on, 48 to each side are taken.
    let Free([from, to]) = taken.free_around(&edge, 150.0);
    assert_eq!((from.round(), to), (98.0, 200.0));
    let places = taken.free_places(&edge, &kinds[0], &seeker, 0.0, &settings);
    assert_eq!(places.iter().map(|place| place.along().round()).collect::<Vec<_>>(), [146.0, 150.0]);

    taken.release(key);
    assert!(taken.claims(edge.key()).is_empty() && taken.claim_again(key, seeker.width(), &settings));
    assert!(taken.remove(key).is_some() && taken.claims(edge.key()).is_empty());
}
