//! People who stay on their meshes, over many frames.

use std::{cell::RefCell, ffi::c_void};

use f4_navigation::{
    avoid::{
        bounds::{Bounds, BoundsSettings, Survey},
        outline::{Outline, Side},
        queue::{Queue, QueueSettings},
    },
    follow::track::Track,
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    follower::{self, Street, any_points, solution},
    memory::{IS_INSIDE, OUTLINE, outline},
    original::{Address, Choices, MANY_USERS, begin, bits, call, get, is_complete, memory, part, put, registry},
    others::{parameters, verdict_number},
    people::{self, Person, StandIns, names},
    shapes::any_outline,
    tape::{self, World},
};

thread_local! {
    /// What is around somebody, and where they asked for it.
    static AROUND: RefCell<Vec<Outline>> = const { RefCell::new(Vec::new()) };
    static ASKED: RefCell<Vec<SurveyBits>> = const { RefCell::new(Vec::new()) };
}

/// Where somebody looks, how far, and with how much room.
type SurveyBits = ([u32; 3], [u32; 2]);

fn survey_bits(survey: &Survey) -> SurveyBits {
    (bits(survey.circle.center), [survey.circle.radius, survey.room].map(f32::to_bits))
}

/// Lets the game make an outline of its own, as it will free that.
fn copy_outline(place: Address, ours: &Outline) {
    type Copy = unsafe extern "win64" fn(Address, Address) -> Address;
    const COPY: usize = 0x1_4256_33e0;
    const KIND: usize = 0xa0;
    let original = outline(ours);
    // SAFETY: the signature is that of the original, and the game is loaded.
    unsafe { std::mem::transmute::<usize, Copy>(COPY)(place, original) };
    put(place, KIND, get::<u32>(original, KIND));
}

/// Takes the place of the function that finds the edges around a place. Another test compares that.
unsafe extern "win64" fn around(place: *const Vec3, radius: f32, room: f32, list: Address) -> bool {
    /// Where a list for four outlines has their number.
    const COUNT: usize = 0x2a8;
    // SAFETY: a location begins with its position.
    let center = bits(unsafe { place.read() });
    ASKED.with_borrow_mut(|asked| asked.push((center, [radius, room].map(f32::to_bits))));
    AROUND.with_borrow(|outlines| {
        assert!(outlines.len() <= 4);
        put(list, 0, IS_INSIDE);
        put(list, COUNT, outlines.len() as u32);
        for (number, outline) in outlines.iter().enumerate() {
            copy_outline(part(list, 8 + number * OUTLINE), outline);
        }
    });
    true
}

/// The game's `MovementPlannerAgentNavmeshBounds`, and the only `MovementNavmeshBoundsManager`.
struct Original<'a> {
    game: &'a Game,
    helper: Address,
    manager: Address,
}

/// The base of the class for who looks after paths.
const KEEPER: usize = 0x20;
const SAVE: usize = 0x1_4254_9780;
const LOAD: usize = 0x1_4254_9800;

impl<'a> Original<'a> {
    fn new(game: &'a Game) -> Self {
        /// Where the game has the manager.
        const MANAGER: usize = 0x1_45a6_bdb0;
        let manager = memory(0x40);
        call!(game, 0x1_4253_1d60, (Address) -> Address, manager);
        // SAFETY: the game has a pointer to it there.
        unsafe { *game.global::<Address>(MANAGER) = manager };
        let helper = memory(0x320);
        call!(game, 0x1_4254_8fc0, (Address) -> Address, helper);
        put(helper, 0x10, people::state());
        put(helper, 0x30, registry(&[(names::PATH, follower::path())]));
        Self { game, helper, manager }
    }

    fn set_path(&self, pace: f32, deceleration: f32, solution: Address) {
        let request = memory(0x180);
        put(request, 8, MANY_USERS);
        put(request, 0x100, parameters([pace, 0.0, deceleration]));
        let keeper = part(self.helper, KEEPER);
        call!(self.game, 0x1_4254_9400, (Address, *const Address, *const Address), keeper, &request, &solution);
    }

    fn next(&self, seconds: f32) -> u32 {
        let (frame, result) = (memory(8), memory(0x40));
        put(frame, 0, seconds);
        call!(self.game, 0x1_4254_9480, (Address, Address, Address), part(self.helper, KEEPER), frame, result);
        get(result, 0)
    }
}

/// An outline that often goes right past somebody. Some that go around something lack their last edge.
fn outline_near(choices: &mut Choices, position: Vec3, direction: Vec3) -> Outline {
    let mut outline = any_outline(choices);
    if outline.side == Side::Inside && choices.one_in(2) {
        outline.points.pop();
    }
    let near = position + direction * choices.between(-2.0, 12.0) - outline.points[0];
    Outline { points: outline.points.iter().map(|&point| point + near).collect(), ..outline }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_stay_on_their_meshes_in_the_same_way() {
    let mut game = game();
    let _stand_ins = StandIns::new(
        &mut game,
        &[&[
            (0x1_424c_b200, people::direction as *const c_void),
            (0x1_4248_9110, people::location as *const c_void),
            (0x1_4256_43a0, around as *const c_void),
        ]],
    );
    let walks = if std::env::var_os("F4_ALL_WALKS").is_some() { 20_000 } else { 400 };
    let counts = walk(&game, walks);
    println!("{counts:?}");
    let [asked, left, kept] = counts;
    assert!(asked > 1000 && left > 300 && kept > 10_000, "{counts:?}");
}

/// How often somebody asked for edges, needed another path, and did not.
fn walk(game: &Game, walks: u32) -> [usize; 3] {
    let mut counts = [0; 3];
    for seed in 0..walks {
        begin();
        ASKED.take();
        let choices = &mut Choices::new(seed);
        let different = if seed % 4 == 0 { seed } else { 0 };
        let settings: BoundsSettings = game.settings(different);
        let limits: QueueSettings = game.settings(different);
        let mut original = Original::new(game);
        let mut ours = Bounds::default();
        let mut queue = Queue::default();
        let mut person = Person::any(choices);
        let mut points = Vec::new();
        let (mut street, mut is_lost) = (Street::default(), false);
        for frame in 0..100 {
            if frame == 0 || choices.one_in(40) {
                points = any_points(choices, person.body.position);
                let (pace, deceleration) = (choices.between(0.5, 2.5), choices.one_of(&[0.0, 0.5, 1.0, 2.0]));
                original.set_path(pace, deceleration, solution(&points));
                ours.set_path(pace, deceleration);
                street.is_walked = true;
            }
            street.is_walked ^= choices.one_in(40);
            person.body.position += person.direction * choices.between(0.0, 30.0);
            person.body.is_sprinting = choices.one_in(4);
            if choices.one_in(10) {
                person.direction = Person::any(choices).direction;
            }
            let seconds = choices.seconds();
            person.show();
            follower::show(&street);
            let mover = person.mover(seconds);
            if street.is_walked && std::mem::take(&mut is_lost) {
                // The game only sees it once somebody walks again.
                ours.ask_again();
            }
            let track = street.is_walked.then(|| Track::new(&points));
            let (verdict, survey) = ours.next(&mover, track, &settings);
            assert_eq!(verdict_number(verdict), original.next(seconds), "{seed} {frame}");
            counts[if verdict_number(verdict) == 0 { 2 } else { 1 }] += 1;
            if let Some(survey) = survey {
                assert!(queue.ask((), survey));
                counts[0] += 1;
            }
            if choices.one_in(3) {
                // Somebody answers, more or less.
                let outlines: Vec<_> = (0..choices.0.below(4))
                    .map(|_| outline_near(choices, person.body.position, person.direction))
                    .collect();
                AROUND.replace(outlines.clone());
                call!(game, 0x1_4253_1fc0, (Address), original.manager);
                let asked: Vec<_> = queue.take(limits.surveys).map(|((), survey)| survey_bits(&survey)).collect();
                assert_eq!(asked, ASKED.take(), "{seed} {frame}");
                if !asked.is_empty() {
                    ours.answer(outlines);
                }
            } else if choices.one_in(60) {
                // Or nobody ever will.
                call!(game, 0x1_4253_1eb0, (Address), original.manager);
                is_lost |= queue.take_all().count() > 0;
            }
            let values = tape::saved(|tape| ours.visit(tape));
            tape::compare(&values, &tape::save(game, SAVE, original.helper), &format!("{seed} {frame}"));
            if choices.one_in(60) {
                let world = World { path: solution(&points) as usize, ..World::default() };
                // As in the game, whoever is loaded is new, and nobody remembers what they asked.
                queue.take_all().for_each(drop);
                is_lost = false;
                original = Original::new(game);
                assert!(tape::load(game, LOAD, original.helper, &values, &world), "{seed} {frame}");
                ours = Bounds::default();
                tape::loaded(&values, &world, |tape| ours.visit(tape));
                ours.ask_again();
                let again = tape::saved(|tape| ours.visit(tape));
                tape::compare(&again, &tape::save(game, SAVE, original.helper), &format!("{seed} {frame}"));
            }
        }
        assert!(is_complete(), "{seed}");
    }
    counts
}
