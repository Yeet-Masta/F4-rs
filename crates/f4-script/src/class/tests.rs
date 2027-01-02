//! What is found in classes without the game. Most of this is compared with the game in the tests of `f4-oracle`.

use f4_core::name::Name;
use f4_formats::script::{
    Access, Debug, Function, Object, Property, PropertyGroup, Script, State, Struct, StructOrder, UserFlag, Value,
    Variable,
};

use super::{BindProblem, Classes, FileProblem, Group, LinkProblem, LinkWarning, Parents, read_script};
use crate::{Call, Class, Handle, Machine, Natives, NoScript, Report, Surroundings, ValueType};

fn name(text: &str) -> Name {
    Name::new(text)
}

fn variable(text: &str) -> Variable {
    Variable {
        name: name(text),
        kind: name("int"),
        user_flags: 0,
        value: Value::None,
        is_const: false,
        documentation: name(""),
    }
}

/// `Scriptname Stove`, with three properties, a struct and a function.
fn stove() -> Script {
    let property = |text: &str| Property {
        name: name(text),
        kind: name("int"),
        documentation: name(""),
        user_flags: 0,
        access: Access::Variable { name: name("heat"), read: true, write: true },
    };
    let light = Function {
        returns: name("int"),
        documentation: name(""),
        user_flags: 0,
        is_global: true,
        is_native: false,
        parameters: Vec::new(),
        locals: Vec::new(),
        code: Vec::new(),
    };
    let group = |text: &str, user_flags, properties: &[&str]| PropertyGroup {
        object: name("Stove"),
        name: name(text),
        documentation: name(""),
        user_flags,
        properties: properties.iter().map(|property| name(property)).collect(),
    };
    Script {
        compiled: 0,
        source: "".into(),
        user: "".into(),
        computer: "".into(),
        debug: Some(Debug {
            modified: 0,
            functions: Vec::new(),
            groups: vec![group("Plates", 2, &["Small", "Lid"]), group("Oven", 1, &["Small"])],
            structs: vec![StructOrder {
                object: name("Stove"),
                name: name("Pan"),
                members: ["size", "weight", "handle"].map(name).into(),
            }],
        }),
        user_flags: vec![UserFlag { name: name("Hidden"), bit: 0 }, UserFlag { name: name("Collapsed"), bit: 1 }],
        objects: vec![Object {
            name: name("Stove"),
            parent: name(""),
            documentation: name(""),
            is_const: false,
            user_flags: 1,
            start_state: name(""),
            structs: vec![Struct { name: name("Pan"), members: ["weight", "size"].map(variable).into() }],
            variables: vec![Variable { user_flags: 2, value: Value::Int(7), ..variable("heat") }],
            properties: ["Small", "large", "Door"].map(property).into(),
            states: vec![State { name: name(""), functions: vec![(name("Light"), light)] }],
        }],
    }
}

/// The script of the stove, and for all other names that of the class that all extend.
fn script(class: Name) -> Result<Script, NoScript> {
    if class == name("Stove") {
        return Ok(stove());
    }
    let base = Object {
        name: name("ScriptObject"),
        structs: Vec::new(),
        variables: Vec::new(),
        properties: Vec::new(),
        states: vec![State { name: name(""), functions: Vec::new() }],
        ..stove().objects.remove(0)
    };
    Ok(Script { debug: None, objects: vec![base], ..stove() })
}

/// Links the stove, and says what was wrong.
fn link(classes: &mut Classes) -> Vec<LinkProblem> {
    let mut problems = Vec::new();
    assert!(classes.link(name("Stove"), &mut script, &mut problems).is_some(), "{problems:?}");
    problems
}

#[test]
fn notes_that_do_not_fit_are_only_warnings() {
    let mut classes = Classes::default();
    let class = name("Stove");
    let warnings = [
        LinkWarning::PropertyAgain { property: name("Small"), group: name("Oven"), class },
        LinkWarning::NoMember { member: name("handle"), name: name("Stove#Pan") },
        LinkWarning::NoProperty { property: name("Lid"), group: name("Plates"), class },
        LinkWarning::EmptyGroup { group: name("Oven"), class },
        LinkWarning::NoGroup { property: name("Door"), class },
        LinkWarning::NoGroup { property: name("large"), class },
    ];
    assert_eq!(link(&mut classes), warnings.map(LinkProblem::Odd));

    let pan = classes.about_struct(name("Stove#Pan")).unwrap();
    assert_eq!(pan.member_names(), ["size", "weight"].map(name), "the order is that of the source");

    let groups = classes.about(class).unwrap().property_groups(Parents::First);
    let [Group { name: first, flags, properties }, rest] = &groups[..] else { panic!("{groups:?}") };
    assert_eq!((*first, &properties[..]), (name("Plates"), &[name("Small")][..]));
    assert!(flags.has(name("collapsed")) && !flags.has(name("Hidden")));
    assert_eq!((rest.name, &rest.properties[..]), (name(""), &["Door", "large"].map(name)[..]));
}

#[test]
fn names_that_are_missing_give_nothing() {
    let mut classes = Classes::default();
    link(&mut classes);
    let about = classes.about(name("stove")).unwrap();
    let heat = about.variable(name("HEAT")).unwrap();
    assert_eq!((heat.kind, heat.start, heat.is_const), (ValueType::Integer, crate::Value::Integer(7), false));
    assert!(heat.flags.has(name("Collapsed")) && about.flags().has(name("Hidden")));
    assert!(about.global(name("Light")).is_some() && about.method(name(""), name("Light")).is_none());
    assert!(about.variable(name("Small")).is_none() && about.property(name("heat")).is_none());
    assert!(about.has_state(name("")) && !about.has_state(name("Hot")));
    assert!(classes.about(name("Fridge")).is_none() && classes.about_struct(name("Stove#Pot")).is_none());
}

/// The class with functions of the game.
enum Stove {}

impl Class for Stove {
    const NAME: &'static str = "Stove";
}

#[test]
fn functions_of_the_game_take_the_place_of_code() {
    let mut natives = Natives::<()>::default();
    natives
        .class::<Stove>()
        .function("Light", |_: &mut Call<'_>, (): &mut ()| 1)
        .function("Clean", |_: &mut Call<'_>, (): &mut ()| 1);
    let [class, light, clean] = ["Stove", "Light", "Clean"].map(name);
    let mut classes = Classes::default();
    let mut problems = Vec::new();
    for function in [light, clean, clean] {
        classes.expect_native(class, function, natives.get(class, function).unwrap(), &mut problems);
    }
    assert_eq!(problems, [BindProblem::Replaced { function: clean, class }.into()]);

    let said = link(&mut classes);
    assert!(said.contains(&BindProblem::NoGlobal { function: clean, class }.into()), "{said:?}");
    assert!(classes.about(class).unwrap().global(light).unwrap().is_native);
}

/// A world with nothing but the scripts.
struct Kitchen;

impl Surroundings for Kitchen {
    fn script(&mut self, class: Name) -> Result<Script, NoScript> {
        script(class)
    }

    fn describe(&self, _: Option<Handle>) -> String {
        String::new()
    }

    fn is_kind(&self, _: Handle, _: Name) -> Option<bool> {
        None
    }
}

#[test]
fn scripts_call_what_took_the_place() {
    let mut natives = Natives::default();
    natives.class::<Stove>().function("Light", |_: &mut Call<'_>, _: &mut Kitchen| 5);
    let [class, light] = ["Stove", "Light"].map(name);
    let call = |is_expected: bool| {
        let mut machine = Machine::default();
        if is_expected {
            machine.expect_native(class, light, natives.get(class, light).unwrap());
        }
        machine.call_global(&natives, &mut Kitchen, class, light, Vec::new())
    };
    // Its code is empty.
    assert_eq!([call(false), call(true)], [crate::Value::None, crate::Value::Integer(5)]);
}

/// A world in which a file is no script, and all others are missing.
struct Cellar;

impl Surroundings for Cellar {
    fn script(&mut self, class: Name) -> Result<Script, NoScript> {
        if class == name("Stove") { Ok(read_script(class, b"no script")?) } else { Err(NoScript::Missing) }
    }

    fn describe(&self, _: Option<Handle>) -> String {
        String::new()
    }

    fn is_kind(&self, _: Handle, _: Name) -> Option<bool> {
        None
    }
}

#[test]
fn the_log_says_why_there_is_no_script() {
    let mut machine = Machine::default();
    assert!(!machine.link(&mut Cellar, name("Stove")) && !machine.link(&mut Cellar, name("Fridge")));
    let said: Vec<_> = machine.take_log().iter().map(|report| report.text(|_| String::new())).collect();
    let expected = [
        "Stove: Magic number doesn't match, file is not a compiled script.",
        "Cannot open store for class \"Fridge\", missing file?",
    ];
    assert_eq!(said, expected);
}

#[test]
fn functions_of_the_game_are_compared_in_their_order() {
    let mut natives = Natives::default();
    let one = |_: &mut Call<'_>, _: &mut Kitchen| 1;
    natives.class::<Stove>().function("Clean", one).function("Light", one).function("Burn", one).function("Clean", one);
    let names: Vec<_> = natives.iter().map(|(class, function, _)| (class, function)).collect();
    assert_eq!(names, ["Clean", "Light", "Burn"].map(|function| (name("Stove"), name(function))));

    let mut machine = Machine::default();
    machine.expect_natives(&natives);
    assert!(machine.link(&mut Kitchen, name("Stove")));
    let said = machine.take_log();
    // The last one first. The script does not have these two.
    let missing = ["Burn", "Clean"]
        .map(|function| BindProblem::NoGlobal { function: name(function), class: name("Stove") })
        .map(|problem| Report::Link(problem.into()));
    let said: Vec<_> =
        said.into_iter().filter(|report| matches!(report, Report::Link(LinkProblem::Native(_)))).collect();
    assert_eq!(said, missing);
}

#[test]
fn files_that_are_no_scripts() {
    let refused = |data: &[u8]| read_script(name("Stove"), data).unwrap_err();
    let magic = [0xde, 0xc0, 0x57, 0xfa];
    let with = |rest: &[u8]| refused(&[&magic, rest].concat());
    assert!(matches!(refused(b""), FileProblem::Broken("script header")));
    assert!(matches!(refused(b"no script"), FileProblem::NoScript));
    assert!(matches!(with(&[3, 10]), FileProblem::TooNew(3, 10)));
    assert!(matches!(with(&[4, 0]), FileProblem::TooNew(4, 0)));
    assert!(matches!(with(&[2, 9]), FileProblem::TooOld(2, 9)));
    assert!(matches!(with(&[3, 9, 1, 0]), FileProblem::OtherGame(1)));
    // The rest of the header is zeros: no time and no names.
    let header = [3, 9, 2, 0].into_iter().chain([0; 8 + 3 * 2]);
    assert!(matches!(with(&header.clone().collect::<Vec<_>>()), FileProblem::Names));
    // The original also reads older files.
    let older = header.map(|byte| if byte == 9 { 8 } else { byte });
    assert!(matches!(with(&older.collect::<Vec<_>>()), FileProblem::Other(_)));
}
