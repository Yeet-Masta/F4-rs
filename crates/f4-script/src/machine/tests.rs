//! Stacks with a made-up game. That all of this is as in the original is tested in `f4-oracle`, which needs the game.

use std::time::Duration;

use f4_core::name::Name;
use f4_formats::script::{Function, Instruction, Local, Object, Operation, Script, State, Value as Code};
use f4_forms::FormId;

use super::Machine;
use crate::{
    Call, Class, Finished, Given, Handle, Natives, NoScript, Report, Run, StackId, Surroundings, Ticket, Time, Value,
    Waiting,
    report::{CrowdProblem, Problem},
};

/// A kitchen whose cooks wait for pots.
#[derive(Default)]
pub(super) struct Kitchen {
    pub(super) scripts: Vec<Script>,
    /// What was said, by which stack.
    pub(super) said: Vec<(StackId, i32)>,
    pub(super) boiling: Vec<Waiting<i32>>,
}

impl Surroundings for Kitchen {
    fn script(&mut self, class: Name) -> Result<Script, NoScript> {
        self.scripts.iter().find(|script| script.objects[0].name == class).cloned().ok_or(NoScript::Missing)
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        handle.map_or_else(|| "nothing".into(), |handle| format!("{:x}", handle.bits()))
    }

    fn is_kind(&self, _: Handle, class: Name) -> Option<bool> {
        (class == name(Cook::NAME)).then_some(true)
    }
}

enum Cook {}

impl Class for Cook {
    const NAME: &'static str = "Cook";
}

pub(super) const COOK: Handle = Handle::Form(FormId(0x800));

pub(super) fn natives() -> Natives<Kitchen> {
    let say = |call: &mut Call<'_>, kitchen: &mut Kitchen, number: i32| kitchen.said.push((call.stack(), number));
    let boil = |call: &mut Call<'_>, kitchen: &mut Kitchen| -> Option<Waiting<i32>> {
        kitchen.boiling.push(call.waiting());
        Some(call.waiting())
    };
    let mut natives = Natives::default();
    natives.class::<Cook>().function("Say", say).function("Boil", boil).immediate(&["Say"]);
    natives
}

pub(super) fn name(text: &str) -> Name {
    Name::new(text)
}

fn var(text: &str) -> Code {
    Code::Variable(name(text))
}

fn function(returns: &str, parameters: &[&str], code: Vec<(Operation, Vec<Code>)>) -> Function {
    let whole_numbers =
        |names: &[&str]| names.iter().map(|&local| Local { name: name(local), kind: name("int") }).collect();
    let code = code.into_iter().map(|(operation, arguments)| Instruction { operation, arguments: arguments.into() });
    Function {
        returns: name(returns),
        documentation: name(""),
        user_flags: 0,
        is_global: false,
        is_native: false,
        parameters: whole_numbers(parameters),
        locals: [whole_numbers(&["got"]), vec![Local { name: name("nothing"), kind: name("None") }]].concat(),
        code: code.collect(),
    }
}

pub(super) fn kitchen() -> Kitchen {
    use Operation::{AddInts, CallMethod, CallStatic, Jump, Return};

    let global = |called: &str, to: &str, arguments: &[Code]| {
        let called = [Code::Text(name("Cook")), Code::Text(name(called)), var(to)];
        (CallStatic, called.into_iter().chain(arguments.iter().cloned()).collect())
    };
    let native = |returns, parameters| Function {
        is_native: true,
        is_global: true,
        locals: Vec::new(),
        ..function(returns, parameters, Vec::new())
    };
    let wait = vec![
        global("Say", "nothing", &[Code::Int(1)]),
        global("Boil", "got", &[]),
        global("Say", "nothing", &[var("got")]),
        (Return, vec![var("got")]),
    ];
    let count = vec![
        (AddInts, vec![var("number"), var("number"), Code::Int(1)]),
        global("Say", "nothing", &[var("number")]),
        (Jump, vec![Code::Int(-2)]),
    ];
    let deeper = vec![
        (AddInts, vec![var("number"), var("number"), Code::Int(1)]),
        (CallMethod, vec![Code::Text(name("Deeper")), var("self"), var("got"), var("number")]),
        (Return, vec![var("number")]),
    ];
    let functions = [
        ("Say", native("None", &["number"])),
        ("Boil", native("int", &[])),
        ("Wait", function("int", &[], wait)),
        ("Count", Function { is_global: true, ..function("None", &["number"], count) }),
        ("Deeper", function("int", &["number"], deeper)),
    ];
    let script = |class: &str, functions: Vec<(Name, Function)>| Script {
        compiled: 0,
        source: "".into(),
        user: "".into(),
        computer: "".into(),
        debug: None,
        user_flags: Vec::new(),
        objects: vec![Object {
            name: name(class),
            parent: name(""),
            documentation: name(""),
            is_const: false,
            user_flags: 0,
            start_state: name(""),
            structs: Vec::new(),
            variables: Vec::new(),
            properties: Vec::new(),
            states: vec![State { name: name(""), functions }],
        }],
    };
    let cook = script("Cook", functions.map(|(function, body)| (name(function), body)).into());
    Kitchen { scripts: vec![script("ScriptObject", Vec::new()), cook], ..Kitchen::default() }
}

pub(super) fn run(target: Option<Handle>, function: &str, arguments: Vec<Value>, ticket: u32) -> Run {
    Run { target, class: name("Cook"), function: name(function), arguments, ticket: Some(Ticket(ticket)) }
}

/// One frame, with a clock that stands still.
pub(super) fn frame(machine: &mut Machine, kitchen: &mut Kitchen) {
    let natives = natives();
    machine.run_scripts(&natives, kitchen, Time::new(Duration::ZERO, &mut || Duration::ZERO));
    machine.update(&natives, kitchen, Time::new(Duration::ZERO, &mut || Duration::ZERO));
}

/// A machine with a cook.
pub(super) fn machine(kitchen: &mut Kitchen) -> Machine {
    let mut machine = Machine::default();
    let cook = machine.create(kitchen, name("Cook")).unwrap();
    machine.bind(cook, COOK);
    machine
}

#[test]
fn a_stack_waits_for_the_game() {
    let mut kitchen = kitchen();
    let mut machine = machine(&mut kitchen);
    assert!(machine.run(&mut kitchen, run(Some(COOK), "Wait", vec![], 7)));
    assert!(!machine.run(&mut kitchen, run(Some(COOK), "Dance", vec![], 8)), "nobody can");
    for _ in 0..5 {
        frame(&mut machine, &mut kitchen);
    }
    let [waiting] = kitchen.boiling[..] else { panic!("{:?}", kitchen.boiling) };
    assert_eq!(kitchen.said, [(waiting.stack(), 1)]);
    assert!(machine.is_running(waiting.stack()) && machine.take_finished().is_empty());

    machine.resume(&natives(), &mut kitchen, waiting.stack(), Value::Integer(100));
    // It goes on, so there is nothing to end any more.
    machine.resume(&natives(), &mut kitchen, waiting.stack(), Value::Integer(5));
    frame(&mut machine, &mut kitchen);
    assert_eq!(kitchen.said[1..], [(waiting.stack(), 100)]);
    assert_eq!(machine.take_finished(), [Finished { ticket: Ticket(7), value: Value::Integer(100) }]);
    assert!(!machine.is_running(waiting.stack()));
    machine.resume(&natives(), &mut kitchen, waiting.stack(), Value::Integer(5));
    let log = machine.take_log();
    let [Report::Run { problem, .. }, Report::Gone(gone)] = &log[..] else { panic!("{log:?}") };
    assert_eq!((problem, *gone), (&Problem::NotLatent(waiting.stack()), waiting.stack()));
}

#[test]
fn endless_loops_end_with_the_time() {
    let mut kitchen = kitchen();
    let mut machine = machine(&mut kitchen);
    for number in [0, 1000] {
        machine.run(&mut kitchen, run(None, "Count", vec![Value::Integer(number)], 0));
    }
    frame(&mut machine, &mut kitchen);
    // Each look at the clock takes a second. So after three rounds, more than two are gone.
    let mut now = Duration::ZERO;
    let mut clock = || {
        now += Duration::from_secs(1);
        now
    };
    machine.run_scripts(&natives(), &mut kitchen, Time::new(Duration::from_secs(2), &mut clock));
    // A loop has three steps, of which the second one says something. So the third turn begins with that and ends with it.
    let of = |stack: u32| kitchen.said.iter().filter(move |(by, _)| by.0 == stack).map(|&(_, number)| number);
    assert_eq!(of(0).collect::<Vec<_>>(), (1..=100).collect::<Vec<_>>());
    assert_eq!(of(1).count(), 100);
    let turns = kitchen.said.chunk_by(|(one, _), (other, _)| one == other).map(<[_]>::len);
    assert_eq!(turns.collect::<Vec<_>>(), [33, 33, 34, 34, 33, 33]);
}

#[test]
fn beginning_anew_gets_a_twentieth_of_the_time() {
    let mut kitchen = kitchen();
    let mut machine = Machine::default();
    for number in 0..20 {
        let cook = machine.create(&mut kitchen, name("Cook")).unwrap();
        let handle = Handle::Form(FormId(0x800 + number));
        machine.bind(cook, handle);
        machine.reset(handle, Given::default());
    }
    // Each look at the clock takes a second, so five things begin in the five seconds that a twentieth is.
    let mut now = Duration::ZERO;
    let mut clock = || {
        now += Duration::from_secs(1);
        now
    };
    machine.update(&natives(), &mut kitchen, Time::new(Duration::from_secs(100), &mut clock));
    assert_eq!(machine.heap.objects.values().filter(|object| object.awaits_reset).count(), 15);
}

#[test]
fn without_memory_nobody_goes_on_until_somebody_looks() {
    const STACKS: u32 = 40;

    let mut kitchen = kitchen();
    let mut machine = Machine::default();
    for number in 0..STACKS {
        let cook = machine.create(&mut kitchen, name("Cook")).unwrap();
        let handle = Handle::Form(FormId(0x800 + number));
        machine.bind(cook, handle);
        machine.run(&mut kitchen, run(Some(handle), "Deeper", vec![Value::Integer(0)], number));
    }
    let mut ended = 0;
    for _ in 0..50 {
        frame(&mut machine, &mut kitchen);
        ended += machine.take_finished().len();
    }
    assert_eq!(ended, 0);
    machine.watch_crowd(&kitchen, Duration::from_secs(1));
    machine.watch_crowd(&kitchen, Duration::from_secs(7));
    let log = machine.take_log();
    assert!(matches!(log[0], Report::Crowd(CrowdProblem::Memory)), "{:?}", log[0]);
    let Report::Stack(text) = &log[1] else { panic!("{:?}", log[1]) };
    assert!(text.contains("State: Waiting on memory"), "{text}");
    for _ in 0..50 {
        frame(&mut machine, &mut kitchen);
        ended += machine.take_finished().len();
    }
    assert_eq!(ended, STACKS as usize);
}

#[test]
fn what_is_gone_has_no_scripts() {
    let mut kitchen = kitchen();
    let mut machine = machine(&mut kitchen);
    let [cook] = machine.objects_on(COOK)[..] else { panic!("one cook") };
    machine.run(&mut kitchen, run(Some(COOK), "Wait", vec![], 0));
    frame(&mut machine, &mut kitchen);
    machine.unbind_all(COOK);
    assert!(machine.objects_on(COOK).is_empty());
    // A stack is still in one of its functions.
    for _ in 0..4 {
        frame(&mut machine, &mut kitchen);
    }
    assert_eq!((machine.class_of(cook), machine.handle(cook)), (Some(name("Cook")), Some(COOK)));
    machine.resume(&natives(), &mut kitchen, StackId(0), Value::Integer(3));
    for _ in 0..2 {
        frame(&mut machine, &mut kitchen);
    }
    assert_eq!(machine.take_finished().len(), 1);
    assert_eq!(machine.class_of(cook), None);
}
