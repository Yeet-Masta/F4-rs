//! Parts for weapons and armor, templates with them, ammunition, rules for names and recipes.

use f4_core::random::Random;
use f4_formats::plugin::{Fields, Tag};
use f4_forms::{
    Form, FormType,
    equipment::Ammo,
    part::{NamingRules, Part, Recipe},
    template::{self, Modifications, Operation, Template},
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, compare,
    conditions::{conditions, same_conditions},
    each_record, field,
    labels::{ATTACH_POINT, LABELS, make_labels, same_keywords, same_place, same_places},
    linked::number_of,
    models::{same_destructible, same_model, same_swapped_model},
    raw, read, shown, text,
};

pub const SPECIAL: Special = Special { least_version, ..Special::NONE };

fn least_version(tag: Tag) -> u16 {
    match &tag.0 {
        // Another part of the test has older ones of these.
        b"OMOD" => 131,
        b"AMMO" => 62,
        _ => 0,
    }
}

/// Compares the ways to put an object together.
fn same_templates(ours: &[Template], theirs: &GameForm) {
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let game_templates = theirs.array::<usize>(0x38);
        assert_eq!(ours.len(), game_templates.len());
        for (ours, address) in ours.iter().zip(game_templates) {
            let theirs = GameForm { address };
            assert_eq!(shown(&ours.title), text(&theirs, 8));
            assert_eq!(ours.parent.unwrap_or(0xffff), theirs.get::<u16>(0x30));
            let flags = u8::from(ours.is_default) | u8::from(ours.is_title_internal) << 1;
            let bytes = [ours.levels[0], ours.levels[1], ours.keywords.len() as u8];
            let bytes = [&bytes[..], &[ours.tier_start_level, ours.levels_per_tier, flags]].concat();
            assert_eq!(bytes, theirs.get::<[u8; 6]>(0x32));
            let keywords = GameForm { address: theirs.get(0x28) };
            for (place, &keyword) in ours.keywords.iter().enumerate() {
                assert_eq!(raw(keyword), keywords.get::<u64>(place * 8));
            }
            same_modifications(&ours.modifications, &GameForm { address: address + 0x10 });
        }
    }
}

/// Compares what a buffer of the game says about parts and changes.
fn same_modifications(ours: &Modifications, theirs: &GameForm) {
    // SAFETY: the callers know that such a buffer is there. After its items, it has the size of each of its two lists.
    let (attachments, changes) = unsafe {
        let items = GameForm { address: theirs.get(0) };
        let end = theirs.get::<u32>(8) as usize;
        let list = |number: u32| {
            if items.address == 0 {
                return 0..0;
            }
            let mut start = 0;
            for place in 0..2 {
                let head: u32 = items.get(end + place * 4);
                let size = (head & 0xff_ffff) as usize;
                match head >> 24 {
                    0xff => break,
                    id if id == number => return start..start + size,
                    _ => start += size,
                }
            }
            0..0
        };
        let attachments = list(0).step_by(0x10).map(|at| (items.get::<u64>(at), items.get::<[u8; 2]>(at + 8)));
        let changes = list(1).step_by(0x10);
        let changes =
            changes.map(|at| (items.get::<[u32; 2]>(at), items.get::<u32>(at + 8), items.get::<i16>(at + 12)));
        (attachments.collect::<Vec<_>>(), changes.collect::<Vec<_>>())
    };
    let ours_attached = ours.attachments.iter().map(|attachment| {
        let flags = u8::from(attachment.is_optional) | u8::from(attachment.is_exclusive) << 1;
        (raw(attachment.part), [attachment.index, flags])
    });
    assert_eq!(ours_attached.collect::<Vec<_>>(), attachments);
    assert_eq!(ours.changes.len(), changes.len());
    // In pairs, the original keeps the number of a form that does not exist.
    let raw_form = |form: Option<f4_forms::Link<f4_forms::Any>>| form.map_or(0, |form| form.id.0);
    for (ours, (bits, what, step)) in ours.changes.iter().zip(changes) {
        let (kind, same_value) = match ours.value {
            template::Value::Int(range) => (0, range.map(|number| number as u32) == bits),
            template::Value::Float(range) => (1, range.map(f32::to_bits) == bits),
            template::Value::Bool(flags) => (2, flags == bits.map(|flag| flag != 0)),
            template::Value::Form(form) => (4, raw(form) == u64::from(bits[0])),
            template::Value::Enum(choice) => (5, choice == bits[0]),
            template::Value::Pair(form, number) => (6, [raw_form(form), number.to_bits()] == bits),
            template::Value::Other => (what >> 13, true),
        };
        assert!(same_value, "{ours:?} {bits:x?}");
        let operation = match ours.operation {
            Operation::Set => 0,
            Operation::Multiply => 1,
            Operation::Add => 2,
            Operation::Other => 3,
        };
        assert_eq!((u32::from(ours.property) | operation << 11 | kind << 13, ours.step), (what, step));
    }
}

/// Compares what all forms have that can stand in the world.
pub fn same_object<T>(ours: &Form<T>, theirs: &GameForm) {
    same_templates(&ours.templates, theirs);
    same_sound_tags(ours, theirs, 0x60);
}

/// Compares the sounds of a form with the `BGSSoundTagComponent` at this offset.
pub fn same_sound_tags<T>(ours: &Form<T>, theirs: &GameForm, offset: usize) {
    const SOUND_TAGS: usize = 0x1_4005_5080;

    // SAFETY: the signature is that of the original.
    let tags =
        unsafe { game().function::<unsafe extern "win64" fn(usize) -> u64>(SOUND_TAGS)(theirs.address + offset) };
    assert_eq!(raw(ours.sound_tags), number_of(tags));
}

/// Compares a part.
fn same_part(ours: &Form<Part>, theirs: &GameForm) {
    const GROUP: usize = 0x1_4004_6ed0;
    const LOOSE_ITEM: usize = 0x1_402f_1dd0;
    const ASSOCIATIONS: usize = 0x1_402f_3730;
    const TYPE: usize = 0x1_4015_37f0;

    let data = &ours.data;
    assert_eq!(shown(&data.title), text(theirs, 0x28));
    same_swapped_model(&data.model, theirs, 0x48);
    same_modifications(&data.modifications, &GameForm { address: theirs.address + 0x88 });
    same_places(&data.attach_points, ATTACH_POINT, theirs, 0xa0);
    same_places(&data.labels, 4, theirs, 0xb0);
    // SAFETY: the places and types are those of the original's classes, and the signatures those of its functions.
    unsafe {
        assert_eq!(data.description.is_some(), theirs.get::<u32>(0x30 + 0xc) != 0);
        same_place(data.attach_point, ATTACH_POINT, theirs.get(0xc0));
        let target = data.target.unwrap_or(Tag(*b"NONE"));
        let target = game().function::<unsafe extern "win64" fn(u32) -> u32>(TYPE)(u32::from_le_bytes(target.0));
        let numbers = [target as u8, data.max_rank, data.more_levels_per_tier, data.priority as u8];
        assert_eq!(numbers, theirs.get::<[u8; 4]>(0xc2));
        let flags = u8::from(data.is_optional) | u8::from(data.is_exclusive) << 1;
        assert_eq!(flags, theirs.get::<u8>(0xc6));

        let find = |address| game().function::<unsafe extern "win64" fn(usize) -> usize>(address)(theirs.address);
        assert_eq!(raw(data.loose_item), number_of(find(LOOSE_ITEM) as u64));
        let associations = find(ASSOCIATIONS);
        if associations == 0 {
            assert!(data.needed_labels.is_empty());
        } else {
            same_places(&data.needed_labels, 5, &GameForm { address: associations }, 0);
        }
        let labels = LABELS.with_borrow(|labels| {
            let labels = labels.as_ref().unwrap().iter();
            labels.map(|(&id, label)| (id, label.as_ptr().addr())).collect::<Vec<_>>()
        });
        for &(link, group) in &data.attach_point_groups {
            let label = labels.iter().find(|(id, _)| *id == link.id.0 & 0xff_ffff).unwrap().1;
            let find = game().function::<unsafe extern "win64" fn(usize, usize) -> u32>(GROUP);
            assert_eq!(find(theirs.address + 0x98, label), group);
        }
    }
}

/// Compares the rules for a name.
fn same_naming_rules(ours: &Form<NamingRules>, theirs: &GameForm) {
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(ours.data.object_type, theirs.get::<u32>(0x20));
        for place in 0..10 {
            let game_rules = GameForm { address: theirs.get(0x28 + place * 0x18) };
            let count = theirs.get::<u32>(0x28 + place * 0x18 + 0x10) as usize;
            let rules = ours.data.sets.get(place).map_or(&[][..], |rules| rules);
            assert_eq!(rules.len(), count);
            for (at, ours) in rules.iter().enumerate() {
                let theirs = GameForm { address: game_rules.address + at * 0x38 };
                assert_eq!(ours.text, text(&theirs, 0));
                same_keywords(&ours.keywords, &theirs, 8);
                let property = theirs.get::<u8>(0x2c);
                assert_eq!(ours.property.map_or(0xff, |rule| rule.property), property);
                if let Some(rule) = ours.property {
                    assert_eq!((rule.value.to_bits(), rule.comparison), (theirs.get(0x28), theirs.get(0x2d)));
                }
                assert_eq!(ours.order, theirs.get::<u16>(0x2e));
            }
        }
    }
}

/// Compares a recipe.
fn same_recipe(ours: &Form<Recipe>, theirs: &GameForm) {
    const ART: usize = 0x1_402e_7e30;

    let data = &ours.data;
    // SAFETY: the places and types are those of the original's classes, and the signature that of its function.
    unsafe {
        assert_eq!([raw(data.sounds.pick_up), raw(data.sounds.put_down)], theirs.get::<[u64; 2]>(0x28));
        assert_eq!(data.description.is_some(), theirs.get::<u32>(0x38 + 0xc) != 0);
        let address = theirs.get::<usize>(0x50);
        let ingredients = if address == 0 { Vec::new() } else { GameForm { address }.array::<[u32; 4]>(0) };
        let ingredients: Vec<_> = ingredients.into_iter().map(|[link, _, count, _]| (link, count)).collect();
        assert_eq!(data.ingredients.iter().map(|(link, n)| (link.id.0, *n)).collect::<Vec<_>>(), ingredients);
        same_conditions(&data.conditions, &conditions(theirs, 0x58));
        assert_eq!([raw(data.product), raw(data.workbench)], theirs.get::<[u64; 2]>(0x60));
        assert_eq!([data.count, data.priority], theirs.get::<[u16; 2]>(0x70));
        same_places(&data.categories, 9, theirs, 0x78);
        let art = game().function::<unsafe extern "win64" fn(usize) -> u64>(ART)(theirs.address);
        assert_eq!(raw(data.art), number_of(art));
    }
}

/// Compares ammunition.
fn same_ammo(ours: &Form<Ammo>, theirs: &GameForm) {
    same_object(ours, theirs);
    let Ammo { item, description, short_title, projectile, flags, damage, health, casing } = &ours.data;
    assert_eq!([shown(&item.title), shown(short_title)], [text(theirs, 0x70), text(theirs, 0x178)]);
    same_swapped_model(&item.model, theirs, 0x78);
    same_destructible(&item.destructible, theirs, 0xf0);
    same_keywords(&item.keywords, theirs, 0x130);
    same_model(casing, theirs, 0x180);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!((item.worth.price, item.worth.weight.to_bits()), (theirs.get(0xe8), theirs.get(0x158)));
        assert_eq!([raw(item.sounds.pick_up), raw(item.sounds.put_down)], theirs.get::<[u64; 2]>(0x108));
        assert_eq!(description.is_some(), theirs.get::<u32>(0x118 + 0xc) != 0);
        assert_eq!([raw(*projectile)], theirs.get::<[u64; 1]>(0x160));
        assert_eq!((*health, *flags, damage.to_bits()), (theirs.get(0x168), theirs.get(0x16c), theirs.get(0x170)));
    }
}

/// Writes the main field of a part as an older version has it, with other numbers and places in groups.
fn older_part(data: &[u8], version: u16, random: &mut Random) -> Vec<u8> {
    let number = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let mut old = data[..14].to_vec();
    old[8] = random.below(4) as u8;
    old[9] = random.below(4) as u8;
    if version >= 0x5a {
        old.push(random.below(256) as u8);
    }
    if version >= 0x6b {
        old.push(random.below(256) as u8);
    }
    let points = number(20);
    old.extend(&data[16..24 + points * 4]);
    let groups = 24 + points * 4;
    let lists = groups + 4 + number(groups) * 8;
    // Some of the labels, some of them twice, with small numbers or none.
    let count = random.below(6);
    old.extend(count.to_le_bytes());
    for _ in 0..count {
        old.extend([0x100 + random.below(4), random.below(3)].map(u32::to_le_bytes).concat());
    }
    let changes = lists + number(0) * 7;
    old.extend(&data[lists..changes]);
    for change in data[changes..].as_chunks::<24>().0 {
        old.extend(&change[..if version >= 0x58 { 24 } else { 20 }]);
    }
    old
}

#[test]
#[ignore = "needs the game's executable and files"]
fn parts_and_ammo_mean_the_same() {
    make_labels();
    let texts = [b"FULL", b"DESC", b"MODL", b"MODT", b"DATA"];
    compare(&texts, &[b"MODC", b"ANAM", b"PNAM"], false, same_part);
    let mut random = Random::new(1);
    let mut groups = 0;
    each_record(
        |tag| tag == Part::TAG,
        |record| {
            let data = record.data().unwrap();
            let main = Fields::new(&data).map(Result::unwrap).find(|part| part.tag == Tag(*b"DATA")).unwrap();
            let version = 0x3f + random.below(131 - 0x3e) as u16;
            let main = older_part(main.data, version, &mut random);
            let data = [field(Tag(*b"DATA"), &main), field(Tag(*b"NAM1"), &[random.below(256) as u8])].concat();
            let ours: Form<Part> = read(version, &data, None);
            groups += ours.data.attach_point_groups.len();
            let theirs = game().load_form(Part::TAG, version, &data);
            same_part(&ours, &theirs);
        },
    );
    println!("{groups} places in groups");
    let texts = [b"FULL", b"DESC", b"MODL", b"MODT", b"ONAM", b"NAM1", b"NAM2", b"KSIZ"];
    compare(&texts, &[b"MODC", b"STCP"], false, same_ammo);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn names_and_recipes_mean_the_same() {
    make_labels();
    // The game makes room for as many rules as `VNAM` says, however many that are.
    compare(&[b"WNAM", b"KSIZ", b"VNAM"], &[], false, same_naming_rules);
    // Rules without a set, for properties, and in more sets than there is room for.
    let rule = |place: u8| {
        let parts = [
            field(Tag(*b"WNAM"), b"Name\0"),
            field(Tag(*b"XNAM"), &[1, 2, 3, 4, [place, 0, 0xff][usize::from(place) % 3], 6]),
        ];
        let more = [field(Tag(*b"XNAM"), &[7; 5]), field(Tag(*b"YNAM"), &[place, 1])];
        [parts, more].concat()[..usize::from(place) % 5].concat()
    };
    let sets = (0..13).map(|place| [field(Tag(*b"VNAM"), &[1, 0, 0, 0]), rule(place), rule(place + 3)].concat());
    let sets: Vec<_> = sets.filter(|set| set.windows(4).any(|tag| tag == b"WNAM")).collect();
    let data = [rule(4), sets.concat(), rule(4)].concat();
    let theirs = game().load_form(NamingRules::TAG, 131, &data);
    same_naming_rules(&read(131, &data, None), &theirs);
    compare(&[b"DESC", b"CTDA", b"CIS1", b"CIS2"], &[], false, same_recipe);
}
