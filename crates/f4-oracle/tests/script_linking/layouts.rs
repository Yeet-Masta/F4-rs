//! Groups of properties, and the order of the members of structs.

use std::ffi::c_void;

use f4_core::{name::Name, random::Random};
use f4_oracle::game::game;
use f4_script::class::Parents;

use super::{
    bytes::{Notes, annotate},
    compiled::{Access, Class, Property},
    original::{get, make_text, memory, text},
    pair::{Pair, assert_same},
    questions::{their_members, their_struct, their_variables},
};

const PROPERTIES: [&str; 5] = ["Pan", "lid", "Oven", "spoon", "Cup"];
const GROUPS: [&str; 4] = ["Tools", "Food", "", "tools"];
/// The members of the struct `Pair`.
const PAIR: [&str; 3] = ["x", "Y", "z"];
/// Those, and one that it does not have.
const MEMBERS: [&str; 4] = ["x", "Y", "z", "w"];
const FLAGS: [(&str, u8); 2] = [("Hidden", 0), ("CollapsedOnRef", 5)];
/// Each class extends the one before it, until there are this many in a family.
const FAMILY: usize = 4;

/// A class with random groups and orders, in which much is twice, missing or unknown. Returns its name, its file, and whether
/// the order of the members of `Pair` is certain.
fn random_class(random: &mut Random, number: usize) -> (String, Vec<u8>, bool) {
    let mut below = |limit: usize| random.below(limit as u32) as usize;
    let name = |number: usize| -> &'static str { format!("Random{number}").leak() };
    let some = |below: &mut dyn FnMut(usize) -> usize, names: &[&str], most: usize| -> Vec<String> {
        (0..below(most + 1)).map(|_| names[below(names.len())].to_owned()).collect()
    };

    let broken = below(20) == 0;
    let properties = PROPERTIES.iter().filter(|_| below(3) > 0).map(|&name| Property {
        name,
        kind: if broken { "Nowhere" } else { "int" },
        access: Access::Variable("a", true, true),
    });
    let class = Class {
        name: name(number),
        parent: if number.is_multiple_of(FAMILY) { "" } else { name(number - 1) },
        properties: properties.collect(),
        variables: vec![("a", "int", "")],
        structs: vec![("Pair", PAIR.iter().map(|&name| (name, "int", "")).collect()), ("Empty", vec![])],
        ..Class::default()
    };
    let of = |other: bool| if other { "SomebodyElse".to_owned() } else { class.name.to_owned() };
    let notes = Notes {
        groups: (0..below(5))
            .map(|_| {
                let properties = some(&mut below, &[&PROPERTIES[..], &["Nothing"]].concat(), 4);
                let flags = [0, 1, 32, 33][below(4)];
                (of(below(8) == 0), GROUPS[below(GROUPS.len())].to_owned(), flags, properties)
            })
            .collect(),
        orders: (0..below(3))
            .map(|_| {
                let members = some(&mut below, &MEMBERS, 5);
                (of(below(8) == 0), ["Pair", "pair", "Empty", "Nothing"][below(4)].to_owned(), members)
            })
            .collect(),
        flags: FLAGS.map(|(name, bit)| (name.to_owned(), bit)).into(),
    };
    // What is not in the order comes last, as it is in memory.
    let order = notes.orders.iter().find(|(owner, name, _)| owner == class.name && name.eq_ignore_ascii_case("Pair"));
    let in_order = |member: &&&str| order.is_some_and(|(.., members)| members.iter().any(|other| other == **member));
    let is_certain = PAIR.iter().filter(in_order).count() + 1 >= PAIR.len();
    (class.name.to_owned(), annotate(&class.file(), &notes), is_certain)
}

/// A group of the original: its name, its flags as bits, and its properties.
type Group = (String, u32, Vec<String>);

/// `MergePropertyGroups`.
fn their_groups(class: usize, parents: Parents) -> Vec<Group> {
    /// Places in a `PropertyGroupInfo`, in which the properties are a `BSTArray`, and in that.
    const NAME: usize = 0x8;
    const FLAGS: usize = 0x18;
    const PROPERTIES: usize = 0x20;
    const COUNT: usize = 0x10;
    const POINTER: usize = size_of::<usize>();

    let merged = memory(0x18);
    call!(0x1_426f_48c0, class, merged, parents as usize => usize);
    let items = |array: usize| {
        let (first, count) = (get::<usize>(array, 0), get::<u32>(array, COUNT) as usize);
        (0..count).map(move |index| first + index * POINTER)
    };
    let groups = items(merged).map(|place| {
        let group: usize = get(place, 0);
        let name = |place: usize| text(place as *const usize).to_lowercase();
        (name(group + NAME), get(group, FLAGS), items(group + PROPERTIES).map(name).collect())
    });
    groups.collect()
}

fn our_groups(pair: &Pair<'_>, class: &str, parents: Parents) -> Vec<Group> {
    let groups = pair.machine.about(Name::new(class)).unwrap().property_groups(parents);
    let groups = groups.into_iter().map(|group| {
        let bits = FLAGS.iter().filter(|(flag, _)| group.flags.has(Name::new(flag))).map(|(_, bit)| 1 << bit);
        let properties = group.properties.iter().map(|property| property.to_lowercase()).collect();
        (group.name.to_lowercase(), bits.sum(), properties)
    });
    groups.collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn groups_and_orders_are_checked_the_same() {
    const CLASSES: usize = 3000;
    let mut random = Random::new(11);
    let classes: Vec<_> = (0..CLASSES).map(|number| random_class(&mut random, number)).collect();
    let certain: Vec<_> = classes.iter().map(|&(.., is_certain)| is_certain).collect();
    let mut files: Vec<_> = classes.into_iter().map(|(name, file, _)| (name, file)).collect();
    let base = Class { name: "ScriptObject", ..Class::default() };
    files.push((base.name.into(), base.file()));

    let mut game = game();
    let mut pair = Pair::new(&mut game, files);
    let (mut differences, mut seen, mut merged) = (Vec::new(), std::collections::BTreeMap::new(), 0);
    let mut ordered = 0;
    for (number, is_certain) in certain.into_iter().enumerate() {
        let class = format!("Random{number}");
        let linked = match pair.link(&class) {
            Ok(linked) => linked,
            Err(difference) => {
                differences.push(difference);
                continue;
            }
        };
        for line in &linked.log {
            // Every second part is a name.
            let words: String = line.split('"').step_by(2).collect();
            *seen.entry(words).or_insert(0) += 1;
        }
        let Some(theirs) = linked.class else { continue };
        if is_certain {
            ordered += 1;
            let name = format!("{class}#Pair");
            let ours = pair.machine.about_struct(Name::new(&name)).unwrap().member_names();
            let members =
                their_members(their_struct(&pair, &raw const *Box::leak(Box::new(make_text(&name)))), PAIR.len());
            if ours != members {
                differences.push(format!("members of {name}: ours {ours:?}, theirs {members:?}"));
            }
        }
        // Each has one, and a parent that cannot be used hides its own and those of its parents.
        let names = [pair.machine.about(Name::new(&class)).unwrap().variable_names(), their_variables(theirs)];
        if names[0] != names[1] {
            differences.push(format!("variables of {class}: ours and theirs {names:?}"));
        }
        for parents in [Parents::First, Parents::Without, Parents::Last] {
            let (ours, theirs) = (our_groups(&pair, &class, parents), their_groups(theirs, parents));
            merged += ours.len();
            if ours != theirs {
                differences.push(format!("{parents:?} of {class}: ours {ours:?}, theirs {theirs:?}"));
            }
        }
    }
    println!("{seen:#?}\n{merged} groups, {ordered} structs in order");
    assert_same(&differences);
    assert!(seen.len() >= 8 && merged > 10_000 && ordered > 100, "not everything was tried");
}
