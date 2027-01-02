//! Functions of the game, and scripts that declare them, leave them out, or have code for them.

use std::ffi::{CString, c_void};

use f4_core::name::Name;
use f4_oracle::game::game;
use f4_script::{Call, Class as _, Native, Natives, class::BindProblem};

use super::{
    compiled::{Class, Function},
    original::{Original, get, make_text, memory},
    pair::{Pair, assert_same},
};

/// The class that has the functions, to which an extender of scripts adds some.
enum Actor {}

impl f4_script::Class for Actor {
    const NAME: &'static str = "Actor";
}

/// What a function gives and takes.
#[derive(Clone, Copy, Debug)]
enum Shape {
    Plain,
    TakesInteger,
    TakesNumber,
    GivesText,
}

use Shape::{GivesText, Plain, TakesInteger, TakesNumber};

impl Shape {
    /// The declaration of a function with this shape.
    fn declare(self, name: &str) -> String {
        match self {
            Plain => format!("int {name}()"),
            TakesInteger => format!("int {name}(int a)"),
            TakesNumber => format!("int {name}(float a)"),
            GivesText => format!("string {name}()"),
        }
    }

    /// The types of the original: what it gives and what it takes.
    fn types(self) -> (usize, Option<usize>) {
        const TEXT: usize = 2;
        const INTEGER: usize = 3;
        const NUMBER: usize = 4;
        match self {
            Plain => (INTEGER, None),
            TakesInteger => (INTEGER, Some(INTEGER)),
            TakesNumber => (INTEGER, Some(NUMBER)),
            GivesText => (TEXT, None),
        }
    }

    /// A function of the game with this shape, among those of [`Actor`].
    fn add_to(self, natives: &mut Natives<()>, name: &str, is_global: bool) {
        type Given<'a, 'b> = &'a mut Call<'b>;
        let mut actor = natives.class::<Actor>();
        type This = f4_script::Object<Actor>;
        match (self, is_global) {
            (Plain, true) => actor.function(name, |_: Given<'_, '_>, _: &mut ()| 0),
            (TakesInteger, true) => actor.function(name, |_: Given<'_, '_>, _: &mut (), _: i32| 0),
            (TakesNumber, true) => actor.function(name, |_: Given<'_, '_>, _: &mut (), _: f32| 0),
            (GivesText, true) => actor.function(name, |_: Given<'_, '_>, _: &mut ()| std::sync::Arc::<str>::from("")),
            (Plain, false) => actor.method(name, |_: Given<'_, '_>, _: &mut (), _: This| 0),
            (TakesInteger, false) => actor.method(name, |_: Given<'_, '_>, _: &mut (), _: This, _: i32| 0),
            (TakesNumber, false) => actor.method(name, |_: Given<'_, '_>, _: &mut (), _: This, _: f32| 0),
            (GivesText, false) => {
                actor.method(name, |_: Given<'_, '_>, _: &mut (), _: This| std::sync::Arc::<str>::from(""))
            }
        };
    }
}

/// A function of the game that is added: its name, whether it is global, and its shape.
type Added = (&'static str, bool, Shape);

/// `BindNativeMethod`, with a function that is never called.
fn add_to_original(original: &Original<'_>, (name, is_global, shape): Added) {
    /// The table of a native function in the original.
    const FUNCTIONS: usize = 0x1_42db_38d8;
    const COUNT: usize = 0x8;
    const RETURNS: usize = 0x28;
    const PARAMETERS: usize = 0x30;

    let (returns, takes) = shape.types();
    let (name, class) = (CString::new(name).unwrap(), CString::new(Actor::NAME).unwrap());
    let function = memory(0x60);
    let parameters = usize::from(takes.is_some());
    call!(0x1_4270_da50, function, name.as_ptr(), class.as_ptr(), is_global, parameters => usize);
    // SAFETY: fields of the function that was just made. The test has it too, so that it is never freed.
    unsafe {
        *(function as *mut usize) = FUNCTIONS;
        *((function + COUNT) as *mut u32) += 1;
        *((function + RETURNS) as *mut usize) = returns;
        if let Some(takes) = takes {
            *((get::<usize>(function, PARAMETERS) + 0x8) as *mut usize) = takes;
        }
    }
    call!(0x1_4273_38a0, original.machine, function => bool);
}

fn add(pair: &mut Pair<'_>, added: Added) {
    let (name, is_global, shape) = added;
    add_to_original(&pair.original, added);
    let mut natives = Natives::default();
    shape.add_to(&mut natives, name, is_global);
    let (class, name) = (Name::new(Actor::NAME), Name::new(name));
    let native: &Native<()> = natives.get(class, name).unwrap();
    pair.machine.expect_native(class, name, native);
}

/// Whether the game does a function of a class in both machines, if the class has it.
fn is_native(pair: &Pair<'_>, class: usize, name: &str, is_global: bool) -> Option<(bool, bool)> {
    /// The place of the function that says so in the table of a function's class.
    const IS_NATIVE: usize = 0x40;
    let name_there = make_text(name);
    let mut function = 0_usize;
    let found = if is_global {
        call!(0x1_426f_3c20, class, &raw const name_there, &raw mut function, true => bool)
    } else {
        let state = make_text("");
        call!(0x1_426f_4010, class, &raw const state, &raw const name_there, &raw mut function, true => bool)
    };
    let about = pair.machine.about(Name::new(Actor::NAME)).unwrap();
    let ours = if is_global { about.global(Name::new(name)) } else { about.method(Name::new(""), Name::new(name)) };
    assert_eq!(found, ours.is_some(), "{name}");
    let theirs = found.then(|| call!(get::<usize>(get(function, 0), IS_NATIVE), function => bool))?;
    Some((ours?.is_native, theirs))
}

/// The ways in which the script of the class can have a function.
#[derive(Clone, Copy, Debug)]
enum Declared {
    Not,
    Native(Shape),
    Code(Shape),
}

#[test]
#[ignore = "needs the game's executable"]
fn functions_of_the_game_find_their_declarations() {
    let shapes = [Plain, TakesInteger, TakesNumber, GivesText];
    let declared = shapes.into_iter().flat_map(|shape| [Declared::Native(shape), Declared::Code(shape)]);
    let mut differences = Vec::new();
    let (mut bound, mut replaced, mut said) = (0, 0, std::collections::BTreeSet::new());
    let mut game = game();
    for declared in declared.chain([Declared::Not]) {
        for is_global in [false, true] {
            // All functions before the class is linked, the first two times the same one, and all afterwards.
            let mut both = Vec::new();
            for shape in shapes {
                both.push(vec![shape]);
                both.push(vec![Plain, shape]);
            }
            for before in both {
                let function = |shape: Shape, is_native| Function {
                    is_native,
                    is_global,
                    ..Function::new(&shape.declare("Extra"), "", "")
                };
                let functions = match declared {
                    Declared::Not => vec![],
                    Declared::Native(shape) => vec![function(shape, true)],
                    Declared::Code(shape) => vec![function(shape, false)],
                };
                let classes = [
                    Class { name: "ScriptObject", ..Class::default() },
                    Class { name: "Actor", states: vec![("", functions)], ..Class::default() },
                ];
                let mut pair = Pair::new(&mut game, classes.map(|class| (class.name.to_owned(), class.file())));
                let what = format!("{declared:?}, global {is_global}, {before:?}");
                before.iter().for_each(|&shape| add(&mut pair, ("Extra", is_global, shape)));
                match pair.link("Actor") {
                    Ok(linked) => {
                        said.extend(linked.log);
                        let class = linked.class.unwrap();
                        for late in [None, Some(Plain), Some(TakesNumber)] {
                            if let Some(late) = late {
                                add(&mut pair, ("Extra", is_global, late));
                                match pair.compare_logs(&format!("{late:?} added to {what}")) {
                                    Ok(log) => said.extend(log),
                                    Err(difference) => differences.push(difference),
                                }
                            }
                            let Some((ours, theirs)) = is_native(&pair, class, "Extra", is_global) else { continue };
                            bound += u32::from(theirs);
                            replaced += u32::from(theirs && matches!(declared, Declared::Code(_)));
                            if ours != theirs {
                                differences.push(format!("{what}, then {late:?}: native {ours}, theirs {theirs}"));
                            }
                        }
                    }
                    Err(difference) => differences.push(format!("{what}: {difference}")),
                }
            }
        }
    }
    println!("{bound} bound, {replaced} in the place of code; {said:#?}");
    assert_same(&differences);
    assert!(said.len() >= 6 && replaced > 0, "{said:#?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn classes_that_cannot_be_used_say_what_is_missing() {
    let base = Class { name: "ScriptObject", ..Class::default() };
    let broken = Class { name: "Actor", variables: vec![("a", "float", "1")], ..Class::default() };
    let named = Class { name: "Named", variables: vec![("a", "Actor", "")], ..Class::default() };
    let mut game = game();
    for classes in [vec![base.clone(), named.clone()], vec![base, named, broken]] {
        let files = classes.iter().map(|class| (class.name.to_owned(), class.file()));
        let mut pair = Pair::new(&mut game, files);
        for (name, is_global) in [("One", false), ("Two", true), ("Three", false)] {
            add(&mut pair, (name, is_global, Plain));
        }
        // The functions are enough for the class to be known, so that naming it does not link it.
        assert_eq!(pair.link("Named").unwrap().log, [""; 0]);
        let linked = pair.link("Actor").unwrap();
        assert!(linked.class.is_none() && linked.log.len() == 4, "{linked:?}");
        let missing = BindProblem::NoGlobal { function: Name::new("Two"), class: Name::new("Actor") };
        assert!(linked.log.contains(&missing.to_string().to_lowercase()));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn functions_are_compared_in_the_same_order() {
    let declared = |name, shape: Shape, is_global| Function {
        is_native: true,
        is_global,
        ..Function::new(&shape.declare(name), "", "")
    };
    let functions = vec![declared("One", Plain, false), declared("Two", Plain, true), declared("Three", Plain, false)];
    let classes = [
        Class { name: "ScriptObject", ..Class::default() },
        Class { name: "Actor", states: vec![("", functions)], ..Class::default() },
    ];
    let mut game = game();
    // Three that do not fit, and two that the script does not have, in two orders.
    let added = [
        ("One", false, GivesText),
        ("Four", true, Plain),
        ("Two", true, TakesInteger),
        ("Five", false, Plain),
        ("Three", false, TakesNumber),
    ];
    for is_reversed in [false, true] {
        let mut pair = Pair::new(&mut game, classes.clone().map(|class| (class.name.to_owned(), class.file())));
        let mut added = added;
        if is_reversed {
            added.reverse();
        }
        added.into_iter().for_each(|added| add(&mut pair, added));
        let [theirs, ours] = pair.link_in_order("Actor");
        assert_eq!(ours, theirs, "reversed {is_reversed}");
        assert_eq!(ours.len(), 5, "{ours:#?}");
    }
}
