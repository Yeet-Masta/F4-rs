//! Functions with many steps in any order, so that what one leaves behind meets the next.

use f4_core::random::Random;
use f4_formats::script::Operation;
use f4_oracle::game::game;

use super::{
    both::Both,
    compiled::{Function, is_valid},
    steps::{FILL, LITERALS, LOCALS, NAMES, SHOW, class, files},
};

/// How many functions there are, and how many steps each has.
const FUNCTIONS: usize = 1500;
const STEPS: u32 = 40;

fn one_of<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize]
}

const INTEGERS: [&str; 5] = ["i", "i2", "0", "1", "2"];
const NUMBERS: [&str; 3] = ["f", "f2", "1.25"];
const ANSWERS: [&str; 2] = ["b", "b2"];
const TEXTS: [&str; 4] = ["s", "s2", "::State", "\"7\""];
const ARRAYS: [&str; 9] = ["ii", "ff", "ss", "vv", "oo", "tt", "ii2", "ss2", "tt2"];
const STRUCTS: [&str; 2] = ["t", "t2"];

/// A step that the readers of files take. Most arguments fit what the operation wants.
fn step(random: &mut Random) -> String {
    loop {
        let operation = one_of(random, Operation::ALL);
        let line = match operation {
            // Numbers stay so simple that both libraries write them in the same way. Others have a test of their own.
            Operation::MultiplyFloats | Operation::DivideFloats | Operation::Return => continue,
            // Calls have tests of their own, too. This is one that sees and changes something.
            Operation::CallMethod => {
                format!(
                    "CallMethod Show self {} {} {}",
                    fitting(random, &TEXTS),
                    fitting(random, &INTEGERS),
                    any(random)
                )
            }
            Operation::SetProperty | Operation::CallStatic | Operation::CallParent | Operation::GetProperty => continue,
            Operation::Jump => format!("Jump {}", 1 + random.below(4)),
            Operation::JumpIf | Operation::JumpUnless => {
                format!("{operation:?} {} {}", fitting(random, &ANSWERS), 1 + random.below(4))
            }
            Operation::Is => {
                let kind = one_of(random, &["Steps", "int", "Var[]", "Steps#Pair", "Base[]"]);
                format!("Is {} {} {kind}", fitting(random, &ANSWERS), any(random))
            }
            _ => {
                let kinds = operation.arguments().chars().enumerate();
                let arguments = kinds.map(|(index, kind)| argument(random, operation, index, kind));
                arguments.fold(format!("{operation:?}"), |line, argument| format!("{line} {argument}"))
            }
        };
        if is_valid(&line) {
            return line;
        }
    }
}

/// An argument of an operation.
fn argument(random: &mut Random, operation: Operation, index: usize, kind: char) -> &'static str {
    let name = format!("{operation:?}");
    let in_array = name.starts_with("Array");
    match kind {
        'I' | 'u' => fitting(random, &INTEGERS),
        'F' => fitting(random, &NUMBERS),
        'N' => one_of(random, &["x", "y"]),
        // The name of a member.
        'Q' if in_array => one_of(random, &["\"x\"", "\"y\"", "s"]),
        'Q' => fitting(random, &TEXTS),
        // The array comes last if there is a result.
        'S' if in_array && (index == 1) == matches!(operation, Operation::ArrayGet | Operation::ArrayLength) => {
            fitting(random, &ARRAYS)
        }
        'S' if name.starts_with("Struct") => fitting(random, &STRUCTS),
        'S' if in_array || name.ends_with("Int") || name.ends_with("Ints") || name == "Remainder" => {
            fitting(random, &INTEGERS)
        }
        'S' if name.ends_with("Float") || name.ends_with("Floats") => fitting(random, &NUMBERS),
        'S' if operation == Operation::JoinTexts => fitting(random, &TEXTS),
        'S' if !matches!(operation, Operation::Assign | Operation::Cast) => fitting(random, &ANSWERS),
        'S' => one_of(random, &NAMES),
        _ => any(random),
    }
}

fn any(random: &mut Random) -> &'static str {
    if random.below(4) == 0 { one_of(random, &LITERALS) } else { one_of(random, &NAMES) }
}

/// Nearly always one of these.
fn fitting(random: &mut Random, these: &[&'static str]) -> &'static str {
    if random.below(10) == 0 { one_of(random, &NAMES) } else { one_of(random, these) }
}

#[test]
#[ignore = "needs the game's executable"]
fn steps_in_any_order_do_the_same() {
    let mut random = Random::new(41);
    let mut functions: Vec<_> = (0..FUNCTIONS)
        .map(|index| {
            let steps: Vec<_> = (0..STEPS).map(|_| step(&mut random)).collect();
            let code = format!("{FILL}{}\n{SHOW}\nReturn s", steps.join("\n"));
            Function::new(&format!("None F{index}()"), LOCALS, &code)
        })
        .collect();
    let show = "AddInts member member i\nCast s i\nCast t v\nJoinTexts s s t\nReturn s";
    functions.push(Function::new("string Show(int i, Var v)", "string s, string t", show));

    let mut game = game();
    let codes: Vec<_> = functions.iter().take(FUNCTIONS).map(|function| function.code.clone()).collect();
    let mut both = Both::new(&mut game, files(class(functions)), &[]);
    let object = both.object("Steps", Some(0x800));
    for (index, code) in codes.iter().enumerate() {
        if let Err(difference) = both.try_call("Steps", Some(object), &format!("F{index}"), &[]) {
            panic!("{code}\n{difference}");
        }
    }
}
