//! Questions about classes, by names that they have and by others.

use std::{
    collections::{BTreeSet, HashMap},
    ffi::c_void,
};

use f4_core::name::Name;
use f4_formats::script::{Object, Script};
use f4_oracle::{data, game::game};
use f4_script::{
    Value, ValueType,
    class::{About, AboutFunction, AboutStruct, Flags},
};

use super::{
    original::{Variable, get, make_text, text},
    pair::{Pair, assert_same},
};

/// Only classes and structs that can be used give answers.
const USABLE: bool = true;
/// How many parts the scripts are in, each of which is a test.
const PARTS: usize = 4;

/// A name as the original has it. Each is made once, as they are never freed.
#[derive(Default)]
struct Names(HashMap<Name, Box<usize>>);

impl Names {
    fn of(&mut self, name: Name) -> *const usize {
        &raw const **self.0.entry(name).or_insert_with(|| Box::new(make_text(&name)))
    }
}

/// What a type of the original is.
fn their_type(kind: usize) -> ValueType {
    const COMPLEX: usize = 0x12;
    const ARRAYS: u32 = 10;
    const NAME: usize = 0x10;

    let place = kind & !1;
    let (raw, is_array) = if kind < COMPLEX {
        let raw = kind as u32;
        if raw > ARRAYS { (raw - ARRAYS, true) } else { (raw, false) }
    } else {
        // The second virtual function.
        (call!(get::<usize>(get(place, 0), size_of::<usize>()), place => u32), kind & 1 == 1)
    };
    let name = || Name::new(&text((place + NAME) as *const usize));
    let element = match raw {
        0 => ValueType::None,
        1 => ValueType::Object(name()),
        2 => ValueType::Text,
        3 => ValueType::Integer,
        4 => ValueType::Number,
        5 => ValueType::Bool,
        6 => ValueType::Any,
        7 => ValueType::Struct(name()),
        other => panic!("no such type: {other}"),
    };
    if is_array { ValueType::List(Box::new(element)) } else { element }
}

/// A struct of the original, by its name as `Class#Struct`.
pub fn their_struct(pair: &Pair<'_>, name: *const usize) -> usize {
    let mut structure = 0_usize;
    assert!(call!(0x1_4273_3050, pair.original.machine, name, &raw mut structure => bool));
    structure
}

/// The names of the members of a struct of the original, in their order there.
pub fn their_members(structure: usize, count: usize) -> Vec<Name> {
    let member = |index: usize| {
        let mut name = make_text("");
        call!(0x1_4271_a210, structure, &raw mut name, index => bool);
        Name::new(&text(&raw const name))
    };
    (0..count).map(member).collect()
}

/// The names of all variables of a class of the original. It sorts those of each class.
pub fn their_variables(class: usize) -> Vec<Name> {
    let mut list = [0_usize; 4];
    call!(0x1_426f_43a0, class, list.as_mut_ptr() => usize);
    // The items are behind the heap that they are in.
    let (items, count) = (list[1], list[3] as u32 as usize);
    (0..count).map(|index| Name::new(&text((items + index * size_of::<usize>()) as *const usize))).collect()
}

/// What a class or a struct is asked with both machines.
struct Asked<'a, 'b> {
    pair: &'a Pair<'b>,
    names: &'a mut Names,
    flags: &'a [Name],
    differences: &'a mut Vec<String>,
    answers: u32,
    /// What is asked now.
    of: String,
}

impl Asked<'_, '_> {
    fn compare<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, name: Name, ours: &T, theirs: &T) {
        self.answers += 1;
        if ours != theirs {
            self.differences.push(format!("{what} {name} of {}: ours {ours:?}, theirs {theirs:?}", self.of));
        }
    }

    /// Compares which flags something has. `has` asks the original about one.
    fn compare_flags(
        &mut self,
        what: &str,
        name: Name,
        ours: Option<&Flags>,
        mut has: impl FnMut(&mut Names, *const usize) -> bool,
    ) {
        for &flag in self.flags {
            let theirs = {
                let flag = self.names.of(flag);
                has(self.names, flag)
            };
            self.compare(&format!("{flag} on {what}"), name, &ours.is_some_and(|flags| flags.has(flag)), &theirs);
        }
    }

    fn class(&mut self, about: About<'_>, class: usize, names: &BTreeSet<&str>, states: &[Name]) {
        self.compare_flags(
            "class",
            about.name(),
            Some(about.flags()),
            |_, flag| call!(0x1_426f_31d0, class, flag, USABLE => bool),
        );
        for &name in names {
            let name = Name::new(name);
            self.variable(about, class, name);
            self.property(about, class, name);

            let key = self.names.of(name);
            let global = about.global(name);
            let theirs = call!(0x1_426f_3b30, class, key, USABLE => bool);
            self.compare("global", name, &global.is_some(), &theirs);
            let mut function = 0_usize;
            call!(0x1_426f_3c20, class, key, &raw mut function, USABLE => bool);
            self.function(name, global.as_ref(), function);
            self.compare_flags(
                "global",
                name,
                global.as_ref().map(|global| global.flags),
                |_, flag| call!(0x1_426f_3d70, class, key, flag, USABLE => bool),
            );

            for &state in states.iter().chain([&Name::new(""), &Name::new("NoSuchState")]) {
                let state_key = self.names.of(state);
                let method = about.method(state, name);
                let theirs = call!(0x1_426f_3ec0, class, state_key, key, USABLE => bool);
                self.compare(&format!("method in {state}"), name, &method.is_some(), &theirs);
                let mut function = 0_usize;
                call!(0x1_426f_4010, class, state_key, key, &raw mut function, USABLE => bool);
                self.function(name, method.as_ref(), function);
                self.compare_flags(
                    "method",
                    name,
                    method.as_ref().map(|method| method.flags),
                    |_, flag| call!(0x1_426f_41e0, class, state_key, key, flag, USABLE => bool),
                );
            }
            let theirs = call!(0x1_426f_3e50, class, key, USABLE => bool);
            self.compare("state", name, &about.has_state(name), &theirs);
        }
        self.variable_names(about, class);
    }

    fn variable(&mut self, about: About<'_>, class: usize, name: Name) {
        let key = self.names.of(name);
        let ours = about.variable(name);
        let mut kind = 0_usize;
        call!(0x1_426f_33d0, class, &raw mut kind, key, USABLE => usize);
        let our_kind = ours.as_ref().map_or(ValueType::None, |variable| variable.kind.clone());
        self.compare("type of variable", name, &our_kind, &their_type(kind));
        let is_const = call!(0x1_426f_3620, class, key, USABLE => bool);
        self.compare("const variable", name, &ours.as_ref().is_some_and(|variable| variable.is_const), &is_const);
        self.compare_flags(
            "variable",
            name,
            ours.as_ref().map(|variable| variable.flags),
            |_, flag| call!(0x1_426f_36e0, class, key, flag, USABLE => bool),
        );
        if let Some(ours) = ours {
            let mut start = Variable::default();
            call!(0x1_426f_3790, class, key, &raw mut start, USABLE => usize);
            let theirs = self.pair.original.value(&start);
            self.compare("start of variable", name, &plain(ours.start), &plain(theirs));
        }
    }

    fn property(&mut self, about: About<'_>, class: usize, name: Name) {
        /// Places in a `PropertyTypeInfo`.
        const SIZE: usize = 0x40;
        const KIND: usize = 0x10;
        const PERMISSIONS: usize = 0x18;

        let key = self.names.of(name);
        let ours = about.property(name);
        let has = call!(0x1_426f_38d0, class, key, USABLE => bool);
        self.compare("property", name, &ours.is_some(), &has);
        self.compare_flags(
            "property",
            name,
            ours.as_ref().map(|property| property.flags),
            |_, flag| call!(0x1_426f_3a40, class, key, flag, USABLE => bool),
        );
        if let Some(ours) = ours {
            let mut found = [0_usize; SIZE / size_of::<usize>()];
            call!(0x1_426f_3970, class, found.as_mut_ptr(), key, USABLE => usize);
            let place = found.as_ptr().expose_provenance();
            let permissions = u32::from(ours.can_read) | u32::from(ours.can_write) << 1;
            let theirs = (their_type(get(place, KIND)), get::<u32>(place, PERMISSIONS));
            self.compare("type and use of property", name, &(ours.kind, permissions), &theirs);
        }
    }

    /// Compares what a function takes and gives. `theirs` is 0 if there is none.
    fn function(&mut self, name: Name, ours: Option<&AboutFunction<'_>>, theirs: usize) {
        const RETURNS: usize = 4;
        const COUNT: usize = 5;
        const PARAMETER: usize = 6;
        const IS_NATIVE: usize = 8;

        let (Some(ours), true) = (ours, theirs != 0) else { return };
        let method = |place: usize| get::<usize>(get(theirs, 0), place * size_of::<usize>());
        let mut returns = 0_usize;
        call!(method(RETURNS), theirs, &raw mut returns => usize);
        let parameters = (0..call!(method(COUNT), theirs => u32)).map(|index| {
            let (mut name, mut kind) = (make_text(""), 0_usize);
            call!(method(PARAMETER), theirs, index, &raw mut name, &raw mut kind => usize);
            (Name::new(&text(&raw const name)), their_type(kind))
        });
        let theirs = (their_type(returns), parameters.collect::<Vec<_>>(), call!(method(IS_NATIVE), theirs => bool));
        self.compare("function", name, &(ours.returns.clone(), ours.parameters.clone(), ours.is_native), &theirs);
    }

    /// Compares the names of all variables, without their order.
    fn variable_names(&mut self, about: About<'_>, class: usize) {
        let [ours, theirs] = [about.variable_names(), their_variables(class)].map(|mut names| {
            names.sort_by_cached_key(|name| name.to_lowercase());
            names
        });
        self.compare("names of variables", about.name(), &ours, &theirs);
    }

    /// Compares the order of the members of a struct.
    fn order(&mut self, about: AboutStruct<'_>, structure: usize) {
        let ours = about.member_names();
        let theirs = their_members(structure, ours.len());
        self.compare("members", Name::new(""), &ours, &theirs);
        for (index, &member) in ours.iter().enumerate() {
            let is_const = call!(0x1_4271_9f50, structure, index, USABLE => bool);
            self.compare("const member", member, &about.member(member).unwrap().is_const, &is_const);
        }
    }

    fn structure(&mut self, about: AboutStruct<'_>, structure: usize, names: &[Name]) {
        for &name in names {
            let key = self.names.of(name);
            let ours = about.member(name);
            self.compare("member", name, &ours.is_some(), &call!(0x1_4271_9cf0, structure, key, USABLE => bool));
            let mut kind = 0_usize;
            call!(0x1_4271_9d10, structure, &raw mut kind, key, USABLE => usize);
            let our_kind = ours.as_ref().map_or(ValueType::None, |member| member.kind.clone());
            self.compare("type of member", name, &our_kind, &their_type(kind));
            self.compare_flags(
                "member",
                name,
                ours.as_ref().map(|member| member.flags),
                |_, flag| call!(0x1_4271_9f80, structure, key, flag, USABLE => bool),
            );
            let mut start = Variable::default();
            call!(0x1_4271_a010, structure, key, &raw mut start, USABLE => bool);
            let theirs = self.pair.original.value(&start);
            self.compare(
                "start of member",
                name,
                &plain(ours.map_or(Value::None, |member| member.start)),
                &plain(theirs),
            );
        }
    }
}

/// Text in small letters, as the original spells names as it saw them first, and numbers as bits.
fn plain(value: Value) -> String {
    match value {
        Value::Number(number) => format!("{:#x}", number.to_bits()),
        other => format!("{other:?}").to_lowercase(),
    }
}

/// All names in the script of a class, and some that are not there.
fn names_of(object: &Object) -> BTreeSet<&str> {
    let variables = object.variables.iter().map(|variable| &*variable.name);
    let properties = object.properties.iter().map(|property| &*property.name);
    let functions = object.states.iter().flat_map(|state| &state.functions).map(|(name, _)| &**name);
    let states = object.states.iter().map(|state| &*state.name);
    let others = ["", "NoSuchName", "self", "GotoState", "OnInit"];
    variables.chain(properties).chain(functions).chain(states).chain(others).collect()
}

/// Asks both about every `PARTS`th script of the owner.
fn ask_about_scripts(part: usize) {
    let mut scripts = HashMap::new();
    for (_, archive) in data::archives() {
        for entry in archive.entries() {
            if data::path_of(entry).to_lowercase().ends_with(".pex") {
                let file = archive.read(entry).unwrap();
                let class = Script::read(&file).unwrap().objects[0].name.to_lowercase();
                scripts.entry(class).or_insert(file);
            }
        }
    }
    let mut classes: Vec<_> = scripts.keys().cloned().collect();
    classes.sort();

    let mut game = game();
    let mut pair = Pair::new(&mut game, scripts.clone());
    let (mut names, mut differences) = (Names::default(), Vec::new());
    let (mut answers, mut structs, mut ordered) = (0, 0, 0);
    for class in classes.iter().skip(part).step_by(PARTS) {
        let linked = match pair.link(class) {
            Ok(linked) => linked,
            Err(difference) => {
                differences.push(difference);
                continue;
            }
        };
        let script = Script::read(&scripts[class]).unwrap();
        let object = &script.objects[0];
        let mut flags: Vec<_> = script.user_flags.iter().map(|flag| flag.name).collect();
        flags.push(Name::new("NoSuchFlag"));
        let about = pair.machine.about(object.name).unwrap();
        let mut asked = Asked {
            pair: &pair,
            names: &mut names,
            flags: &flags,
            differences: &mut differences,
            answers: 0,
            of: class.clone(),
        };
        let states: Vec<_> = object.states.iter().map(|state| state.name).filter(|name| !name.is_empty()).collect();
        asked.class(about, linked.class.unwrap(), &names_of(object), &states);
        for one in &object.structs {
            let name = Name::new(&format!("{class}#{}", one.name));
            let structure = their_struct(&pair, asked.names.of(name));
            let mut members: Vec<_> = one.members.iter().map(|member| member.name).collect();
            members.extend([Name::new("NoSuchName"), Name::new("")]);
            asked.of = name.to_string();
            let about = pair.machine.about_struct(name).unwrap();
            asked.structure(about, structure, &members);
            // Without an order in the script, that of the original depends on where the names are in memory.
            if script.debug.iter().flat_map(|debug| &debug.structs).any(|order| order.name == one.name) {
                asked.order(about, structure);
                ordered += 1;
            }
            structs += 1;
        }
        answers += asked.answers;
    }
    println!("{answers} answers, {structs} structs, {ordered} with an order");
    assert_same(&differences);
    assert!(answers > 100_000 && ordered > 0, "only {answers} answers and {ordered} structs with an order");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn scripts_answer_the_same_0() {
    ask_about_scripts(0);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn scripts_answer_the_same_1() {
    ask_about_scripts(1);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn scripts_answer_the_same_2() {
    ask_about_scripts(2);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn scripts_answer_the_same_3() {
    ask_about_scripts(3);
}
