//! Runs small scripts with functions of a made-up game. What the machine does with values is compared with the original
//! in `f4-oracle`, which needs the game. Here is what only the port has, or what the original cannot do.

use f4_core::name::Name;
use f4_formats::script::{
    Function, Instruction, Local, Object, Operation, Script, State, Struct, Value as Given, Variable,
};
use f4_forms::FormId;
use f4_script::{
    Call, Class, Handle, LinkProblem, Machine, Natives, NoScript, Report, Surroundings, Value, Waiting,
    native::Severity,
    report::{CallProblem, Problem},
};

/// The game: a shop that counts what it sells.
#[derive(Default)]
struct Shop {
    sold: Vec<i32>,
    scripts: Vec<Script>,
}

impl Surroundings for Shop {
    fn script(&mut self, class: Name) -> Result<Script, NoScript> {
        self.scripts.iter().find(|script| script.objects[0].name == class).cloned().ok_or(NoScript::Missing)
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        format!("{handle:?}")
    }

    fn is_kind(&self, _: Handle, class: Name) -> Option<bool> {
        (class == Name::new("Till")).then_some(true)
    }
}

enum Till {}

impl Class for Till {
    const NAME: &'static str = "Till";
}

/// `int Function Sell(int[] prices, string name) native`
fn sell(call: &mut Call<'_>, shop: &mut Shop, _: f4_script::Object<Till>, prices: Vec<i32>, name: Value) -> i32 {
    if prices.is_empty() {
        call.complain(Severity::Warning, format!("{name:?} bought nothing"));
    }
    shop.sold.extend(&prices);
    prices.iter().sum()
}

fn natives() -> Natives<Shop> {
    let mut natives = Natives::default();
    natives
        .class::<Till>()
        .method("Sell", sell)
        .function("Wrong", |_: &mut Call<'_>, _: &mut Shop, _: f32| 1)
        .function("Sleep", |call: &mut Call<'_>, _: &mut Shop| -> Option<Waiting<i32>> { Some(call.waiting()) });
    natives
}

fn name(text: &str) -> Name {
    Name::new(text)
}

/// A variable with this name.
fn var(text: &str) -> Given {
    Given::Variable(name(text))
}

/// `int a, int b` as variables of a function.
fn locals(text: &str) -> Vec<Local> {
    let pairs = text.split(", ").filter_map(|pair| pair.split_once(' '));
    pairs.map(|(kind, local)| Local { name: name(local), kind: name(kind) }).collect()
}

fn function(returns: &str, parameters: &str, variables: &str, code: Vec<(Operation, Vec<Given>)>) -> Function {
    let code = code.into_iter().map(|(operation, arguments)| Instruction { operation, arguments: arguments.into() });
    Function {
        returns: name(returns),
        documentation: name(""),
        user_flags: 0,
        is_global: false,
        is_native: false,
        parameters: locals(parameters),
        locals: locals(variables),
        code: code.collect(),
    }
}

fn native(returns: &str, parameters: &str) -> Function {
    Function { is_native: true, ..function(returns, parameters, "", Vec::new()) }
}

fn global(function: Function) -> Function {
    Function { is_global: true, ..function }
}

fn script(class: &str, structs: Vec<Struct>, functions: Vec<(&str, Function)>) -> Script {
    let functions = functions.into_iter().map(|(function, body)| (name(function), body)).collect();
    let object = Object {
        name: name(class),
        parent: name(""),
        documentation: name(""),
        is_const: false,
        user_flags: 0,
        start_state: name(""),
        structs,
        variables: Vec::new(),
        properties: Vec::new(),
        states: vec![State { name: name(""), functions }],
    };
    Script {
        compiled: 0,
        source: "Till.psc".into(),
        user: "".into(),
        computer: "".into(),
        debug: None,
        user_flags: Vec::new(),
        objects: vec![object],
    }
}

/// A shop whose tills have these functions beside those of the game.
fn shop(functions: Vec<(&str, Function)>) -> Shop {
    let given = [
        ("Sell", native("int", "int[] prices, Var name")),
        ("Wrong", global(native("int", "int number"))),
        ("Sleep", global(native("int", ""))),
        ("Unknown", global(native("int", ""))),
    ];
    let member = |member: &str, kind: &str| Variable {
        name: name(member),
        kind: name(kind),
        user_flags: 0,
        value: Given::None,
        is_const: false,
        documentation: name(""),
    };
    let receipt = Struct { name: name("Receipt"), members: vec![member("sum", "int"), member("items", "Receipt")] };
    // A name of a type always says the class.
    let receipt = Struct { members: vec![receipt.members[0].clone(), member("next", "Till#Receipt")], ..receipt };
    let till = script("Till", vec![receipt], given.into_iter().chain(functions).collect());
    Shop { scripts: vec![script("ScriptObject", Vec::new(), Vec::new()), till], sold: Vec::new() }
}

const TILL: Handle = Handle::Form(FormId(0x800));

fn whole(numbers: &[i32]) -> Value {
    Value::List(numbers.iter().map(|&number| Value::Integer(number)).collect())
}

/// The problems of functions that ran, in order.
fn problems(machine: &mut Machine) -> Vec<Problem> {
    let problem = |report| match report {
        Report::Run { problem, .. } => problem,
        other => panic!("{other:?}"),
    };
    machine.take_log().into_iter().map(problem).collect()
}

#[test]
fn scripts_call_the_game() {
    use Operation::{ArrayCreate, ArraySet, CallMethod, Return};
    let code = vec![
        (ArrayCreate, vec![var("prices"), Given::Int(2)]),
        (ArraySet, vec![var("prices"), Given::Int(0), var("price")]),
        (ArraySet, vec![var("prices"), Given::Int(1), Given::Int(5)]),
        (CallMethod, vec![Given::Text(name("Sell")), var("self"), var("sum"), var("prices"), var("who")]),
        (CallMethod, vec![Given::Text(name("Sell")), var("self"), var("other"), var("none"), var("who")]),
        (Return, vec![var("sum")]),
    ];
    let code = function("int", "int price, Var who", "int sum, int other, int[] prices, int[] none", code);
    let mut shop = shop(vec![("SellTwo", code)]);
    let (mut machine, natives) = (Machine::default(), natives());
    let till = machine.create(&mut shop, name("Till")).unwrap();
    machine.bind(till, TILL);

    let arguments = vec![Value::Integer(37), Value::Text("Codsworth".into())];
    let sum = machine.call_method(&natives, &mut shop, till, name("selltwo"), arguments);
    assert_eq!(sum, Value::Integer(42));
    assert_eq!(shop.sold, [37, 5]);

    let log = machine.take_log();
    let [Report::Run { severity: Severity::Warning, problem, calls }] = &log[..] else { panic!("{log:?}") };
    assert_eq!(*problem, Problem::Native("Text(\"Codsworth\") bought nothing".into()));
    let running: Vec<_> = calls.iter().map(|call| (&*call.function, &*call.source)).collect();
    assert_eq!(running, [("Sell", "<native>"), ("SellTwo", "Till.psc")]);
}

#[test]
fn what_the_game_does_not_have_gives_nothing() {
    let mut shop = shop(Vec::new());
    let (mut machine, natives) = (Machine::default(), natives());
    for (function, arguments) in
        [("Unknown", vec![]), ("Wrong", vec![Value::Integer(1)]), ("Sleep", vec![]), ("Nobody", vec![])]
    {
        let result = machine.call_global(&natives, &mut shop, name("Till"), name(function), arguments);
        assert_eq!(result, Value::None, "{function}");
    }
    let expected = [
        Problem::Unbound(name("Unknown")),
        // The one of the game takes another type.
        Problem::Unbound(name("Wrong")),
        // Nobody ends the wait of `Sleep`, which is nothing wrong.
        CallProblem::NoGlobal { function: name("Nobody"), class: name("Till") }.into(),
    ];
    assert_eq!(problems(&mut machine), expected);

    // Without an object on something, there is nothing that the game could sell at.
    let till = machine.create(&mut shop, name("Till")).unwrap();
    let arguments = vec![whole(&[1]), Value::None];
    assert_eq!(machine.call_method(&natives, &mut shop, till, name("Sell"), arguments), Value::None);
    assert!(shop.sold.is_empty());
}

#[test]
fn values_go_in_and_out() {
    let same = |kind: &str| function(kind, &format!("{kind} given"), "", vec![(Operation::Return, vec![var("given")])]);
    let functions = [("List", "Var[]"), ("Receipt", "Till#Receipt"), ("Object", "Till"), ("Any", "Var")];
    let mut shop = shop(functions.iter().map(|(function, kind)| (*function, global(same(kind)))).collect());
    let (mut machine, natives) = (Machine::default(), natives());
    let mut call =
        |function: &str, value| machine.call_global(&natives, &mut shop, name("Till"), name(function), vec![value]);
    let receipt = |sum, next| Value::Struct {
        name: name("Till#Receipt"),
        members: vec![(name("sum"), Value::Integer(sum)), (name("next"), next)],
    };
    // The class is one of the game, so the thing gets a script when it is asked for.
    let till = Value::Object { handle: TILL, class: name("Till") };
    for (function, value) in [
        ("List", Value::List(vec![Value::Integer(1), Value::None, Value::Text("x".into()), till.clone()])),
        ("Receipt", receipt(1, receipt(2, Value::None))),
        ("Object", till.clone()),
        ("Any", receipt(3, Value::None)),
        ("Any", till),
        ("List", Value::None),
    ] {
        assert_eq!(call(function, value.clone()), value, "{function}");
    }
    assert_eq!(call("Receipt", Value::Integer(1)), Value::None);
    assert_eq!(problems(&mut machine), [CallProblem::Arguments("Type mismatch for argument 1. ".into()).into()]);
}

/// The processor refuses these, so the original crashes.
#[test]
fn the_lowest_number_can_be_divided() {
    let divide = |operation| {
        let code = vec![(operation, vec![var("i"), var("i"), Given::Int(-1)]), (Operation::Return, vec![var("i")])];
        global(function("int", "int i", "", code))
    };
    let mut shop = shop(vec![("Divide", divide(Operation::DivideInts)), ("Rest", divide(Operation::Remainder))]);
    let (mut machine, natives) = (Machine::default(), natives());
    for (function, expected) in [("Divide", i32::MIN), ("Rest", 0)] {
        let lowest = vec![Value::Integer(i32::MIN)];
        let result = machine.call_global(&natives, &mut shop, name("Till"), name(function), lowest);
        assert_eq!(result, Value::Integer(expected));
    }
    assert_eq!(problems(&mut machine), []);
}

/// A struct that has itself can only be seen to some depth, from outside and as text.
#[test]
fn circles_end() {
    use Operation::{Cast, Return, StructCreate, StructSet};
    let code = vec![
        (StructCreate, vec![var("r")]),
        (StructSet, vec![var("r"), Given::Text(name("next")), var("r")]),
        (Return, vec![var("r")]),
    ];
    let mut written = code.clone();
    written.splice(2.., [(Cast, vec![var("s"), var("r")]), (Return, vec![var("s")])]);
    let mut shop = shop(vec![
        ("Circle", global(function("Till#Receipt", "", "Till#Receipt r", code))),
        ("Written", global(function("string", "", "Till#Receipt r, string s", written))),
    ]);
    let mut machine = Machine::default();
    let mut value = machine.call_global(&natives(), &mut shop, name("Till"), name("Circle"), vec![]);
    let mut depth = 0;
    while let Value::Struct { mut members, .. } = value {
        value = members.pop().unwrap().1;
        depth += 1;
    }
    assert!((2..100).contains(&depth), "{depth}");

    let text = machine.call_global(&natives(), &mut shop, name("Till"), name("Written"), vec![]);
    let Value::Text(text) = text else { panic!("{text:?}") };
    assert!(text.contains("next = [") && text.contains("next = ..."), "{text}");
}

/// Arrays that nobody has any more go away, and the others stay.
#[test]
fn used_arrays_stay() {
    use Operation::{AddInts, ArrayCreate, ArrayGet, ArraySet, JumpIf, Less, Return};
    let code = vec![
        (ArrayCreate, vec![var("kept"), Given::Int(1)]),
        (ArraySet, vec![var("kept"), Given::Int(0), Given::Int(7)]),
        (ArrayCreate, vec![var("lost"), Given::Int(100)]),
        (AddInts, vec![var("i"), var("i"), Given::Int(1)]),
        (Less, vec![var("more"), var("i"), Given::Int(50_000)]),
        (JumpIf, vec![var("more"), Given::Int(-3)]),
        (ArrayGet, vec![var("i"), var("kept"), Given::Int(0)]),
        (Return, vec![var("i")]),
    ];
    let code = global(function("int", "", "int[] kept, int[] lost, int i, bool more", code));
    let mut shop = shop(vec![("Waste", code)]);
    let mut machine = Machine::default();
    let result = machine.call_global(&natives(), &mut shop, name("Till"), name("Waste"), vec![]);
    assert_eq!(result, Value::Integer(7));
}

/// The log has the same order each time, also where the script says nothing about it.
#[test]
fn problems_have_an_order() {
    const NAMES: [&str; 8] = ["Hotel", "Alfa", "Golf", "Bravo", "Foxtrot", "Charlie", "Echo", "Delta"];
    let mut shop = shop(Vec::new());
    let functions = NAMES.map(|text| (name(text), native("int", ""))).into();
    shop.scripts[1].objects[0].states.push(State { name: name("Closed"), functions });
    let mut machine = Machine::default();
    assert!(!machine.link(&mut shop, name("Till")));
    let mut expected = NAMES;
    expected.sort_unstable();
    let found: Vec<_> = machine
        .take_log()
        .into_iter()
        .map(|report| match report {
            Report::Link(LinkProblem::OnlyInState { function, .. }) => function.to_string(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn missing_classes_are_in_the_log() {
    let (mut machine, mut shop) = (Machine::default(), shop(Vec::new()));
    assert!(!machine.link(&mut shop, name("Nowhere")));
    assert!(machine.create(&mut shop, name("Nowhere")).is_none());
    // It is not looked for again.
    assert_eq!(machine.take_log(), [Report::Link(LinkProblem::Missing(name("Nowhere")))]);
}
