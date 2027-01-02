//! Paths over small floors.

use super::*;
use crate::{
    Action, HazardKind,
    map::place_around,
    test_floor::{Floor, at},
    test_world::{TestWorld, door, info, inside, map, mesh, outside},
};

/// Two floors side by side, of 300 by 300 each.
struct Setting {
    map: Map,
    meshes: Meshes,
    world: TestWorld,
    settings: PathSettings,
    walker: Walker,
}

const FIRST: u32 = 0x800;
const SECOND: u32 = 0x801;

impl Setting {
    /// The second floor can be missing, as its cell is not loaded.
    fn new(first: Floor, second: Option<Floor>) -> Self {
        let mut meshes = Meshes::default();
        first.with_exit_to(SECOND).add(&mut meshes, FIRST);
        if let Some(second) = second {
            second.at(300.0).add(&mut meshes, SECOND);
        }
        let map = map([info(FIRST, outside(), 150.0, &[SECOND]), info(SECOND, outside(), 450.0, &[FIRST])]);
        let walker = Walker { radius: 20.0, ..Walker::default() };
        Self { map, meshes, world: TestWorld::default(), settings: PathSettings::default(), walker }
    }

    fn open() -> Self {
        Self::new(Floor::new(3, 3), Some(Floor::new(3, 3)))
    }

    fn build(&self, request: &Request) -> Path {
        let Self { map, meshes, world, settings, walker } = self;
        PathBuilder { map, meshes, surroundings: world, settings, walker }.build(request)
    }
}

fn request(from: [f32; 2], to: [f32; 2]) -> Request {
    let [from, to] = [from, to].map(|[x, y]| Vec3::new(x, y, 0.0));
    Request::new(Start { position: from, place: outside(), heading: None }, Destination::new(to, outside()))
}

fn ends(path: &Path) -> [Vec3; 2] {
    [path.points.first().unwrap().position, path.points.last().unwrap().position]
}

/// How close the corners of a path come to a position.
fn distance(path: &Path, position: Vec3) -> f32 {
    let curve = |ends: &[PathPoint]| {
        let spline = crate::Spline::new(&ends[0], &ends[1]);
        (0..=20).map(move |part| spline.point(part as f32 / 20.0))
    };
    path.points.windows(2).flat_map(curve).map(|point| point.distance(position)).fold(f32::MAX, f32::min)
}

#[test]
fn paths_go_straight_if_nothing_is_in_the_way() {
    let path = Setting::open().build(&request([50.0, 150.0], [250.0, 150.0]));
    assert_eq!((path.outcome, path.loaded.clone()), (Outcome::Complete, Some(0..=1)));
    assert_eq!(ends(&path), [Vec3::new(50.0, 150.0, 0.0), Vec3::new(250.0, 150.0, 0.0)]);
    assert!(path.points.iter().all(|point| point.position.y == 150.0));
}

#[test]
fn paths_lead_over_meshes_that_join() {
    let path = Setting::open().build(&request([50.0, 250.0], [550.0, 250.0]));
    assert_eq!(path.outcome, Outcome::Complete);
    let meshes: Vec<_> = path.stops.iter().filter_map(|stop| stop.mesh).collect();
    assert_eq!((meshes.first(), meshes.last()), (Some(&mesh(FIRST)), Some(&mesh(SECOND))));
    // The floors only join in the first row.
    let at_border = path.points.windows(2).find(|ends| ends[0].position.x <= 300.0 && ends[1].position.x > 300.0);
    assert!(at_border.is_some_and(|ends| ends[0].position.y < 200.0), "{:?}", path.points);
}

#[test]
fn paths_end_toward_what_is_not_loaded() {
    let mut setting = Setting::new(Floor::new(3, 3), None);
    let mut request = request([50.0, 50.0], [5000.0, 50.0]);
    request.goal.place = place_around(request.goal.position, outside());
    setting.map = map([info(FIRST, outside(), 150.0, &[SECOND]), info(SECOND, request.goal.place, 4500.0, &[FIRST])]);
    let path = setting.build(&request);
    let last = path.points.last().unwrap();
    assert!(last.is_not_loaded && last.position.x > 300.0, "{last:?}");
    assert!(path.points[..path.points.len() - 1].iter().all(|point| !point.is_not_loaded));
}

#[test]
fn without_a_way_paths_end_early_or_are_not_there() {
    // A wall all across the first floor.
    let setting = Setting::new(Floor::new(3, 3).with_squares(|x, _| x != 1), None);
    let mut request = request([50.0, 150.0], [250.0, 150.0]);
    request.tries = 1;
    let path = setting.build(&request);
    assert!(path.outcome == Outcome::Incomplete && ends(&path)[1].x < 100.0);
    request.allowance = Allowance::empty();
    let path = setting.build(&request);
    assert_eq!((path.outcome, path.points.len()), (Outcome::Nowhere, 0));
}

#[test]
fn gaps_that_are_too_narrow_are_avoided_at_the_next_try() {
    // The wall has a hole of one square at the bottom, and one of two squares farther away at the top.
    let floor = Floor::new(5, 7).with_squares(|x, y| x != 2 || y == 1 || y >= 5);
    let mut setting = Setting::new(floor, None);
    let mut request = request([100.0, 150.0], [400.0, 150.0]);
    let highest = |path: &Path| path.points.iter().map(|point| point.position.y).fold(0.0, f32::max);
    assert!(highest(&setting.build(&request)) < 200.0);
    setting.walker.radius = 60.0;
    let path = setting.build(&request);
    assert!(path.outcome == Outcome::Complete && highest(&path) > 500.0, "{path:?}");
    request.tries = 1;
    assert_ne!(setting.build(&request).outcome, Outcome::Complete);
}

#[test]
fn other_starts_count_if_the_first_one_is_beside_the_meshes() {
    let setting = Setting::open();
    let mut request = request([50.0, 2000.0], [250.0, 150.0]);
    let other = Vec3::new(50.0, 50.0, 0.0);
    request.other_starts = vec![Start { position: other, place: outside(), heading: None }];
    let path = setting.build(&request);
    assert_eq!((path.outcome, ends(&path)[0]), (Outcome::Complete, other));
}

#[test]
fn paths_begin_and_end_as_the_walker_looks() {
    let mut request = request([50.0, 50.0], [50.0, 250.0]);
    // Both look east, and the way goes north.
    request.start.heading = Some(std::f32::consts::FRAC_PI_2);
    request.goal.facing = Some(Facing::Toward(Vec3::new(900.0, 250.0, 0.0)));
    request.goal.is_halt = false;
    let path = Setting::open().build(&request);
    let [first, last] = [path.points.first(), path.points.last()].map(|point| point.unwrap().tangent);
    // At the start, it is how far one sees but for 1.2 times the radius. At the end, there are 50 to the wall behind.
    assert!((first - Vec3::X * (256.0 - 24.0)).length() < 0.01, "{first}");
    assert!((last - Vec3::X * 50.0).length() < 0.01, "{last}");
    // Who comes to a halt first turns there.
    request.goal.is_halt = true;
    assert!(Setting::open().build(&request).points.last().unwrap().tangent.y > 0.0);
}

#[test]
fn hazards_and_things_are_passed_at_a_distance() {
    let middle = Vec3::new(150.0, 120.0, 0.0);
    let mut setting = Setting::open();
    let mut request = request([30.0, 150.0], [270.0, 150.0]);
    assert!(distance(&setting.build(&request), middle) < 31.0);
    request.hazards = vec![Hazard { position: middle, radius: 50.0, cost: 1.0, kind: HazardKind::Blocked }];
    let path = setting.build(&request);
    assert_eq!(path.outcome, Outcome::Complete);
    assert!(distance(&path, middle) > 65.0, "{:?}", path.points);
    // Things count only for those who do not go straight.
    request.hazards.clear();
    setting.settings.straight_first = false;
    setting.world.things.insert(FIRST, vec![Sphere { center: middle, radius: 50.0 }]);
    assert!(distance(&setting.build(&request), middle) > 65.0);
}

#[test]
fn doors_to_other_cells_end_the_part_that_is_loaded() {
    let mut setting = Setting::open();
    let (outer, inner) = (0x10, 0x11);
    let with_door = |number, place, door_number| {
        let (mesh, mut info) = info(number, place, 150.0, &[]);
        info.doors = vec![Some(door(door_number))];
        (mesh, info)
    };
    setting.map = map([with_door(FIRST, outside(), outer), with_door(0x900, inside(), inner)]);
    let entrance = Vec3::new(250.0, 150.0, 0.0);
    setting.world = TestWorld::default().with_door([outer, inner], entrance, Vec3::X * 9000.0);
    let mut request = request([50.0, 150.0], [9100.0, 0.0]);
    request.goal.place = inside();
    let path = setting.build(&request);
    let last = path.points.last().unwrap();
    assert_eq!((last.action, last.position), (Some(Action::Door(door(outer))), entrance));
    assert_eq!(path.outcome, Outcome::Complete);
}

#[test]
fn walkers_have_to_get_closer_to_doors_than_to_other_goals() {
    let mut setting = Setting::open();
    let (outer, inner) = (0x10, 0x11);
    let with_door = |number, place, door_number| {
        let (mesh, mut info) = info(number, place, 150.0, &[]);
        info.doors = vec![Some(door(door_number))];
        (mesh, info)
    };
    setting.map = map([with_door(FIRST, outside(), outer), with_door(0x900, inside(), inner)]);
    // Both are 20 beyond the edge of the floor.
    let entrance = Vec3::new(150.0, 320.0, 0.0);
    setting.world = TestWorld::default().with_door([outer, inner], entrance, Vec3::X * 9000.0);
    let mut request = request([150.0, 50.0], [150.0, 320.0]);
    // Without this, the walker would go straight to the edge, and nobody would ask how close that is.
    setting.settings.straight_first = false;
    assert_eq!(setting.build(&request).outcome, Outcome::Complete);
    request.goal = Destination::new(Vec3::X * 9100.0, inside());
    assert_eq!(setting.build(&request).outcome, Outcome::Incomplete);
}

#[test]
fn goals_beside_the_meshes_can_be_moved_to_them() {
    let mut request = request([50.0, 150.0], [150.0, 330.0]);
    request.allowance |= Allowance::MOVE_GOAL;
    let path = Setting::open().build(&request);
    let end = ends(&path)[1];
    assert!(
        path.outcome == Outcome::Complete && (290.0..300.0).contains(&end.y) && (end.x - 150.0).abs() < 10.0,
        "{end}"
    );
}

#[test]
fn a_start_beside_everything_keeps_the_mesh_of_one_before() {
    // The first start is close to the meshes, and the other one in a cell without any.
    let mut request = request([50.0, 2000.0], [250.0, 150.0]);
    request.other_starts = vec![Start { position: Vec3::ZERO, place: inside(), heading: None }];
    request.allowance |= Allowance::GAPS;
    let path = Setting::open().build(&request);
    assert_eq!((path.stops[0].mesh, path.stops.last().unwrap().mesh), (None, Some(mesh(FIRST))));
    request.start.place = inside();
    assert!(Setting::open().build(&request).stops.is_empty());
}

#[test]
fn meshes_above_each_other_are_not_mixed_up() {
    let mut meshes = Meshes::default();
    let [lower, upper] = [FIRST, SECOND].map(|number| Floor::new(3, 3).add(&mut meshes, number));
    let (settings, walker) = (PathSettings::default(), Walker::default());
    let search = crate::Search::new(&meshes, &settings, &walker);
    let start = at(&meshes, lower, 40.0, 150.0);
    let straight = |goal| search.straight(start, at(&meshes, goal, 240.0, 150.0)).is_some();
    assert_eq!([lower, upper].map(straight), [true, false]);
}
