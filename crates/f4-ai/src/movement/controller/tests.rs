//! Somebody in an empty world, without the game.

use std::f32::consts::FRAC_PI_2;

use f4_core::maths::{AngleOrder, Sphere, rotation::from_angles};
use f4_forms::{Any, FormId, Link, navigation::Navigation, navmesh::Place};
use f4_navigation::{
    Destination, Footing, Gateway, Moves, Outcome as Search, Passage, Path, PathPoint, Presence, Request, Start, Stop,
    Surroundings, Walker,
    avoid::{
        Size,
        doors::{DoorState, Doors},
        others::{self, Courtesy, Crowd, Neighbor, Standing},
    },
    controller::{planning::Vigor, trip::TripStage},
    follow::{Around, Course, Hold, Manner, PathAnimations, Sight, Task, facing::Viewer, traveler::Places},
    walk::{
        Ahead, Body, Medium,
        choice::{Animations, Candidate, Path as Way},
        correction::Correction,
        player::{Drive as PlayerDrive, Manner as PlayerManner, Player, Wish},
        steering::Usual,
        transitions::{Purpose, Request as Transition},
    },
};
use f4_save::{FormNumbers, Reader, Text, Writer};
use glam::Vec3;

use super::{
    AnimationNow, Controller, Errand, Guides, LegsNow, Lifts, Outcome, Papers, Person, Scene, Settings, Terms, Wings,
    messages::{Delivery, Jump, Mailbox, Message, MessageKind},
    modes::{Drive, Mode, Modes, Now},
    sets::Set,
};
use crate::movement::agents::{
    saved::{Spot, Stream, kind},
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

impl Crowd<FormId> for Empty {
    fn nearest(&self, _: Vec3, _: f32, _: usize) -> Vec<Neighbor<FormId>> {
        Vec::new()
    }

    fn standing(&self, _: f32) -> Standing {
        Standing::default()
    }

    fn has_noticed(&self, _: FormId) -> bool {
        false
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

impl Guides for Empty {
    fn search(&mut self, _: &Errand, _: u32) -> bool {
        false
    }

    fn renew(&mut self, _: &mut Errand) -> bool {
        false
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

/// Nobody plays anybody.
impl Player for Empty {
    fn wish(&mut self) -> Option<Wish> {
        None
    }

    fn manner(&self) -> PlayerManner {
        PlayerManner::default()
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

/// Somebody, and where they are.
struct Somebody {
    controller: Controller<()>,
    body: Body,
    speed: f32,
}

impl Somebody {
    fn new() -> Self {
        let ways = [0.0, 80.0, 300.0, 450.0];
        let turns = [1.5, 1.5, 4.5, 6.0];
        let speeds = [ways, ways, ways, ways, turns, turns, turns];
        let body = Body { speeds, medium: Medium::Ground, can_turn: true, ..Body::default() };
        Self { controller: Controller::new(ME), body, speed: 0.0 }
    }

    /// Lets the controller do something in the empty world.
    fn with<R>(
        &mut self,
        seconds: f32,
        act: impl FnOnce(&mut Controller<()>, &Person<'_>, &mut Scene<'_, Empty, Empty>) -> R,
    ) -> R {
        let (mut around, mut animations, mut guides, mut lifts) = (Empty, Empty, Empty, Empty);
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
            legs: LegsNow::default(),
            is_on_stairs: false,
            flight: Wings::default(),
            animation: AnimationNow::default(),
            carried_to: None,
            time: 0.0,
            seconds,
        };
        let mut scene = Scene {
            around: &mut around,
            animations: &mut animations,
            hands: None,
            guides: &mut guides,
            lifts: &mut lifts,
            crowd: &Empty,
            doors: &Empty,
            places: &Empty,
            cells: &Empty,
            settings: &Settings::default(),
        };
        act(&mut self.controller, &person, &mut scene)
    }

    fn come_near(&mut self) {
        self.controller.come_near(false);
        self.with(0.0, |controller, person, scene| controller.drive(Drive::Themselves, false, person, scene));
    }

    fn go_away(&mut self) {
        self.controller.go_away(false);
        self.with(0.0, |controller, person, scene| controller.drive(Drive::Themselves, false, person, scene));
    }

    fn follow(&mut self, OnePath { errand, course }: OnePath) {
        self.with(0.0, |controller, person, scene| controller.follow(errand, course, person, scene));
    }

    /// Lets a frame go by.
    fn walk(&mut self) -> Outcome {
        let outcome = self.with(FRAME, |controller, person, scene| controller.next(person, false, scene));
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

#[test]
fn somebody_goes_on_after_loading() {
    let mut somebody = Somebody::new();
    somebody.come_near();
    somebody.follow(corner());
    (0..40).for_each(|_| _ = somebody.walk());
    somebody.controller.mail.post(Message::Path(f4_navigation::controller::trip::News::Fixed(true)));
    let data = save(&somebody.controller, false);

    let mut other = Somebody { controller: Controller::new(ME), body: somebody.body, speed: somebody.speed };
    let forms = FormNumbers::default();
    let mut load = |other: &mut Somebody, data: &[u8]| {
        let mut reader = Reader::new(data, &forms, 68);
        let done = other
            .with(0.0, |controller, person, scene| controller.load(false, &mut corner(), person, scene, &mut reader));
        done.and_then(|()| reader.finish())
    };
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
