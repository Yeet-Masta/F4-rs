//! Whole walks: in each frame, all parts of the game's controller and all of ours say how somebody goes on, and then
//! they do.

use f4_ai::movement::{
    agents::warp::Search,
    controller::{
        AnimationNow, Controller, Errand, LegsNow, Outcome, Person, Scene, Settings, Terms, Wings, modes::Drive,
    },
};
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
        angles::wrapped,
        player::{Drive as PlayerDrive, Manner as PlayerManner, Player, Wish},
        steering::Usual,
    },
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    original::{self, Address, Choices, call, get, is_complete, memory, part},
    people::StandIns,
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
fn settings(game: &Game, seed: u32) -> Settings {
    Settings {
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
fn any_course(choices: &mut Choices, start: Vec3) -> Course {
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

fn any_errand(choices: &mut Choices, course: &Course) -> Errand {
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
fn any_town(choices: &mut Choices) -> Town {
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
struct Both<'g> {
    game: &'g Game,
    original: Original<'g>,
    ours: Controller<u32>,
    settings: Settings,
    town: Town,
    seconds: f32,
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
        hold: Hold::Level,
        current_speed: town.current_speed,
        vigor: town.vigor,
        evades: town.evades,
        legs: LegsNow::default(),
        is_on_stairs: false,
        flight: Wings { gain: 0.1, hovers: town.hovers, most: town.most },
        animation: AnimationNow::default(),
        carried_to: None,
        time: 0.0,
        seconds,
    }
}

impl<'g> Both<'g> {
    fn new(game: &'g Game, town: Town, settings: Settings) -> Self {
        town::begin(game);
        town::show(&town);
        let original = Original::new(game, town::state());
        Self { game, original, ours: Controller::new(FormId(ME)), settings, town, seconds: 1.0 / 30.0 }
    }

    /// The stage of the game's controller with a name.
    fn stage(&self, name: &str) -> Address {
        let stages = self.original.parts(theirs::STAGES, 2);
        stages.into_iter().find(|(_, other, _)| other == name).unwrap().0
    }

    fn come_near(&mut self, can_fly: bool) {
        town::show(&self.town);
        self.original.load(true, can_fly);
        self.original.motion(2);
        self.ours.come_near(can_fly);
        with_ours!(self, |ours, person, scene| ours.drive(Drive::Themselves, false, person, scene));
    }

    fn follow(&mut self, errand: &Errand, course: &Course) {
        town::show(&self.town);
        /// The part of the stage for paths that takes orders.
        const ORDERS: usize = 0x18;
        let orders = part(self.stage("Path Manager Stage"), ORDERS);
        let (request, path) = (town::request(errand), town::solution(course));
        call!(self.game, 0x1_424f_fb50, (Address, *const Address, *const Address), orders, &path, &request);
        with_ours!(self, |ours, person, scene| ours.follow(errand.clone(), course.clone(), person, scene));
    }

    fn look_at(&mut self, target: Option<FaceTarget>, turn: f32, acceleration: f32) {
        let gaze = self.part("Actor State");
        let of_game = super::gazes::target_of_game(target);
        call!(self.game, 0x1_4250_2b90, (Address, Address, f32, f32), part(gaze, 0x20), of_game, turn, acceleration);
        self.ours.parts.gaze.look_at(target, turn, acceleration);
    }

    /// Whether only the last bits decide if somebody gives up their path.
    ///
    /// Who turns where they stand for long enough did not want to go anywhere in the time that [`Progress`] remembers. What
    /// is left of the sums is the error of many additions, and with half of these, they give up.
    ///
    /// [`Progress`]: f4_navigation::avoid::progress::Progress
    fn is_undecided(&self) -> bool {
        /// Where the game has how far they wanted to go.
        const WANTED: usize = 0x68;
        const ERROR: f32 = 0.05;
        let helper = self.part("Static Avoider");
        get::<f32>(helper, WANTED).abs() < ERROR && self.town.body.motion.speed == 0.0
    }

    /// The part of the game's controller with a name.
    fn part(&self, name: &str) -> Address {
        let parts = self.original.parts(theirs::PARTS, 1);
        parts.into_iter().find(|(_, other, _)| other == name).unwrap().0
    }

    /// Lets both say how somebody goes on, and lets them do so. Gives nothing if only the last bits decide that.
    fn next(&mut self, when: &str) -> Option<()> {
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
        let stage = self.ours.trip().stage();
        let theirs = get::<u32>(self.stage("Path Manager Stage"), 0x48);
        if stage as u32 != theirs && self.is_undecided() {
            return None;
        }
        assert_eq!(stage as u32, theirs, "{when}: {outcome:?}");
        let theirs = Theirs {
            direction: get(output, 0),
            turn: get(output, 0x10),
            speed: get(output, 0x20),
            push: get(pushed, 0),
            pushed_turn: get(pushed, 12),
        };
        if !theirs.is_same(&outcome) {
            // With a body that is a last bit different, we would do the same as the game.
            let town = self.town.clone();
            for part in [1.0 - 2e-6, 1.0 + 2e-6] {
                self.ours = before.clone();
                self.town.body.turn *= part;
                let other = with_ours!(self, |ours, person, scene| ours.next(person, false, scene));
                if theirs.is_same(&other) {
                    return None;
                }
                self.town = town.clone();
            }
            panic!("{when}: {outcome:?}\n{theirs:?}\n{:?}\n{:?}", self.town, self.ours.parts.follower.part);
        }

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
}

/// What the game says that somebody does.
#[derive(Clone, Copy, Debug)]
struct Theirs {
    direction: Vec3,
    turn: Vec3,
    speed: f32,
    push: Vec3,
    pushed_turn: Vec3,
}

impl Theirs {
    fn is_same(&self, ours: &Outcome) -> bool {
        const TOLERANCE: f32 = 1e-3;
        /// Velocities are differences of positions, divided by the seconds of a frame.
        const VELOCITY: f32 = 2e-2;
        let Outcome { step, push, .. } = ours;
        let off = Vec3::from((step.motion.direction - self.direction).to_array().map(wrapped));
        (step.motion.speed - self.speed).abs() <= TOLERANCE * self.speed.max(1.0)
            && (self.speed == 0.0 || off.abs().max_element() <= TOLERANCE)
            && step.turn.abs_diff_eq(self.turn, TOLERANCE * self.turn.length().max(1.0))
            && push.velocity.abs_diff_eq(self.push, VELOCITY)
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

#[test]
#[ignore = "needs the game's executable"]
fn people_walk_in_the_same_way() {
    let mut game = game();
    let _stand_ins = StandIns::new(&mut game, &[&town::REPLACED]);
    theirs::make_sets(&game);
    let walks = if std::env::var_os("F4_ALL_WALKS").is_some() { 5_000 } else { 150 };
    let (mut arrived, mut frames, mut undecided) = (0, 0, 0);
    for seed in 0..walks {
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
            if choices.one_in(90) {
                let count = choices.0.below(4);
                let around = both.town.body.position;
                both.town.people = (0..count).map(|who| any_neighbor(choices, who + 20, around)).collect();
            }
            for other in &mut both.town.people {
                other.position += other.direction * other.speed * both.seconds;
            }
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
    println!("{arrived} of {frames} frames at the goal, {undecided} walks undecided");
    assert!(undecided * 10 < walks, "{undecided} of {walks}");
}
