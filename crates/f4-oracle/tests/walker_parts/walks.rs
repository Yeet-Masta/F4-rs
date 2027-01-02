//! Whole walks: in each frame, all parts of the game's controller and all of ours say how somebody goes on, and then
//! they do.

use f4_ai::movement::{
    agents::{
        ordered::Ordered,
        warp::{Arrival, Search},
    },
    controller::{
        AnimationNow, Controller, Errand, LegsNow, Outcome, Papers, Person, Scene, Settings, Terms, Wings,
        messages::{Delivery, Message, MessageKind},
        modes::Drive,
        sets::Set,
    },
};
use std::{collections::BTreeMap, ops::Range};

use f4_core::maths::{AngleOrder, rotation::from_angles};
use f4_forms::FormId;
use f4_navigation::{
    Allowance, Destination, Facing, Footing, Moves, Path, PathPoint, Request, Start, Stop, Walker,
    avoid::{
        Size,
        others::{Courtesy, Neighbor, Standing},
    },
    controller::{planning::Vigor, trip::TripStage},
    follow::{
        Course, Hold, Manner, Task,
        facing::{FaceTarget, Viewer},
    },
    walk::{
        Medium, Motion, Step,
        angles::wrapped,
        correction::{Correction, Goal, Movement, Window},
        player::{Drive as PlayerDrive, Manner as PlayerManner, Player, Wish},
        saved::Saved,
        speed,
        steering::Usual,
    },
};
use f4_oracle::game::{Game, game};
use f4_save::Reader;
use glam::Vec3;

use super::{
    modes::{FORCED, ORDERED},
    original::{self, Address, Aligned, Choices, call, get, is_complete, memory, part, put},
    people::StandIns,
    streams::{Loading, write},
    theirs::{self, Original},
    town::{self, ME, Still, Town, here},
};

/// Nobody plays anybody here.
struct Nobody;

impl Player for Nobody {
    fn wish(&mut self) -> Option<Wish> {
        None
    }

    fn manner(&self) -> PlayerManner {
        PlayerManner::default()
    }

    fn restrict(&mut self, _: &PlayerDrive, _: &mut PlayerDrive, _: f32) {}

    fn finish(&mut self, _: &PlayerDrive, _: &mut f4_navigation::walk::Step) {}
}

/// Settings that depend on a number. Those that several parts share stay as they are, as each would want another value.
pub fn settings(game: &Game, seed: u32) -> Settings {
    Settings {
        control: game.settings(0),
        follow: f4_navigation::follow::Settings {
            follow: game.settings(0),
            track: game.settings(0),
            facing: game.settings(seed),
            walk: f4_navigation::walk::steering::Settings {
                // With a tolerance of 0, the last bits would decide whether somebody looks where they go.
                steering: game.settings(0),
                choice: game.settings(0),
                correction: game.settings(0),
            },
        },
        fly: game.settings(seed),
        flight: game.settings(seed),
        gaze: game.settings(0),
        choice: game.settings(0),
        others: game.settings(seed),
        bounds: game.settings(0),
        progress: game.settings(seed),
        clearance: game.settings(seed),
        order: game.settings(0),
        sprint: game.settings(0),
        stairs: game.settings(0),
        player: game.settings(0),
    }
}

/// A path with curves. It begins at a position.
pub fn any_course(choices: &mut Choices, start: Vec3) -> Course {
    let (mut position, mut heading) =
        (start + choices.vector(20.0) * Vec3::new(1.0, 1.0, 0.0), choices.between(-3.1, 3.1));
    let count = choices.0.below(5) + 2;
    let points: Vec<_> = (0..count)
        .map(|_| {
            let length = choices.between(60.0, 400.0);
            let way = Vec3::new(heading.sin(), heading.cos(), 0.0);
            let point = PathPoint {
                footing: Footing::Unknown,
                position,
                tangent: way * length * choices.between(0.3, 1.2),
                is_in_water: false,
                action: None,
                is_not_loaded: false,
            };
            heading += if choices.one_in(3) { 0.0 } else { choices.between(-1.6, 1.6) };
            position += Vec3::new(heading.sin(), heading.cos(), 0.0) * length;
            point
        })
        .collect();
    let stop = |position| Stop { position, place: here(), mesh: None, triangle: None, is_exact: true, door: None };
    let stops = vec![stop(points[0].position), stop(points[points.len() - 1].position)];
    Course::from(Path { loaded: Some(0..=1), outcome: f4_navigation::Outcome::Complete, stops, points })
}

pub fn any_errand(choices: &mut Choices, course: &Course) -> Errand {
    let points = &course.path.points;
    let (first, last) = (points[0].position, points[points.len() - 1].position);
    let goal = Destination {
        radius: choices.one_of(&[35.0, 5.0, 80.0]),
        facing: match choices.0.below(3) {
            0 => Some(Facing::Heading(choices.between(-3.1, 3.1))),
            1 => Some(Facing::Toward(last + choices.vector(300.0))),
            _ => None,
        },
        ..Destination::new(last, here())
    };
    let (pace, acceleration, deceleration) =
        (choices.between(0.5, 2.5), choices.between(0.4, 3.0), choices.between(0.4, 3.0));
    let radius = choices.between(10.0, 40.0);
    let task = Task {
        start: first,
        goal,
        is_open: false,
        is_soft: choices.one_in(3),
        facing_tolerance: choices.between(0.05, 0.5),
        end_pace: if choices.one_in(3) { choices.between(0.0, 2.0) } else { 0.0 },
        usual: Usual { pace, acceleration },
        deceleration,
        radius,
        float_height: None,
        cuts_corners: false,
        manner: Manner::default(),
    };
    let start = Start { position: first, place: here(), heading: None };
    let request = Request { allowance: Allowance::INCOMPLETE, ..Request::new(start, goal) };
    let walker = Walker { radius, height: 120.0, moves: Moves::WALK, ..Walker::default() };
    Errand {
        search: Search { request, walker },
        task,
        others: f4_navigation::avoid::others::Errand { courtesy: Courtesy::Usual, pace: Some(pace) },
        turn: Vec3::splat(choices.between(0.4, 1.0)),
        turn_acceleration: choices.between(0.5, 5.0),
        terms: Terms::default(),
    }
}

/// Somebody on the ground who can walk, run and turn.
pub fn any_town(choices: &mut Choices) -> Town {
    let mut body = choices.body();
    for (axis, speeds) in body.speeds.iter_mut().enumerate() {
        let (walking, running) = if axis < 4 { (80.0, 300.0) } else { (1.6, 4.5) };
        let part = choices.between(0.7, 1.3);
        *speeds = [0.0, walking * part, running * part, running * 1.5 * part];
    }
    body.angles = Vec3::Z * choices.between(-3.1, 3.1);
    (body.position, body.motion.direction) = (choices.vector(50.0).with_z(0.0), Vec3::ZERO);
    body.motion.speed = 0.0;
    (body.turn, body.is_sprinting, body.can_turn) = (Vec3::ZERO, false, true);
    let radius = choices.between(12.0, 35.0);
    let size = Size { radius, path_radius: radius + 5.0, width: radius * 2.0, length: radius * 1.5, height: 120.0 };
    let vigor = Vigor {
        acceleration: choices.between(0.5, 3.0),
        deceleration: choices.between(0.5, 3.0),
        turn: Vec3::splat(choices.between(0.3, 1.0)),
        turn_acceleration: choices.between(1.0, 10.0),
    };
    Town { body, size, vigor, evades: choices.one_in(2), most: Vec3::ONE, can_search: true, ..Town::default() }
}

/// The two controllers of somebody.
pub struct Both<'g> {
    game: &'g Game,
    pub original: Original<'g>,
    pub ours: Controller<u32>,
    settings: Settings,
    pub town: Town,
    pub seconds: f32,
    /// The kinds of all messages.
    told: Vec<MessageKind>,
    /// Whether they turned along their path in the last frame while an animation moved them.
    turned_along: bool,
    /// Where they were put last.
    warp: Option<(Vec3, Vec3)>,
}

/// Runs something of ours with somebody and what surrounds them.
macro_rules! with_ours {
    ($both:ident, |$ours:ident, $person:ident, $scene:ident| $action:expr) => {{
        let town = $both.town.clone();
        let mut world = [town.clone(), town.clone(), town.clone()];
        let [around, guides, lifts] = &mut world;
        let mut animations = Still;
        let $person = &person(&town, $both.seconds);
        let mut scene: Scene<'_, Still, Nobody> = Scene {
            around,
            animations: &mut animations,
            hands: None,
            guides,
            lifts,
            crowd: &town,
            doors: &town,
            places: &town,
            cells: &town,
            settings: &$both.settings,
        };
        let ($ours, $scene) = (&mut $both.ours, &mut scene);
        let result = $action;
        let searches = world[1].searches;
        $both.town.searches = searches;
        result
    }};
}

fn person(town: &Town, seconds: f32) -> Person<'_> {
    Person {
        body: &town.body,
        place: here(),
        is_attached: true,
        footing: Footing::Unknown,
        size: town.size,
        viewer: town.viewer,
        hold: if town.gait == 4 { Hold::Free } else { Hold::Level },
        current_speed: town.current_speed,
        vigor: town.vigor,
        evades: town.evades,
        legs: LegsNow::default(),
        is_on_stairs: false,
        flight: Wings { gain: town.gain, hovers: town.hovers, most: town.most },
        // Without an animation, the game never hears that one has blended in.
        animation: AnimationNow { blends: true, ..AnimationNow::default() },
        carried_to: None,
        time: 0.0,
        seconds,
    }
}

impl<'g> Both<'g> {
    pub fn new(game: &'g Game, town: Town, settings: Settings) -> Self {
        town::begin(game);
        town::show(&town);
        let original = Original::new(game, town::state());
        Self {
            game,
            original,
            ours: Controller::new(FormId(ME)),
            settings,
            town,
            seconds: 1.0 / 30.0,
            told: Vec::new(),
            turned_along: false,
            warp: None,
        }
    }

    /// The stage of the game's controller with a name.
    fn stage(&self, name: &str) -> Address {
        let stages = self.original.parts(theirs::STAGES, 2);
        stages.into_iter().find(|(_, other, _)| other == name).unwrap().0
    }

    /// Loads the parts of somebody who is far away now.
    pub fn go_away(&mut self, can_fly: bool) {
        town::show(&self.town);
        self.original.load(false, can_fly);
        self.original.motion(2);
        self.ours.go_away(can_fly);
        with_ours!(self, |ours, person, scene| ours.drive(Drive::Themselves, false, person, scene));
    }

    pub fn set_flying(&mut self, flies: bool) {
        (self.town.gait, self.town.body.medium) = if flies { (4, Medium::Open) } else { (0, Medium::Ground) };
        town::show(&self.town);
        call!(self.game, 0x1_40f2_8e20, (Address, bool), self.original.controller, flies);
        with_ours!(self, |ours, person, scene| ours.set_flying(flies, person, scene));
    }

    /// Lets some time go by far away, and puts somebody to where both say.
    pub fn travel(&mut self, seconds: f32, when: &str) {
        self.seconds = seconds;
        town::show(&self.town);
        let output = memory(0x100);
        call!(self.game, 0x1_424e_c720, (Address, f32, Address), self.original.controller, seconds, output);
        let deeds = with_ours!(self, |ours, person, scene| ours.travel(person, scene));
        assert_eq!(deeds, [], "{when}: nobody far away does anything");
        let theirs = get::<u32>(self.stage("Path Manager Stage"), 0x48);
        assert_eq!(self.ours.trip().stage() as u32, theirs, "{when}");
        self.read_mail(when);
        if let Some((position, angles)) = self.warp.take() {
            (self.town.body.position, self.town.body.angles) = (position, angles);
        }
    }

    pub fn come_near(&mut self, can_fly: bool) {
        town::show(&self.town);
        self.original.load(true, can_fly);
        self.original.motion(2);
        self.ours.come_near(can_fly);
        with_ours!(self, |ours, person, scene| ours.drive(Drive::Themselves, false, person, scene));
    }

    pub fn follow(&mut self, errand: &Errand, course: &Course) {
        town::show(&self.town);
        /// The part of the stage for paths that takes orders.
        const ORDERS: usize = 0x18;
        let orders = part(self.stage("Path Manager Stage"), ORDERS);
        let (request, path) = (town::request(errand), town::solution(course));
        super::saves::note(request, path, errand, course);
        call!(self.game, 0x1_424f_fb50, (Address, *const Address, *const Address), orders, &path, &request);
        with_ours!(self, |ours, person, scene| ours.follow(errand.clone(), course.clone(), person, scene));
    }

    pub fn look_at(&mut self, target: Option<FaceTarget>, turn: f32, acceleration: f32) {
        let gaze = self.part("Actor State");
        let of_game = super::gazes::target_of_game(target);
        call!(self.game, 0x1_4250_2b90, (Address, Address, f32, f32), part(gaze, 0x20), of_game, turn, acceleration);
        self.ours.parts.gaze.look_at(target, turn, acceleration);
    }

    /// Whether only the last bits decide if somebody gives up their path.
    ///
    /// They do so once they have missed a certain part of the way that they wanted to go. Who turns where they stand for
    /// long enough did not want to go anywhere in the time that [`Progress`] remembers, and with some settings, nobody may
    /// miss anything. What is left of the sums is the error of many additions then.
    ///
    /// [`Progress`]: f4_navigation::avoid::progress::Progress
    fn is_undecided(&self) -> bool {
        /// Where the game has how far they were from where they wanted to be, and how far they wanted to go.
        const MISSED: usize = 0x60;
        const WANTED: usize = 0x68;
        const ERROR: f32 = 0.05;
        let progress = self.part("Static Avoider");
        let may_miss = get::<f32>(progress, WANTED) * self.settings.progress.tolerance;
        (get::<f32>(progress, MISSED) - may_miss).abs() < ERROR
    }

    /// Whether only the last bits decide what somebody does in this frame.
    ///
    /// Then we do the same as the game with a body, or a frame, that is a last bit different. The slowest speed is a limit
    /// at which somebody can stay for long. And who turns along their path while an animation moves them can look from
    /// another place of it, as [`Theirs::is_same`] says. They still do so in the frame after that.
    fn is_undecided_step(&mut self, before: &Controller<u32>, theirs: &Theirs) -> bool {
        const PART: f32 = 2e-6;
        let (town, seconds) = (self.town.clone(), self.seconds);
        let as_slow = (before.last().step.motion.speed - speed::SLOWEST).abs() < 1e-3;
        let mut others: Vec<_> = almost(&town).into_iter().map(|town| (town, seconds)).collect();
        others.extend([1.0 - PART, 1.0 + PART].map(|part| (town.clone(), seconds * part)));
        let is_same = others.into_iter().any(|(town, seconds)| {
            self.ours = before.clone();
            (self.town, self.seconds) = (town, seconds);
            let other = with_ours!(self, |ours, person, scene| ours.next(person, false, scene));
            let turn = if before.set() == Some(Set::AnimatedTurning) { theirs.turn } else { other.step.turn };
            let other = Outcome { step: Step { turn, ..other.step }, ..other };
            theirs.is_same(&other, self.ours.trip().stage(), before.set())
        });
        (self.town, self.seconds) = (town, seconds);
        is_same || as_slow || self.turned_along
    }

    /// Checks that the same messages wait, and takes them all.
    fn read_mail(&mut self, when: &str) {
        /// Where a controller has its messages and its warps, and how large a warp is.
        const MESSAGES: usize = 0x158;
        const WARPS: usize = 0x170;
        const WARP: usize = 0x40;
        let controller = self.original.controller;
        let list = |place: usize| (get::<Address>(controller, place), get::<u32>(controller, place + 0x10) as usize);
        let (messages, count) = list(MESSAGES);
        let mut theirs: Vec<_> = (0..count)
            .map(|number| {
                let message = get::<Address>(messages, 8 * number);
                // SAFETY: the third function of a message gives its kind.
                let kind = unsafe { get::<unsafe extern "win64" fn(Address) -> u32>(get(message, 0), 16)(message) };
                (kind, if kind == MessageKind::Warp.number() { get(message, 0x10) } else { Vec3::ZERO })
            })
            .collect();
        let (warps, count) = list(WARPS);
        // All warps that wait come after the messages that were there before.
        for number in (0..count).rev() {
            let warp = part(warps, WARP * number);
            let after = get::<u32>(warp, 0x3c) as usize;
            theirs.insert(after.min(theirs.len()), (MessageKind::Warp.number(), get(warp, 0)));
        }
        let mut ours = Vec::new();
        self.ours.mail.deliver(|_, message| {
            let position = if let Message::Warp(arrival) = &message { arrival.spot.position } else { Vec3::ZERO };
            if let Message::Warp(Arrival { spot, angles }) = &message {
                self.warp = Some((spot.position, *angles));
            }
            ours.push((message.kind().number(), position));
            self.told.push(message.kind());
            Delivery::GoesOn
        });
        let is_same = |((kind, place), (other, there)): (&(u32, Vec3), &(u32, Vec3))| {
            kind == other && place.abs_diff_eq(*there, 1e-2)
        };
        assert!(ours.len() == theirs.len() && ours.iter().zip(&theirs).all(is_same), "{when}: {ours:?} {theirs:?}");
        call!(self.game, 0x1_40f2_98f0, (Address), controller);
    }

    /// Lets something else move them. `place` is the function of the game's controller for that.
    pub fn drive(&mut self, drive: Drive, place: usize) {
        town::show(&self.town);
        self.original.motion(place);
        with_ours!(self, |ours, person, scene| ours.drive(drive, false, person, scene));
    }

    /// Says what is to come of the next animation.
    pub fn set_correction(&mut self, correction: Option<Correction>) {
        /// Where the stage for nudges has it.
        const CORRECTION: usize = 0x50;
        let bytes = write(|output| correction.clone().visit(output));
        let loading = Loading::new(self.game, &bytes, 68);
        let place = part(self.stage("Tweener Stage"), CORRECTION);
        call!(self.game, 0x1_4253_7250, (Address, Address), place, loading.stream);
        self.ours.set_correction(correction);
    }

    /// Begins to correct an animation that has begun.
    pub fn correct(&mut self) {
        call!(self.game, 0x1_424f_6900, (Address), part(self.stage("Tweener Stage"), 0x18));
        self.ours.correct(&self.town.body, &self.settings);
    }

    /// Lets a script step for them, or ends that.
    pub fn set_forced(&mut self, is_forced: bool, direction: Vec3, pace: f32, turn: Vec3, seconds: f32) {
        town::show(&self.town);
        let order = part(self.original.controller, FORCED);
        if !is_forced {
            call!(self.game, 0x1_40f2_a1c0, (Address), order);
            with_ours!(self, |ours, person, scene| ours.set_forced(false, person, scene));
            return;
        }
        call!(self.game, 0x1_40f2_9e10, (Address), order);
        with_ours!(self, |ours, person, scene| ours.set_forced(true, person, scene));
        let [direction_of_game, turn_of_game] = [direction, turn].map(Aligned::from);
        call!(self.game, 0x1_40f2_a010, (Address, *const Aligned, f32), order, &direction_of_game, seconds);
        call!(self.game, 0x1_40f2_a0a0, (Address, f32, f32), order, pace, seconds);
        call!(self.game, 0x1_40f2_a130, (Address, *const Aligned, f32), order, &turn_of_game, seconds);
        let forced = &mut self.ours.parts.forced;
        forced.set_direction(direction, seconds);
        forced.set_pace(pace, seconds);
        forced.set_turn(turn, seconds);
    }

    /// Lets a script say where they go, or ends that.
    pub fn set_ordered(&mut self, is_ordered: bool, direction: Vec3, pace: f32, heading: f32) {
        town::show(&self.town);
        let order = part(self.original.controller, ORDERED);
        if !is_ordered {
            call!(self.game, 0x1_40f2_a480, (Address), order);
            with_ours!(self, |ours, person, scene| ours.set_ordered(false, person, scene));
            return;
        }
        call!(self.game, 0x1_40f2_a280, (Address), order);
        with_ours!(self, |ours, person, scene| ours.set_ordered(true, person, scene));
        let [direction_of_game, look] = [direction, Vec3::Z * heading].map(Aligned::from);
        call!(self.game, 0x1_40f2_a300, (Address, *const Aligned), order, &direction_of_game);
        call!(self.game, 0x1_40f2_a380, (Address, f32), order, pace);
        call!(self.game, 0x1_40f2_a400, (Address, *const Aligned), order, &look);
        let motion = Motion { direction, speed: pace };
        self.ours.parts.ordered = Ordered { motion, heading: Some(heading) };
    }

    pub fn set_fixed_path(&mut self, is_fixed: bool) {
        town::show(&self.town);
        call!(self.game, 0x1_40f2_a540, (Address, bool), self.original.controller, is_fixed);
        with_ours!(self, |ours, person, scene| ours.set_fixed_path(is_fixed, person, scene));
    }

    /// The part of the game's controller with a name.
    fn part(&self, name: &str) -> Address {
        let parts = self.original.parts(theirs::PARTS, 1);
        parts.into_iter().find(|(_, other, _)| other == name).unwrap().0
    }

    /// Lets both say how somebody goes on, and lets them do so. Gives nothing if only the last bits decide that.
    pub fn next(&mut self, when: &str) -> Option<()> {
        /// The seconds of the frame, and the milliseconds since the start of the game.
        const SECONDS: usize = 0x1_45b5_b6d0;
        let seconds = self.seconds;
        town::show(&self.town);
        // SAFETY: a number in the image.
        unsafe { *self.game.global::<f32>(SECONDS) = seconds };
        let (output, pushed) = (memory(0x40), memory(0x20));
        call!(
            self.game,
            0x1_424e_c5a0,
            (Address, f32, Address, Address),
            self.original.controller,
            seconds,
            output,
            pushed
        );
        let before = self.ours.clone();
        let outcome = with_ours!(self, |ours, person, scene| ours.next(person, false, scene));
        let theirs = Theirs {
            stage: get(self.stage("Path Manager Stage"), 0x48),
            direction: get(output, 0),
            turn: get(output, 0x10),
            speed: get(output, 0x20),
            push: get(pushed, 0),
            pushed_turn: get(pushed, 12),
        };
        if !theirs.is_same(&outcome, self.ours.trip().stage(), before.set()) {
            if self.is_undecided() || self.is_undecided_step(&before, &theirs) {
                return None;
            }
            panic!("{when}: {outcome:?}\n{theirs:?}\n{:?}\n{:?}", self.town, self.ours.parts.follower.part);
        }

        if before.set() == Some(Set::AnimatedTurning) {
            // See `is_same`. What the game adds up of that is not to count later.
            const SPEED: usize = 0x40;
            const TOTAL: usize = 0x28;
            let (stage, drift) = (self.stage("Tweener Stage"), self.ours.drift());
            put(stage, SPEED, drift.velocity());
            put(stage, TOTAL, drift.total.translation);
            // The one who follows the path remembers the last part of it, seen from the world.
            const LAST: usize = 0x150;
            let level = from_angles(AngleOrder::Zxy, self.town.body.angles);
            put(self.part("Path Follower"), LAST, level * outcome.push.velocity * seconds);
        }
        self.turned_along = before.set() == Some(Set::AnimatedTurning);
        self.read_mail(when);
        let step = outcome.step;
        let body = &mut self.town.body;
        let (turned, way) = (body.angles.z + step.turn.z * seconds, step.motion.velocity() * seconds);
        let level = from_angles(AngleOrder::Zxy, body.angles);
        let moved = level * way + from_angles(AngleOrder::Zxy, Vec3::Z * turned) * outcome.push.velocity * seconds;
        body.position += moved;
        body.angles.z = wrapped(turned + outcome.push.turn.z * seconds);
        (body.motion, body.turn) = (step.motion, step.turn);
        self.town.current_speed = moved.length() / seconds;
        self.town.viewer =
            Viewer { position: body.position + Vec3::Z * 100.0, angles: body.angles, height: 100.0, leans: false };
        Some(())
    }

    /// Lets others come and go around them, and walk on.
    fn meet_others(&mut self, choices: &mut Choices) {
        if choices.one_in(90) {
            let count = choices.0.below(4);
            let around = self.town.body.position;
            self.town.people = (0..count).map(|who| any_neighbor(choices, who + 20, around)).collect();
        }
        for other in &mut self.town.people {
            other.position += other.direction * other.speed * self.seconds;
        }
    }

    /// Lets an animation, a script or somebody themselves move them from now on, or none of that. Gives what it was.
    pub fn let_others_decide(&mut self, choices: &mut Choices) -> u32 {
        let (direction, pace, seconds) =
            (choices.vector(3.0).with_x(0.0).with_y(0.0), choices.between(0.0, 2.2), choices.one_of(&[0.0, 0.7]));
        let what = choices.0.below(200);
        match what {
            0 => self.set_ordered(true, direction, pace, choices.between(-3.0, 3.0)),
            1 => self.set_ordered(false, direction, pace, 0.0),
            2 => self.set_forced(true, direction, pace, Vec3::Z * choices.between(-1.0, 1.0), seconds),
            3 => self.set_forced(false, direction, pace, Vec3::ZERO, seconds),
            4 | 5 => {
                let correction = any_correction(choices, &self.town);
                self.set_correction(correction);
                self.drive(Drive::Animation, 1);
                // The first animation begins its correction by itself, and another one after it has to be told.
                if !choices.one_in(4) {
                    self.correct();
                }
            }
            6 => self.drive(Drive::AnimationButTurning, 3),
            7 | 8 => self.drive(Drive::Themselves, 2),
            9 => self.set_fixed_path(choices.one_in(2)),
            10 => {
                let target = (!choices.one_in(3)).then(|| FaceTarget::heading(choices.between(-3.1, 3.1), 0.1));
                self.look_at(target, choices.between(0.2, 1.0), choices.between(0.5, 3.0));
            }
            _ => {}
        }
        what
    }

    /// Lets them come near, go away, or begin or stop to fly, or none of that.
    pub fn come_or_go(&mut self, choices: &mut Choices, can_fly: bool) {
        match choices.0.below(150) {
            0 => self.come_near(can_fly),
            1 => self.go_away(can_fly),
            2 | 3 if can_fly => {
                let flies = self.town.gait != 4;
                self.set_flying(flies);
            }
            4 => self.town.hovers ^= true,
            _ => {}
        }
    }

    /// Lets a frame go by, or more time if they are far away. Gives nothing if only the last bits decide what happens.
    pub fn go_on(&mut self, choices: &mut Choices, when: &str) -> Option<()> {
        if self.ours.set().is_some_and(Set::is_far) {
            self.travel(choices.between(0.1, 2.0), when);
            return Some(());
        }
        self.seconds = 1.0 / 30.0;
        self.next(when)
    }

    /// Lets anything happen that can, and then goes on.
    pub fn live_on(&mut self, choices: &mut Choices, can_fly: bool, when: &str) -> Option<()> {
        if choices.one_in(40) {
            let course = any_course(choices, self.town.body.position);
            let errand = any_errand(choices, &course);
            self.follow(&errand, &course);
        }
        self.meet_others(choices);
        self.come_or_go(choices, can_fly);
        if !self.ours.set().is_some_and(Set::is_far) {
            self.let_others_decide(choices);
        }
        self.go_on(choices, &format!("{when} {:?}", self.ours.set()))
    }

    /// Takes our controller out of a save.
    pub fn load(&mut self, can_fly: bool, papers: &mut impl Papers<u32>, reader: &mut Reader<'_>, when: &str) {
        town::show(&self.town);
        let done = with_ours!(self, |ours, person, scene| ours.load(can_fly, papers, person, scene, reader));
        done.unwrap_or_else(|problem| panic!("{when}: {problem}"));
    }
}

/// Takes the controller of somebody out of a real save, without a world around them.
pub fn of_save(who: FormId, can_fly: bool, papers: &mut impl Papers<u32>, reader: &mut Reader<'_>) -> Controller<u32> {
    let town = Town::default();
    let [mut around, mut guides, mut lifts] = [(); 3].map(|()| town.clone());
    let mut scene: Scene<'_, Still, Nobody> = Scene {
        around: &mut around,
        animations: &mut Still,
        hands: None,
        guides: &mut guides,
        lifts: &mut lifts,
        crowd: &town,
        doors: &town,
        places: &town,
        cells: &town,
        settings: &Settings::default(),
    };
    let mut controller = Controller::new(who);
    controller.load(can_fly, papers, &person(&town, 0.0), &mut scene, reader).unwrap();
    controller
}

/// The same town, but for the last bits of whoever walks there. If one of these does the same as in the game, only rounding
/// decides.
fn almost(town: &Town) -> Vec<Town> {
    const PART: f32 = 2e-6;
    const ANGLE: f32 = 2e-6;
    const LENGTH: f32 = 2e-4;
    /// This speed is a difference of positions, divided by the seconds of a frame.
    const SPEED: f32 = 1e-3;
    let changes: [fn(&mut Town, f32); 7] = [
        |town, sign| town.body.turn *= 1.0 + sign * PART,
        |town, sign| town.body.motion.speed *= 1.0 + sign * PART,
        |town, sign| town.body.angles.z += sign * ANGLE,
        |town, sign| town.body.motion.direction.z += sign * ANGLE,
        |town, sign| town.body.position.x += sign * LENGTH,
        |town, sign| town.body.position.y += sign * LENGTH,
        |town, sign| town.current_speed += sign * SPEED,
    ];
    let both = [-1.0, 1.0].into_iter();
    both.flat_map(|sign| {
        changes.map(|change| {
            let mut other = town.clone();
            change(&mut other, sign);
            other
        })
    })
    .collect()
}

/// What the game says that somebody does.
#[derive(Clone, Copy, Debug)]
struct Theirs {
    stage: u32,
    direction: Vec3,
    turn: Vec3,
    speed: f32,
    push: Vec3,
    pushed_turn: Vec3,
}

impl Theirs {
    fn is_same(&self, ours: &Outcome, stage: TripStage, set: Option<Set>) -> bool {
        const TOLERANCE: f32 = 1e-3;
        /// Who begins to walk has a direction that depends on the last bits, and that changes how fast they get faster.
        const SPEED: f32 = 2e-3;
        /// In units per second, squared.
        const NEARLY_STILL: f32 = 0.5;
        /// Velocities are differences of positions, divided by the seconds of a frame.
        const VELOCITY: f32 = 2e-2;
        /// Who is moved by an animation and turns along their path is seen at its closest place. In the game, that is
        /// searched for again each time somebody asks, from where it was found before, and is a little elsewhere then.
        const SEARCHED_AGAIN: f32 = 20.0;
        let velocity = if set == Some(Set::AnimatedTurning) { SEARCHED_AGAIN } else { VELOCITY };
        let Outcome { step, push, .. } = ours;
        let off = Vec3::from((step.motion.direction - self.direction).to_array().map(wrapped));
        // Who comes to a stop has a speed like the root of the way that is left, and the last bits of that count much then.
        let is_as_fast = (step.motion.speed - self.speed).abs() <= SPEED * self.speed.max(1.0)
            || (step.motion.speed.powi(2) - self.speed.powi(2)).abs() <= NEARLY_STILL;
        is_as_fast
            && stage as u32 == self.stage
            && (self.speed == 0.0 || off.abs().max_element() <= TOLERANCE)
            && step.turn.abs_diff_eq(self.turn, TOLERANCE * self.turn.length().max(1.0))
            && push.velocity.abs_diff_eq(self.push, velocity)
            && push.turn.abs_diff_eq(self.pushed_turn, TOLERANCE)
    }
}

fn any_neighbor(choices: &mut Choices, who: u32, around: Vec3) -> Neighbor<FormId> {
    let speed = choices.one_of(&[0.0, 0.0, 90.0, 200.0]);
    let heading = choices.between(-3.1, 3.1);
    Neighbor {
        who: FormId(who),
        position: around + choices.vector(300.0) * Vec3::new(1.0, 1.0, 0.0),
        direction: Vec3::new(heading.sin(), heading.cos(), 0.0),
        speed,
        radius: choices.between(12.0, 40.0),
        standing: Standing { rank: choices.one_of(&[50, 150]), tie: who },
    }
}

/// How many walks to make: these, or 5,000 if `F4_ALL_WALKS` is set.
pub fn walks(usual: u32) -> u32 {
    if std::env::var_os("F4_ALL_WALKS").is_some() { 5_000 } else { usual }
}

/// Lets people walk along one path after the other. Gives how many frames they were at a goal, how many frames there were,
/// and how many walks are undecided.
fn walk(seeds: Range<u32>) -> [u32; 3] {
    let mut game = game();
    let _stand_ins = StandIns::new(&mut game, &[&town::REPLACED]);
    theirs::make_sets(&game);
    let (mut arrived, mut frames, mut undecided) = (0, 0, 0);
    for seed in seeds {
        original::begin();
        let choices = &mut Choices::new(seed);
        let settings = settings(&game, if seed % 4 == 0 { seed } else { 0 });
        let town = any_town(choices);
        let mut both = Both::new(&game, town, settings);
        both.come_near(false);
        for frame in 0..400 {
            let is_done = both.ours.trip().stage() != TripStage::Follows;
            if frame == 0 || is_done && choices.one_in(20) {
                let course = any_course(choices, both.town.body.position);
                let errand = any_errand(choices, &course);
                both.follow(&errand, &course);
            }
            both.meet_others(choices);
            if choices.one_in(60) {
                both.seconds = choices.between(0.01, 0.05);
            }
            if choices.one_in(150) {
                let target = (!choices.one_in(3)).then(|| FaceTarget::heading(choices.between(-3.1, 3.1), 0.1));
                both.look_at(target, choices.between(0.2, 1.0), choices.between(0.5, 3.0));
            }
            if both.next(&format!("{seed} {frame}")).is_none() {
                undecided += 1;
                break;
            }
            arrived += u32::from(both.ours.trip().stage() == TripStage::Arrived);
            frames += 1;
        }
        assert!(is_complete(), "{seed}");
    }
    [arrived, frames, undecided]
}

#[test]
#[ignore = "needs the game's executable"]
fn people_walk_in_the_same_way() {
    let walks = walks(150);
    let [arrived, frames, undecided] = walk(0..walks);
    println!("{arrived} of {frames} frames at the goal, {undecided} walks undecided");
    assert!(arrived > walks && undecided * 20 < walks, "{arrived}, {undecided} of {walks}");
}

/// What an animation is to do, by a fixed way or to a place.
pub fn any_correction(choices: &mut Choices, town: &Town) -> Option<Correction> {
    let movement = Movement {
        translation: choices.vector(150.0).with_z(0.0),
        rotation: Vec3::Z * choices.between(-2.0, 2.0),
        duration: 2.0,
        window: Window { start: 0.1, end: choices.between(0.5, 1.9) },
        turn_window: Window { start: 0.2, end: choices.between(0.5, 1.9) },
        ..Movement::default()
    };
    match choices.0.below(4) {
        0 => None,
        1 => Some(Correction::By {
            translation: choices.vector(60.0).with_z(0.0),
            rotation: Vec3::Z * choices.between(-1.0, 1.0),
            movement,
        }),
        kind => Some(Correction::ToGoal {
            goal: Goal {
                position: town.body.position + choices.vector(150.0).with_z(0.0),
                angles: Vec3::Z * choices.between(-3.0, 3.0),
                ..Goal::default()
            },
            keeps_facing: kind == 2,
            movement,
        }),
    }
}

/// Lets scripts, animations and paths move people by turns. Gives how many frames of each set there were, and how many walks
/// are undecided.
fn be_moved(seeds: Range<u32>) -> (BTreeMap<Set, u32>, u32) {
    let mut game = game();
    let _stand_ins = StandIns::new(&mut game, &[&town::REPLACED]);
    theirs::make_sets(&game);
    let (mut seen, mut undecided) = (BTreeMap::new(), 0);
    for seed in seeds {
        original::begin();
        let choices = &mut Choices::new(seed);
        let settings = settings(&game, 0);
        let town = any_town(choices);
        let mut both = Both::new(&game, town, settings);
        both.come_near(false);
        for frame in 0..300 {
            if frame == 0 || choices.one_in(120) {
                let course = any_course(choices, both.town.body.position);
                let errand = any_errand(choices, &course);
                both.follow(&errand, &course);
            }
            both.meet_others(choices);
            let what = both.let_others_decide(choices);
            *seen.entry(both.ours.set().unwrap()).or_insert(0) += 1;
            if both.next(&format!("{seed} {frame} {what} {:?}", both.ours.set())).is_none() {
                undecided += 1;
                break;
            }
        }
        assert!(is_complete(), "{seed}");
    }
    (seen, undecided)
}

#[test]
#[ignore = "needs the game's executable"]
fn others_move_people_in_the_same_way() {
    let walks = walks(200);
    let (seen, undecided) = be_moved(0..walks);
    println!("{seen:?}, {undecided} undecided");
    assert!(seen.len() == 9 && seen.values().all(|&frames| frames > 1_000), "{seen:?}");
    assert!(undecided * 20 < walks, "{undecided} of {walks}");
}

/// How many frames of each set there were, how often each message came, and how many walks are undecided.
type Counts = (BTreeMap<Set, u32>, BTreeMap<&'static str, u32>, u32);

/// Lets people fly, or walk and fly, and go away and come back in between.
fn come_and_go(seeds: Range<u32>) -> Counts {
    let mut game = game();
    let _stand_ins = StandIns::new(&mut game, &[&town::REPLACED]);
    theirs::make_sets(&game);
    let (mut seen, mut told, mut undecided) = (BTreeMap::new(), BTreeMap::new(), 0);
    for seed in seeds {
        original::begin();
        let choices = &mut Choices::new(seed);
        let settings = settings(&game, if seed % 4 == 0 { seed } else { 0 });
        let mut town = any_town(choices);
        (town.gain, town.most) = (choices.between(0.02, 0.3), Vec3::new(1.0, 0.5, 3.2));
        town.body.motion.speed = 100.0;
        let can_fly = !choices.one_in(4);
        let mut both = Both::new(&game, town, settings);
        if choices.one_in(2) {
            both.come_near(can_fly);
        } else {
            both.go_away(can_fly);
        }
        if can_fly {
            both.set_flying(choices.one_in(2));
        }
        for frame in 0..200 {
            if frame == 0 || choices.one_in(60) {
                let course = any_course(choices, both.town.body.position);
                let errand = any_errand(choices, &course);
                both.follow(&errand, &course);
            }
            both.come_or_go(choices, can_fly);
            let set = both.ours.set().unwrap();
            *seen.entry(set).or_insert(0) += 1;
            let when = format!("{seed} {frame} {set:?}");
            if both.go_on(choices, &when).is_none() {
                undecided += 1;
                break;
            }
        }
        assert!(is_complete(), "{seed}");
        for kind in both.told {
            *told.entry(kind.name()).or_insert(0) += 1;
        }
    }
    (seen, told, undecided)
}

#[test]
#[ignore = "needs the game's executable"]
fn people_fly_and_travel_in_the_same_way() {
    let walks = walks(300);
    let (seen, told, undecided) = come_and_go(0..walks);
    println!("{seen:?}, {told:?}, {undecided} undecided");
    assert!([Set::Walks, Set::Flies, Set::Travels, Set::FliesFar].iter().all(|set| seen[set] > 1_000), "{seen:?}");
    assert!(undecided * 20 < walks, "{undecided} of {walks}");
}
