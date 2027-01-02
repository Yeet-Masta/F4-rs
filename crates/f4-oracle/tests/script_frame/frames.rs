//! Random frames with their length, menus, and things that are put off.

use f4_core::{random::Random, settings::Settings};
use f4_gameplay::scripts::{debug::Logging, frame::Loading, later::Line};
use f4_oracle::game::{Game, game};
use f4_script::{Limits, Value};

use super::{
    compiled::{Access, Class, Function, Property},
    deeds,
    game::Budgets,
    kitchen::Chore,
    pair::{Kind, Pair, Twin, files},
};

const LOGS: Logging = Logging { is_on: true, has_traces: true };

/// Somebody with much to do.
fn worker() -> Class {
    let functions = [
        ("int Count(string who, int to)", "int i, int n, bool b", COUNT),
        ("int Ask(string who, int number)", "int r", "CallStatic Game Ask r who number\nAddInts r r 1\nReturn r"),
        ("int Wait(string who, int number)", "int r", WAIT),
        ("int WaitNow(string who, int number)", "int r", "CallStatic Game WaitNow r who number\nReturn r"),
        ("int Visit(string who, int number)", "int r", VISIT),
        ("int Hello(string who, int number)", "int n", HELLO),
        ("int Endless(string who, int number)", "int n", "CallStatic Game Spend n who number\nJump -1"),
        ("int Late(string who, int number)", "int r", "CallStatic Game SpendLate r who number\nReturn r"),
        ("int Fail(string who, int number)", "int r", FAIL),
    ];
    Class {
        name: "Worker",
        parent: "Pawn",
        variables: vec![("other", "Worker", ""), ("visits", "int", "0")],
        properties: vec![Property { name: "Other", kind: "Worker", access: Access::Variable("other", true, true) }],
        states: vec![("", functions.map(|(signature, locals, code)| Function::new(signature, locals, code)).into())],
        ..Class::default()
    }
}

/// Tells of every 20th number, which takes more than a turn.
const COUNT: &str = "
    AddInts i i 1
    Remainder n i 20
    Equal b n 0
    JumpUnless b 2
    CallStatic Game Tell n who i
    Less b i to
    JumpIf b -6
    Return i
";
const WAIT: &str = "
    CallStatic Game Tell r who visits
    CallStatic Game Wait r who number
    CallStatic Game Tell r who r
    CallStatic Game WaitNow r who r
    Return r
";
/// Goes into another object, which others may be in.
const VISIT: &str = "
    CallMethod Hello other r who number
    CallStatic Game Tell r who r
    Return r
";
const HELLO: &str = "
    AddInts visits visits 1
    CallMethod Count self n who 60
    AddInts n visits number
    Return n
";
/// Puts something into the log.
const FAIL: &str = "
    CallStatic Game Missing r who number
    CallStatic Game Refuse r who number
    DivideInts r number 0
    Return r
";

fn workers<'a>(game: &'a mut Game, count: u32, budgets: Budgets) -> (Pair<'a>, Vec<Twin>) {
    let files = files(deeds::classes().into_iter().chain([worker()]));
    let mut pair = Pair::new(game, &files, budgets, LOGS);
    let workers: Vec<_> = (0..count).map(|number| pair.object("Worker", 0x801 + 2 * number)).collect();
    for (index, &worker) in workers.iter().enumerate() {
        pair.give(worker, "Other", workers[(index + 1) % workers.len()]);
    }
    (pair, workers)
}

/// Something to put off, for a stack that waits or for nobody.
fn chore(random: &mut Random, number: u32, has_waiter: bool) -> (Line, Chore) {
    let line = |random: &mut Random| if random.below(3) == 0 { Line::Casts } else { Line::Changes };
    let adds = (random.below(4) == 0).then(|| line(random));
    let cost = random.below(2) as i32;
    let rounds = if random.below(3) == 0 { 1 + random.below(3) } else { 0 };
    (line(random), Chore { number, cost, rounds, has_waiter, adds })
}

#[test]
#[ignore = "needs the game's executable"]
fn any_frames_do_the_same() {
    const ROUNDS: u32 = 300;
    const FUNCTIONS: [&str; 12] =
        ["Count", "Count", "Ask", "Wait", "Wait", "WaitNow", "WaitNow", "Visit", "Hello", "Late", "Late", "Fail"];

    let mut game = game();
    let (mut events, mut ended, mut chores, mut kinds) = (0, 0, 0, [0; 3]);
    for seed in 0..ROUNDS {
        let mut random = Random::new(seed);
        // The game's constructor keeps them between 0.1 and 10.
        let budget = |random: &mut Random| [0.1, 1.3, 4.7, 8.9, 10.0][random.below(5) as usize];
        let budgets = Budgets { update: budget(&mut random), scripts: budget(&mut random), loading: 30.5 };
        let count = 1 + random.below(4);
        let (mut pair, workers) = workers(&mut game, count, budgets);
        let (mut number, mut days) = (0, random.between(0.0, 400.0));
        for frame in 0..50 {
            for _ in 0..if frame < 35 { random.below(3) } else { 0 } {
                let is_endless = frame == 20 && random.below(4) == 0;
                let function = if is_endless { "Endless" } else { FUNCTIONS[random.below(12) as usize] };
                let amount = if function == "Count" { random.below(90) } else { 1 + random.below(3) };
                let arguments = [Value::Text("ann".into()), Value::Integer(amount as i32)];
                let worker = workers[random.below(count) as usize];
                pair.start(number, "Worker", Some(worker), function, &arguments);
                number += 1;
            }
            for _ in 0..random.below(3) {
                let choose = |waiting: &[u32]| {
                    let last = waiting.len().checked_sub(1)?;
                    Some(waiting[random.below(last as u32 + 1) as usize])
                };
                let stack = pair.take_waiting(choose);
                let (line, chore) = chore(&mut random, chores, stack.is_some());
                assert!(pair.put_off(line, stack.unwrap_or(0), &chore));
                chores += 1;
            }
            let kind = match random.below(10) {
                0..=6 => Kind::Running,
                7..=8 => Kind::Menu,
                _ => Kind::Frozen,
            };
            kinds[kind as usize] += 1;
            days += 0.001;
            let happened = pair.frame(kind, random.between(-0.01, 0.2), days);
            events += happened.events;
            ended += happened.ended;
        }
        pair.compare_logs();
    }
    println!("{events} events, {ended} stacks ended, {chores} things were put off, kinds of frames: {kinds:?}");
    assert!(events > 20_000 && ended > 2_000 && chores > 5_000 && kinds.iter().all(|&count| count > 300));
}

/// Behind a loading screen, all of it happens again and again until the time is over.
#[test]
#[ignore = "needs the game's executable"]
fn scripts_catch_up_after_travelling() {
    let mut game = game();
    let mut most = 0;
    for seed in 0..60 {
        let mut random = Random::new(seed);
        let budgets = Budgets { update: 2.3, scripts: 1.3, loading: [0.1, 7.7, 90.3][seed as usize % 3] };
        let (mut pair, workers) = workers(&mut game, 3, budgets);
        for number in 0..12 {
            let function = ["Count", "Wait", "WaitNow", "Hello"][random.below(4) as usize];
            let arguments = [Value::Text("ben".into()), Value::Integer(50)];
            pair.start(number, "Worker", Some(workers[random.below(3) as usize]), function, &arguments);
            let (line, mut chore) = chore(&mut random, number, false);
            // Each takes time, so that the end is never at a whole part of the budget.
            chore.cost = 1;
            assert!(pair.put_off(line, 0, &chore));
        }
        let happened = pair.catch_up(5.25);
        most = most.max(happened.events);
        pair.frame(Kind::Running, 0.016, 5.25);
        pair.compare_logs();
    }
    assert!(most > 60, "only {most} things happened");
}

/// Each of the two places has room for 512, and nothing is done in the frame in which it was put off.
#[test]
#[ignore = "needs the game's executable"]
fn there_is_room_for_as_much() {
    let mut game = game();
    let budgets = Budgets { update: 2.3, scripts: 1.3, loading: 1.0 };
    let (mut pair, _) = workers(&mut game, 1, budgets);
    let chore = |number| Chore { number, cost: 0, rounds: 0, has_waiter: false, adds: None };
    for line in [Line::Casts, Line::Changes] {
        let room = (0..600).filter(|&number| pair.put_off(line, 0, &chore(number))).count();
        assert_eq!(room, 512);
    }
    let happened = pair.frame(Kind::Menu, 0.1, 0.0);
    assert_eq!(happened.events, 1 + 512, "nobody casts while there is a menu, and the timers are looked at");
    assert_eq!(pair.frame(Kind::Running, 0.1, 0.0).events, 1 + 512);
}

/// Clocks with any length of a frame, until they begin anew after more than 49 days.
#[test]
#[ignore = "needs the game's executable"]
fn clocks_go_on_the_same() {
    let mut game = game();
    let budgets = Budgets { update: 2.3, scripts: 1.3, loading: 1.0 };
    let (mut pair, _) = workers(&mut game, 1, budgets);
    let mut random = Random::new(1);
    let odd = [0.0, -0.0, -1.0, 1e-9, 0.999_999, 4e6, 1e15, 9.3e15, 1e17, 1e30, f32::INFINITY, f32::NAN];
    for step in 0..5_000 {
        let [seconds, days] = [(); 2].map(|()| match random.below(3) {
            0 => odd[random.below(odd.len() as u32) as usize],
            1 => random.between(0.0, 0.1),
            _ => random.between(0.0, 5_000_000.0),
        });
        let is_in_menu = random.below(2) == 0;
        pair.keeper.tick(seconds, is_in_menu, days);
        pair.scripts.tick(seconds, is_in_menu, days);
        assert_eq!(*pair.scripts.clocks(), pair.keeper.clocks(), "step {step}: {seconds} {days}");
    }
}

/// The first lines are those that one knows from the log of the game.
#[test]
#[ignore = "needs the game's executable"]
fn the_log_begins_with_the_settings() {
    let mut game = game();
    let (mut pair, _) = workers(&mut game, 1, Budgets { update: 1.2, scripts: 1.2, loading: 500.0 });
    pair.scripts.introduce(&mut pair.kitchen);
    let wanted = "Update budget: 1.200000ms (Extra tasklet budget: 1.200000ms, Load screen budget: 500.000000ms)
Memory page: 128 (min) 512 (max) 153600 (max total)
Maximum stack depth: 100
This is a script log only and does not contain information on any other part of the game, including crashes.
";
    assert_eq!(pair.kitchen.log("Papyrus.0.log"), wanted);
}

/// The names and defaults of the settings are those of the game.
#[test]
#[ignore = "needs the game's executable"]
fn settings_are_those_of_the_game() {
    let game = game();
    let count = |group: &mut dyn FnMut(&mut dyn FnMut())| {
        let mut count = 0;
        group(&mut || count += 1);
        count
    };
    assert_eq!(count(&mut |add| game.settings::<Limits>(0).visit(&mut |_, _, _| add())), 6);
    assert_eq!(count(&mut |add| game.settings::<Loading>(0).visit(&mut |_, _, _| add())), 1);
    assert_eq!(count(&mut |add| game.settings::<Logging>(0).visit(&mut |_, _, _| add())), 2);
}
