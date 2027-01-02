//! The scripts that the forms of the owner's plugins have, with their properties.

use std::{collections::HashMap, env, fs, rc::Rc};

use f4_core::name::Name;
use f4_formats::{
    plugin::{self, Fields, Item, Items, Record, Tag},
    script::{Script as Compiled, State},
};
use f4_forms::{
    Form, FormId, FormType,
    load_order::{Plugin, Slot},
    record::{Field, Origin},
    script::{Change, Script},
};
use f4_oracle::{data, game::game};
use f4_script::Value;

use super::{
    both::{Twin, files_by_name},
    forms,
    original::Files,
    world::{KINDS, Said, World},
};

/// Stands for a type of form of which only the scripts matter.
#[derive(Clone, Default)]
struct Holder<const TAG: u32>;

impl<const TAG: u32> FormType for Holder<TAG> {
    const TAG: Tag = Tag(TAG.to_le_bytes());

    fn read(&mut self, _: &mut Field<'_>) {}
}

/// The scripts in the field of a record. Another test compares what this reads with what the game does.
fn read(data: &[u8]) -> Vec<Script> {
    let plugin =
        Plugin { name: String::new(), header: plugin::Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let size = (data.len() as u32).to_le_bytes();
    let data = [b"XXXX\x04\0", &size[..], b"VMAD\0\0", data].concat();
    let record = Record::new(Tag([0; 4]), 0x800, 131, &data);
    let (form, _) = Form::<Holder<0>>::read(&record, Origin { plugin: &plugin, texts: None }, None).unwrap();
    form.scripts.attached
}

/// The scripts of all forms in the plugins of the game and its add-ons.
fn all_scripts() -> Vec<Script> {
    fn visit(items: Items<'_>, scripts: &mut Vec<Script>) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) => {
                    for field in Fields::new(&record.data().unwrap()).take(3).map(Result::unwrap) {
                        if field.tag == Tag(*b"VMAD") {
                            scripts.extend(read(field.data));
                        }
                    }
                }
                Item::Group(group) => visit(group.items, scripts),
            }
        }
    }
    let mut scripts = Vec::new();
    for name in ["Fallout4.esm", "DLCCoast.esm", "DLCNukaWorld.esm"] {
        visit(plugin::read(&fs::read(data::folder().join(name)).unwrap()).unwrap().1, &mut scripts);
    }
    scripts
}

/// All compiled scripts in the archives, by class.
pub fn files() -> Files {
    let mut found = HashMap::new();
    for (_, archive) in data::archives() {
        for entry in archive.entries() {
            if data::path_of(entry).to_lowercase().ends_with(".pex") {
                let data = archive.read(entry).unwrap();
                let class = Compiled::read(&data).unwrap().objects[0].name.to_lowercase();
                found.entry(class).or_insert(data);
            }
        }
    }
    files_by_name(found)
}

/// What is known of the compiled scripts.
struct Library {
    files: Files,
    compiled: HashMap<Name, Rc<Compiled>>,
}

impl Library {
    /// The compiled script of a class, if there is one.
    fn script(&mut self, class: Name) -> Option<Rc<Compiled>> {
        if let Some(known) = self.compiled.get(&class) {
            return Some(Rc::clone(known));
        }
        let script = Rc::new(Compiled::read(self.files.get(&class.to_lowercase())?).unwrap());
        self.compiled.insert(class, Rc::clone(&script));
        Some(script)
    }

    /// The class and all that it extends.
    fn family(&mut self, class: Name) -> Vec<Rc<Compiled>> {
        let mut family: Vec<_> = self.script(class).into_iter().collect();
        while let Some(parent) = family.last().and_then(|last| self.script(last.objects[0].parent)) {
            family.push(parent);
        }
        family
    }
}

/// The bits of a kind of thing that can have such a script.
fn bits_for(family: &[Rc<Compiled>]) -> Option<u32> {
    let bit = |class: &Rc<Compiled>| KINDS.iter().position(|(_, kind)| class.objects[0].name == Name::new(kind));
    Some(family.iter().filter_map(bit).map(|bit| 1 << bit).sum()).filter(|&bits| bits != 0)
}

/// The events that a script has functions for, and something that they can say.
fn events(family: &[Rc<Compiled>]) -> Vec<(Name, Vec<Said>)> {
    let functions = |state: &State| state.functions.clone();
    let functions = family.iter().flat_map(|class| class.objects[0].states.iter().flat_map(functions));
    let mut events: Vec<(Name, Vec<Said>)> = Vec::new();
    for (name, function) in functions {
        let is_event = name.to_lowercase().starts_with("on") && !name.eq_ignore_ascii_case("OnInit");
        if !is_event || function.code.is_empty() || events.iter().any(|(other, _)| *other == name) {
            continue;
        }
        let say = |kind: &str| match &*kind.to_lowercase() {
            "int" => Said::Integer(3),
            "string" => Said::Text("text"),
            _ => Said::Nothing,
        };
        events.push((name, function.parameters.iter().map(|parameter| say(&parameter.kind)).collect()));
    }
    events
}

/// A value without the classes of objects. If two properties of different types name the same thing, the one that is set
/// first decides which script it gets, and the original has no fixed order for that.
fn without_classes(value: Value) -> Value {
    match value {
        Value::Object { handle, .. } => Value::Object { handle, class: Name::new("any") },
        Value::Text(text) => Value::Text(text.to_lowercase().into()),
        Value::List(items) => Value::List(items.into_iter().map(without_classes).collect()),
        Value::Struct { name, members } => {
            let mut members: Vec<_> = members.into_iter().map(|(name, value)| (name, without_classes(value))).collect();
            members.sort_by_key(|(name, _)| name.to_lowercase());
            Value::Struct { name, members }
        }
        plain => plain,
    }
}

fn compare(world: &World<'_>, script: Twin, what: &str) {
    let sorted = |values: Vec<Value>| {
        let mut values: Vec<_> = values.into_iter().map(|value| format!("{:?}", without_classes(value))).collect();
        values.sort();
        values
    };
    let ours = world.both.machine.variables(script.ours).into_iter().map(|(_, value)| value).collect();
    assert_eq!(sorted(ours), sorted(world.both.original.variables(script.theirs)), "{what}");
    let state = world.both.machine.state(script.ours).unwrap();
    assert!(state.eq_ignore_ascii_case(&world.both.original.state(script.theirs)), "{what}");
}

/// Gives the scripts of every `parts`th form to things, and tells those of everything that they have a function for.
fn run(part: usize, parts: usize) {
    /// How many scripts one world has. Those that never end would get into the way of too many.
    const TOGETHER: usize = 100;
    /// How many frames each of them gets.
    const FRAMES: usize = 30;

    let parts = if env::var_os("F4_ALL_SCRIPTS").is_some() { 4 } else { parts };
    let scripts: Vec<_> = all_scripts().into_iter().skip(part).step_by(parts).collect();
    let mut library = Library { files: files(), compiled: HashMap::new() };
    let mut game = game();
    let (mut given, mut properties, mut told) = (0, 0, 0);
    for scripts in scripts.chunks(TOGETHER) {
        let mut world = World::with_files(&mut game, Files::clone(&library.files));
        for (index, script) in (0x1000_u32..).zip(scripts) {
            let family = library.family(script.name);
            let Some(bits) = bits_for(&family) else { continue };
            let form: FormId = forms::form((index * 0x100) | bits);
            world.load(form, vec![Script { change: Change::New, ..script.clone() }]);
            world.attach(form);
            let class = script.name.to_string();
            let what = format!("{class}: {script:?}");
            let Some(twin) = world.script(form, &class) else { continue };
            (given, properties) = (given + 1, properties + script.properties.len());
            compare(&world, twin, &what);
            for (name, said) in events(&family) {
                world.send(form, &name, &said, None);
                told += 1;
            }
            world.both.frame(0.0, 1e6);
            compare(&world, twin, &what);
        }
        for _ in 0..FRAMES {
            world.both.frame(0.0, 1e6);
        }
    }
    println!("{given} scripts with {properties} properties, told of {told} events");
    assert!(given > 100 && properties > 300 && told > 100, "{given} scripts, {properties} properties, {told} events");
}

macro_rules! parts {
    ($($name:ident = $part:literal;)*) => {$(
        #[test]
        #[ignore = "needs the game's executable, plugins and scripts"]
        fn $name() {
            run($part, 20);
        }
    )*};
}
parts! {
    scripts_of_forms_live_the_same_0 = 0;
    scripts_of_forms_live_the_same_1 = 1;
    scripts_of_forms_live_the_same_2 = 2;
    scripts_of_forms_live_the_same_3 = 3;
}
