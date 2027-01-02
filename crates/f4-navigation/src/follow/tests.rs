//! Whole ways along paths, without the game.

use std::collections::VecDeque;

use f4_forms::form::FormId;

use super::{
    flyer::{FlySettings, FlyStage, Flyer},
    saved::PathArchive,
    traveler::{Places, TravelStage, Traveler},
    walker::{Follower, Stage, Stopped},
    *,
};
use crate::{
    Action, Stop,
    walk::{
        angles::{direction, wrapped},
        correction::Movement,
        saved::Archive,
        steering::{Freedom, Steering, Surroundings as Beside},
    },
};

const FRAME: f32 = 1.0 / 30.0;

/// A world without others, where a door is from which somebody comes out to the east.
#[derive(Debug, Default)]
struct Empty {
    sight: Option<Sight>,
}

impl Around for Empty {
    fn is_on(&self, _: Footing) -> bool {
        true
    }

    fn has_others(&self) -> bool {
        false
    }

    fn seconds_to_others(&self, _: Vec3) -> Option<f32> {
        None
    }

    fn door_distance(&self, _: Link<Any>) -> f32 {
        100.0
    }

    fn door_heading(&self, _: Link<Any>) -> Option<f32> {
        Some(std::f32::consts::FRAC_PI_2)
    }

    fn look_along(&mut self, _: Vec3, _: Vec3, _: f32) {
        self.sight = Some(Sight::Free);
    }

    fn sight(&mut self) -> Sight {
        self.sight.take().unwrap_or(Sight::Unknown)
    }
}

/// The only animation that somebody has, if any. It begins paths.
#[derive(Clone, Debug, Default)]
struct OneAnimation {
    movement: Option<Movement>,
    plays: bool,
}

impl Animations for OneAnimation {
    type Animation = ();

    fn candidates(&mut self, request: &transitions::Request) -> Vec<Candidate<()>> {
        let fits = request.purpose == transitions::Purpose::PathStart;
        let candidate =
            |movement| Candidate { animation: (), movement, average_turn: Vec3::ZERO, release: None, steps: [None; 4] };
        self.movement.filter(|_| fits).map(candidate).into_iter().collect()
    }

    fn play(&mut self, (): (), _: Correction) {
        self.plays = true;
    }

    fn forget(&mut self) {
        self.plays = false;
    }

    fn is_waiting(&self) -> bool {
        false
    }

    fn is_playing(&self) -> bool {
        self.plays
    }

    fn stop(&mut self, _: f32) {
        self.plays = false;
    }
}

impl PathAnimations for OneAnimation {
    fn along_path(
        &mut self,
        _: &transitions::Request,
        _: &Body,
        _: &dyn Walked,
        _: Ahead,
        _: f32,
    ) -> Option<Candidate<()>> {
        None
    }

    fn begin(&mut self, (): (), _: Option<&Correction>) -> bool {
        self.plays = true;
        true
    }

    fn speed_for_steps(&mut self, _: f32, _: f32, _: &[Option<f32>; 4]) -> Option<f32> {
        None
    }

    fn restore(&mut self, (): (), purpose: transitions::Purpose) -> Option<Candidate<()>> {
        let velocity = Vec3::ZERO;
        let request = transitions::Request {
            purpose,
            velocity,
            turn: velocity,
            wanted: transitions::Wanted::default(),
            speeds: [[0.0; 4]; 7],
            is_quick_turn: false,
            is_corrected: false,
        };
        self.candidates(&request).pop()
    }
}

fn cell(number: u32) -> Place {
    Place::Cell(Some(Link::new(FormId(number))))
}

/// A path through these points, which all are in a cell.
fn course(points: &[Vec3]) -> Course {
    let point = |(number, position): (usize, &Vec3)| {
        let before = points[number.saturating_sub(1)];
        let after = points[(number + 1).min(points.len() - 1)];
        PathPoint {
            footing: Footing::Unknown,
            position: *position,
            tangent: (after - before) * 0.5,
            is_in_water: false,
            action: None,
            is_not_loaded: false,
        }
    };
    let stop = |position| Stop { position, place: cell(1), mesh: None, triangle: None, is_exact: true, door: None };
    let ends = [points[0], points[points.len() - 1]];
    Course::from(Path {
        stops: ends.map(stop).to_vec(),
        loaded: Some(0..=1),
        points: points.iter().enumerate().map(point).collect(),
        outcome: Outcome::Complete,
    })
}

/// Somebody who wants to run to the end of a path.
fn task(course: &Course) -> Task {
    let [start, .., goal] = course.path.stops.as_slice() else { panic!("no goal: {course:?}") };
    Task {
        start: start.position,
        goal: Destination::new(goal.position, goal.place),
        is_open: false,
        is_soft: false,
        facing_tolerance: 0.1,
        end_pace: 0.0,
        usual: Usual { pace: 2.0, acceleration: 2.0 },
        deceleration: 2.0,
        radius: 20.0,
        float_height: None,
        cuts_corners: false,
        manner: Manner::default(),
    }
}

/// Somebody who can go to all sides.
fn body() -> Body {
    let speeds = [
        [0.0, 80.0, 200.0, 200.0],
        [0.0, 90.0, 210.0, 210.0],
        [0.0, 100.0, 300.0, 500.0],
        [0.0, 60.0, 150.0, 150.0],
        [0.0; 4],
        [0.0; 4],
        [1.0, 2.0, 3.0, 4.0],
    ];
    Body { speeds, can_turn: true, ..Body::default() }
}

fn now(body: &Body) -> Now<'_> {
    let viewer = Viewer { position: body.position, angles: body.angles, height: 0.0, leans: false };
    Now {
        body,
        viewer,
        target: None,
        path_radius: 20.0,
        radius: 20.0,
        current_speed: body.motion.speed,
        hold: Hold::Level,
        moves_freely: true,
        time: 0.0,
        seconds: FRAME,
    }
}

/// Around a corner to the east.
const CORNER: [Vec3; 3] = [Vec3::ZERO, Vec3::new(0.0, 500.0, 0.0), Vec3::new(600.0, 500.0, 0.0)];

/// Somebody on their way, with what they have gone through.
struct Trip {
    follower: Follower<()>,
    body: Body,
    steering: Steering,
    around: Empty,
    animations: OneAnimation,
    settings: Settings,
    stages: Vec<Stage>,
    events: Vec<Event>,
}

impl Trip {
    fn new(task: Task, course: Course) -> Self {
        let mut trip = Self {
            follower: Follower::default(),
            body: Body { position: task.start, ..body() },
            steering: Steering::default(),
            around: Empty::default(),
            animations: OneAnimation::default(),
            settings: Settings::default(),
            stages: Vec::new(),
            events: Vec::new(),
        };
        trip.act(|follower, now, surroundings| follower.set_path(task, course, now, surroundings));
        trip
    }

    fn act<R>(
        &mut self,
        action: impl FnOnce(&mut Follower<()>, &Now<'_>, &mut Surroundings<'_, OneAnimation>) -> R,
    ) -> R {
        let animations = self.animations.movement.is_some().then_some(&mut self.animations);
        let mut surroundings = Surroundings { around: &mut self.around, animations, settings: &self.settings };
        action(&mut self.follower, &now(&self.body), &mut surroundings)
    }

    /// Goes on for a frame, in the way that the path wants.
    fn go_on(&mut self) {
        let steps = self.act(|follower, now, surroundings| follower.next(now, surroundings));
        self.events.extend(steps.events);
        if self.stages.last() != Some(&self.follower.stage()) {
            self.stages.push(self.follower.stage());
        }
        let turn = Vec3::splat(4.0);
        let limits = Limits { acceleration: 600.0, deceleration: 600.0, turn, turn_acceleration: 30.0 };
        let Some(plan) = steps.wish.plan(&self.body, limits, FRAME) else { return };
        let freedom = Freedom { moves_freely: true, turns_freely: false };
        let beside = Beside { animations: &mut self.animations, freedom, path: None, errand: None, last: None };
        let mut step = crate::walk::Step::default();
        self.steering.next(&plan, &self.body, beside, &self.settings.walk, &mut step);
        let body = &mut self.body;
        body.angles += step.turn * FRAME;
        body.angles.z = wrapped(body.angles.z);
        body.position += direction(body.angles + step.motion.direction) * step.motion.speed * FRAME + steps.drift;
        (body.motion, body.turn) = (step.motion, step.turn);
    }

    fn go(&mut self, seconds: f32) {
        for _ in 0..(seconds / FRAME) as u32 {
            self.go_on();
        }
    }
}

#[test]
fn a_path_leads_around_a_corner() {
    let course = course(&CORNER);
    let task = task(&course);
    let mut trip =
        Trip::new(Task { goal: Destination { facing: Some(Facing::Heading(0.0)), ..task.goal }, ..task }, course);
    trip.go(1.0);
    assert!(trip.follower.is_walking() && !trip.follower.has_arrived());
    let left = trip.follower.goal_distance().unwrap();
    assert!((700.0..1100.0).contains(&left), "{left}");
    for _ in 0..240 {
        let Body { position, .. } = trip.body;
        // The path swings out before the corner, and nobody gets far from it.
        assert!(position.x > -60.0 && position.y < 560.0 && (position.x < 40.0 || position.y > 300.0), "{position}");
        trip.go_on();
    }
    assert!(trip.follower.has_arrived(), "{:?}", trip.follower);
    let Body { position, angles, motion, .. } = trip.body;
    assert!(position.distance(CORNER[2]) < 40.0 && motion.speed < 5.0, "{position} {motion:?}");
    assert!(wrapped(angles.z).abs() < 0.11, "{angles}");
    assert_eq!(trip.stages.last(), Some(&Stage::Arrived));
    assert!(trip.stages.contains(&Stage::Walks) && trip.stages.contains(&Stage::TurnsAtGoal), "{:?}", trip.stages);
}

#[test]
fn who_looks_the_wrong_way_turns_first() {
    let course = course(&CORNER);
    let mut trip = Trip::new(task(&course), course);
    trip.body.angles.z = 3.0;
    trip.go(0.2);
    assert_eq!(trip.follower.stage(), Stage::TurnsToPath);
    assert!(trip.body.position.length() < 1.0, "{}", trip.body.position);
    trip.go(2.0);
    assert!(trip.follower.is_walking(), "{:?}", trip.stages);
}

#[test]
fn doors_are_events() {
    let mut course = course(&CORNER);
    let door = Link::new(FormId(7));
    course.path.points[1].action = Some(Action::Door(door));
    let mut trip = Trip::new(task(&course), course);
    trip.go(5.0);
    assert_eq!(trip.events.first(), Some(&Event::Approaches(door)));
    assert!(trip.events.contains(&Event::Acts(1)), "{:?}", trip.events);
}

#[test]
fn an_animation_begins_a_path() {
    let course = course(&CORNER);
    let manner = Manner { needs_start: true, ..Manner::default() };
    let task = Task { manner, ..task(&course) };
    let mut trip = Trip::new(task, course.clone());
    trip.animations.movement = Some(Movement { translation: Vec3::Y * 50.0, duration: 1.0, ..Movement::default() });
    trip.go(0.1);
    assert!(trip.animations.plays, "{:?}", trip.follower);
    assert_eq!(trip.follower.stage(), Stage::PlaysStart);
    trip.animations.plays = false;
    trip.follower.animation_ended();
    trip.go(0.2);
    assert!(trip.follower.is_walking(), "{:?}", trip.follower);

    // Who has to begin with an animation does not go without one.
    let mut trip = Trip::new(task, course);
    trip.go(0.2);
    assert!(trip.follower.was_interrupted(), "{:?}", trip.follower);
}

#[test]
fn a_path_can_be_left() {
    let course = course(&CORNER);
    let mut trip = Trip::new(task(&course), course);
    trip.go(1.0);
    let settings = Settings::default();
    assert!(!trip.follower.needs_path(&now(&trip.body), &settings));
    let pushed = Body { position: trip.body.position + Vec3::X * 300.0, ..trip.body };
    assert!(trip.follower.needs_path(&now(&pushed), &settings));
    assert_eq!(trip.act(|follower, now, around| follower.stop_walking(now, around, false)), Stopped::Not);
    assert_eq!(trip.act(|follower, now, around| follower.stop_walking(now, around, true)), Stopped::OnTheWay);
    assert!(trip.follower.was_interrupted() && trip.follower.course().is_none());
    assert_eq!(trip.follower.goal_distance(), None);
}

#[test]
fn flyers_get_to_their_goal() {
    let points = [CORNER[0], CORNER[1] + Vec3::Z * 200.0, CORNER[2] + Vec3::Z * 300.0];
    let mut course = course(&points);
    course.path.stops =
        course.path.points.iter().map(|at| Stop { position: at.position, ..course.path.stops[0] }).collect();
    let (mut flyer, mut body) = (Flyer::default(), body());
    // Who wants to stop there is very slow before it.
    flyer.set_path(Task { end_pace: 2.0, ..task(&course) }, course);
    (body.medium, body.motion.speed) = (crate::walk::Medium::Open, 50.0);
    let (settings, facing) = (FlySettings::default(), facing::FacingSettings::default());
    let mut highest = 0.0_f32;
    for _ in 0..900 {
        let wish = flyer.next(&now(&body), Vec3::ONE, &settings, &facing);
        if flyer.stage() == FlyStage::Arrived {
            break;
        }
        body.motion.speed = flyer.speed(&now(&body), &settings);
        body.position += direction(wish.going.unwrap().direction) * body.motion.speed * FRAME;
        highest = highest.max(body.position.z);
    }
    assert!(flyer.has_arrived(), "{flyer:?}");
    assert!(body.position.distance(points[2]) < 40.0 && highest < 340.0, "{}", body.position);
}

/// Cells without an edge.
struct Everywhere;

impl Places for Everywhere {
    fn is_close(&self, here: (Vec3, Place), there: (Vec3, Place), distance: f32) -> bool {
        here.1 == there.1 && here.0.distance(there.0) < distance
    }

    fn cell_at(&self, _: Vec3, near: Place) -> Option<Place> {
        Some(near)
    }
}

#[test]
fn travelers_go_through_doors() {
    let mut course = course(&CORNER);
    let inside = Vec3::new(5000.0, 0.0, 0.0);
    course.path.stops = vec![
        Stop { position: CORNER[0], ..course.path.stops[0] },
        Stop { position: CORNER[1], door: Some(Link::new(FormId(7))), ..course.path.stops[0] },
        Stop { position: inside, place: cell(2), ..course.path.stops[0] },
        Stop { position: inside + Vec3::X * 1000.0, place: cell(2), ..course.path.stops[0] },
    ];
    let task = task(&course);
    let (mut traveler, mut body, mut place) = (Traveler::default(), body(), cell(1));
    traveler.set_path(task, course);
    let mut has_acted = false;
    for _ in 0..40 {
        for event in traveler.next(&body, place, 1.0, &Everywhere) {
            match event {
                Event::Warps(warp) => (body.position, body.angles, place) = (warp.position, warp.angles, warp.place),
                Event::Acts(stop) => {
                    // Who opens the door also puts them to the other side.
                    assert_eq!(stop, 1);
                    (body.position, place, has_acted) = (inside, cell(2), true);
                }
                Event::Approaches(_) => {}
            }
        }
    }
    assert!(has_acted && place == cell(2), "{place:?}");
    assert_eq!(traveler.stage(), TravelStage::Arrived);
    assert!(body.position.distance(task.goal.position) <= task.goal.radius + 1.0, "{}", body.position);
}

/// A save in memory. What it has is read in the order in which it was written.
#[derive(Debug, Default)]
struct Memory {
    numbers: VecDeque<u32>,
    task: Option<Task>,
    course: Option<Course>,
    is_read: bool,
}

impl Memory {
    fn pass(&mut self, value: u32) -> u32 {
        if self.is_read {
            return self.numbers.pop_front().unwrap();
        }
        self.numbers.push_back(value);
        value
    }
}

impl Archive for Memory {
    fn version(&self) -> u32 {
        33
    }

    fn number(&mut self, value: &mut f32) {
        *value = f32::from_bits(self.pass(value.to_bits()));
    }

    fn whole(&mut self, value: &mut u32) {
        *value = self.pass(*value);
    }

    fn flag(&mut self, value: &mut bool) {
        *value = self.pass(u32::from(*value)) != 0;
    }
}

impl PathArchive<()> for Memory {
    fn task(&mut self, task: &mut Option<Task>) {
        if self.is_read { *task = self.task } else { self.task = *task }
    }

    fn course(&mut self, course: &mut Option<Course>) {
        if self.is_read { course.clone_from(&self.course) } else { self.course.clone_from(course) }
    }

    fn listener(&mut self) {}

    fn animation(&mut self, animation: &mut Option<()>) {
        *animation = Some(());
    }

    fn animation_number(&mut self, animation: &mut Option<()>) {
        *animation = Some(());
    }
}

#[test]
fn a_walk_goes_on_after_a_save() {
    let course = course(&CORNER);
    let mut trip = Trip::new(task(&course), course);
    trip.go(1.5);
    let mut memory = Memory::default();
    trip.follower.visit(&mut memory);
    memory.is_read = true;
    let mut follower = Follower::default();
    follower.visit(&mut memory);
    follower.restore(None::<&mut OneAnimation>);
    assert!(memory.numbers.is_empty(), "{memory:?}");
    assert_eq!((follower.stage(), follower.spot()), (trip.follower.stage(), trip.follower.spot()));
    trip.follower = follower;
    trip.go(8.0);
    assert!(trip.follower.has_arrived(), "{:?}", trip.follower);
}

#[test]
fn a_path_that_does_not_join_is_forgotten() {
    let mut course = course(&CORNER);
    assert!(course.is_valid());
    course.path.stops[1].place = cell(2);
    assert!(!course.is_valid());
    let mut trip = Trip::new(task(&course), course);
    trip.follower.restore(None::<&mut OneAnimation>);
    assert!(trip.follower.course().is_none());
}
