//! The life of a bell that counts how often it rings. That all of this is as in the original is tested in `f4-oracle`,
//! which needs the game.

use std::time::Duration;

use f4_core::name::Name;
use f4_formats::script::{
    Access, Function, Instruction, Local, Object, Operation, Property as Declared, Script, State, Value as Code,
    Variable,
};
use f4_forms::{
    FormId,
    script::{Change, Property, Script as OfForm, Value as Given},
};
use f4_script::{
    Event, Given as Scripts, Handle, Machine, Natives, NoScript, Report, Surroundings, Time, Value,
    happening::{Happening, Plain, With},
};

const BELL: Handle = Handle::Form(FormId(0x800));
const DOOR: Handle = Handle::Form(FormId(0x801));

/// The world of the bell, in which it can hang on everything.
struct Tower;

impl Surroundings for Tower {
    fn script(&mut self, class: Name) -> Result<Script, NoScript> {
        if class == name("ScriptObject") {
            let mut base = bell();
            for object in &mut base.objects {
                object.name = class;
                object.variables.clear();
                object.properties.clear();
                object.states.iter_mut().for_each(|state| state.functions.clear());
            }
            return Ok(base);
        }
        (class == name("Bell")).then(bell).ok_or(NoScript::Missing)
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        handle.map_or_else(|| "nothing".into(), |handle| format!("{:x}", handle.bits()))
    }

    fn is_kind(&self, handle: Handle, class: Name) -> Option<bool> {
        (class == name("Bell")).then_some(handle == BELL)
    }
}

fn name(text: &str) -> Name {
    Name::new(text)
}

/// A function that adds something to the number of rings.
fn adds(parameters: Vec<Local>, added: Code) -> Function {
    let count = || Code::Variable(name("count"));
    let code = vec![Instruction { operation: Operation::AddInts, arguments: [count(), count(), added].into() }];
    Function {
        returns: name("None"),
        documentation: name(""),
        user_flags: 0,
        is_global: false,
        is_native: false,
        parameters,
        locals: Vec::new(),
        code,
    }
}

/// Counts one ring when it begins, and then as many as it is told.
fn bell() -> Script {
    let number = Local { name: name("number"), kind: name("int") };
    let functions = vec![
        (name("OnInit"), adds(Vec::new(), Code::Int(1))),
        (name("OnRing"), adds(vec![number], Code::Variable(name("number")))),
    ];
    Script {
        compiled: 0,
        source: "".into(),
        user: "".into(),
        computer: "".into(),
        debug: None,
        user_flags: Vec::new(),
        objects: vec![Object {
            name: name("Bell"),
            parent: name(""),
            documentation: name(""),
            is_const: false,
            user_flags: 0,
            start_state: name(""),
            structs: Vec::new(),
            variables: vec![Variable {
                name: name("count"),
                kind: name("int"),
                user_flags: 0,
                value: Code::None,
                is_const: false,
                documentation: name(""),
            }],
            properties: vec![Declared {
                name: name("Count"),
                kind: name("int"),
                documentation: name(""),
                user_flags: 0,
                access: Access::Variable { name: name("count"), read: true, write: true },
            }],
            states: vec![State { name: name(""), functions }],
        }],
    }
}

/// The scripts of a form on which a bell has rung this often.
fn rung(count: Given) -> Vec<OfForm> {
    let count = Property { name: name("Count"), change: Change::New, value: count };
    vec![OfForm { name: name("Bell"), change: Change::New, properties: vec![count] }]
}

/// Some frames without an end to the time that scripts have.
fn frames(machine: &mut Machine) {
    let natives = Natives::default();
    for _ in 0..4 {
        machine.run_scripts(&natives, &mut Tower, Time::new(Duration::from_secs(1), &mut || Duration::ZERO));
        machine.update(&natives, &mut Tower, Time::new(Duration::from_secs(1), &mut || Duration::ZERO));
    }
}

fn count(machine: &Machine) -> Option<Value> {
    let [bell] = machine.objects_on(BELL)[..] else { panic!("one bell") };
    machine.variable(bell, name("count"))
}

/// A bell that has rung ten times before its `OnInit`, which does not know yet how often that was.
fn held() -> Machine {
    let scripts = rung(Given::Integer(10));
    let mut machine = Machine::default();
    machine.hold_properties();
    machine.attach(&mut Tower, BELL, Scripts { own: &scripts, base: None });
    machine
}

#[test]
fn events_wait_until_a_bell_is_ready() {
    let mut machine = held();
    machine.send(&mut Tower, Event::new(BELL, name("OnRing"), vec![Value::Integer(100)]));
    // It has no function for this.
    machine.send(&mut Tower, Event::new(BELL, name("OnLoad"), Vec::new()));
    frames(&mut machine);
    assert_eq!(count(&machine), Some(Value::Integer(0)));
    machine.fill_properties(&mut Tower);
    assert_eq!(count(&machine), Some(Value::Integer(10)));
    frames(&mut machine);
    assert_eq!(count(&machine), Some(Value::Integer(111)));
    // Who loads the same form again does not change it.
    let scripts = rung(Given::Integer(10));
    machine.attach(&mut Tower, BELL, Scripts { own: &scripts, base: None });
    frames(&mut machine);
    assert_eq!(count(&machine), Some(Value::Integer(111)));
    assert!(machine.take_log().is_empty());
}

#[test]
fn a_bell_begins_anew() {
    let mut machine = held();
    machine.fill_properties(&mut Tower);
    frames(&mut machine);
    let scripts = rung(Given::Integer(20));
    machine.reset(BELL, Scripts { own: &scripts, base: None });
    machine.send(&mut Tower, Event::new(BELL, name("OnRing"), vec![Value::Integer(100)]));
    assert_eq!(count(&machine), Some(Value::Integer(11)));
    frames(&mut machine);
    assert_eq!(count(&machine), Some(Value::Integer(121)));
    machine.forget(BELL);
    assert!(machine.objects_on(BELL).is_empty());
}

#[test]
fn what_does_not_fit_is_in_the_log() {
    let mut machine = Machine::default();
    let scripts = rung(Given::Bool(true));
    machine.attach(&mut Tower, BELL, Scripts { own: &scripts, base: None });
    // Doors are no things whose scripts anybody expects.
    machine.attach(&mut Tower, DOOR, Scripts { own: &scripts, base: None });
    frames(&mut machine);
    assert_eq!(count(&machine), Some(Value::Integer(1)));
    assert!(machine.objects_on(DOOR).is_empty());
    let log = machine.take_log();
    let [Report::Bind(problem)] = &log[..] else { panic!("{log:?}") };
    assert_eq!(
        Report::Bind(problem.clone()).text(|handle| Tower.describe(handle)),
        "error: Property Count on script Bell attached to ffff00000800 cannot be initialized because the value is the \
         incorrect type"
    );
}

#[test]
fn what_happens_has_events() {
    let bell = Happening::Plain { thing: BELL, what: Plain::Loaded }.events(DOOR, |_| Vec::new());
    assert_eq!(bell, [Event::new(BELL, name("OnLoad"), Vec::new())]);
    let opened = Happening::With { thing: DOOR, other: Some(BELL), what: With::Opened }.events(DOOR, |_| Vec::new());
    let by = Value::Object { handle: BELL, class: name("ObjectReference") };
    assert_eq!(opened, [Event::new(DOOR, name("OnOpen"), vec![by])]);
}
