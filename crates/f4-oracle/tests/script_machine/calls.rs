//! Functions that call each other: with states, parents, properties, and other scripts on the same thing.

use f4_oracle::game::game;
use f4_script::Value;

use super::{
    both::{Argument, Both, Twin},
    compiled::{Access, Class, Function, Property},
    steps::files,
};

const GRANDPARENT: &str = r#"
    Assign r "grandparent "
    JoinTexts r r a
    Return r
"#;

/// A function that says where it is and then asks the one that it takes the place of.
fn asks_parent(signature: &str, says: &str) -> Function {
    let code = format!(
        "Assign r \"{says} \"\nCallParent {} t a\nJoinTexts r r t\nReturn r",
        signature.split([' ', '(']).nth(1).unwrap()
    );
    Function::new(signature, "string r, string t", &code)
}

/// A family of three classes with states, in which not every function is in each of them.
pub fn family() -> Vec<Class> {
    let who = "string Who(string a)";
    let grandparent = Class {
        name: "Grandparent",
        start_state: "Resting",
        variables: vec![("name", "string", "\"old\""), ("zeal", "int", "1"), ("const fixed", "int", "5")],
        properties: vec![
            Property { name: "Zeal", kind: "int", access: Access::Variable("zeal", true, true) },
            Property { name: "Fixed", kind: "int", access: Access::Variable("zeal", true, false) },
            Property { name: "Sealed", kind: "int", access: Access::Variable("fixed", true, true) },
            Property {
                name: "Double",
                kind: "int",
                access: Access::Functions(
                    Some(Box::new(Function::new("int ()", "int r", "MultiplyInts r zeal 2\nReturn r"))),
                    Some(Box::new(Function::new("None (int value)", "", "DivideInts zeal value 2"))),
                ),
            },
            Property {
                name: "Written",
                kind: "int",
                access: Access::Functions(
                    None,
                    Some(Box::new(Function::new("None (int value)", "", "Assign zeal value"))),
                ),
            },
        ],
        states: vec![
            (
                "",
                vec![
                    Function::new(who, "string r", GRANDPARENT),
                    Function::new("string Plain(string a)", "string r", "JoinTexts r \"plain \" a\nReturn r"),
                    Function::new("None GoTo(string to)", "", "Assign ::State to"),
                    Function::new("string Where()", "", "Return ::State"),
                    Function::global("int Twice(int a)", "int r", "AddInts r a a\nReturn r"),
                    Function { is_native: true, ..Function::new("int Game(int a)", "", "") },
                    Function { is_native: true, ..Function::global("int GameWide(int a)", "", "") },
                ],
            ),
            (
                "Resting",
                vec![Function::new("string Plain(string a)", "string r", "JoinTexts r \"resting \" a\nReturn r")],
            ),
            ("Busy", vec![Function::new(who, "string r", "Assign r \"busy grandparent\"\nReturn r")]),
        ],
        ..Class::default()
    };
    // Objects of `Child` have this from `Parent`, whose parent it asks, and not that of their own class.
    let code = "CallParent Who r a\nCallMethod Nobody self r\nCallParent Who r a\nReturn r";
    let skip = Function::new("string Skip(string a)", "string r", code);
    let parent = Class {
        name: "Parent",
        parent: "Grandparent",
        variables: vec![("name", "string", "\"middle\"")],
        states: vec![
            ("", vec![asks_parent(who, "parent"), skip, Function::new("string Name()", "", "Return name")]),
            ("Busy", vec![Function::new("string Name()", "", "Return \"busy\"")]),
        ],
        ..Class::default()
    };
    let child = Class {
        name: "Child",
        parent: "Parent",
        start_state: "Waiting",
        variables: vec![("other", "Child", ""), ("count", "int", "0")],
        states: vec![
            ("", vec![asks_parent(who, "child"), uses_everything(), recursive(), wrong_calls()]),
            ("Waiting", vec![Function::new("string Name()", "", "Return \"waiting\"")]),
        ],
        ..Class::default()
    };
    vec![grandparent, parent, child]
}

fn uses_everything() -> Function {
    let code = r#"
        GetProperty Zeal self i
        Cast r i
        SetProperty Double self 20
        GetProperty Zeal self i
        Cast t i
        JoinTexts r r t
        SetProperty Fixed self 9
        GetProperty Fixed self i
        Cast t i
        JoinTexts r r t
        CallMethod Who self t "x"
        JoinTexts r r t
        CallMethod GoTo self n "Busy"
        CallMethod Who self t "y"
        JoinTexts r r t
        CallMethod Name self t
        JoinTexts r r t
        CallMethod Plain self t "z"
        JoinTexts r r t
        CallStatic Grandparent Twice i 21
        Cast t i
        JoinTexts r r t
        Return r
    "#;
    Function::new("string All()", "string r, string t, int i, None n", code)
}

fn recursive() -> Function {
    Function::new("int Deep()", "int r", "AddInts count count 1\nCallMethod Deep self r\nReturn count")
}

/// Calls that do not work, one for each number.
fn wrong_calls() -> Function {
    const CALLS: [&str; 20] = [
        "CallMethod Nobody self i",
        "CallMethod Who other s \"a\"",
        "CallMethod Who n s \"a\"",
        "CallMethod Who self s",
        "CallMethod Who self s \"a\" \"b\"",
        "CallMethod Who self s 5",
        "CallMethod Who self s None",
        "CallMethod Who self i \"a\"",
        "CallMethod Who self s missing",
        "CallStatic Nowhere Twice i 1",
        "CallStatic Parent Twice i 1",
        "CallStatic Grandparent Who s \"a\"",
        "CallParent Nobody i",
        "GetProperty Nothing self i",
        "GetProperty Written self i",
        "GetProperty Zeal self s",
        "SetProperty Zeal self \"text\"",
        "SetProperty Zeal other 5",
        "CallMethod Game self i 5",
        "CallStatic Grandparent GameWide i 5",
    ];
    let cases =
        CALLS.iter().enumerate().map(|(index, call)| format!("Equal b which {index}\nJumpUnless b 2\n{call}\n"));
    let code = cases.collect::<String>() + "Cast t i\nJoinTexts s s t\nReturn s";
    Function::new("string Wrong(int which)", "int i, string s, string t, None n, bool b", &code)
}

/// How many cases [`wrong_calls`] has.
const WRONG_CALLS: i32 = 20;

fn text(value: &Value) -> &str {
    if let Value::Text(text) = value { text } else { panic!("{value:?} is no text") }
}

#[test]
#[ignore = "needs the game's executable"]
fn functions_come_from_states_and_parents() {
    let mut game = game();
    let mut both = Both::new(&mut game, files(family()), &[]);
    for class in ["Child", "Parent", "Grandparent"] {
        let object = both.object(class, Some(0x800));
        let mut call = |function, arguments: &[Argument]| both.call(class, Some(object), function, arguments);
        for state in [None, Some(""), Some("busy"), Some("Waiting"), Some("nowhere")] {
            if let Some(state) = state {
                call("GoTo", &[Argument::Text(state)]);
            }
            call("Where", &[]);
            call("Who", &[Argument::Text("a")]);
            call("Plain", &[Argument::Text("b")]);
            call("Skip", &[Argument::Text("c")]);
            call("Name", &[]);
        }
    }
    let object = both.object("Child", Some(0x800));
    let who = both.call("Child", Some(object), "Who", &[Argument::Text("me")]);
    assert_eq!(text(&who.result), "child parent grandparent me");
    both.call("Child", Some(object), "All", &[]);
}

/// A state without functions does not count, so objects begin in that of a parent or in none.
#[test]
#[ignore = "needs the game's executable"]
fn objects_begin_in_a_state() {
    let place = || Function::new("string Where()", "", "Return ::State");
    let class = |name, parent, start_state, other: Option<(&'static str, Vec<Function>)>| Class {
        name,
        parent,
        start_state,
        states: [("", vec![place()])].into_iter().chain(other).collect(),
        ..Class::default()
    };
    let mut game = game();
    let classes = [
        class("Plain", "", "", None),
        class("Nowhere", "", "Gone", None),
        class("Empty", "", "Idle", Some(("Idle", vec![]))),
        class("Full", "", "Busy", Some(("Busy", vec![place()]))),
        class("PlainChild", "Full", "", None),
        class("NowhereChild", "Full", "Gone", None),
        class("EmptyChild", "Full", "Idle", Some(("Idle", vec![]))),
        class("FullChild", "Full", "Idle", Some(("Idle", vec![place()]))),
        class("SameChild", "Full", "Busy", None),
    ];
    let names = classes.each_ref().map(|class| class.name);
    let mut both = Both::new(&mut game, files(classes), &[]);
    let states = names.map(|name| {
        let object = both.object(name, Some(0x800));
        text(&both.call(name, Some(object), "Where", &[]).result).to_owned()
    });
    // The comparison makes all letters small.
    assert_eq!(states, ["", "", "", "busy", "busy", "busy", "busy", "idle", "busy"]);
}

#[test]
#[ignore = "needs the game's executable"]
fn calls_that_do_not_work_say_so() {
    let mut game = game();
    let mut both = Both::new(&mut game, files(family()), &[]);
    let object = both.object("Child", Some(0x800));
    for which in 0..WRONG_CALLS {
        let seen = both.call("Child", Some(object), "Wrong", &[Argument::Integer(which)]);
        // All but reading a property into another type and calling with too little say something.
        println!("{which}: {seen:?}");
    }
    let seen = both.call("Child", Some(object), "Deep", &[]);
    assert_eq!(seen.result, Value::Integer(100));
    // From outside, too.
    both.call("Child", Some(object), "Nobody", &[]);
    both.call("Child", Some(object), "Who", &[]);
    both.call("Child", Some(object), "Who", &[Argument::Integer(1)]);
    both.call("Child", Some(object), "Who", &[Argument::None]);
    both.call("Child", None, "Who", &[Argument::None]);
    both.call("Grandparent", None, "Twice", &[Argument::Integer(4)]);
    both.call("Grandparent", None, "Twice", &[Argument::Number(4.0)]);
}

/// Scripts of several classes, some of the game, and one whose functions look for the others.
fn neighbours() -> Vec<Class> {
    const CLASSES: [&str; 8] = ["Thing", "Person", "Left", "Right", "RightChild", "Fixed", "FixedChild", "FixedPerson"];
    let casts = CLASSES.iter().flat_map(|class| {
        let array = format!("{class}[]");
        let other = format!("{class} to, {class} none, {array} many, bool b, string s, string r");
        let code = "Cast to self\nCast s to\nEqual b to self\nCast r b\nJoinTexts r r s\nReturn r";
        let is = format!("Is b self {class}\nCast r b\nIs b none {class}\nCast s b\nJoinTexts r r s\nReturn r");
        let back = "Cast to self\nCast to to\nArrayCreate many 1\nArraySet many 0 to\nArrayFind many i to 0\nReturn i";
        [
            Function::new(&format!("string To{class}()"), &other, code),
            Function::new(&format!("string Is{class}()"), &other, &is),
            Function::new(&format!("int Find{class}()"), &format!("{class} to, {array} many, int i"), back),
        ]
    });
    let casts: Vec<_> = casts.collect();
    let class = |name, parent| Class { name, parent, states: vec![("", casts.clone())], ..Class::default() };
    vec![
        class("Thing", ""),
        class("Person", "Thing"),
        class("Left", "Thing"),
        class("Right", "Person"),
        class("RightChild", "Right"),
        Class { is_const: true, ..class("Fixed", "Thing") },
        Class { is_const: true, ..class("FixedChild", "Fixed") },
        Class { is_const: true, ..class("FixedPerson", "Person") },
    ]
}

#[test]
#[ignore = "needs the game's executable"]
fn casts_find_other_scripts_on_the_thing() {
    const ALL: [&str; 8] = ["Left", "Right", "RightChild", "Fixed", "FixedChild", "FixedPerson", "Thing", "Person"];
    let mut game = game();
    // A form with bit 0 is a `Thing`, and one with bit 1 a `Person`.
    for form in [0b00, 0b01, 0b11, 0b10] {
        for scripts in [
            &ALL[..5],
            &ALL[3..5],
            &["Left", "FixedChild", "Fixed"],
            &["Left"],
            &["Right", "Left"],
            &["Left", "FixedPerson"],
            &ALL,
        ] {
            let mut both = Both::new(&mut game, files(neighbours()), &["Thing", "Person"]);
            let objects: Vec<(&str, Twin)> =
                scripts.iter().map(|&class| (class, both.object(class, Some(0x800 | form)))).collect();
            let alone = both.object(scripts[0], None);
            for (class, object) in objects.into_iter().chain([(scripts[0], alone)]) {
                for other in ALL {
                    for function in ["Is", "To", "Find"] {
                        both.call(class, Some(object), &format!("{function}{other}"), &[]);
                    }
                }
            }
        }
    }
}
