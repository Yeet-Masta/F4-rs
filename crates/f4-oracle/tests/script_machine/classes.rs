//! Which classes can be used, and what is said about those that cannot.

use f4_oracle::game::game;

use super::{
    both::Both,
    compiled::{Access, Class, Function, Property},
    steps::files,
};

fn plain(name: &'static str) -> Class {
    Class { name, states: vec![("", Vec::new())], ..Class::default() }
}

fn function(signature: &str) -> Function {
    Function::new(signature, "", "")
}

fn with(functions: impl IntoIterator<Item = Function>) -> Class {
    Class { states: vec![("", functions.into_iter().collect())], ..plain("Tried") }
}

/// A class called `Tried` with something that may be wrong, and what that is.
type Tried = (&'static str, Class);

fn native(signature: &str, locals: &str, code: &str) -> Function {
    Function { is_native: true, ..Function::new(signature, locals, code) }
}

fn states(states: Vec<(&'static str, Vec<Function>)>) -> Class {
    Class { states, ..plain("Tried") }
}

fn variables() -> Vec<Tried> {
    let own = |kind, value| Class { variables: vec![("a", kind, value)], ..plain("Tried") };
    let member = |kind, value| Class { structs: vec![("S", vec![("a", kind, value)])], ..plain("Tried") };
    vec![
        ("nothing", plain("Tried")),
        ("no state", Class { name: "Tried", ..Class::default() }),
        (
            "types",
            Class { variables: vec![("a", "int", "1"), ("b", "Good[]", ""), ("c", "Good#Pair", "")], ..plain("Tried") },
        ),
        ("missing class", own("Nowhere", "")),
        ("broken class", own("Broken", "")),
        ("missing struct", own("Good#Nothing", "")),
        ("missing struct of a missing class", own("Nowhere#Nothing", "")),
        ("wrong start", own("float", "1")),
        ("start for an object", own("Good", "\"text\"")),
        ("start from a variable", own("int", "b")),
        ("array with a start", own("int[]", "1")),
        ("var with a start", own("Var", "1")),
        ("nothing at all", own("None", "")),
        ("double brackets", own("int[][]", "")),
        ("only brackets", own("[]", "")),
        ("struct without a class", own("#Pair", "")),
        ("member", member("int", "1")),
        ("member of its own type", member("Tried#S", "")),
        ("member of a missing class", member("Nowhere", "")),
        ("member with a wrong start", member("int", "1.5")),
        ("member from a variable", member("int", "b")),
        ("two members", Class { structs: vec![("S", vec![("a", "int", ""), ("A", "int", "")])], ..plain("Tried") }),
        ("two structs", Class { structs: vec![("S", vec![]), ("s", vec![])], ..plain("Tried") }),
        ("two variables", Class { variables: vec![("a", "int", ""), ("A", "float", "")], ..plain("Tried") }),
    ]
}

fn parents() -> Vec<Tried> {
    vec![
        ("itself", Class { parent: "Tried", ..plain("Tried") }),
        ("missing parent", Class { parent: "Nowhere", ..plain("Tried") }),
        ("broken parent", Class { parent: "Broken", ..plain("Tried") }),
        ("parent in a circle", Class { parent: "Circle", ..plain("Tried") }),
        ("const", Class { is_const: true, variables: vec![("const a", "int", "1")], ..plain("Tried") }),
        ("const that is not", Class { is_const: true, variables: vec![("a", "int", "1")], ..plain("Tried") }),
        ("const with a state", Class { is_const: true, ..states(vec![("", vec![]), ("S", vec![])]) }),
    ]
}

fn properties() -> Vec<Tried> {
    let property = |kind, access| Class {
        variables: vec![("a", "int", "")],
        properties: vec![Property { name: "P", kind, access }],
        ..plain("Tried")
    };
    let functions = |get: Option<Function>, set: Option<Function>| {
        property("int", Access::Functions(get.map(Box::new), set.map(Box::new)))
    };
    vec![
        ("property", property("int", Access::Variable("a", true, true))),
        ("property of another type", property("float", Access::Variable("a", true, true))),
        ("property of a missing class", property("Nowhere", Access::Variable("a", true, true))),
        ("property without a variable", property("int", Access::Variable("b", true, true))),
        (
            "property with a parent's variable",
            Class { parent: "Good", ..property("int", Access::Variable("inherited", true, true)) },
        ),
        ("property functions", functions(Some(function("int ()")), Some(function("None (int v)")))),
        ("getter with a parameter", functions(Some(function("int (int a)")), None)),
        ("getter of another type", functions(Some(function("float ()")), Some(function("None (int v)")))),
        ("setter of another type", functions(None, Some(function("None (float v)")))),
        ("setter that returns", functions(None, Some(function("int (int v)")))),
        ("getter for all", functions(Some(Function::global("int ()", "", "")), None)),
        ("native getter", functions(Some(native("int ()", "", "")), None)),
        ("getter of a missing class", functions(Some(function("Nowhere ()")), None)),
        ("getter that uses something missing", functions(Some(Function::new("int ()", "", "Return b")), None)),
        (
            "two properties",
            Class {
                properties: [(); 2]
                    .map(|()| Property { name: "P", kind: "int", access: Access::Variable("a", true, false) })
                    .into(),
                ..property("int", Access::Variable("a", true, true))
            },
        ),
    ]
}

fn types_in_functions() -> Vec<Tried> {
    vec![
        ("result of a missing class", with([function("Nowhere F()")])),
        ("result of a broken class", with([function("Broken F()")])),
        ("parameter of a missing class", with([function("None F(int a, Nowhere b)")])),
        ("local of a missing class", with([Function::new("None F()", "Nowhere a", "")])),
        ("global with a missing class", with([Function::global("Nowhere F()", "", "")])),
        ("missing class in code", with([Function::new("None F()", "bool b", "Is b self Nowhere")])),
        ("missing variable in code", with([Function::new("None F()", "", "Assign b c")])),
        ("global that uses a member", with([Function::global("None F()", "int i", "Assign i a\nAssign i self")])),
        ("two functions", with([function("None F()"), function("int f(int a)")])),
        ("two globals", with([(); 2].map(|()| Function::global("None F()", "", "")))),
        ("a function and a global", with([function("None F()"), Function::global("None F()", "", "")])),
        ("a global and a function", with([Function::global("None F()", "", ""), function("None F()")])),
        ("native", with([native("int F(int a)", "", "")])),
        ("native with variables", with([native("int F(int a)", "int b", "")])),
        ("native with code", with([native("int F(int a)", "", "Return a")])),
    ]
}

fn functions_in_states() -> Vec<Tried> {
    vec![
        ("two empty states", states(vec![("", vec![]), ("", vec![])])),
        ("two states", states(vec![("", vec![]), ("S", vec![]), ("s", vec![])])),
        ("global in a state", states(vec![("", vec![]), ("S", vec![Function::global("None F()", "", "")])])),
        ("function only in a state", states(vec![("", vec![]), ("S", vec![function("None F()")])])),
        (
            "function of the parent in a state",
            Class { parent: "Good", ..states(vec![("", vec![]), ("S", vec![function("int Get(int a)")])]) },
        ),
        (
            "other function of the parent in a state",
            Class { parent: "Good", ..states(vec![("", vec![]), ("S", vec![function("int Get(float a)")])]) },
        ),
        ("states that differ", states(vec![("", vec![function("None F()")]), ("S", vec![function("int F()")])])),
        (
            "two states that differ",
            states(vec![("", vec![]), ("S", vec![function("None F()")]), ("T", vec![function("int F()")])]),
        ),
        ("same as the parent", Class { parent: "Good", ..with([function("int Get(int b)")]) }),
        ("other than the parent", Class { parent: "Good", ..with([function("int Get(float b)")]) }),
        (
            "global instead of the parent's",
            Class { parent: "Good", ..with([Function::global("int Get(int b)", "", "")]) },
        ),
        ("other than the grandparent", Class { parent: "GoodChild", ..with([function("None Get(int b)")]) }),
        ("parent with a wrong property", Class { parent: "WrongProperty", ..plain("Tried") }),
    ]
}

/// Classes that the tried ones name.
fn known() -> Vec<Class> {
    let good = Class {
        variables: vec![("inherited", "int", "")],
        structs: vec![("Pair", vec![("x", "int", "")])],
        states: vec![("", vec![function("int Get(int a)")])],
        ..plain("Good")
    };
    let wrong = Access::Functions(Some(Box::new(function("float ()"))), None);
    vec![
        good,
        Class { parent: "Good", ..plain("GoodChild") },
        Class { variables: vec![("a", "Nowhere", ""), ("b", "float", "1")], ..plain("Broken") },
        Class { parent: "Tried", ..plain("Circle") },
        Class { properties: vec![Property { name: "P", kind: "int", access: wrong }], ..plain("WrongProperty") },
    ]
}

#[test]
#[ignore = "needs the game's executable"]
fn classes_are_refused_for_the_same_reasons() {
    let mut game = game();
    let (mut usable, mut differences) = (0, Vec::new());
    let tried = [variables(), parents(), properties(), types_in_functions(), functions_in_states()];
    for (what, class) in tried.into_iter().flatten() {
        // What was linked before can make a difference.
        for before in [&[][..], &["Nowhere", "Broken"], &["Good", "GoodChild"]] {
            let classes = known().into_iter().chain([class.clone()]);
            let mut both = Both::new(&mut game, files(classes), &[]);
            // Those that it names are linked too, and looked at afterwards.
            let after = ["Tried", "Circle", "Good", "Nowhere", "Broken", "GoodChild"];
            for &class in before.iter().chain(&after) {
                match both.link(class) {
                    Ok(is_usable) => usable += u32::from(is_usable && class == "Tried"),
                    Err(difference) => differences.push(format!("{what}, after {before:?}: {difference}")),
                }
            }
        }
    }
    assert!(differences.is_empty(), "{} differ:\n{}", differences.len(), differences.join("\n"));
    println!("{usable} usable");
    assert!(usable > 30, "only {usable} can be used");
}
