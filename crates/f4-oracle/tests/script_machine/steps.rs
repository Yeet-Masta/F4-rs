//! Every operation, with values of every type.

use f4_oracle::game::game;

use super::{
    both::{Argument, Both},
    compiled::{Class, Function, is_valid},
};

/// The class that all others extend.
pub fn base() -> Class {
    Class { name: "ScriptObject", ..Class::default() }
}

pub fn files(classes: impl IntoIterator<Item = Class>) -> Vec<(String, Vec<u8>)> {
    classes.into_iter().chain([base()]).map(|class| (class.name.to_owned(), class.file())).collect()
}

/// Local variables of every type. Those with a 2 begin with something else, as [`FILL`] says.
pub const LOCALS: &str = "int i, float f, bool b, string s, Var v, Steps o, Base p, Steps#Pair t, int[] ii, float[] ff, \
                      string[] ss, Var[] vv, Steps[] oo, Steps#Pair[] tt, int i2, float f2, bool b2, string s2, Var v2, \
                      Steps o2, Base p2, Steps#Pair t2, int[] ii2, string[] ss2, Steps#Pair[] tt2, Var v3, None n";

/// Gives variables something.
pub const FILL: &str = r#"
    Assign i2 7
    Assign f2 2.5
    Assign b2 true
    Assign s2 "12.75 apples"
    Cast v2 i2
    Cast v3 s2
    Assign o2 self
    Cast p2 self
    StructCreate t2
    StructSet t2 x 3
    ArrayCreate ii2 3
    ArraySet ii2 1 5
    ArrayCreate ss2 2
    ArraySet ss2 0 "abc"
    ArrayCreate tt2 2
    ArraySet tt2 1 t2
"#;

pub const NAMES: [&str; 30] = [
    "i", "f", "b", "s", "v", "o", "p", "t", "ii", "ff", "ss", "vv", "oo", "tt", "i2", "f2", "b2", "s2", "v2", "v3",
    "o2", "p2", "t2", "ii2", "ss2", "tt2", "n", "self", "::State", "missing",
];

pub const LITERALS: [&str; 9] = ["None", "0", "-3", "0.0", "1.25", "true", "false", "\"\"", "\"7\""];

pub fn class(functions: Vec<Function>) -> Vec<Class> {
    let pair = ("Pair", vec![("x", "int", "4"), ("y", "string", "\"why\"")]);
    vec![
        Class { name: "Base", ..Class::default() },
        Class {
            name: "Steps",
            parent: "Base",
            structs: vec![pair],
            variables: vec![("member", "int", "11")],
            states: vec![("", functions)],
            ..Class::default()
        },
    ]
}

/// How many differences a message has.
pub const SHOWN: usize = 12;

/// Runs each code after [`FILL`] with an object, and compares `returned` afterwards.
fn compare(codes: impl IntoIterator<Item = (String, &'static str)>) {
    let functions: Vec<_> = codes
        .into_iter()
        .filter(|(code, _)| is_valid(code))
        .enumerate()
        .map(|(index, (code, returned))| {
            Function::new(&format!("None F{index}()"), LOCALS, &format!("{FILL}{code}\nReturn {returned}"))
        })
        .collect();
    let codes: Vec<_> = functions.iter().map(|function| (function.name.clone(), function.code.clone())).collect();
    let mut game = game();
    let mut differences = Vec::new();
    // A class has fewer than 2,048 functions in the original.
    for (functions, codes) in functions.chunks(1500).zip(codes.chunks(1500)) {
        let mut both = Both::new(&mut game, files(class(functions.to_vec())), &[]);
        let object = both.object("Steps", Some(0x800));
        for (name, code) in codes {
            if let Err(difference) = both.try_call("Steps", Some(object), name, &[]) {
                differences.push(format!(
                    "{}\n{difference}",
                    code.trim_start_matches(FILL).trim_end_matches("\nReturn s").trim_end_matches(SHOW)
                ));
            }
        }
    }
    let shown = differences.iter().take(SHOWN).map(String::as_str).collect::<Vec<_>>().join("\n\n");
    assert!(differences.is_empty(), "{} of {} differ:\n{shown}", differences.len(), codes.len());
}

fn operands() -> impl Iterator<Item = &'static str> + Clone {
    NAMES.into_iter().chain(LITERALS)
}

/// What variables of all types have in the end, as one text.
pub const SHOW: &str = "Cast s i\nCast ss ii\nCast s2 ss\nJoinTexts s s s2\nCast s2 f\nJoinTexts s s s2\nCast s2 b\n\
                    JoinTexts s s s2\nCast s2 ii2\nJoinTexts s s s2\nCast s2 ss2\nJoinTexts s s s2\nCast s2 tt2\n\
                    JoinTexts s s s2\nCast s2 t2\nJoinTexts s s s2";

/// Runs each code and compares everything that it can have changed.
fn compare_all(codes: impl IntoIterator<Item = String>) {
    compare(codes.into_iter().map(|code| (format!("{code}\n{SHOW}"), "s")));
}

/// One variable of each kind that matters, with something and with nothing in it, and a few values.
const SOME: [&str; 24] = [
    "i", "f", "b", "s", "v", "o", "t", "ii", "tt", "i2", "f2", "b2", "s2", "v2", "o2", "p2", "t2", "ii2", "ss2", "tt2",
    "self", "None", "-3", "\"7\"",
];

#[test]
#[ignore = "needs the game's executable"]
fn values_go_into_variables() {
    let steps = NAMES.into_iter().flat_map(|to| {
        operands().flat_map(move |value| {
            ["Assign", "Cast"].map(|operation| {
                // What a cast leaves shows in how it compares with nothing.
                (format!("{operation} {to} {value}\nEqual b {to} None\nCast s {to}\nJoinTexts s2 s s"), "s2")
            })
        })
    });
    compare(steps);
}

#[test]
#[ignore = "needs the game's executable"]
fn two_values_make_one() {
    const ARITHMETIC: [(&str, &str); 10] = [
        ("AddInts", "i"),
        ("SubtractInts", "i"),
        ("MultiplyInts", "i"),
        ("DivideInts", "i"),
        ("Remainder", "i"),
        ("AddFloats", "f"),
        ("SubtractFloats", "f"),
        ("MultiplyFloats", "f"),
        ("DivideFloats", "f"),
        ("JoinTexts", "s"),
    ];
    const COMPARISONS: [(&str, &str); 5] =
        [("Equal", "b"), ("Less", "b"), ("LessOrEqual", "b"), ("Greater", "b"), ("GreaterOrEqual", "b")];
    let pairs = || SOME.into_iter().flat_map(|left| SOME.into_iter().map(move |right| (left, right)));
    let steps = ARITHMETIC
        .into_iter()
        .chain(COMPARISONS)
        .flat_map(|(operation, to)| pairs().map(move |(left, right)| (format!("{operation} {to} {left} {right}"), to)));
    compare(steps);
}

#[test]
#[ignore = "needs the game's executable"]
fn numbers_at_their_limits() {
    const INTEGERS: [&str; 9] = ["0", "1", "-1", "2", "-7", "65536", "2147483647", "-2147483647", "-2147483648"];
    const FLOATS: [&str; 12] = [
        "0.0",
        "1.0",
        "-1.0",
        "0.0001",
        "0.00009",
        "-0.00005",
        "2.5",
        "-2.75",
        "2147483648.0",
        "-2147483904.0",
        "300000000000000000000000000000000000000.0",
        "16777217.0",
    ];
    const TEXTS: [&str; 16] = [
        "\"\"",
        "\" 12\"",
        "\"-5x\"",
        "\"+3\"",
        "\"2147483648\"",
        "\"4294967297\"",
        "\"99999999999999999999\"",
        "\"-99999999999999999999\"",
        "\"1.5e2\"",
        "\".5\"",
        "\"5.\"",
        "\"e5\"",
        "\"- 3\"",
        "\"abc\"",
        "\"ABD\"",
        "\"ab\"",
    ];
    let mut codes = Vec::new();
    for operation in ["AddInts", "SubtractInts", "MultiplyInts", "DivideInts", "Remainder"] {
        for (left, right) in INTEGERS.into_iter().flat_map(|left| INTEGERS.map(|right| (left, right))) {
            // The processor refuses this, and the original crashes.
            let crashes = ["DivideInts", "Remainder"].contains(&operation) && left == INTEGERS[8] && right == "-1";
            if !crashes {
                codes.push((format!("{operation} i {left} {right}"), "i"));
            }
        }
    }
    for operation in ["AddFloats", "SubtractFloats", "MultiplyFloats", "DivideFloats"] {
        for (left, right) in FLOATS.into_iter().flat_map(|left| FLOATS.map(|right| (left, right))) {
            codes.push((format!("{operation} f {left} {right}"), "f"));
        }
    }
    for operation in ["Equal", "Less", "LessOrEqual", "Greater", "GreaterOrEqual"] {
        for values in [&INTEGERS[..], &FLOATS, &TEXTS] {
            for (left, right) in values.iter().flat_map(|left| values.iter().map(move |right| (left, right))) {
                codes.push((format!("{operation} b {left} {right}"), "b"));
            }
        }
    }
    for value in INTEGERS.into_iter().chain(FLOATS).chain(TEXTS) {
        for (to, operation) in [("i", "Cast"), ("f", "Cast"), ("b", "Cast"), ("b", "Not")] {
            codes.push((format!("{operation} {to} {value}"), to));
        }
    }
    for value in INTEGERS.into_iter().chain(FLOATS) {
        codes.push((format!("NegateInt i {value}"), "i"));
        codes.push((format!("NegateFloat f {value}"), "f"));
    }
    compare(codes);
}

#[test]
#[ignore = "needs the game's executable"]
fn one_value_makes_another() {
    const KINDS: [&str; 16] = [
        "Int",
        "float",
        "bool",
        "String",
        "var",
        "Steps",
        "Base",
        "ScriptObject",
        "Steps#Pair",
        "int[]",
        "String[]",
        "Var[]",
        "Steps[]",
        "Steps#Pair[]",
        "Nowhere",
        "Steps#Nothing",
    ];
    let is = KINDS.into_iter().flat_map(|kind| operands().map(move |value| (format!("Is b {value} {kind}"), "b")));
    let single = ["Not b", "NegateInt i", "NegateFloat f", "ArrayLength i"];
    let single = single.into_iter().flat_map(|step| {
        // A length is always that of a variable.
        let values = operands().filter(move |value| !step.starts_with("Array") || NAMES.contains(value));
        values.map(move |value| (format!("{step} {value}"), &step[step.len() - 1..]))
    });
    compare(is.chain(single));
}

#[test]
#[ignore = "needs the game's executable"]
fn empty_arrays_become_none() {
    let codes =
        ["ArrayClear ii2\nCast ss ii2", "ArrayClear ss2\nCast vv ss2", "ArrayClear ii2\nCast ii ii2", "Cast ss ii2"];
    let codes = codes.into_iter().flat_map(|code| {
        let array = code.split(' ').nth_back(1).unwrap_or_default();
        // Nothing can be added to an array that is not there.
        [
            format!("{code}\nEqual b {array} None"),
            format!("{code}\nArrayAdd {array} None 1\nArrayLength i {array}\nCast b i"),
        ]
    });
    compare(codes.map(|code| (code, "b")));
}

#[test]
#[ignore = "needs the game's executable"]
fn variables_with_the_same_name() {
    let functions = [
        ("string Locals()", "int x, string x, float y, string s", "Assign x 3\nAssign x \"text\"\nCast s x\nReturn s"),
        ("string Others()", "string x, int x, string s", "Assign x 3\nAssign x \"text\"\nCast s x\nReturn s"),
        ("string Parameter(int x)", "string x, string s", "Assign x \"text\"\nCast s x\nReturn s"),
        ("string Parameters(int x, string x)", "string s", "Cast s x\nReturn s"),
    ];
    let functions = functions.map(|(signature, locals, code)| Function::new(signature, locals, code));
    let mut game = game();
    let mut both = Both::new(&mut game, files(class(functions.to_vec())), &[]);
    let object = both.object("Steps", Some(0x800));
    for (name, arguments) in [
        ("Locals", vec![]),
        ("Others", vec![]),
        ("Parameter", vec![Argument::Integer(5)]),
        ("Parameters", vec![Argument::Integer(5), Argument::Text("five")]),
    ] {
        both.call("Steps", Some(object), name, &arguments);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn jumps_look_at_every_value() {
    let codes = ["JumpIf", "JumpUnless"].into_iter().flat_map(|jump| {
        let after = "Assign i 1\nJump 2\nAssign i 2\nAddInts i i 10";
        operands().map(move |value| (format!("{jump} {value} 3\n{after}"), "i"))
    });
    // Jumps to the end, over it, and back.
    let odd = ["Jump 2", "Jump 900", "Assign i 3\nSubtractInts i i 1\nJumpIf i -1", "JumpIf true -900"];
    compare(codes.chain(odd.map(|code| (code.to_owned(), "i"))));
}

/// Places for arrays and structs, those that have none among them.
const PLACES: [&str; 11] = ["i", "s", "ii", "tt", "ii2", "ss2", "tt2", "t", "t2", "missing", "v2"];

#[test]
#[ignore = "needs the game's executable"]
fn arrays_change() {
    const INDICES: [&str; 8] = ["0", "1", "2", "3", "-1", "s2", "None", "129"];
    const VALUES: [&str; 9] = ["5", "0", "\"abc\"", "\"ABC\"", "None", "t2", "i2", "2.5", "missing"];
    let mut codes = Vec::new();
    for array in PLACES {
        codes.push(format!("ArrayRemoveLast {array}"));
        codes.push(format!("ArrayClear {array}"));
        for index in INDICES {
            codes.push(format!("ArrayCreate {array} {index}"));
            codes.push(format!("ArrayGet i {array} {index}"));
            codes.push(format!("ArrayGet t2 {array} {index}"));
            for count in ["0", "1", "2", "9", "-4", "true"] {
                codes.push(format!("ArrayRemove {array} {index} {count}"));
            }
            for value in VALUES {
                codes.push(format!("ArraySet {array} {index} {value}"));
                codes.push(format!("ArrayInsert {array} {value} {index}"));
                codes.push(format!("ArrayAdd {array} {value} {index}"));
                codes.push(format!("ArrayFind {array} i {value} {index}"));
                codes.push(format!("ArrayFindLast {array} i {value} {index}"));
            }
        }
    }
    // Nothing in a `Var` is found, though no other `Var` is equal to another.
    for find in ["ArrayFind vv i None 0", "ArrayFindLast vv i None -1", "ArrayFind vv i v2 0", "ArrayFind vv i v 0"] {
        codes.push(format!("ArrayCreate vv 3\nArraySet vv 0 v2\n{find}"));
    }
    compare_all(codes);
}

#[test]
#[ignore = "needs the game's executable"]
fn arrays_grow_to_their_limit() {
    let codes = [
        "ArrayCreate ii2 128\nArrayAdd ii2 1 1",
        "ArrayCreate ii2 127\nArrayAdd ii2 1 1\nArrayInsert ii2 1 0",
        "ArrayCreate ii2 127\nArrayInsert ii2 1 127\nArrayInsert ii2 1 0",
        "ArrayCreate ii2 127\nArrayAdd ii2 1 2",
        "ArrayAdd ii2 9 125\nArrayAdd ii2 9 2147483647",
        "ArrayClear ii2\nArrayGet i ii2 0\nArrayInsert ii2 1 1\nArrayRemove ii2 0 1\nArrayFind ii2 i 4 7",
        // Long arrays become short text.
        "ArrayCreate ss2 128\nArrayAdd ss2 \"a long text that is there many times\" 1",
        "ArrayClear ss2\nArrayAdd ss2 \"a long text that is there many times\" 100",
    ];
    compare_all(codes.map(str::to_owned));
}

/// What does not fit into 1,023 letters ends in dots. Here it does so at every length around that.
#[test]
#[ignore = "needs the game's executable"]
fn long_text_is_cut_off() {
    let codes = (1000..1030).flat_map(|length| {
        let text = "x".repeat(length);
        let list = "ArrayClear ss2\nArrayAdd ss2";
        [
            format!("Assign ss2 None\nCast v \"{text}\"\nCast s v"),
            format!("{list} \"{text}\" 1\nCast s ss2"),
            format!("{list} \"{text}\" 1\nArrayAdd ss2 \"\" 1\nCast s ss2"),
            format!("{list} \"\" 1\nArrayAdd ss2 \"{text}\" 1\nCast s ss2"),
            format!("{list} \"\" 2\nArrayInsert ss2 \"{text}\" 1\nCast s ss2"),
            format!("StructSet t2 y \"{text}\"\nCast s t2"),
        ]
    });
    compare(codes.map(|code| (code, "s")));
}

#[test]
#[ignore = "needs the game's executable"]
fn structs_change() {
    let mut codes = Vec::new();
    for place in PLACES {
        codes.push(format!("StructCreate {place}\nStructGet i {place} x"));
        for member in ["x", "Y", "z"] {
            codes.push(format!("StructGet i {place} {member}"));
            codes.push(format!("StructGet t {place} {member}"));
            for value in ["8", "\"text\"", "None", "2.5", "t2"] {
                codes.push(format!("StructSet {place} {member} {value}"));
                for start in ["0", "-1", "1", "5", "s2"] {
                    codes.push(format!("ArrayFindStruct {place} i \"{member}\" {value} {start}"));
                    codes.push(format!("ArrayFindLastStruct {place} i \"{member}\" {value} {start}"));
                }
            }
        }
        codes.push(format!("ArrayFindStruct {place} i i2 4 0"));
    }
    // The same struct in two variables, and another one that is equal to it.
    codes.push("Assign t t2\nStructSet t x 99\nEqual b t t2".into());
    codes.push("StructCreate t\nStructCreate t2\nEqual b t t2".into());
    compare_all(codes);
}
