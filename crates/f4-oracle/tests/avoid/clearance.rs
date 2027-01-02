//! People who look whether their way is free, and open doors, over many frames.

use std::{cell::RefCell, ffi::c_void};

use f4_navigation::{
    Action, ClosedDoors, Passage,
    avoid::{
        clearance::{Clearance, ClearanceSettings, Finding, Journey, Route},
        doors::DoorState,
        queue::{Queue, QueueSettings},
    },
    follow::track::Track,
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    cubes,
    doors::{self, Door, Yard, footing, link, number_of},
    follower::{self, Street, any_points, point, solution},
    original::{
        Address, Choices, MANY_USERS, begin, bits, call, get, is_complete, memory, object, part, put, registry,
    },
    others::parameters,
    people::{self, Person, StandIns, names},
    progress::verdict_bits,
    tape::{self, World},
};

thread_local! {
    /// The doors that somebody has opened.
    static OPENED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

/// `IMovementMessageInterface` gets a message that somebody opens a door.
unsafe extern "win64" fn post(_: Address, message: *const Address) {
    // SAFETY: the game passes a pointer to a message, which has the door.
    let door = get::<Address>(unsafe { message.read() }, 0x10);
    OPENED.with_borrow_mut(|opened| opened.push(number_of(door)));
}

unsafe extern "win64" fn is_valid(_: Address) -> bool {
    true
}

/// The game's `MovementPathManagerAgentAvoidBox`, and the only `MovementAvoidBoxManager`.
struct Original<'a> {
    game: &'a Game,
    helper: Address,
    manager: Address,
}

/// The base of the class for who looks after paths.
const KEEPER: usize = 0x18;
const SAVE: usize = 0x1_4254_b820;
const LOAD: usize = 0x1_4254_b900;

impl<'a> Original<'a> {
    fn new(game: &'a Game) -> Self {
        /// Where the game has the manager.
        const MANAGER: usize = 0x1_45a6_bda8;
        let manager = memory(0x40);
        call!(game, 0x1_4253_09f0, (Address) -> Address, manager);
        // SAFETY: the game has a pointer to it there.
        unsafe { *game.global::<Address>(MANAGER) = manager };
        let helper = memory(0xc0);
        call!(game, 0x1_4254_b210, (Address) -> Address, helper);
        put(helper, 0x10, people::state());
        Self { game, helper, manager }
    }

    /// Whether somebody follows their path by themselves.
    fn set_follows(&self, follows: bool) {
        let messages = (names::MESSAGES, object(&[(2, post as *const c_void)]));
        let path = (names::PATH, follower::path());
        put(self.helper, 0x28, if follows { registry(&[messages, path]) } else { registry(&[messages]) });
    }

    fn set_path(&self, deceleration: Option<f32>, closed_doors: ClosedDoors, solution: Address) {
        let request = memory(0x180);
        put(request, 8, MANY_USERS);
        // The third and fourth bit say what somebody does about doors. Only one combination means that they open none.
        let (flags, locks) = match closed_doors {
            ClosedDoors::Avoid => (8_u32, 0),
            ClosedDoors::Open => (4, 0),
            ClosedDoors::IfAllowed => (12, doors::locks() as usize),
        };
        put(request, 0xd0, locks);
        put(request, 0xd8, flags);
        if let Some(deceleration) = deceleration {
            put(request, 0x100, parameters([0.0, 0.0, deceleration]));
        }
        let keeper = part(self.helper, KEEPER);
        call!(self.game, 0x1_4254_b540, (Address, *const Address, *const Address), keeper, &request, &solution);
    }

    fn next(&self, seconds: f32) -> (u32, Option<([u32; 3], u32)>) {
        let (frame, result) = (memory(8), memory(0x40));
        put(frame, 0, seconds);
        call!(self.game, 0x1_4254_b630, (Address, Address, Address), part(self.helper, KEEPER), frame, result);
        let verdict = get::<u32>(result, 0);
        (verdict, (verdict == 4).then(|| (bits(get::<[f32; 3]>(result, 8)), get(result, 0x38))))
    }
}

const STATES: [DoorState; 6] =
    [DoorState::Closed, DoorState::Closed, DoorState::Closed, DoorState::Open, DoorState::Opening, DoorState::Closing];

fn any_yard(choices: &mut Choices, around: Vec3) -> Yard {
    let doors = (1..6)
        .map(|number| Door {
            number,
            state: choices.one_of(&STATES),
            angles: (!choices.one_in(10)).then(|| Vec3::new(0.0, 0.0, choices.between(-3.2, 3.2))),
            other_side: choices.one_in(3).then(|| choices.0.below(5) + 1),
            passage: choices.one_of(&[Passage::Open, Passage::Open, Passage::LastResort, Passage::Locked]),
            mesh: choices.0.below(3) as usize + 1,
            position: around + choices.vector(200.0) * Vec3::new(1.0, 1.0, 0.1),
        })
        .collect();
    Yard { doors, ground: (!choices.one_in(4)).then(|| choices.between(-50.0, 50.0)) }
}

/// What comes on the way: some points, doors and jumps, and where somebody will stop.
fn any_street(choices: &mut Choices, from: Vec3) -> Street {
    let to = from + choices.vector(500.0) * Vec3::new(1.0, 1.0, 0.1);
    let length = (to - from).length();
    let mut ahead = Vec::new();
    let mut distance = 0.0;
    while distance < length && ahead.len() < 8 {
        distance += choices.between(5.0, 120.0);
        let position = from.lerp(to, distance / length) + choices.vector(15.0);
        let mut point = point(position, choices.vector(50.0));
        let mesh = if choices.one_in(5) { 0 } else { choices.0.below(3) as usize + 1 };
        point.footing = footing(mesh);
        point.action = match choices.0.below(8) {
            0 => Some(Action::Door(link(choices.0.below(5) + 1))),
            1 | 2 => Some(Action::Jump),
            _ => None,
        };
        ahead.push((point, distance, mesh));
    }
    let stop = (!choices.one_in(8)).then(|| (to, choices.between(0.0, 400.0)));
    Street { from, to, stop, ahead, ..Street::default() }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_open_doors_and_stop_in_the_same_way() {
    let mut game = game();
    let _stand_ins = StandIns::new(
        &mut game,
        &[
            &cubes::REPLACED,
            &doors::REPLACED,
            &follower::REPLACED,
            &tape::REPLACED,
            &[
                (0x1_424c_b200, people::direction as *const c_void),
                (0x1_4248_9110, people::location as *const c_void),
                (0x1_4249_ca00, is_valid as *const c_void),
            ],
        ],
    );
    let walks = if std::env::var_os("F4_ALL_WALKS").is_some() { 20_000 } else { 400 };
    let counts = walk(&game, walks);
    println!("{counts:?}");
    let Counts { verdicts, opened, probes, carried } = counts;
    assert!(verdicts[1..].iter().all(|&count| count > 150), "{verdicts:?}");
    assert!(opened > 300 && probes > 3000 && carried > 10, "{opened} {probes} {carried}");
}

/// How often each verdict came, and how often somebody opened a door, looked, or opened one while something carried them.
#[derive(Debug, Default)]
struct Counts {
    verdicts: [u32; 5],
    opened: usize,
    probes: usize,
    carried: usize,
}

fn walk(game: &Game, walks: u32) -> Counts {
    let mut counts = Counts::default();
    for seed in 0..walks {
        begin();
        doors::begin();
        OPENED.take();
        let choices = &mut Choices::new(seed);
        let different = if seed % 3 == 0 { seed } else { 0 };
        let settings: ClearanceSettings = game.settings(different);
        let limits: QueueSettings = game.settings(different);
        let follows = !choices.one_in(4);
        let mut original = Original::new(game);
        original.set_follows(follows);
        let mut ours = Clearance::default();
        let mut queue = Queue::default();
        let mut person = Person::any(choices);
        let (mut points, mut has_path) = (Vec::new(), true);
        let mut yard = any_yard(choices, person.body.position);
        for frame in 0..80 {
            // Who is carried by something else often moves away from where the path leads.
            if frame == 0 || choices.one_in(30) {
                (points, has_path) = (any_points(choices, person.body.position), true);
                let deceleration = (!choices.one_in(4)).then(|| choices.one_of(&[0.0, 0.5, 2.0]));
                let closed_doors = choices.one_of(&[ClosedDoors::Open, ClosedDoors::IfAllowed, ClosedDoors::Avoid]);
                doors::show(game, &yard);
                original.set_path(deceleration, closed_doors, solution(&points));
                if settings_are_used(&settings) {
                    queue.forget(&people::ME);
                }
                ours.set_path(deceleration, closed_doors, &settings);
            }
            change(choices, &mut person, &mut yard);
            let street = any_street(choices, person.body.position);
            put_door_beside_path(choices, &mut yard, &street);
            let (is_attached, mesh) = (!choices.one_in(15), choices.0.below(4) as usize);
            let cell = cubes::cell(!choices.one_in(20), is_attached);
            (person.cell, person.mesh) = (cell as usize, mesh);
            let seconds = choices.seconds();
            person.show();
            follower::show(&street);
            doors::show(game, &yard);
            let mover = person.mover(seconds);
            let ahead: Vec<_> = street.ahead.iter().map(|(point, distance, _)| (point, *distance)).collect();
            let journey = if follows {
                Journey::Follows(Route { path: &street, stop: street.stop, ahead: &ahead })
            } else {
                Journey::Carried(has_path.then(|| Track::new(&points)))
            };
            let outcome = ours.next(&mover, footing(mesh), is_attached, &journey, &yard, &settings);
            let (verdict, trouble) = verdict_bits(outcome.verdict);
            assert_eq!((verdict, trouble), original.next(seconds), "{seed} {frame}");
            assert_eq!(OPENED.take(), Vec::from_iter(outcome.opens.map(|door| door.id.0)), "{seed} {frame}");
            counts.verdicts[verdict as usize] += 1;
            counts.opened += usize::from(outcome.opens.is_some());
            counts.carried += usize::from(!follows && outcome.opens.is_some());
            counts.probes += usize::from(outcome.probe.is_some());
            if let Some(probe) = outcome.probe {
                queue.ask(people::ME, (probe, cell as usize));
            }
            // The place is where somebody looked, so the same save means the same question.
            let values = tape::saved(|tape| ours.visit(tape));
            tape::compare(&values, &tape::save(game, SAVE, original.helper), &format!("{seed} {frame}"));
            if choices.one_in(2) {
                let touches = cubes::any_touches(choices);
                let asked: Vec<_> = queue.take(limits.probes).collect();
                // Cells without physics have nothing in them.
                let has_physics = asked.first().is_some_and(|(_, (_, cell))| cubes::has_physics(*cell as Address));
                asked.iter().for_each(|(_, (_, cell))| cubes::show(*cell as Address, &touches));
                call!(game, 0x1_4253_0d80, (Address), original.manager);
                if !asked.is_empty() {
                    ours.answer(if has_physics { touches.into_iter().collect() } else { Finding::default() });
                }
            }
            match choices.0.below(60) {
                0 => {
                    call!(game, 0x1_4254_b6d0, (Address), part(original.helper, KEEPER));
                    if settings_are_used(&settings) {
                        queue.forget(&people::ME);
                    }
                    ours.clear_path(&settings);
                    has_path = false;
                }
                1 => {
                    queue.take_all().for_each(drop);
                    original = Original::new(game);
                    original.set_follows(follows);
                    let world = World { path: solution(&points) as usize, ..World::default() };
                    assert!(tape::load(game, LOAD, original.helper, &values, &world), "{seed} {frame}");
                    // The path comes from somewhere else, and a save has none here.
                    put(original.helper, 0xa8, solution(&points));
                    has_path = true;
                    ours = Clearance::default();
                    tape::loaded(&values, &world, |tape| ours.visit(tape));
                    ours.ask_again();
                    let again = tape::saved(|tape| ours.visit(tape));
                    tape::compare(&again, &tape::save(game, SAVE, original.helper), &format!("{seed} {frame}"));
                }
                _ => {}
            }
        }
        assert!(is_complete(), "{seed}");
    }
    counts
}

/// Lets somebody go on, and doors open and close.
fn change(choices: &mut Choices, person: &mut Person, yard: &mut Yard) {
    person.body.position += choices.vector(20.0) * Vec3::new(1.0, 1.0, 0.1);
    person.body.motion.speed = choices.speed();
    if choices.one_in(4) {
        person.direction = Person::any(choices).direction;
    }
    if choices.one_in(12) {
        *yard = any_yard(choices, person.body.position);
    }
    for door in &mut yard.doors {
        if choices.one_in(10) {
            door.state = choices.one_of(&STATES);
        }
    }
}

/// Puts a door nearly at a point of the path, where a small step decides whether somebody has passed it.
fn put_door_beside_path(choices: &mut Choices, yard: &mut Yard, street: &Street) {
    let place = choices.0.below(8) as usize;
    if let Some((point, _, mesh)) = street.ahead.get(place).filter(|(_, _, mesh)| *mesh > 0) {
        let door = &mut yard.doors[place % 5];
        (door.position, door.mesh) = (point.position + choices.vector(6.0), *mesh);
    }
}

/// Whether anybody looks at all with these settings.
fn settings_are_used(settings: &ClearanceSettings) -> bool {
    settings.is_used
}
