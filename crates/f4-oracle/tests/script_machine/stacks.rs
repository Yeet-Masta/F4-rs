//! Many stacks at once: in which order they run, how they wait for each other and for the game, and what happens when
//! time or memory runs out.

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_script::Value;

use super::{
    both::{Argument, Both, Twin},
    compiled::{Access, Class, Function, Property},
    deeds::{self, OURS},
    steps::files,
};

/// More milliseconds than anything needs.
const PLENTY: f32 = 1e6;

/// A class whose objects call the game and each other.
fn worker() -> Class {
    let functions = [
        // Each of these takes more than one turn of 100 steps.
        ("int Count(string who, int to)", "int i, int n, bool b", COUNT),
        ("int Ask(string who, int number)", "int r", "CallStatic Game Ask r who number\nAddInts r r 1\nReturn r"),
        ("int Wait(string who, int number)", "int r", WAIT),
        ("int WaitNow(string who, int number)", "int r", "CallStatic Game WaitNow r who number\nReturn r"),
        ("int Refuse(string who, int number)", "int r", "CallStatic Game Refuse r who number\nReturn r"),
        // Goes into another object, which stays shut until it is done.
        ("int Visit(string who, int number)", "int r", VISIT),
        ("int Hello(string who, int number)", "int n, int r", HELLO),
        ("int Own(string who, int number)", "int r, int n", OWN),
        ("int Hold(string who, int number)", "int i, int r, bool b", HOLD),
        ("int Fetch(string who, int number)", "int[] found, int r", FETCH),
        ("int[] Make(int number)", "int[] made", "ArrayCreate made 3\nArraySet made 2 number\nReturn made"),
        ("int Fail(string who, int number)", "int r", FAIL),
        ("int DeepWait(string who, int number)", "int r, int n, bool b", DEEP_WAIT),
        ("int Poke(string who, int number)", "int r", "CallMethod Touch other r who number\nReturn r"),
        ("int Ring(string who, int number)", "int r", "CallMethod Touch friend r who number\nReturn r"),
        ("int Forget(string who, int number)", "", "Assign friend None\nReturn number"),
        ("int Deep(string who, int number)", "int r, int n, bool b", DEEP),
        ("int Endless(string who, int number)", "int n", "CallStatic Game Spend n who number\nJump -1"),
        ("int Late(string who, int number)", "int n", "CallStatic Game SpendLate n who number\nJump -1"),
    ];
    Class {
        name: "Worker",
        parent: "Pawn",
        variables: vec![("other", "Worker", ""), ("friend", "Pawn", ""), ("visits", "int", "0")],
        properties: vec![
            Property { name: "Friend", kind: "Pawn", access: Access::Variable("friend", true, true) },
            Property { name: "Other", kind: "Worker", access: Access::Variable("other", true, true) },
            Property { name: "Visits", kind: "int", access: Access::Variable("visits", true, true) },
        ],
        states: vec![("", functions.map(|(signature, locals, code)| Function::new(signature, locals, code)).into())],
        ..Class::default()
    }
}

/// Counts slowly, and tells of every 20th number.
const COUNT: &str = r#"
    AddInts i i 1
    Remainder n i 20
    Equal b n 0
    JumpUnless b 2
    CallStatic Game Tell n who i
    Less b i to
    JumpIf b -6
    Return i
"#;
/// Waits twice, and looks at a variable before and afterwards.
const WAIT: &str = r#"
    CallStatic Game Tell r who visits
    CallStatic Game Wait r who number
    CallStatic Game Tell r who r
    CallMethod Stay self r who visits
    CallStatic Game Tell r who visits
    Return r
"#;
const VISIT: &str = r#"
    CallMethod Hello other r who number
    CallStatic Game Tell number who r
    GetProperty Visits other number
    CallStatic Game Tell number who number
    Return r
"#;
/// Changes something before it has finished, so that others could see it if they were let in.
const HELLO: &str = r#"
    AddInts visits visits 1
    CallMethod Count self n who 60
    CallMethod Touch self n who visits
    AddInts r visits number
    Return r
"#;
/// Calls its own object through a variable of another, and one without an object in between.
const OWN: &str = r#"
    CallMethod Ask self r who number
    CallStatic Game Ask n who r
    CallMethod Hello self r who n
    CallStatic Game Tell n who visits
    Return r
"#;
const DEEP: &str = r#"
    AddInts n number 1
    Less b n 400
    JumpUnless b 2
    CallMethod Deep self r who n
    Return n
"#;

/// Stays in its object for as many milliseconds.
const HOLD: &str = r#"
    AddInts i i 1
    CallStatic Game Spend r who 1
    Less b i number
    JumpIf b -3
    Return i
"#;
/// Gets an array that nobody else has, also if it has to wait for its own object meanwhile.
const FETCH: &str = r#"
    CallMethod Make other found number
    ArrayGet r found 2
    CallStatic Game Tell r who r
    Return r
"#;
/// Calls what does not work, in between of what does.
const FAIL: &str = r#"
    CallMethod Hello self r who number
    CallMethod Nobody other r
    CallStatic Game Tell r who r
    CallMethod Hello other r who number
    CallMethod Touch friend r who number
    CallStatic Game Tell r who visits
    CallStatic Game Missing r who number
    CallStatic Game Tell r who visits
    Return r
"#;
/// Goes this deep and waits there.
const DEEP_WAIT: &str = r#"
    SubtractInts n number 1
    Less b 0 n
    JumpUnless b 3
    CallMethod DeepWait self r who n
    Return r
    CallStatic Game WaitNow r who number
    Return r
"#;

const WHO: [&str; 6] = ["ann", "ben", "cat", "dan", "eve", "fay"];

/// Machines with some workers, each of which knows the next one.
fn workers(game: &mut Game, count: u32) -> (Both<'_>, Vec<Twin>) {
    let classes = deeds::classes().into_iter().chain([worker()]);
    let mut both = Both::new(game, files(classes), &["Pawn"]);
    both.add_deeds();
    let workers: Vec<_> = (0..count).map(|number| both.object("Worker", Some(0x801 + 2 * number))).collect();
    for (index, &worker) in workers.iter().enumerate() {
        both.give(worker, "Other", workers[(index + 1) % workers.len()]);
    }
    // The first one has a friend whose thing is gone, and the others have none.
    let friend = both.object("Pawn", Some(0x0100_0801));
    both.give(workers[0], "Friend", friend);
    both.unbind(friend);
    (both, workers)
}

fn arguments(who: usize, number: i32) -> [Argument; 2] {
    [Argument::Text(WHO[who % WHO.len()]), Argument::Integer(number)]
}

/// Runs frames until `count` stacks have ended. Returns what they gave and how many frames that took.
fn finish(both: &mut Both<'_>, count: usize, scripts: f32, update: f32) -> (Vec<(u32, Value)>, usize) {
    let mut ended = Vec::new();
    for frames in 1..5000 {
        ended.extend(both.frame(scripts, update).ended);
        if ended.len() >= count {
            return (ended, frames);
        }
    }
    panic!("only {} of {count} ended", ended.len());
}

#[test]
#[ignore = "needs the game's executable"]
fn stacks_take_turns() {
    let mut game = game();
    let (mut both, workers) = workers(&mut game, 3);
    for (number, &worker) in workers.iter().enumerate() {
        both.start(number as u32, "Worker", Some(worker), "Count", &arguments(number, 100 - 20 * number as i32));
    }
    let mut events = Vec::new();
    let mut ended = Vec::new();
    while ended.len() < 3 {
        let progress = both.frame(PLENTY, PLENTY);
        events.extend(progress.events);
        ended.extend(progress.ended);
    }
    assert_eq!(ended.iter().map(|(number, _)| *number).collect::<Vec<_>>(), [2, 1, 0]);
    // 20 numbers need more than 100 steps, so everybody has told of one before the first tells of another. Giving each
    // of them something took the first four numbers of stacks.
    assert_eq!(events[..4], ["4: Tell ann 20", "5: Tell ben 20", "6: Tell cat 20", "4: Tell ann 40"]);
}

/// Everything at once, many times: functions begin and waits end at any time, and the time that there is often ends in the
/// middle. Each comparison is of what happened in which order.
#[test]
#[ignore = "needs the game's executable"]
fn any_frames_do_the_same() {
    const ROUNDS: u32 = 300;
    const FUNCTIONS: [&str; 16] = [
        "Count", "Ask", "Wait", "WaitNow", "Refuse", "Visit", "Visit", "Hello", "Own", "Late", "Endless", "Poke",
        "Fail", "Fail", "Hold", "Fetch",
    ];
    /// The parts of these are no whole milliseconds, as the two machines round them differently.
    const BUDGETS: [f32; 5] = [0.0, 0.5, 3.0, 11.0, 41.0];

    let mut game = game();
    let (mut events, mut ended, mut ended_waits) = (0, 0, 0);
    for seed in 0..ROUNDS {
        let mut random = Random::new(seed);
        let count = 1 + random.below(5);
        let (mut both, workers) = workers(&mut game, count);
        // One that takes time at each look at the clock, and others where only functions of the game do.
        let does_tick = seed % 3 == 0;
        both.set_tick(u64::from(does_tick));
        let mut number = 0;
        for frame in 0..40 {
            for _ in 0..if frame < 25 { random.below(4) } else { 0 } {
                let function = FUNCTIONS[random.below(FUNCTIONS.len() as u32) as usize];
                // Those without an end would use up everything if there is plenty.
                let amount = if function == "Count" { random.below(70) } else { 1 + random.below(9) };
                let worker = workers[random.below(count) as usize];
                let given = arguments(random.below(6) as usize, amount as i32);
                both.start(number, "Worker", Some(worker), function, &given);
                number += 1;
            }
            let [scripts, mut update] = [(); 2].map(|()| BUDGETS[random.below(BUDGETS.len() as u32) as usize]);
            if does_tick && update > 0.0 {
                // In the update, the original looks at the clock once more than the port does.
                update = PLENTY;
            }
            let progress = both.frame(scripts, update);
            events += progress.events.len();
            ended += progress.ended.len();
            for stack in waiting() {
                if random.below(3) == 0 {
                    both.end_wait(stack, Argument::Integer(random.below(100) as i32));
                    ended_waits += 1;
                }
            }
            workers.iter().for_each(|&worker| both.compare_object(worker, "a frame").unwrap());
        }
    }
    println!("{events} calls of the game, {ended} stacks ended, {ended_waits} waits");
    assert!(events > 10_000 && ended > 2000 && ended_waits > 1000);
}

/// The stacks that wait for the game in both machines.
fn waiting() -> Vec<u32> {
    OURS.with_borrow(|diary| diary.waiting.clone())
}

/// Stacks wait in lines that are full at some point. Then those that came last are served first.
#[test]
#[ignore = "needs the game's executable"]
fn lines_get_full() {
    let mut game = game();
    for count in [127, 128, 129, 300] {
        let (mut both, workers) = workers(&mut game, 2);
        // All want to go into the second worker.
        for number in 0..count {
            both.start(number, "Worker", Some(workers[1]), "Hello", &arguments(number as usize, number as i32));
        }
        finish(&mut both, count as usize, PLENTY, PLENTY);
    }
    for count in [1023, 1024, 1025, 1200] {
        let (mut both, _) = workers(&mut game, 1);
        for number in 0..count {
            both.start(number, "Game", None, "Ask", &arguments(number as usize, number as i32));
        }
        let (ended, _) = finish(&mut both, count as usize, PLENTY, PLENTY);
        let last = ended.last().map(|(number, _)| *number);
        assert_eq!(last, Some(if count > 1024 { 1024 } else { count - 1 }));
    }
}

/// Without memory, stacks wait until others give some back.
#[test]
#[ignore = "needs the game's executable"]
fn memory_runs_out() {
    let mut game = game();
    let (mut both, workers) = workers(&mut game, 20);
    // Most of these wait for the game and keep their memory meanwhile.
    for number in 0..1400 {
        both.start(number, "Worker", Some(workers[number as usize % 20]), "WaitNow", &arguments(0, number as i32));
    }
    let (mut ended, mut most) = (0, 0);
    while ended < 1400 {
        let waiting = waiting();
        most = most.max(waiting.len());
        ended += both.frame(PLENTY, PLENTY).ended.len();
        waiting.iter().take(50).for_each(|&stack| both.end_wait(stack, Argument::Integer(1)));
    }
    assert!(most < 1200, "{most} had memory at once");
}

/// If all stacks need more memory and there is none, nobody gives any back. The original never comes out of this.
#[test]
#[ignore = "needs the game's executable"]
fn stacks_can_block_each_other() {
    let mut game = game();
    for (count, is_stuck) in [(6, false), (40, true)] {
        let (mut both, workers) = workers(&mut game, count);
        for (number, &worker) in (0..).zip(&workers) {
            both.start(number, "Worker", Some(worker), "Deep", &arguments(0, 0));
        }
        let mut ended = 0;
        for _ in 0..200 {
            ended += both.frame(PLENTY, PLENTY).ended.len();
        }
        assert_eq!(ended, if is_stuck { 0 } else { 6 }, "{count} stacks");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_log_describes_stacks() {
    let mut game = game();
    let (mut both, workers) = workers(&mut game, 2);
    let mut text = String::new();
    for round in 0..3 {
        for (number, function) in (0..).zip(["Visit", "Hello", "Wait", "Deep"]) {
            both.start(number, "Worker", Some(workers[round % 2]), function, &arguments(0, 7));
            both.start(number, "Game", None, "WaitNow", &[Argument::Text("a \"b\""), Argument::Integer(-3)]);
        }
        for _ in 0..3 {
            text += &both.describe_stacks().join("\n");
            both.frame(0.0, 30.0);
        }
    }
    for state in ["Running", "Waiting on latent function", "Waiting on other stack for call"] {
        assert!(text.contains(state), "{state}");
    }
}

/// With more than 200 stacks, or 100 that wait for others, or too little memory, all get more time and memory. After five
/// seconds of that, the log says so, but not more than once in a minute.
#[test]
#[ignore = "needs the game's executable"]
fn too_many_stacks() {
    let mut game = game();
    // What they do, how many, on how many objects, and what the log says.
    let cases = [
        ("WaitNow", 201, 201, Some("running")),
        ("WaitNow", 200, 200, None),
        ("Hello", 102, 1, Some("suspended")),
        ("Hello", 101, 1, None),
        ("Hello", 250, 1, Some("running and suspended")),
        ("WaitNow", 190, 190, None),
    ];
    for (function, count, objects, problem) in cases {
        let (mut both, workers) = workers(&mut game, objects);
        for number in 0..count {
            let worker = workers[number as usize % workers.len()];
            both.start(number, "Worker", Some(worker), function, &arguments(0, number as i32));
        }
        let mut told = Vec::new();
        for frame in 1..90 {
            // After the second update, nothing changes any more.
            if frame < 3 {
                both.frame(PLENTY, PLENTY);
            }
            let now = frame * 1000;
            told.extend(
                both.watch(now).into_iter().filter(|(_, text)| text.contains("threshold")).map(|one| (now, one)),
            );
        }
        println!("{function} {count}: {told:?}");
        assert_eq!(told.is_empty(), problem.is_none(), "{function} {count}");
        if let Some(problem) = problem {
            assert!(told[0].1.1.contains(&format!("Count of {problem} stacks")), "{told:?}");
        }
    }
}

/// Those that wait for others get no less than they need while there are too many of them. Then those that came when the
/// line was full are served in their order.
#[test]
#[ignore = "needs the game's executable"]
fn crowds_hurry() {
    let mut game = game();
    for count in [90, 180, 400] {
        for budget in [3.0, 41.0] {
            let (mut both, workers) = workers(&mut game, 2);
            both.start(1000, "Worker", Some(workers[1]), "Hold", &arguments(0, 3000));
            for number in 0..count {
                both.start(number, "Worker", Some(workers[0]), "Poke", &arguments(1, number as i32));
            }
            let mut ended = Vec::new();
            for frame in 1..3000 {
                ended.extend(both.frame(1.0, budget).ended);
                both.watch(frame);
                if ended.len() as u32 > count {
                    break;
                }
            }
            assert_eq!(ended.len() as u32, count + 1);
        }
    }
}

/// Things that the game made lose scripts of its own classes as soon as no variable has them.
#[test]
#[ignore = "needs the game's executable"]
fn unneeded_objects_go_away() {
    const MADE: u32 = 0xff00_0801;
    let mut game = game();
    let (mut both, workers) = workers(&mut game, 1);
    let worker = workers[0];
    let forms = [(MADE, "Pawn", false), (MADE + 2, "Worker", true), (0x0100_0801, "Pawn", true)];
    for (form, class, _) in forms {
        let object = both.object(class, Some(form));
        both.let_go(object);
        assert!(both.has_script(form, class));
    }
    both.frame(PLENTY, PLENTY);
    for (form, class, stays) in forms {
        assert_eq!(both.has_script(form, class), stays, "{class} on {form:x}");
    }

    // A variable keeps it.
    let friend = both.object("Pawn", Some(MADE));
    both.give(worker, "Friend", friend);
    both.let_go(friend);
    both.frame(PLENTY, PLENTY);
    assert!(both.has_script(MADE, "Pawn"));
    both.start(0, "Worker", Some(worker), "Forget", &arguments(0, 0));
    finish(&mut both, 1, PLENTY, PLENTY);
    both.frame(PLENTY, PLENTY);
    assert!(!both.has_script(MADE, "Pawn"));

    // So does a stack that waits in one of its functions.
    let friend = both.object("Pawn", Some(MADE));
    both.start(0, "Pawn", Some(friend), "Stay", &arguments(0, 1));
    both.let_go(friend);
    both.frame(PLENTY, PLENTY);
    both.frame(PLENTY, PLENTY);
    assert!(both.has_script(MADE, "Pawn"));
    both.end_wait(waiting()[0], Argument::Integer(1));
    both.frame(PLENTY, PLENTY);
    assert!(!both.has_script(MADE, "Pawn"));
}

/// An object that is taken off its thing goes on as long as a variable has it.
#[test]
#[ignore = "needs the game's executable"]
fn dropped_objects_stay_while_they_are_used() {
    const FRIEND: u32 = 0x0100_0801;
    let mut game = game();
    let (mut both, workers) = workers(&mut game, 1);
    let friend = both.object("Pawn", Some(FRIEND));
    both.give(workers[0], "Friend", friend);
    both.unbind(friend);
    both.let_go(friend);
    assert!(!both.has_script(FRIEND, "Pawn"));
    // Its thing is gone, so functions of the game cannot be called on it.
    both.start(0, "Worker", Some(workers[0]), "Ring", &arguments(0, 1));
    let mut log = Vec::new();
    for _ in 0..4 {
        log.extend(both.frame(PLENTY, PLENTY).log);
    }
    assert!(log[0].contains("no native object bound"), "{log:?}");
    assert!(both.machine.class_of(friend.ours).is_some());

    both.start(1, "Worker", Some(workers[0]), "Forget", &arguments(0, 1));
    finish(&mut both, 1, PLENTY, PLENTY);
    both.frame(PLENTY, PLENTY);
    assert!(both.machine.class_of(friend.ours).is_none());
}

/// Many stacks of many sizes, so that there is never enough memory. Each byte counts for who goes on first.
#[test]
#[ignore = "needs the game's executable"]
fn any_crowd_does_the_same() {
    const STACKS: u32 = 500;
    const FUNCTIONS: [&str; 5] = ["DeepWait", "DeepWait", "Visit", "Poke", "Fail"];

    let mut game = game();
    for seed in 0..40 {
        let mut random = Random::new(seed);
        let count = 2 + random.below(60);
        let (mut both, workers) = workers(&mut game, count);
        for number in 0..STACKS {
            let function = FUNCTIONS[random.below(FUNCTIONS.len() as u32) as usize];
            let given = arguments(0, 1 + random.below(20) as i32);
            both.start(number, "Worker", Some(workers[random.below(count) as usize]), function, &given);
        }
        let mut ended = 0;
        for frame in 1..400 {
            ended += both.frame(41.0, if seed % 4 == 0 { 41.0 } else { PLENTY }).ended.len();
            for stack in waiting() {
                if random.below(20) == 0 {
                    both.end_wait(stack, Argument::Integer(1));
                }
            }
            if seed % 2 == 0 {
                both.watch(frame * 16);
            }
        }
        println!("{seed}: {ended} of {STACKS} ended");
    }
}

/// As [`stacks_can_block_each_other`], but now somebody looks after the machine.
#[test]
#[ignore = "needs the game's executable"]
fn more_memory_helps() {
    let mut game = game();
    let (mut both, workers) = workers(&mut game, 40);
    for (number, &worker) in (0..).zip(&workers) {
        both.start(number, "Worker", Some(worker), "Deep", &arguments(0, 0));
    }
    let mut ended = 0;
    for frame in 1..50 {
        ended += both.frame(PLENTY, PLENTY).ended.len();
        both.watch(frame * 16);
    }
    assert_eq!(ended, 40);
}

/// Functions without any step are not even called, so the answer is there at once.
#[test]
#[ignore = "needs the game's executable"]
fn empty_functions_end_at_once() {
    let class = |name, parent, prefix: &str| {
        let empty = Function::new(&format!("int {prefix}Nothing()"), "", "");
        let short = Function::new(&format!("int {prefix}Little()"), "", "Return 1");
        let global = |function: &Function| Function {
            is_global: true,
            name: format!("Global{}", function.name),
            ..function.clone()
        };
        let functions = vec![global(&empty), global(&short), empty, short];
        Class { name, parent, states: vec![("", functions)], ..Class::default() }
    };
    let mut game = game();
    let mut both = Both::new(&mut game, files([class("Old", "", "Old"), class("New", "Old", "New")]), &[]);
    let object = both.object("New", Some(0x800));
    let mut expected = Vec::new();
    for (number, (object, function)) in (0..).zip([
        (Some(object), "NewNothing"),
        (Some(object), "OldNothing"),
        (Some(object), "OldLittle"),
        (None, "GlobalNewNothing"),
        (None, "GlobalNewLittle"),
    ]) {
        both.start(number, "New", object, function, &[]);
        if function.ends_with("Nothing") {
            expected.push((number, Value::None));
        }
    }
    assert_eq!(both.compare_progress("the start").unwrap().ended, expected);
    let (ended, _) = finish(&mut both, 2, PLENTY, PLENTY);
    assert_eq!(ended, [(2, Value::Integer(1)), (4, Value::Integer(1))]);
}

#[test]
#[ignore = "needs the game's executable"]
fn waits_that_nobody_has() {
    let mut game = game();
    let (mut both, workers) = workers(&mut game, 1);
    both.start(0, "Worker", Some(workers[0]), "Wait", &arguments(0, 1));
    // It is there, but does not wait.
    let stack = 2;
    both.end_wait(stack, Argument::Integer(1));
    both.frame(PLENTY, PLENTY);
    both.frame(PLENTY, PLENTY);
    assert_eq!(waiting(), [stack]);
    both.end_wait(stack, Argument::Integer(1));
    both.end_wait(7, Argument::None);
}

#[test]
#[ignore = "needs the game's executable"]
fn settings_are_those_of_the_game() {
    let _: f4_script::Limits = game().settings(0);
}
