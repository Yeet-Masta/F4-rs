//! Somebody in an empty world, without the game.

use std::f32::consts::FRAC_PI_2;

use f4_core::maths::{AngleOrder, Sphere, rotation::from_angles};
use f4_forms::{Any, FormId, Link, navigation::Navigation, navmesh::Place};
use f4_navigation::{
    Action, Destination, Footing, Gateway, Moves, Outcome as Search, Passage, Path, PathPoint, Presence, Request,
    Start, Stop, Surroundings, Walker,
    avoid::{
        Size,
        choice::Evasion,
        doors::{DoorState, Doors},
        others::{self, Courtesy, Crowd, Neighbor, Standing},
    },
    controller::{
        planning::{Planner, Vigor},
        trip::{Party, TripStage},
    },
    follow::{
        Around, Course, Event, Hold, Manner, PathAnimations, Sight, Task,
        facing::Viewer,
        traveler::{Places, stops_around},
        walker::Stopped,
    },
    walk::{
        Ahead, Body, Medium, Step,
        animated::Handover,
        choice::{Animations, Candidate, Path as Way},
        correction::{Correction, Movement, Window},
        player::{Drive as PlayerDrive, Manner as PlayerManner, Player, Wish},
        steering::Usual,
        transitions::{Purpose, Request as Transition},
    },
};
use f4_save::{FormNumbers, Reader, Text, Writer};
use glam::Vec3;

use super::{
    AnimationNow, Controller, Deed, Errand, Guides, LegsNow, Lifts, Outcome, Papers, Person, Scene, Settings, Terms,
    Wings,
    messages::{Delivery, Jump, Legs, Mailbox, Message, MessageKind},
    modes::{Drive, Mode, Modes, Now},
    parts::Part,
    sets::Set,
};
use crate::movement::agents::{
    saved::{Spot, Stream, kind},
    sprint::Change,
    warp::{self, Arrival, Warp},
};

/// A flat world with nobody else. It finds no paths by itself.
#[derive(Debug)]
struct Empty;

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
        0.0
    }

    fn door_heading(&self, _: Link<Any>) -> Option<f32> {
        None
    }

    fn look_along(&mut self, _: Vec3, _: Vec3, _: f32) {}

    fn sight(&mut self) -> Sight {
        Sight::Free
    }
}

/// Others who make way for nobody.
#[derive(Default)]
struct People(Vec<Neighbor<FormId>>);

impl Crowd<FormId> for People {
    fn nearest(&self, position: Vec3, within: f32, _: usize) -> Vec<Neighbor<FormId>> {
        self.0.iter().filter(|other| other.position.distance(position) < within).copied().collect()
    }

    fn standing(&self, _: f32) -> Standing {
        Standing::default()
    }

    fn has_noticed(&self, _: FormId) -> bool {
        true
    }
}

impl Doors for Empty {
    fn closest_closed(&self, _: Footing, _: Vec3, _: f32) -> Option<(Link<Any>, Vec3)> {
        None
    }

    fn state(&self, _: Link<Any>) -> DoorState {
        DoorState::Open
    }

    fn angles(&self, _: Link<Any>) -> Option<Vec3> {
        None
    }

    fn other_side(&self, _: Link<Any>) -> Option<Link<Any>> {
        None
    }

    fn passage(&self, _: Link<Any>) -> Passage {
        Passage::Open
    }

    fn ground(&self, _: Vec3) -> Option<f32> {
        None
    }
}

impl Places for Empty {
    fn is_close(&self, here: (Vec3, Place), there: (Vec3, Place), distance: f32) -> bool {
        here.0.distance(there.0) < distance
    }

    fn cell_at(&self, _: Vec3, near: Place) -> Option<Place> {
        Some(near)
    }
}

impl Surroundings for Empty {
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

/// Remembers what was searched for.
#[derive(Default)]
struct Searches {
    /// Whether a search can begin.
    can_begin: bool,
    all: Vec<Errand>,
}

impl Guides for Searches {
    fn search(&mut self, errand: &Errand, _: u32) -> bool {
        self.all.push(errand.clone());
        self.can_begin
    }

    fn renew(&mut self, errand: &mut Errand) -> bool {
        errand.search.request.start.position += Vec3::Y;
        self.can_begin
    }

    fn accept(&mut self, _: &Errand, _: &Course) {}
}

impl Lifts for Empty {
    fn next(&mut self, _: &mut Warp, _: f32, _: Vec3) -> Option<Arrival> {
        None
    }
}

/// There are no animations.
impl Animations for Empty {
    type Animation = ();

    fn candidates(&mut self, _: &Transition) -> Vec<Candidate<()>> {
        Vec::new()
    }

    fn play(&mut self, (): (), _: Correction) {}

    fn forget(&mut self) {}

    fn is_waiting(&self) -> bool {
        false
    }

    fn is_playing(&self) -> bool {
        false
    }

    fn stop(&mut self, _: f32) {}
}

impl PathAnimations for Empty {
    fn along_path(&mut self, _: &Transition, _: &Body, _: &dyn Way, _: Ahead, _: f32) -> Option<Candidate<()>> {
        None
    }

    fn begin(&mut self, (): (), _: Option<&Correction>) -> bool {
        false
    }

    fn speed_for_steps(&mut self, _: f32, _: f32, _: &[Option<f32>; 4]) -> Option<f32> {
        None
    }

    fn restore(&mut self, (): (), _: Purpose) -> Option<Candidate<()>> {
        None
    }
}

/// Hands that want to run ahead, and to turn and look down as fast as possible.
impl Player for Empty {
    fn wish(&mut self) -> Option<Wish> {
        Some(Wish { direction: Vec3::ZERO, pace: 2.0, turn: Vec3::new(1.0, 0.0, 1.0), facing: Vec3::ZERO })
    }

    fn manner(&self) -> PlayerManner {
        PlayerManner { smoothing: Some([300.0, 300.0]), ..PlayerManner::default() }
    }

    fn restrict(&mut self, _: &PlayerDrive, _: &mut PlayerDrive, _: f32) {}

    fn finish(&mut self, _: &PlayerDrive, _: &mut f4_navigation::walk::Step) {}
}

/// Only one request and one path are ever in these saves.
struct OnePath {
    errand: Errand,
    course: Course,
}

impl Papers<()> for OnePath {
    fn errand_kind(&self, _: &Errand) -> u32 {
        kind("Errand")
    }

    fn errand(&mut self, number: u32, errand: &mut Option<Errand>, _: &mut impl Stream) {
        *errand = (number == kind("Errand")).then(|| self.errand.clone());
    }

    fn course_kind(&self, _: &Course) -> u32 {
        kind("Course")
    }

    fn course(&mut self, number: u32, course: &mut Option<Course>, _: &mut impl Stream) {
        *course = (number == kind("Course")).then(|| self.course.clone());
    }

    fn animation(&self, (): ()) -> (Text, u32) {
        (Text::default(), 0)
    }

    fn find_animation(&self, _: &Text, _: u32) -> Option<()> {
        None
    }

    fn idle(&self, (): ()) -> FormId {
        FormId(0)
    }

    fn find_idle(&self, _: FormId) -> Option<()> {
        None
    }
}

const ME: FormId = FormId(0x14);
const FRAME: f32 = 1.0 / 30.0;

fn here() -> Place {
    Place::Cell(Some(Link::new(FormId(0x800))))
}

/// A path around one corner: 300 to the north, and then 300 to the east.
fn corner() -> OnePath {
    let places =
        [(Vec3::ZERO, Vec3::Y), (Vec3::Y * 300.0, Vec3::new(1.0, 1.0, 0.0)), (Vec3::new(300.0, 300.0, 0.0), Vec3::X)];
    let (first, last) = (places[0].0, places[2].0);
    let point = |(position, way): (Vec3, Vec3)| PathPoint {
        footing: Footing::Unknown,
        position,
        tangent: way.normalize() * 300.0,
        is_in_water: false,
        action: None,
        is_not_loaded: false,
    };
    let stop = |position| Stop { position, place: here(), mesh: None, triangle: None, is_exact: true, door: None };
    let path = Path {
        loaded: Some(0..=1),
        outcome: Search::Complete,
        stops: vec![stop(first), stop(last)],
        points: places.into_iter().map(point).collect(),
    };
    let goal = Destination { radius: 20.0, ..Destination::new(last, here()) };
    let task = Task {
        start: first,
        goal,
        is_open: false,
        is_soft: false,
        facing_tolerance: 0.1,
        end_pace: 0.0,
        usual: Usual { pace: 2.0, acceleration: 1.0 },
        deceleration: 1.0,
        radius: 20.0,
        float_height: None,
        cuts_corners: false,
        manner: Manner::default(),
    };
    let start = Start { position: first, place: here(), heading: None };
    let walker = Walker { radius: 20.0, height: 120.0, moves: Moves::WALK, ..Walker::default() };
    let errand = Errand {
        search: warp::Search { request: Request::new(start, goal), walker },
        task,
        others: others::Errand { courtesy: Courtesy::Usual, pace: Some(2.0) },
        turn: Vec3::ONE,
        turn_acceleration: 2.0,
        terms: Terms::empty(),
    };
    OnePath { errand, course: Course::from(path) }
}

/// A path to the north, without any corner.
fn straight() -> OnePath {
    const PART: f32 = 1500.0;
    let OnePath { mut errand, mut course } = corner();
    for (number, point) in course.path.points.iter_mut().enumerate() {
        (point.position, point.tangent) = (Vec3::Y * PART * number as f32, Vec3::Y * PART);
    }
    let goal = Vec3::Y * PART * 2.0;
    course.path.stops[1].position = goal;
    (errand.task.goal.position, errand.search.request.goal.position) = (goal, goal);
    OnePath { errand, course }
}

/// Somebody, and where they are.
struct Somebody {
    controller: Controller<()>,
    body: Body,
    speed: f32,
    legs: LegsNow,
    is_on_stairs: bool,
    animation: AnimationNow,
    searches: Searches,
    people: People,
}

impl Somebody {
    fn new() -> Self {
        let ways = [0.0, 80.0, 300.0, 450.0];
        let turns = [1.5, 1.5, 4.5, 6.0];
        let speeds = [ways, ways, ways, ways, turns, turns, turns];
        let body = Body { speeds, medium: Medium::Ground, can_turn: true, ..Body::default() };
        Self {
            controller: Controller::new(ME),
            body,
            speed: 0.0,
            legs: LegsNow::default(),
            is_on_stairs: false,
            animation: AnimationNow::default(),
            searches: Searches::default(),
            people: People::default(),
        }
    }

    /// Lets the controller do something in the empty world.
    fn with<R>(
        &mut self,
        seconds: f32,
        act: impl FnOnce(&mut Controller<()>, &Person<'_>, &mut Scene<'_, Empty, Empty>) -> R,
    ) -> R {
        let (mut around, mut animations, mut lifts, mut hands) = (Empty, Empty, Empty, Empty);
        let body = self.body;
        let person = Person {
            body: &body,
            place: here(),
            is_attached: true,
            footing: Footing::Unknown,
            size: Size { radius: 20.0, path_radius: 25.0, width: 40.0, length: 30.0, height: 120.0 },
            viewer: Viewer::default(),
            hold: Hold::Level,
            current_speed: self.speed,
            vigor: Vigor::default(),
            evades: true,
            legs: self.legs,
            is_on_stairs: self.is_on_stairs,
            flight: Wings::default(),
            animation: self.animation,
            carried_to: None,
            time: 0.0,
            seconds,
        };
        let mut scene = Scene {
            around: &mut around,
            animations: &mut animations,
            hands: Some(&mut hands),
            guides: &mut self.searches,
            lifts: &mut lifts,
            crowd: &self.people,
            doors: &Empty,
            places: &Empty,
            cells: &Empty,
            settings: &Settings::default(),
        };
        act(&mut self.controller, &person, &mut scene)
    }

    fn drive(&mut self, drive: Drive) {
        self.with(0.0, |controller, person, scene| controller.drive(drive, false, person, scene));
    }

    fn come_near(&mut self) {
        self.controller.come_near(false);
        self.drive(Drive::Themselves);
    }

    fn go_away(&mut self) {
        self.controller.go_away(false);
        self.drive(Drive::Themselves);
    }

    fn follow(&mut self, OnePath { errand, course }: OnePath) {
        self.with(0.0, |controller, person, scene| controller.follow(errand, course, person, scene));
    }

    /// Lets a frame go by in which they stay where they are, whatever they want.
    fn stay(&mut self) -> Outcome {
        self.with(FRAME, |controller, person, scene| controller.next(person, false, scene))
    }

    /// Lets a frame go by.
    fn walk(&mut self) -> Outcome {
        let outcome = self.stay();
        let step = outcome.step;
        let way = from_angles(AngleOrder::Zxy, self.body.angles) * step.motion.velocity() * FRAME;
        self.speed = way.length() / FRAME;
        self.body.position += way;
        self.body.angles += step.turn * FRAME;
        (self.body.motion, self.body.turn) = (step.motion, step.turn);
        outcome
    }

    /// The kinds of all messages that wait.
    fn mail(&mut self) -> Vec<MessageKind> {
        let mut kinds = Vec::new();
        self.controller.mail.deliver(|_, message| {
            kinds.push(message.kind());
            Delivery::GoesOn
        });
        kinds
    }
}

#[test]
fn somebody_walks_around_a_corner_and_stops() {
    let mut somebody = Somebody::new();
    somebody.come_near();
    somebody.follow(corner());
    assert_eq!(somebody.mail(), [MessageKind::NewPath]);
    let (mut fastest, mut farthest, mut frames) = (0.0_f32, 0.0_f32, 0);
    while somebody.controller.trip().stage() == TripStage::Follows {
        somebody.walk();
        frames += 1;
        assert!(frames < 300, "{:?}", somebody.body);
        fastest = fastest.max(somebody.speed);
        // The curve stays close to its points, so they are never far from both legs of the way.
        let position = somebody.body.position;
        farthest = farthest.max(position.x.abs().min((position.y - 300.0).abs()));
    }
    // They run at 300, over about 560, and get faster and slower by 300 each second.
    assert!((60..150).contains(&frames), "{frames}");
    assert!((250.0..=301.0).contains(&fastest) && farthest < 60.0, "{fastest} {farthest}");
    let Body { position, angles, .. } = somebody.body;
    assert!(position.distance(Vec3::new(300.0, 300.0, 0.0)) < 25.0, "{position}");
    assert!((angles.z - FRAC_PI_2).abs() < 0.3, "{angles}");
    assert_eq!(somebody.mail(), [MessageKind::PathComplete]);
    for _ in 0..30 {
        somebody.walk();
    }
    assert_eq!(somebody.body.motion.speed, 0.0);
}

#[test]
fn somebody_far_away_is_put_along_their_path() {
    let mut somebody = Somebody::new();
    somebody.go_away();
    assert_eq!(somebody.controller.set(), Some(Set::Travels));
    somebody.follow(corner());
    let mut places = Vec::new();
    for _ in 0..10 {
        let deeds = somebody.with(1.0, |controller, person, scene| controller.travel(person, scene));
        assert_eq!(deeds, []);
        somebody.controller.mail.deliver(|_, message| {
            places.extend(if let Message::Warp(arrival) = message { Some(arrival.spot.position) } else { None });
            Delivery::GoesOn
        });
        places.last().into_iter().for_each(|&place| somebody.body.position = place);
    }
    // They run 300 in each second, and only the stops count: straight to the last one, which is 424 away.
    assert!(places[0].abs_diff_eq(Vec3::new(1.0, 1.0, 0.0).normalize() * 300.0, 0.1), "{places:?}");
    assert!(places.last().unwrap().distance(Vec3::new(300.0, 300.0, 0.0)) < 25.0, "{places:?}");
    assert_eq!(somebody.controller.trip().stage(), TripStage::Arrived);
}

#[test]
fn who_moves_somebody_depends_on_who_wants_to() {
    let (mut modes, now) = (Modes::default(), Now::default());
    assert_eq!(modes.drive(Drive::Animation, now), None);
    assert!(modes.come_near(true) && !modes.come_near(true));
    assert_eq!(modes.drive(Drive::Themselves, now), Some(Set::Walks));
    // The later ones of these count more.
    assert_eq!(modes.set_fixed_path(true, now), Some(Set::FollowsFixedPath));
    assert_eq!(modes.set_ordered(true, now), Some(Set::Ordered));
    assert_eq!(modes.set_forced(true, now), Some(Set::Forced));
    assert_eq!(modes.set_played(true, now), Some(Set::Played));
    assert_eq!(modes.set_flying(true, now), Some(Set::Flies));
    // An animation that moves somebody counts more than all of them, and what changes meanwhile counts afterwards.
    assert_eq!(modes.drive(Drive::Animation, now), Some(Set::PlayerAnimated));
    assert_eq!(modes.set_flying(false, now), None);
    modes.begin_frame();
    assert_eq!(modes.drive(Drive::Themselves, now), None);
    assert_eq!((modes.end_frame(now), modes.mode()), (Some(Set::Played), Mode::Played));
    assert!(modes.go_away(true));
    assert_eq!(modes.drive(Drive::Animation, now), None);
    assert_eq!(modes.drive(Drive::Themselves, now), Some(Set::Travels));
}

#[test]
fn messages_are_told_in_their_order() {
    let arrival = |x| Arrival { spot: Spot { position: Vec3::X * x, ..Spot::default() }, angles: Vec3::ZERO };
    let mut mail = Mailbox::default();
    mail.post_warp(arrival(1.0));
    mail.post(Message::Blocked);
    mail.post(Message::RanInto(None));
    mail.post_warp(arrival(2.0));
    mail.post(Message::Jump(Jump { height: 16.0, is_limited: true }));
    // Without what came before it, the second warp still comes before the jump.
    assert!(mail.forget(MessageKind::RanInto) && !mail.forget(MessageKind::RanInto));
    let mut told = Vec::new();
    mail.clone().deliver(|mail, message| {
        // What is posted meanwhile waits for the next time.
        mail.post(Message::FightWarp);
        told.push((
            message.kind(),
            if let Message::Warp(Arrival { spot, .. }) = message { spot.position.x } else { 0.0 },
        ));
        Delivery::GoesOn
    });
    use MessageKind::{Blocked, Warp};
    assert_eq!(told, [(Warp, 1.0), (Blocked, 0.0), (Warp, 2.0), (MessageKind::Jump, 0.0)]);

    let mut count = 0;
    mail.deliver(|_, _| {
        count += 1;
        if count == 2 { Delivery::Ends } else { Delivery::GoesOn }
    });
    assert!(count == 2 && mail.is_empty());
}

#[test]
fn each_kind_of_message_has_its_number() {
    for kind in MessageKind::ALL {
        assert_eq!(MessageKind::from_saved_number(kind.saved_number()), Some(kind));
    }
    // The length of "MovementMessageJump" and a checksum.
    assert_eq!((MessageKind::Jump.number(), MessageKind::Warp.number()), (19, 1_742_376_995));
    assert_eq!(MessageKind::from_saved_number(0), None);
}

fn save(controller: &Controller<()>, has_animations: bool) -> Vec<u8> {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    controller.save(Some(here()), has_animations, &mut corner(), &mut writer);
    writer.finish()
}

/// Reads a save of a version, all of it.
fn load(somebody: &mut Somebody, data: &[u8], version: u8) -> Result<(), f4_formats::Error> {
    let forms = FormNumbers::default();
    let mut reader = Reader::new(data, &forms, version);
    let done = somebody
        .with(0.0, |controller, person, scene| controller.load(false, &mut corner(), person, scene, &mut reader));
    done.and_then(|()| reader.finish())
}

#[test]
fn somebody_goes_on_after_loading() {
    let mut somebody = Somebody::new();
    somebody.come_near();
    somebody.follow(corner());
    (0..40).for_each(|_| _ = somebody.walk());
    somebody.controller.mail.post(Message::Path(f4_navigation::controller::trip::News::Fixed(true)));
    let data = save(&somebody.controller, false);

    let mut other = Somebody { body: somebody.body, speed: somebody.speed, ..Somebody::new() };
    let load = |other: &mut Somebody, data: &[u8]| load(other, data, 68);
    // What they had asked for is asked for anew. Beside that, nothing changes, and after the next time nothing at all.
    load(&mut other, &data).unwrap();
    let again = save(&other.controller, false);
    assert!(again.len() == data.len() && again.iter().zip(&data).filter(|(new, old)| new != old).count() < 6);
    load(&mut other, &again).unwrap();
    assert!(save(&other.controller, false) == again);
    assert_eq!(other.mail(), [MessageKind::NewPath, MessageKind::FixedPath]);
    somebody.mail();
    while somebody.controller.trip().stage() == TripStage::Follows {
        assert_eq!(somebody.walk().step, other.walk().step);
    }
    assert_eq!(other.controller.trip().stage(), TripStage::Arrived);

    // A save that ends too early, or has something that nobody knows, is refused.
    for length in [0, 3, 30, 200, data.len() - 1] {
        assert!(load(&mut other, &data[..length]).is_err(), "{length}");
    }
    let mut broken = data;
    broken[4..8].copy_from_slice(&77_u32.to_le_bytes());
    assert!(load(&mut other, &broken).unwrap_err().to_string().contains("nobody knows"));
}

#[test]
fn who_is_far_away_and_goes_nowhere_needs_little() {
    let mut somebody = Somebody::new();
    somebody.go_away();
    let expected = [
        &[0; 8][..],
        // Mode 10, and of the flags, that there are parts.
        &[10, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0],
        // Two stages: the path, and the plan, which goes on and was never blocked.
        &[2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 1, 0, 0, 0, 0],
        // One part, which rests and has no path.
        &[1, 0, 0, 0, 14, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        // No animations.
        &[0],
    ];
    assert_eq!(save(&somebody.controller, false), expected.concat());
}

/// What a save has of somebody who walks, with these messages and parts, and no stages.
fn walker(messages: &[&[u8]], parts: &[&[u8]]) -> Vec<u8> {
    let list = |items: &[&[u8]]| [&(items.len() as u32).to_le_bytes(), &items.concat()[..]].concat();
    // No warps wait. They walk, are near and have parts.
    let start = [&[0; 4][..], &[2, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0], &[0; 4]].concat();
    [list(messages), start, list(parts), vec![0]].concat()
}

#[test]
fn older_saves_have_less() {
    let height = 20.0_f32.to_le_bytes();
    let jump = [&19_u32.to_le_bytes()[..], &height].concat();
    for (version, message, is_limited) in [(0x12, jump.clone(), false), (0x13, [&jump[..], &[1]].concat(), true)] {
        let mut somebody = Somebody::new();
        load(&mut somebody, &walker(&[&message], &[]), version).unwrap();
        let waits = Message::Jump(Jump { height: 20.0, is_limited });
        assert!(somebody.controller.mail.messages == [Some(waits)], "{version}");
    }
    // What asks for another path knows only the path, and later also what was asked for.
    let path = [&1_u32.to_le_bytes()[..], &kind("Course").to_le_bytes()].concat();
    let errand = [&1_u32.to_le_bytes()[..], &kind("Errand").to_le_bytes()].concat();
    for (version, part) in [(10, [&[17][..], &path].concat()), (11, [&[17][..], &errand, &path].concat())] {
        let mut somebody = Somebody::new();
        load(&mut somebody, &walker(&[], &[&part]), version).unwrap();
        let ahead = &somebody.controller.parts.ahead;
        assert_eq!((ahead.errand.is_some(), ahead.course.is_some()), (version == 11, true), "{version}");
    }
    // Two versions have a flag more at the end.
    for (version, rest) in [(1, 0), (2, 1), (3, 1), (4, 0)] {
        let data = [walker(&[], &[]), vec![0; rest]].concat();
        load(&mut Somebody::new(), &data, version).unwrap();
    }
    // Parts that the game does not have any more: a number, and a flag with a number, and a form with 8 numbers.
    let old = [&[6, 9, 9, 9, 9][..], &[9, 1, 9, 9, 9, 9], &[[138].as_slice(), &[0; 35]].concat()];
    load(&mut Somebody::new(), &walker(&[], &old), 68).unwrap();
    assert!(load(&mut Somebody::new(), &walker(&[], &[&[200]]), 68).is_err());
}

#[test]
fn old_legs_keep_a_direction() {
    let kept = [0, 1, 2, 3, 4, 5].map(|number| Legs::from_parts(number, 1.0));
    let usual = Legs::Release;
    assert_eq!(kept, [Legs::Keep(1.0), Legs::BlendInto(1.0), usual, Legs::Keep(1.0), Legs::Turn, usual]);
}

#[test]
fn who_cannot_get_through_looks_for_another_way() {
    let mut somebody = Somebody::new();
    somebody.searches.can_begin = true;
    somebody.come_near();
    somebody.follow(corner());
    let mut frames = 0;
    let trouble = loop {
        let deeds = somebody.stay().deeds;
        frames += 1;
        assert!(frames < 200);
        if let Some(Deed::Avoid(trouble)) = deeds.into_iter().find(|deed| matches!(deed, Deed::Avoid(_))) {
            break trouble;
        }
    };
    // They tried for a second. The place is right before them, and others stay away from it.
    assert!(frames > 30 && trouble.position.distance(Vec3::Y * 20.0) < 15.0, "{frames} {trouble:?}");
    assert_eq!(somebody.controller.trip().stage(), TripStage::Nothing);
    // Who asks for a path after that goes around it.
    let errand = corner().errand;
    assert!(somebody.with(0.0, |controller, person, scene| controller.ask(errand, person, scene)));
    let hazards = &somebody.searches.all.last().unwrap().search.request.hazards;
    assert!(hazards.iter().any(|hazard| hazard.position == trouble.position), "{hazards:?}");
}

#[test]
fn who_has_to_turn_around_begins_in_any_direction() {
    let mut somebody = Somebody::new();
    somebody.searches.can_begin = true;
    somebody.come_near();
    let mut errand = corner().errand;
    errand.search.request.start.heading = Some(0.0);
    let mut ask = |goal: Vec3| {
        let mut errand = errand.clone();
        (errand.task.goal.position, errand.search.request.goal.position) = (goal, goal);
        let begins = somebody.with(0.0, |controller, person, scene| controller.ask(errand, person, scene));
        begins.then(|| somebody.searches.all.last().unwrap().search.request.start.heading)
    };
    assert_eq!(ask(Vec3::Y * 1000.0), Some(Some(0.0)));
    // They would walk around a goal that is close beside them.
    assert_eq!(ask(Vec3::X * 12.0), Some(None));
    assert_eq!(ask(Vec3::splat(f32::MAX)), None);
}

#[test]
fn hands_decide_less_while_an_animation_moves_the_player() {
    let mut player = Somebody::new();
    player.come_near();
    player.with(0.0, |controller, person, scene| controller.set_played(true, false, person, scene));
    // They want to run at 300, but do not begin with that.
    let Step { motion, turn } = player.stay().step;
    assert!(motion.speed > 0.0 && motion.speed < 100.0 && turn.z > 0.0, "{motion:?} {turn}");
    player.drive(Drive::AnimationButTurning);
    let Step { motion, turn } = player.stay().step;
    assert!(motion.speed == 0.0 && turn.z > 0.0, "{motion:?} {turn}");
    player.drive(Drive::Animation);
    assert_eq!(player.stay().step, Step::default());
}

#[test]
fn an_animation_takes_over() {
    let mut somebody = Somebody::new();
    somebody.legs = LegsNow { is_running: true, can_run: true, is_lame: false };
    somebody.come_near();
    somebody.controller.parts.sprint.is_wanted = true;
    somebody.follow(straight());
    assert!((0..10).any(|_| somebody.walk().deeds.contains(&Deed::Sprint(Change::Start))));
    somebody.controller.planner.evasion.blocked = 1.0;

    let movement = Movement { duration: 1.0, window: Window { start: 0.0, end: 1.0 }, ..Movement::default() };
    let correction = Correction::By { translation: Vec3::Y * 10.0, rotation: Vec3::ZERO, movement };
    somebody.animation.blends = true;
    somebody.controller.set_correction(Some(correction));
    somebody.drive(Drive::Animation);
    assert_eq!(somebody.controller.set(), Some(Set::AnimatedByWay));
    assert!(somebody.controller.parts.sprint.is_off && somebody.controller.planner.evasion.blocked == 0.0);
    // The correction begins at once.
    let push = (0..20).map(|_| somebody.stay().push.velocity.y).sum::<f32>();
    assert!(push > 0.0, "{push}");
    assert_eq!(somebody.controller.parts.animation, Handover::Blending);
    somebody.animation.blends = false;
    somebody.stay();
    assert_eq!(somebody.controller.parts.animation, Handover::Done);
}

#[test]
fn who_bumps_into_steps_does_not_get_slower() {
    let mut somebody = Somebody::new();
    somebody.is_on_stairs = true;
    somebody.come_near();
    somebody.follow(straight());
    // So close to the goal, they get slower. After a second they know that something is in the way.
    somebody.body.position = Vec3::Y * 2970.0;
    let speeds: Vec<_> = (0..90).map(|_| somebody.stay().step.motion.speed).collect();
    assert!(speeds[25] < speeds[89] && speeds[89] >= 80.0, "{speeds:?}");
    assert_eq!(somebody.controller.trip().stage(), TripStage::Follows);
}

#[test]
fn who_flies_far_away_tells_places_like_anything_else() {
    let far = |can_fly| {
        let mut somebody = Somebody::new();
        somebody.controller.go_away(can_fly);
        somebody.with(0.0, |controller, person, scene| controller.set_flying(can_fly, person, scene));
        somebody.drive(Drive::Themselves);
        somebody.follow(straight());
        somebody.with(1.0, |controller, person, scene| controller.travel(person, scene));
        (somebody.controller.mail.has(MessageKind::Warp), somebody.mail())
    };
    let told = vec![MessageKind::NewPath, MessageKind::Warp];
    assert_eq!([true, false].map(far), [(true, told.clone()), (false, told)]);
}

#[test]
fn who_travels_stops_only_if_they_must() {
    let mut somebody = Somebody::new();
    somebody.go_away();
    somebody.follow(corner());
    somebody.with(0.0, |controller, person, scene| {
        let (_, mut company) = controller.company(person, scene);
        assert_eq!([false, true, true].map(|must| company.stop(must)), [Stopped::Not, Stopped::OnTheWay, Stopped::Not]);
    });
}

#[test]
fn somebody_jumps_and_goes_through_doors() {
    let mut course = corner().course;
    let door = Link::new(FormId(0x900));
    let happens = |course: &Course, event: Event| {
        let mut somebody = Somebody::new();
        somebody.controller.parts.follower.course = Some(course.clone());
        somebody.with(0.0, |controller, person, scene| {
            controller.company(person, scene).1.tell_all(Part::Follower, [event]);
        });
        somebody.controller.mail.messages.pop().flatten()
    };
    let tell = |course: &Course| happens(course, Event::Acts(1));
    assert_eq!(happens(&course, Event::Approaches(door)), Some(Message::ApproachesDoor(Some(door))));
    assert_eq!(tell(&course), None);
    course.path.stops[1].door = Some(door);
    // Where points are, they say what there is to do.
    assert_eq!(tell(&course), None);
    course.path.points[1].action = Some(Action::Jump);
    assert_eq!(tell(&course), Some(Message::Jump(Jump { height: 16.0, is_limited: true })));
    course.path.points.clear();
    assert_eq!(tell(&course), Some(Message::UsesDoor(Some(door))));
}

#[test]
fn the_player_needs_no_correction_after_loading() {
    let mut player = Somebody::new();
    player.come_near();
    for is_played in [true, false] {
        player.with(0.0, |controller, person, scene| controller.set_played(is_played, false, person, scene));
        let movement = Movement::default();
        let correction = Correction::By { translation: Vec3::Y, rotation: Vec3::ZERO, movement };
        player.controller.set_correction(Some(correction));
        let data = save(&player.controller, false);
        let mut other = Somebody::new();
        load(&mut other, &data, 68).unwrap();
        assert_eq!(other.controller.correction.is_none(), is_played);
    }
}

#[test]
fn who_is_held_back_still_looks_as_far_as_they_wanted_to_go() {
    let mut somebody = Somebody::new();
    somebody.come_near();
    somebody.follow(straight());
    (0..60).for_each(|_| _ = somebody.walk());
    let ahead = somebody.body.position + Vec3::new(40.0, 400.0, 0.0);
    somebody.people.0 = vec![Neighbor { who: FormId(0x15), position: ahead, radius: 20.0, ..Neighbor::default() }];
    somebody.speed = 0.0;
    somebody.stay();
    assert_eq!(somebody.controller.parts.others.part.watched().len(), 1);
    // Who has arrived does not care about others any more.
    somebody.body.position = Vec3::Y * 2999.0;
    somebody.people.0[0].position = Vec3::new(40.0, 2990.0, 0.0);
    let mut frames = 0;
    while somebody.controller.trip().stage() == TripStage::Follows {
        somebody.walk();
        frames += 1;
        assert!(frames < 200);
    }
    assert_eq!(somebody.controller.trip().stage(), TripStage::Arrived);
    assert!(somebody.controller.parts.others.part.watched().is_empty());
}

#[test]
fn a_plan_is_kept_in_saves() {
    let mut somebody = Somebody::new();
    somebody.come_near();
    somebody.controller.planner = Planner { evasion: Evasion { blocked: 0.5 }, pauses: true };
    let data = save(&somebody.controller, false);
    let mut other = Somebody::new();
    load(&mut other, &data, 68).unwrap();
    assert_eq!(other.controller.planner, somebody.controller.planner);
}

#[test]
fn who_is_between_two_stops_knows_both() {
    let OnePath { course, .. } = straight();
    let around = |position| stops_around(&course.path.stops, position, here(), &Empty);
    assert_eq!([Vec3::Y * 50.0, Vec3::Y * 2000.0].map(around), [Some([0, 1]); 2]);
    assert_eq!(stops_around(&[], Vec3::ZERO, here(), &Empty), None);
}

#[test]
fn all_parts_know_the_same_errand() {
    let mut somebody = Somebody::new();
    somebody.searches.can_begin = true;
    somebody.come_near();
    somebody.follow(corner());
    somebody.with(0.0, |controller, person, scene| controller.ask_again(person, scene));
    let Controller { trip, parts, .. } = &somebody.controller;
    assert_eq!(trip.request().unwrap().search.request.start.position, Vec3::Y);
    assert!(parts.follower.errand.as_ref() == trip.request() && parts.ahead.errand.as_ref() == trip.request());
}

#[test]
fn who_was_put_along_their_path_begins_with_a_new_step() {
    let mut somebody = Somebody::new();
    somebody.come_near();
    somebody.follow(straight());
    (0..30).for_each(|_| _ = somebody.walk());
    assert!(somebody.controller.last().step.motion.speed > 100.0);
    // More time goes by at once, as when somebody waits.
    let deeds = somebody.with(600.0, |controller, person, scene| controller.travel(person, scene));
    assert_eq!(deeds, []);
    let last = *somebody.controller.last();
    assert_eq!((last.step, last.seconds, last.position), (Step::default(), 600.0, somebody.body.position));
}
