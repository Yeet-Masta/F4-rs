//! Eating, as a procedure of a package of its own.

use f4_ai::packages::{
    rules::objects::ObjectKind,
    tree::live::{
        Resident,
        meal::{Food, Meal, Wanted},
    },
};
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    Any, FormId, Forms, Link,
    load_order::{Plugin, Slot},
    package::TargetChoice,
};

use super::{
    original::{self, Object, get, put, room},
    resting::LEVELS,
    sandbox::{FORMS, Frame, prepared, their_meal},
    saving, tries,
    world::{Chance, World},
};

/// What people can eat here, and what they cannot: the type of the form, its number, and whether it is food.
const THINGS: [(&[u8; 4], u32, bool); 8] = [
    (b"ALCH", 0x900, true),
    (b"ALCH", 0x901, false),
    (b"INGR", 0x902, false),
    (b"MISC", 0x903, false),
    (b"BOOK", 0x904, false),
    (b"KEYM", 0x905, false),
    (b"ALCH", 0x906, true),
    (b"INGR", 0x907, false),
];
/// A list with food and other things, and nothing at one place.
pub const FOOD_LIST: u32 = 0x910;
const LISTED: [u32; 5] = [0x900, 0x902, 0x903, 0, 0x906];

fn record(tag: &[u8; 4], id: u32, fields: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let field = |(tag, data): &(&[u8; 4], Vec<u8>)| [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat();
    let data: Vec<u8> = fields.iter().flat_map(field).collect();
    let numbers = [data.len() as u32, 0, id, 0, 131].map(u32::to_le_bytes);
    [tag, numbers.as_flattened(), &data].concat()
}

fn list(id: u32, forms: &[u32]) -> Vec<u8> {
    let fields: Vec<_> = forms.iter().map(|form| (b"LNAM", form.to_le_bytes().to_vec())).collect();
    record(b"FLST", id, &fields)
}

/// The forms that the tests need.
pub fn forms() -> Forms {
    const IS_FOOD: u32 = 1 << 1;

    let mut records = vec![
        record(b"TES4", 0, &[]),
        record(b"KYWD", 0x13794, &[]),
        list(0x13, &[0x13794, 0x1003, 0x1005, 0x1007]),
        list(FOOD_LIST, &LISTED),
    ];
    for (tag, id, is_food) in THINGS {
        let flags = if is_food { IS_FOOD } else { 0 };
        let numbers = [0, flags, 0, 0, 0].map(u32::to_le_bytes);
        let fields = [(b"ENIT", numbers.as_flattened().to_vec())];
        records.push(record(tag, id, if tag == b"ALCH" { &fields } else { &[] }));
    }
    let header = Header::default();
    let plugin = Plugin { name: String::new(), header, slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &records.concat(), None).unwrap();
    assert!(ObjectKind::Food.has(&forms, FormId(0x900)) && !ObjectKind::Food.has(&forms, FormId(0x901)));
    assert_eq!(forms.type_of(FormId(FOOD_LIST)), Some(Tag(*b"FLST")));
    forms
}

thread_local! {
    static OBJECTS: Vec<(u32, Object)> = {
        let mut objects: Vec<_> = THINGS
            .iter()
            .map(|&(tag, id, is_food)| {
                let kind: u8 = match tag {
                    b"ALCH" => 0x30,
                    b"INGR" => 0x21,
                    b"MISC" => 0x23,
                    b"BOOK" => 0x1e,
                    _ => 0x2f,
                };
                (id, original::form(kind, id, is_food))
            })
            .collect();
        let (list, entries) = (original::form(0x5e, FOOD_LIST, false), room(LISTED.len() * 8));
        for (place, id) in LISTED.iter().enumerate() {
            put(entries, place * 8, objects.iter().find(|(other, _)| other == id).map_or(0, |&(_, object)| object));
        }
        put(list, 0x20, entries);
        put(list, 0x30, LISTED.len() as u32);
        objects.push((FOOD_LIST, list));
        objects
    };
}

/// The game's object for one of the forms, or 0 for none.
pub fn food_object(id: u32) -> Object {
    OBJECTS.with(|objects| objects.iter().find(|(other, _)| *other == id).map_or(0, |&(_, object)| object))
}

fn any_form(chance: &mut Chance) -> Option<u32> {
    (!chance.one_in(6)).then(|| chance.one_of(&THINGS).1)
}

/// What the person has, as an inventory or in the record of the person. The game goes through both.
fn give(who: Object, carried: &[u32], is_inventory: bool) {
    let objects: Vec<Object> = carried.iter().map(|&id| food_object(id)).collect();
    original::set_container(0);
    put(who, 0xf8, 0_usize);
    if is_inventory {
        let (inventory, entries) = (room(0x90), room(0x10 * carried.len().max(1)));
        objects.iter().enumerate().for_each(|(place, &object)| put(entries, place * 0x10, object));
        put(inventory, 0x58, entries);
        put(inventory, 0x68, carried.len() as u32);
        put(who, 0xf8, inventory);
    } else if !carried.is_empty() {
        let (container, entries) = (room(0x20), room(8 * carried.len()));
        for (place, &object) in objects.iter().enumerate() {
            let entry = room(0x10);
            put(entry, 0, 1_u32);
            put(entry, 8, object);
            put(entries, place * 8, entry);
        }
        put(container, 8, entries);
        put(container, 0x10, carried.len() as u32);
        original::set_container(container);
    }
}

#[test]
#[ignore = "needs private/kit"]
fn people_eat_alike() {
    const PROCESS: Object = 0x1_406c_bc20;
    const SAVE: Object = 0x1_406c_c010;
    const LOAD: Object = 0x1_406c_c0c0;

    let mut game = prepared();
    let (mut eaten, mut pretended) = (0, 0);
    for seed in 1..=tries(10_000) {
        let mut chance = Chance::new(u64::from(seed) ^ 0x3333_0000);
        let mut world = World::new(seed, game.random(seed));
        world.closeness = chance.one_of(&LEVELS);
        original::enter(world.clone());
        let mut state = room(0x18);
        // `BGSProcedureEatExecState`, whose constructor has nothing else to do.
        let stage = Frame::new(state, 0);

        let carried: Vec<u32> = (0..chance.below(6)).map(|_| chance.one_of(&THINGS).1).collect();
        give(original::thing(0), &carried, chance.one_in(2));
        let usual = chance.one_of(&[Some(FOOD_LIST), Some(FOOD_LIST), Some(0x900), Some(0x903), None]);
        original::set_usual_food(usual.map_or(0, food_object));
        let best = any_form(&mut chance);
        original::set_best_food(best.map_or(0, food_object));
        let meant = chance.below(world.things.len() as u32) as usize;
        let base = any_form(&mut chance);
        original::set_base(meant, base.map_or(0, food_object));

        let target = match chance.below(7) {
            0..2 => Some(TargetChoice::Object(any_form(&mut chance).map(|id| Link::new(FormId(id))))),
            2 => Some(TargetChoice::Object(Some(Link::new(FormId(FOOD_LIST))))),
            3 => Some(TargetChoice::Kind(chance.one_of(&[0, 3, 6, 13, 14, 14, 15]))),
            4 => Some(TargetChoice::Myself),
            5 => Some(TargetChoice::Reference(Some(Link::new(FormId(meant as u32))))),
            _ => None,
        };
        if let Some(target) = target {
            let (input, object) = (room(0x20), room(0x18));
            let kind = match target {
                TargetChoice::Object(form) => {
                    put(object, 8, form.map_or(0, |form| food_object(form.id.0)));
                    1_u8
                }
                TargetChoice::Kind(kind) => {
                    put(object, 8, kind);
                    2
                }
                TargetChoice::Myself => 6,
                _ => {
                    put(object, 8, 100 + meant as u32);
                    0
                }
            };
            put(object, 0, kind);
            put(input, 0x10, object);
            put(stage.inputs, 0, input);
        }
        let pretends = chance.one_of(&[None, Some(true), Some(false), Some(false)]);
        if let Some(pretends) = pretends {
            let input = room(0x20);
            put(input, 8, if pretends { 2_u8 } else { 0 });
            put(stage.inputs, 8, input);
        }

        let mut ours = Meal::default();
        for frame in 0..25 {
            world.pass_time();
            original::with_world(World::pass_time);
            original::update();
            original::set_base(meant, base.map_or(0, food_object));
            let theirs = stage.go_on_as_is(&game, PROCESS);
            let their_events = original::take_events();
            let form = |id: Option<u32>| id.map(|id| Link::<Any>::new(FormId(id)));
            let is_here = world.here(meant).is_some();
            let wanted = || Wanted { target, base: form(base.filter(|_| is_here)), best: form(best) };
            let food = Food { forms: &FORMS, usual: form(usual) };
            let inventory = || carried.iter().map(|&id| FormId(id)).collect();
            let outcome = ours.go_on(wanted, pretends, food, &mut world, inventory);
            assert_eq!(original::comparable(&mut world), their_events, "{seed}, {frame}: {target:?} {ours:?}");
            assert_eq!(outcome, theirs, "{seed}, {frame}: {target:?} {ours:?}");
            assert_eq!(ours, their_meal(state), "{seed}, {frame}: {target:?}");
            assert_eq!(get::<Object>(original::process(), 0xa8), 0, "the item that they use is as before");
            eaten += u32::from(ours.has_eaten);
            pretended += u32::from(world.is_eating() && ours.pretends);

            if chance.one_in(20) {
                let bytes = saving::our_bytes(|writer| ours.save(writer));
                assert_eq!(bytes, saving::their_bytes(&game, SAVE, state), "{seed}, {frame}");
                state = room(0x18);
                saving::their_load(&mut game, LOAD, state, &bytes, saving::VERSION, false);
                ours = saving::our_load(&bytes, saving::VERSION, Meal::load);
                assert_eq!(ours, their_meal(state), "{seed}, {frame}");
                put(stage.context, 8, state);
            }
        }
    }
    assert!(eaten > 1000 && pretended > 1000, "{eaten} {pretended}");
}
