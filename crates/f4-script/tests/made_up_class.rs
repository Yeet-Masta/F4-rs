//! Shows that a script class can have its functions in one place, outside of the crate with the table: a kettle that
//! the game does not have, with a function that takes time.

use f4_core::name::Name;
use f4_formats::script::Script;
use f4_forms::FormId;
use f4_script::{
    Call, Class, Event, Handle, Native, Natives, Object, Reading, Request, Scripted, StackId, Surroundings, Value,
    ValueType, Waiting,
    native::{CallError, Complaint, Outcome, Severity},
};

/// Stands for the game.
#[derive(Default)]
struct Engine {
    boiling: Vec<Boiling>,
    requests: Vec<Request>,
}

/// Water that is not hot yet.
struct Boiling {
    kettle: Handle,
    seconds: f32,
    waiting: Waiting<i32>,
}

impl Engine {
    /// Lets time go on, as the game does in each frame. Kettles that are done tell it to all scripts on them, and
    /// let those go on that wait.
    fn advance(&mut self, seconds: f32) {
        for pot in &mut self.boiling {
            pot.seconds -= seconds;
        }
        for done in self.boiling.extract_if(.., |pot| pot.seconds <= 0.0) {
            self.requests.push(Request::Event(Event {
                target: done.kettle,
                class: None,
                name: Name::new("OnBoiled"),
                arguments: vec![Value::Integer(100)],
            }));
            self.requests.push(done.waiting.done(100));
        }
    }
}

/// What the game knows about things: that forms with numbers below 0x01000900 are kettles, and which one is broken.
impl Surroundings for Engine {
    fn script(&mut self, _: Name) -> Option<Script> {
        None
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        format!("{handle:?}")
    }

    fn is_kind(&self, handle: Handle, class: Name) -> Option<bool> {
        let is_kettle = matches!(handle, Handle::Form(form) if form < FormId(0x0100_0900));
        (class == Name::new(Kettle::NAME)).then_some(is_kettle)
    }

    fn is_there(&self, handle: Handle) -> bool {
        handle != BROKEN
    }
}

/// `Scriptname Kettle extends ObjectReference Native`
enum Kettle {}

impl Class for Kettle {
    const NAME: &'static str = "Kettle";
}

/// Adds the functions of `Kettle`.
fn add_to(natives: &mut Natives<Engine>) {
    natives.class::<Kettle>().function("CountBoiling", count_boiling).method("Boil", boil).immediate(&["CountBoiling"]);
}

/// `int Function CountBoiling(Kettle[] kettles) global native`
fn count_boiling(_: &mut Call<'_>, engine: &mut Engine, kettles: Vec<Option<Object<Kettle>>>) -> i32 {
    let is_boiling = |kettle: &&Object<Kettle>| engine.boiling.iter().any(|pot| pot.kettle == kettle.handle);
    kettles.iter().flatten().filter(is_boiling).count() as i32
}

/// `int Function Boil(float seconds) native`, which waits for the water and gives its temperature.
fn boil(call: &mut Call<'_>, engine: &mut Engine, kettle: Object<Kettle>, seconds: f32) -> Option<Waiting<i32>> {
    if seconds < 0.0 {
        call.complain(Severity::Error, "water does not boil in the past");
        return None;
    }
    let waiting = call.waiting();
    engine.boiling.push(Boiling { kettle: kettle.handle, seconds, waiting });
    Some(waiting)
}

const STACK: StackId = StackId(41);
const KETTLE: Handle = Handle::Form(FormId(0x0100_0800));
const BROKEN: Handle = Handle::Form(FormId(0x0100_0801));
const TEAPOT: Handle = Handle::Form(FormId(0x0100_0900));

fn natives() -> Natives<Engine> {
    let mut natives = Natives::default();
    add_to(&mut natives);
    natives
}

fn native<'a>(natives: &'a Natives<Engine>, name: &str) -> &'a Native<Engine> {
    natives.get(Name::new("kettle"), Name::new(name)).unwrap()
}

/// Calls a function as the machine does.
fn call(
    engine: &mut Engine,
    name: &str,
    target: Option<Handle>,
    arguments: Vec<Value>,
) -> (Result<Outcome, CallError>, Vec<Complaint>) {
    let mut complaints = Vec::new();
    let mut call = Call::new(STACK, &mut complaints);
    let script = Some(Scripted { handle: target, class: Name::new(Kettle::NAME) });
    let outcome = native(&natives(), name).call(&mut call, engine, script, arguments);
    (outcome, complaints)
}

#[test]
fn rust_types_say_what_scripts_see() {
    let natives = natives();
    let boil = native(&natives, "BOIL");
    assert_eq!((boil.parameters(), boil.result()), (&[ValueType::Number][..], &ValueType::Integer));
    assert!(boil.is_method() && boil.is_latent() && !boil.is_immediate());

    let count = native(&natives, "CountBoiling");
    let kettles = ValueType::List(Box::new(ValueType::Object(Name::new("Kettle"))));
    assert_eq!((count.parameters(), count.result()), (&[kettles][..], &ValueType::Integer));
    assert!(!count.is_method() && !count.is_latent() && count.is_immediate());
}

#[test]
fn a_script_waits_for_a_latent_function() {
    let mut engine = Engine::default();
    let boil = call(&mut engine, "Boil", Some(KETTLE), vec![Value::Number(2.0)]);
    assert_eq!(boil, (Ok(Outcome::Waiting), vec![]));

    let kettle = |handle| Value::Object { handle, class: Name::new("Kettle") };
    let kettles = vec![Value::None, kettle(KETTLE)];
    let count = call(&mut engine, "CountBoiling", None, vec![Value::List(kettles)]);
    assert_eq!(count, (Ok(Outcome::Done(Value::Integer(1))), vec![]));

    engine.advance(1.5);
    assert_eq!(engine.requests, []);
    engine.advance(1.5);
    let [Request::Event(event), Request::Return { stack, value }] = &engine.requests[..] else {
        panic!("{:?}", engine.requests)
    };
    assert_eq!((event.target, event.name), (KETTLE, Name::new("OnBoiled")));
    assert_eq!((*stack, value), (STACK, &Value::Integer(100)));
}

#[test]
fn what_cannot_be_called_says_why() {
    let mut engine = Engine::default();
    let mut boil = |target, arguments| call(&mut engine, "Boil", target, arguments);

    let (outcome, complaints) = boil(Some(KETTLE), vec![Value::Number(-1.0)]);
    assert_eq!(outcome, Err(CallError::NotStarted));
    assert_eq!((complaints[0].stack, complaints[0].severity), (STACK, Severity::Error));

    for target in [None, Some(BROKEN), Some(TEAPOT)] {
        assert_eq!(boil(target, vec![Value::Number(1.0)]).0, Err(CallError::NoObject));
    }
    assert_eq!(boil(Some(KETTLE), vec![Value::Bool(true)]).0, Err(CallError::Argument(0)));
    assert_eq!(boil(Some(KETTLE), vec![]).0, Err(CallError::Count { wanted: 1, given: 0 }));
    assert!(engine.boiling.is_empty());
}

#[test]
fn what_is_gone_or_something_else_is_nothing() {
    let mut natives = Natives::default();
    let count_given = |_: &mut Call<'_>, _: &mut Engine, kettles: Vec<Option<Object<Kettle>>>, most: u32| {
        kettles.iter().flatten().count().min(most as usize) as u32
    };
    natives.class::<Kettle>().function("CountGiven", count_given);
    let count = native(&natives, "CountGiven");
    assert_eq!(count.readings(), [Reading::Plain, Reading::Unsigned]);

    let given = [KETTLE, BROKEN, TEAPOT, KETTLE];
    let given = given.map(|handle| Value::Object { handle, class: Name::new("Kettle") });
    for (most, counted) in [(5, 2), (1, 1), (0, 0), (-1, 0), (i32::MIN, 0)] {
        let arguments = vec![Value::List(given.to_vec()), Value::Integer(most)];
        let outcome = count.call(&mut Call::new(STACK, &mut Vec::new()), &mut Engine::default(), None, arguments);
        assert_eq!(outcome, Ok(Outcome::Done(Value::Integer(counted))), "at most {most}");
    }
}

#[test]
fn what_is_added_later_takes_the_place() {
    let mut natives = natives();
    natives.class::<Kettle>().function("CountBoiling", |_: &mut Call<'_>, _: &mut Engine| 7);
    let count = native(&natives, "CountBoiling");
    let outcome = count.call(&mut Call::new(STACK, &mut Vec::new()), &mut Engine::default(), None, vec![]);
    assert_eq!(outcome, Ok(Outcome::Done(Value::Integer(7))));
    assert!(native(&natives, "Boil").is_latent());
}
