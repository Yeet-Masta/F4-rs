//! Two rooms, each 100 wide, long and high, with an opening between them that is 20 wide and as high as the rooms.

use f4_core::maths::{Frustum, Transform};
use f4_formats::visibility::{
    Bounds, Cell, Cut, Gate, Object, ObjectId, Opening, Place, Portal, Room, RoomList, ShownDistances, Side,
    StepBounds, Target, Tile, Tree, TreeNode, VisibilityMap,
};
use glam::{Mat3, Vec3};

use super::{VisibilitySettings, Visible, eye::Eye, mask::Rectangle};
use crate::View;

const SIZE: Vec3 = Vec3::new(200.0, 100.0, 100.0);

fn bounds(low: [f32; 3], high: [f32; 3]) -> Bounds {
    Bounds { low: low.into(), high: high.into() }
}

/// A box in steps of the map.
fn steps(low: [f32; 3], high: [f32; 3]) -> StepBounds {
    let steps =
        |place: [f32; 3]| (Vec3::from(place) / SIZE * f32::from(StepBounds::STEPS)).to_array().map(|n| n as u16);
    StepBounds { low: steps(low), high: steps(high) }
}

/// The rooms with objects, each with whether it is in the first room. Those come first.
fn rooms(opening: Opening, objects: &[(Bounds, bool)]) -> VisibilityMap {
    let map_bounds = Bounds { low: Vec3::ZERO, high: SIZE };
    let first_count = objects.iter().take_while(|(_, is_in_first)| *is_in_first).count();
    let cell = |number: usize, low, high| Cell {
        portals: number..number + 1,
        objects: number..number + 1,
        rooms: RoomList::One(0),
        bounds: steps(low, high),
    };
    let portal =
        |cell, is_up| Portal { target: Some(Target { tile: 0, cell }), side: Side { axis: 0, is_up }, opening };
    let tile = Tile {
        bounds: map_bounds,
        // Both rooms are cut in the middle, and there is rock below them.
        tree: Tree {
            nodes: vec![
                TreeNode::Split { axis: 2, at: Some(1.0), children: 1 },
                TreeNode::Leaf(0),
                TreeNode::Split { axis: 0, at: None, children: 3 },
                TreeNode::Leaf(1),
                TreeNode::Leaf(2),
            ],
        },
        places: vec![Place::Solid, Place::Cell(0), Place::Cell(1)],
        cuts: Vec::new(),
        margin: 0.0,
        detail: 1.0,
        cells: vec![cell(0, [0.0; 3], [100.0; 3]), cell(1, [100.0, 0.0, 0.0], SIZE.to_array())],
        portals: vec![portal(1, true), portal(0, false)],
        coarse_cells: Vec::new(),
        borders: Vec::new(),
    };
    let object = |&(bounds, _): &(Bounds, bool)| Object { bounds, id: ObjectId::Placed(0), distances: None };
    VisibilityMap {
        made_with: "test".into(),
        bounds: map_bounds,
        tree: Tree { nodes: vec![TreeNode::Leaf(0)] },
        tiles: vec![Some(tile)],
        least_detail_distance: 0.0,
        objects: objects.iter().map(object).collect(),
        object_runs: vec![0..first_count as u32, first_count as u32..objects.len() as u32],
        doors: vec![0x123],
        gates: vec![Gate { doors: vec![0], bounds: bounds([99.0, 40.0, 0.0], [101.0, 60.0, 100.0]) }],
        rooms: vec![Room { passages: 0..0, bounds: steps([0.0; 3], SIZE.to_array()) }],
        passages: Vec::new(),
        room_runs: Vec::new(),
    }
}

/// An opening without a door.
fn hole() -> Opening {
    Opening::Rectangle(steps([100.0, 40.0, 0.0], [100.0, 60.0, 100.0]))
}

/// A camera in the first room that looks straight at the opening, and sees as far to each side as ahead.
fn view(position: [f32; 3]) -> View {
    let camera = Transform {
        rotation: Mat3::from_cols(Vec3::X, Vec3::Z, Vec3::NEG_Y),
        translation: position.into(),
        scale: 1.0,
    };
    let frustum =
        Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 1.0, far: 10_000.0, orthographic: false };
    View::new(&camera, &frustum)
}

/// 80 before the opening, in its middle. At the far wall of the other room, one sees 22.5 to each side.
const CAMERA: [f32; 3] = [20.0, 50.0, 50.0];

const AHEAD: Bounds = Bounds { low: Vec3::new(180.0, 45.0, 40.0), high: Vec3::new(190.0, 55.0, 60.0) };
const BEHIND_THE_WALL: Bounds = Bounds { low: Vec3::new(180.0, 85.0, 40.0), high: Vec3::new(190.0, 95.0, 60.0) };

#[test]
fn walls_hide_what_is_not_behind_the_opening() {
    let objects = [
        (bounds([60.0, 80.0, 40.0], [70.0, 85.0, 60.0]), true),
        (bounds([5.0, 45.0, 40.0], [10.0, 55.0, 60.0]), true),
        (AHEAD, false),
        (BEHIND_THE_WALL, false),
        // Its corner reaches to where one just sees it.
        (bounds([180.0, 65.0, 40.0], [190.0, 95.0, 60.0]), false),
    ];
    let map = rooms(hole(), &objects);
    let seen = Visible::new(&map, &view(CAMERA), &VisibilitySettings::default(), |_| false).unwrap();
    assert_eq!(seen.objects, [true, false, true, false, true]);
    // The same for things that are not in the map.
    assert_eq!(objects.map(|(bounds, _)| seen.sees(&bounds)), [true, false, true, false, true]);
    // Behind the far wall, one sees nothing.
    assert!(!seen.sees(&bounds([300.0, 45.0, 40.0], [310.0, 55.0, 60.0])));
}

#[test]
fn closed_doors_hide_what_is_behind_them() {
    let map = rooms(Opening::Gate(0), &[(AHEAD, false), (BEHIND_THE_WALL, false)]);
    let look = |is_open| {
        let seen = Visible::new(&map, &view(CAMERA), &VisibilitySettings::default(), |_| is_open).unwrap();
        (seen.objects.clone(), seen.sees(&AHEAD))
    };
    assert_eq!(look(true), (vec![true, false], true));
    assert_eq!(look(false), (vec![false, false], false));
}

#[test]
fn all_doors_of_an_opening_have_to_be_open() {
    let mut map = rooms(Opening::Gate(0), &[(AHEAD, false)]);
    map.doors = vec![0x123, 0x124];
    map.gates[0].doors = vec![0, 1];
    for (doors, is_seen) in [([true, true], true), ([true, false], false), ([false, true], false)] {
        let seen = Visible::new(&map, &view(CAMERA), &VisibilitySettings::default(), |door| doors[door]).unwrap();
        assert_eq!(seen.objects, [is_seen], "{doors:?}");
    }
}

#[test]
fn planes_separate_walls_from_rooms() {
    let mut map = rooms(hole(), &[(AHEAD, false)]);
    let tile = map.tiles[0].as_mut().unwrap();
    // A slope through the first room, with the wall behind it.
    tile.cuts =
        vec![Cut { normal: Vec3::new(0.0, 0.8, 0.6), offset: -70.0, behind: Place::Solid, front: Place::Cell(0) }];
    tile.places[1] = Place::Cut(0);
    for (height, is_in_room) in [(50.5, true), (49.5, false), (90.0, true), (10.0, false)] {
        let seen = Visible::new(&map, &view([20.0, 50.0, height]), &VisibilitySettings::default(), |_| true);
        assert_eq!(seen.map(|seen| seen.objects), is_in_room.then(|| vec![true]), "{height}");
    }
}

#[test]
fn nothing_is_known_from_within_a_wall() {
    let map = rooms(hole(), &[(AHEAD, false)]);
    for position in [[20.0, 50.0, 0.5], [20.0, 50.0, -10.0], [-10.0, 50.0, 50.0]] {
        assert!(Visible::new(&map, &view(position), &VisibilitySettings::default(), |_| true).is_none());
    }
}

#[test]
fn a_leeway_shows_what_one_would_see_from_beside_the_camera() {
    let map = rooms(hole(), &[(BEHIND_THE_WALL, false)]);
    let look = |leeway| {
        let settings = VisibilitySettings { leeway, ..VisibilitySettings::default() };
        Visible::new(&map, &view(CAMERA), &settings, |_| true).unwrap().objects
    };
    assert_eq!(look(0.0), [false]);
    // From 18 to the other side, the edge of the opening hides what is beyond 88 there, and the object starts at 85.
    assert_eq!(look(18.0), [true]);
}

#[test]
fn objects_are_shown_from_some_distances_only() {
    let mut map = rooms(hole(), &[(AHEAD, false)]);
    // The camera is 160 before it.
    for (near, far, is_shown) in [(0.0, 159.0, false), (0.0, 161.0, true), (159.0, 161.0, true), (161.0, 200.0, false)]
    {
        map.objects[0].distances =
            Some(ShownDistances { bounds: AHEAD, near_squared: near * near, far_squared: far * far });
        let seen = Visible::new(&map, &view(CAMERA), &VisibilitySettings::default(), |_| true).unwrap();
        assert_eq!(seen.objects, [is_shown], "{near} to {far}");
    }
}

#[test]
fn tiles_count_from_the_camera_on() {
    let eye = Eye::new(&view(CAMERA), &Rectangle::WHOLE);
    // Relative to the camera, whose view begins at 1.
    let before_the_view = bounds([0.2, -0.1, -0.1], [0.8, 0.1, 0.1]);
    assert!(eye.sees_tile(&before_the_view) && !eye.sees(&before_the_view, 0.0));
    let in_view = bounds([5.0, -0.1, -0.1], [6.0, 0.1, 0.1]);
    assert!(eye.sees_tile(&in_view) && eye.sees(&in_view, 0.0));
    let behind = bounds([-6.0, -0.1, -0.1], [-5.0, 0.1, 0.1]);
    assert!(!eye.sees_tile(&behind) && !eye.sees(&behind, 0.0));
    let beside = bounds([5.0, 7.0, -0.1], [6.0, 8.0, 0.1]);
    assert!(!eye.sees_tile(&beside) && !eye.sees(&beside, 0.0));
}
