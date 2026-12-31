//! `f4_forms` with the plugins of the owner's `Data` folder.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
};

use f4_core::{name::Name, random::Random};
use f4_formats::{
    plugin::{self, Fields, GroupKind, Item, Items, Record, Tag},
    strings::{StringTable, TextEnds},
};
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    global::Global,
    keyword::{Action, AttractionRule, Keyword, LocationRefType},
    list::{FormList, Outfit},
    load_order::{ADD_ONS, Found, LoadOrder, Plugin, Slot},
    record::{Origin, Texts},
    relationship::Relationship,
    store::{Stored, Table},
    transform::Transform,
    voice::VoiceType,
};
use f4_oracle::{data, game::game, records::GameForm};
use f4_platform::files::{Files, Settings};

/// The plugins of the owner in their order, and the contents of the files.
fn plugins() -> (LoadOrder, BTreeMap<String, Vec<u8>>) {
    let mut contents = BTreeMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let data = fs::read(&path).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let written = path.metadata().unwrap().modified().unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        contents.insert(name.clone(), data);
        Found { name, written, header }
    });
    (LoadOrder::new(found.collect(), &[], "").unwrap(), contents)
}

fn load(order: &LoadOrder, contents: &BTreeMap<String, Vec<u8>>) -> Forms {
    let mut files = Files::new(data::folder());
    files.add_all(&Settings::default(), &ADD_ONS, &[]).unwrap();
    let mut forms = Forms::default();
    for plugin in order.plugins() {
        let table = |extension, ends| {
            let name = plugin.name.trim_end_matches(".esm");
            let table = files.read(&format!("Strings/{name}_en.{extension}")).unwrap();
            StringTable::read(&table, ends).unwrap()
        };
        let texts = Texts {
            names: table("strings", TextEnds::Zero),
            descriptions: table("dlstrings", TextEnds::Size),
            speech: table("ilstrings", TextEnds::Size),
        };
        forms.load(plugin, &contents[&plugin.name], Some(&texts)).unwrap();
    }
    forms
}

/// The fields of the last record of each form, with the tag of the record.
type Last = HashMap<FormId, (Tag, Vec<(Tag, Vec<u8>)>)>;

fn find_last(items: Items<'_>, plugin: &Plugin, last: &mut Last) {
    for item in items {
        match item.unwrap() {
            Item::Record(record) if Forms::has_type(record.tag) => {
                let data = record.data().unwrap();
                let fields = Fields::new(&data).map(|field| field.map(|field| (field.tag, field.data.to_vec())));
                last.insert(plugin.form_id(record.id), (record.tag, fields.collect::<Result<_, _>>().unwrap()));
            }
            Item::Record(_) => {}
            Item::Group(group) => find_last(group.items, plugin, last),
        }
    }
}

fn check<T: Stored>(forms: &Forms, last: &Last) {
    let table: &Table<T> = T::table(forms);
    let expected = last.iter().filter(|(_, (tag, _))| *tag == T::TAG);
    assert_eq!(table.len(), expected.clone().count(), "{}", T::TAG);
    for (id, (_, fields)) in expected {
        let form = table.get(*id).unwrap_or_else(|| panic!("{} {id} is missing", T::TAG));
        let name = fields.iter().find(|(tag, _)| *tag == Tag(*b"EDID"));
        let name = name.map(|(_, name)| Name::new(str::from_utf8(name).unwrap().trim_end_matches('\0')));
        assert_eq!((form.id, form.name), (*id, name));
    }
    println!("{} {}", T::TAG, table.len());
}

#[test]
#[ignore = "needs the game's files"]
fn all_forms_load() {
    let (order, contents) = plugins();
    let forms = load(&order, &contents);
    let mut problems = BTreeMap::new();
    for problem in &forms.problems {
        problems.entry(format!("{} {:?}", problem.record, problem.kind)).or_insert((0, problem.id)).0 += 1;
    }
    assert!(problems.is_empty(), "{problems:#?}");

    let mut last = Last::new();
    for plugin in order.plugins() {
        find_last(plugin::read(&contents[&plugin.name]).unwrap().1, plugin, &mut last);
    }
    check::<Keyword>(&forms, &last);
    check::<Action>(&forms, &last);
    check::<AttractionRule>(&forms, &last);
    check::<LocationRefType>(&forms, &last);
    check::<Global>(&forms, &last);
    check::<FormList>(&forms, &last);
    check::<Outfit>(&forms, &last);
    check::<Relationship>(&forms, &last);
    check::<Transform>(&forms, &last);
    check::<VoiceType>(&forms, &last);
    for form in &forms.globals {
        let (_, value) = last[&form.id].1.iter().find(|(tag, _)| *tag == Tag(*b"FLTV")).unwrap();
        assert_eq!(form.data.value.to_le_bytes(), value[..], "{form:?}");
    }
    for form in &forms.keywords {
        assert!(form.data.title.as_ref().is_none_or(|title| !title.is_empty()), "{form:?}");
        if let Some(rule) = form.data.attraction {
            assert!(forms.get(rule).is_some(), "{form:?}");
        }
        // Some share a name, and the last one has it.
        assert!(form.name.is_none_or(|name| forms.named(name).is_some()), "{form:?}");
    }
    println!("{} settings", forms.settings.len());
}

/// Up to which of its changes [`compare`] goes.
const OTHER_NUMBERS: u32 = 2;
const SHORTENED: u32 = 3;

/// Lets the game and the port read all records of a type, and changed ones: with other numbers, and with fields
/// that end too early. `same` compares the results. `text` names the fields that keep their contents.
fn compare<T: FormType>(
    contents: &BTreeMap<String, Vec<u8>>,
    text: &[&[u8; 4]],
    changes: u32,
    same: impl Fn(&Form<T>, &GameForm),
) {
    // Links stay as they are in the record, as the game leaves them at first.
    let plugin = Plugin {
        name: String::new(),
        header: plugin::Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    let check = |version, data: &[u8]| {
        let record = Record::new(T::TAG, 0x800, version, data);
        let (ours, _) = Form::<T>::read(&record, Origin { plugin: &plugin, texts: None }).unwrap();
        same(&ours, &game().load_form(T::TAG, version, data));
    };
    check(131, &[]);
    let mut random = Random::new(1);
    let mut count = 0;
    for contents in contents.values() {
        for item in plugin::read(contents).unwrap().1 {
            let Item::Group(group) = item.unwrap() else { continue };
            if group.kind != GroupKind::Type(T::TAG) {
                continue;
            }
            for item in group.items {
                let Item::Record(record) = item.unwrap() else { continue };
                let original = record.data().unwrap();
                for change in 0..=changes {
                    let mut data = Vec::new();
                    for field in Fields::new(&original) {
                        let field = field.unwrap();
                        let mut value = field.data.to_vec();
                        if !text.contains(&&field.tag.0) && change > 0 {
                            value.chunks_mut(4).for_each(|part| {
                                let bits = if random.below(2) == 0 { random.below(20) } else { random.number() };
                                part.copy_from_slice(&bits.to_le_bytes()[..part.len()]);
                            });
                            if change == 3 {
                                value.truncate(random.below(value.len() as u32 / 4 + 1) as usize * 4);
                            }
                        }
                        data.extend(field.tag.0);
                        data.extend((value.len() as u16).to_le_bytes());
                        data.extend(value);
                    }
                    check(record.version, &data);
                    count += 1;
                }
            }
        }
    }
    println!("{} {count}", T::TAG);
    assert_ne!(count, 0);
}

/// A link as the game has it before it looks for the form.
fn raw<T>(link: Option<Link<T>>) -> u64 {
    link.map_or(0, |link| link.id.0.into())
}

#[test]
#[ignore = "needs the game's executable and files"]
#[expect(clippy::undocumented_unsafe_blocks, reason = "one comment is for all of them")]
fn records_mean_the_same() {
    let (_, contents) = plugins();
    // SAFETY, for all of these: the places and types are those of the original's classes.
    compare::<Global>(&contents, &[b"EDID"], SHORTENED, |ours, theirs| unsafe {
        assert_eq!(ours.data.value.to_bits(), theirs.get::<u32>(0x30), "{ours:?}");
    });
    compare::<Transform>(&contents, &[b"EDID"], SHORTENED, |ours, theirs| unsafe {
        let Transform { position, rotation, scale, zoom: [out, near] } = ours.data;
        let ours = [position.x, position.y, position.z, rotation.x, rotation.y, rotation.z, scale, out, near];
        assert_eq!(ours.map(f32::to_bits), theirs.get::<[u32; 9]>(0x20));
    });
    // Where the field is too short, the original has whatever was in memory.
    compare::<Relationship>(&contents, &[b"EDID"], OTHER_NUMBERS, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!([raw(data.people[0]), raw(data.people[1]), raw(data.association)], theirs.get::<[u64; 3]>(0x20));
        assert_eq!(data.level | u32::from(data.is_secret) << 31, theirs.get::<u32>(0x38), "{ours:?}");
    });
    compare::<VoiceType>(&contents, &[b"EDID"], SHORTENED, |ours, theirs| unsafe {
        assert_eq!(ours.data.flags, theirs.get::<u8>(0x20), "{ours:?}");
    });
    compare::<AttractionRule>(&contents, &[b"EDID"], SHORTENED, |ours, theirs| unsafe {
        let data = &ours.data;
        assert_eq!([data.radius, data.min_delay, data.max_delay].map(f32::to_bits), theirs.get::<[u32; 3]>(0x20));
        assert_eq!([data.needs_sight, data.is_combat_target], theirs.get::<[u8; 2]>(0x2c).map(|value| value != 0));
    });
    compare::<FormList>(&contents, &[b"EDID", b"FULL"], SHORTENED, |ours, theirs| unsafe {
        assert_eq!(ours.data.forms.iter().copied().map(raw).collect::<Vec<_>>(), theirs.array::<u64>(0x20));
    });
    compare::<Outfit>(&contents, &[b"EDID"], SHORTENED, |ours, theirs| unsafe {
        assert_eq!(ours.data.items.iter().copied().map(raw).collect::<Vec<_>>(), theirs.array::<u64>(0x20));
    });
}
