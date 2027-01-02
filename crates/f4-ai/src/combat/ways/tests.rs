//! Ways on a made-up floor of five by five squares with sides of 100.

use std::sync::Arc;

use f4_core::maths::Sphere;
use f4_forms::{
    Any, Link,
    form::FormId,
    navigation::{MeshInfo, Navigation, NavigationMap},
    navmesh::{Grid, NavMesh, Place, Triangle},
};
use f4_navigation::{
    Destination, Gateway, Hazard, HazardKind, Map, Meshes, Outcome, Passage, PathBuilder, PathSettings, Presence,
    Start, Surroundings, Walker,
};
use glam::Vec3;

use super::{
    Aim, Area, Areas, Covered, Covers, Danger, Digging, FightingPlaceSettings, KeepAway, PossibleGoal, Range, Request,
    SearchSettings, Shoot, Shooter, Spot, TakeCover, Usual, Way, WayFinder,
};
use crate::combat::{
    questions::{distances::HeightSettings, ground::RoomSettings},
    shapes::{Member, Solid},
};

const SQUARES: u16 = 5;
const SIDE: f32 = 100.0;
fn room() -> Place {
    Place::Cell(Some(Link::new(FormId(0x800))))
}

#[derive(Debug)]
struct Quiet;

impl Surroundings for Quiet {
    fn presence(&self, _: Place) -> Presence {
        Presence::Attached
    }

    fn gateway(&self, _: Link<Any>) -> Option<Gateway> {
        None
    }

    fn passage(&self, _: Link<Any>) -> Passage {
        Passage::Open
    }

    fn obstacles(&self, _: Link<Navigation>) -> Vec<Sphere> {
        Vec::new()
    }

    fn water_height(&self, _: Vec3, _: Place) -> f32 {
        f32::MIN
    }
}

/// A level floor. Nobody gets to the squares that are walls, and those who dig get into the ground at soft ones.
struct Stage {
    map: Map,
    meshes: Meshes,
    settings: PathSettings,
    search: SearchSettings,
    heights: HeightSettings,
    walker: Walker,
}

impl Stage {
    fn new(is_wall: impl Fn(u16, u16) -> bool, is_soft: impl Fn(u16, u16) -> bool) -> Self {
        const NONE: u16 = u16::MAX;
        const SOFT: u32 = 1 << 6;
        const DELETED: u32 = 1 << 5;
        let beside = |x: Option<u16>, y: Option<u16>, upper: u16| match (x, y) {
            (Some(x), Some(y)) if x < SQUARES && y < SQUARES && !is_wall(x, y) => 2 * (y * SQUARES + x) + upper,
            _ => NONE,
        };
        let mut triangles = Vec::new();
        for (x, y) in (0..SQUARES).flat_map(|y| (0..SQUARES).map(move |x| (x, y))) {
            let corner = |x: u16, y: u16| y * (SQUARES + 1) + x;
            let [a, b, c, d] = [corner(x, y), corner(x + 1, y), corner(x + 1, y + 1), corner(x, y + 1)];
            let lower =
                [beside(Some(x), y.checked_sub(1), 1), beside(Some(x + 1), Some(y), 1), beside(Some(x), Some(y), 1)];
            let upper =
                [beside(Some(x), Some(y), 0), beside(Some(x), Some(y + 1), 0), beside(x.checked_sub(1), Some(y), 0)];
            let is_wall = is_wall(x, y);
            let flags = if is_wall { DELETED } else { 0 } | if is_soft(x, y) { SOFT } else { 0 };
            for (vertices, neighbors) in [([a, b, c], lower), ([a, c, d], upper)] {
                let neighbors = if is_wall { [NONE; 3] } else { neighbors };
                triangles.push(Triangle { vertices, neighbors, height: 200.0, flags, ..Triangle::default() });
            }
        }
        let side = f32::from(SQUARES) * SIDE;
        let all = (0..).take(triangles.len()).collect();
        let grid =
            Grid { size: 1, square: [side; 2], min: [0.0, 0.0, -10.0], max: [side, side, 10.0], triangles: vec![all] };
        let corners =
            (0..=SQUARES).flat_map(|y| (0..=SQUARES).map(move |x| [f32::from(x) * SIDE, f32::from(y) * SIDE, 0.0]));
        let mesh = NavMesh { vertices: corners.collect(), triangles, grid, ..NavMesh::default() };

        let number = Link::new(FormId(0x900));
        let info = MeshInfo {
            flags: 0,
            position: [0.0; 3],
            preferred: 0.0,
            neighbors: vec![None],
            preferred_neighbors: Vec::new(),
            doors: Vec::new(),
            border: None,
            place: Some(room()),
        };
        let map = Map::new(NavigationMap { meshes: [(number, info)].into(), ..NavigationMap::default() });
        let mut meshes = Meshes::default();
        meshes.insert(number, Arc::new(mesh)).unwrap();
        Self {
            map,
            meshes,
            settings: PathSettings::default(),
            search: SearchSettings::default(),
            heights: HeightSettings::default(),
            walker: Walker { radius: 10.0, ..Walker::default() },
        }
    }

    /// A floor with a wall across the middle column, except in some rows.
    fn with_gaps(gaps: &'static [u16]) -> Self {
        Self::new(|x, y| x == 2 && !gaps.contains(&y), |x, _| x != 2)
    }

    fn finder(&self) -> WayFinder<'_> {
        let Self { map, meshes, settings, walker, .. } = self;
        WayFinder {
            ground: PathBuilder { map, meshes, surroundings: &Quiet, settings, walker },
            off_meshes: None,
            settings: &self.search,
            heights: &self.heights,
            old: None,
            keeps_steps: false,
        }
    }
}

fn at(x: f32, y: f32) -> Vec3 {
    Vec3::new(x, y, 0.0)
}

fn request(start: Vec3, goal: Vec3) -> Request {
    let start = Start { position: start, place: room(), heading: None };
    Request::new(f4_navigation::Request::new(start, Destination::new(goal, room())))
}

/// Whether a way goes through a row of squares in the middle column.
fn goes_through(way: &Way, row: u16) -> bool {
    let ends = way.path.points.windows(2).map(|ends| [ends[0].position, ends[1].position]);
    let middle = f32::midpoint(2.0 * SIDE, 3.0 * SIDE);
    let crossings = ends.filter(|[from, to]| (from.x < middle) != (to.x < middle));
    let heights = crossings.map(|[from, to]| from.y + (to.y - from.y) * (middle - from.x) / (to.x - from.x));
    heights.into_iter().any(|y| (f32::from(row) * SIDE..=f32::from(row + 1) * SIDE).contains(&y))
}

const START: Vec3 = Vec3::new(50.0, 240.0, 0.0);
const GOAL: Vec3 = Vec3::new(450.0, 240.0, 0.0);

#[test]
fn goes_straight_or_around_a_wall() {
    let open = Stage::new(|_, _| false, |_, _| false);
    let way = open.finder().go_to(&request(START, GOAL));
    assert_eq!(way.path.points.iter().map(|point| point.position).collect::<Vec<_>>(), [START, GOAL]);

    let way = Stage::with_gaps(&[0]).finder().go_to(&request(START, GOAL));
    assert!(way.path.outcome == Outcome::Complete && goes_through(&way, 0), "{way:?}");
    let way = Stage::with_gaps(&[]).finder().go_to(&request(START, GOAL));
    assert!(way.path.outcome == Outcome::Incomplete && way.path.points.iter().all(|point| point.position.x <= 200.0));
}

#[test]
fn keeps_to_its_areas_and_away_from_hazards() {
    let stage = Stage::with_gaps(&[1, 4]);
    let usual = request(START, GOAL);
    assert!(goes_through(&stage.finder().go_to(&usual), 1));

    let gap = Sphere { center: at(250.0, 150.0), radius: 90.0 };
    let hazard = Hazard { position: gap.center, radius: gap.radius, cost: f32::MAX, kind: HazardKind::Sphere };
    let avoiding =
        Request { path: f4_navigation::Request { hazards: vec![hazard], ..usual.path.clone() }, ..usual.clone() };
    assert!(goes_through(&stage.finder().go_to(&avoiding), 4));

    let member = Member { id: 1, shape: Solid::Ball(gap).into(), is_forbidden: true };
    let areas = Areas { all: vec![Area { member, is_preferred: false }] };
    let inside = Request { areas, ..usual };
    let way = stage.finder().go_to(&Request { keeps_to_triangles: true, ..inside.clone() });
    assert!(goes_through(&way, 4), "{way:?}");
    // Nobody asks for areas when a way is straightened.
    assert!(goes_through(&stage.finder().go_to(&inside), 1));
}

#[test]
fn digs_where_the_ground_is_soft() {
    let stage = Stage::with_gaps(&[]);
    let digging = Request { digging: Digging::Gladly, ..request(START, GOAL) };
    let way = stage.finder().go_to(&digging);
    let &[first] = &way.digs_in[..] else { panic!("{way:?}") };
    let heights: Vec<_> = way.path.points[first..first + 4].iter().map(|point| point.position.z).collect();
    assert_eq!(heights, [0.0, -1024.0, -1024.0, 0.0]);
    assert_eq!(way.path.outcome, Outcome::Complete);

    let hard = Stage::new(|x, _| x == 2, |_, _| false);
    assert_eq!(hard.finder().go_to(&digging).path.outcome, Outcome::Incomplete);
}

#[test]
fn stays_on_the_old_way_unless_another_one_is_much_better() {
    let stage = Stage::with_gaps(&[0, 4]);
    let from_above = request(at(50.0, 320.0), at(450.0, 320.0));
    let from_below = request(at(50.0, 180.0), at(450.0, 180.0));
    let old = stage.finder().go_to(&from_above);
    assert!(goes_through(&old, 4) && goes_through(&stage.finder().go_to(&from_below), 0));
    let finder = WayFinder { old: Some(&old), ..stage.finder() };
    assert!(goes_through(&finder.go_to(&from_below), 4));
    assert!(goes_through(&finder.go_to(&request(at(150.0, 50.0), at(350.0, 50.0))), 0));
}

#[test]
fn chooses_among_goals_by_what_they_cost() {
    let stage = Stage::new(|_, _| false, |_, _| false);
    let goal = |position, cost| PossibleGoal { position, place: room(), radius: 20.0, cost };
    let choose = |goals: &[PossibleGoal]| stage.finder().go_to_any(&request(START, GOAL), goals).1;
    let [near, far] = [at(150.0, 240.0), at(450.0, 240.0)];
    assert_eq!(choose(&[goal(far, 0.0), goal(near, 0.0)]), Some(1));
    assert_eq!(choose(&[goal(far, 0.0), goal(near, 1000.0)]), Some(0));
    assert_eq!(choose(&[]), None);
    // Of two on one triangle, both get lost if the second one costs less, as in the original.
    let beside = near + at(5.0, 0.0);
    assert_eq!(choose(&[goal(far, 0.0), goal(near, 10.0), goal(beside, 0.0)]), Some(0));
    assert_eq!(choose(&[goal(far, 0.0), goal(near, 0.0), goal(beside, 10.0)]), Some(1));
}

/// Nothing is dangerous, and everybody can be hit from the right half only. There is cover at the end of each square.
#[derive(Debug)]
struct Plain;

impl Danger for Plain {
    fn threatens(&self, _: Sphere, _: f32) -> bool {
        false
    }

    fn score(&self, _: Sphere, _: f32) -> f32 {
        0.0
    }
}

impl Aim for Plain {
    fn is_free(&self, _: Vec3) -> bool {
        true
    }

    fn reaches(&self, _: Vec3) -> bool {
        true
    }

    fn sees(&self, eyes: Vec3) -> bool {
        eyes.x > 300.0
    }
}

impl Covers for Plain {
    fn has_cover(&self, _: &Spot) -> bool {
        true
    }

    fn places(&mut self, spot: &Spot) -> Vec<Covered> {
        let corner = (spot.place.position / SIDE).floor() * SIDE;
        vec![Covered { place: corner + at(90.0, 50.0), rank: 6 }]
    }

    fn is_good(&mut self, _: usize, spot: &Spot) -> bool {
        spot.place.position.x > 300.0
    }
}

#[test]
fn finds_places_to_keep_away_shoot_and_hide() {
    let stage = Stage::new(|_, _| false, |_, _| false);
    let request = Request { has_goal: false, ..request(START, GOAL) };
    let last = |way: &Way| {
        assert_eq!(way.path.outcome, Outcome::Complete);
        way.path.points.last().unwrap().position
    };

    let mut away = KeepAway { from: at(0.0, 240.0), distance: 300.0 };
    let way = stage.finder().look_for(&request, &mut away, &Usual);
    assert!(last(&way).distance(away.from) >= 300.0 && last(&way).x < 420.0);
    assert_eq!(way.goal.position, last(&way));

    let (settings, needs) = (FightingPlaceSettings::default(), RoomSettings::default());
    let range = Range { target: at(480.0, 480.0), least: 100.0, most: 400.0 };
    let shooter = Shooter {
        range,
        possible_range: range,
        aims_at: range.target,
        aim: &Plain,
        danger: &Plain,
        ground: stage.finder().ground,
        start: START,
        space: room(),
        speed: 100.0,
        eyes: Vec3::Z * 100.0,
        settings: &settings,
        room: &needs,
    };
    // In the game, this is not quite 7 steps of 5 degrees upward.
    let edge = Vec3::new(1945.1766, 499.40466, 1406.2004);
    assert_eq!(Shooter { aims_at: Vec3::ZERO, ..shooter }.direction_of(edge), [15, -6]);
    let mut shoot = Shoot::new(shooter);
    let place = last(&stage.finder().look_for(&request, &mut shoot, &Usual));
    assert!(place.x > 300.0 && (100.0..=400.0).contains(&place.distance(range.target)), "{place}");

    let mut plain = Plain;
    let mut cover = TakeCover::new(range, &mut plain, &settings);
    let place = last(&stage.finder().look_for(&request, &mut cover, &Usual));
    assert!(place.x > 300.0 && place.x % SIDE == 90.0 && place.y % SIDE == 50.0, "{place}");
}
