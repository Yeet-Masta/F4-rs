//! Saves that are made here.

use f4_formats::plugin::Header;
use f4_forms::{
    FormId, Forms, Link,
    load_order::{Plugin, Slot},
};
use f4_save::{
    Extra, LongList, SavedPlugins,
    extra::{self, Interactions},
    inventory::{self, Stack},
    player,
    quest::GlobalValue,
};
use f4_world::calendar::Calendar;

use super::{Globals, SavedInventory};
use crate::inventory::{Marks, Then};

const HOUR: FormId = FormId(0x38);
const DAYS_PASSED: FormId = FormId(0x39);
const PLAY_CREDITS: FormId = FormId(0x63);
const CHANGES: FormId = FormId(0x900);
const CONSTANT: FormId = FormId(0x901);
const GONE: FormId = FormId(0x0500_0800);

/// A plugin with two variables, of which the second is constant.
fn forms() -> Forms {
    let record = |tag: &[u8; 4], id: u32, flags: u32, data: &[u8]| {
        let numbers = [data.len() as u32, flags, id, 0, 131].map(u32::to_le_bytes);
        [tag, numbers.as_flattened(), data].concat()
    };
    let value = |value: f32| [&b"FLTV\x04\0"[..], &value.to_le_bytes()].concat();
    let records =
        [record(b"GLOB", CHANGES.0, 0, &value(1.5)), record(b"GLOB", CONSTANT.0, 1 << 6, &value(2.5))].concat();
    let size = (records.len() as u32 + 24).to_le_bytes();
    let group = [&b"GRUP"[..], &size, b"GLOB", &[0; 12], &records].concat();
    let slot = Slot::Normal(0);
    let plugin = Plugin { name: "first.esm".to_owned(), header: Header::default(), slot, masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&plugin, &[record(b"TES4", 0, 0, &[]), group].concat(), None).unwrap();
    forms
}

#[test]
fn constants_and_the_gone_are_not_taken_from_a_save() {
    let (forms, mut calendar) = (forms(), Calendar::default());
    let values = [(HOUR, 6.0), (DAYS_PASSED, 10.25), (CHANGES, 10.0), (CONSTANT, 11.0), (GONE, 12.0)];
    let values = values.map(|(global, value)| GlobalValue { global, value }).to_vec();
    let mut globals = Globals::load(&player::Globals { values }, &mut calendar, &forms);
    let get = |globals: &Globals, calendar: &Calendar, id| globals.get(Link::new(id), calendar, &forms);
    assert_eq!([CHANGES, CONSTANT, GONE].map(|id| get(&globals, &calendar, id)), [Some(10.0), Some(2.5), None]);
    assert_eq!(calendar.hour, 6.0);
    // Days go on from there.
    calendar.go_on(0.0);
    assert_eq!(calendar.days_passed, 10.25);

    globals.set(Link::new(CHANGES), 20.0, &mut calendar);
    globals.set(Link::new(HOUR), 8.0, &mut calendar);
    let saved: Vec<_> =
        globals.saved(&calendar, &forms).values.iter().map(|value| (value.global, value.value)).collect();
    // First comes what the game makes itself.
    assert_eq!(saved.iter().map(|(id, _)| id.0).collect::<Vec<_>>(), [0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x63, 0x900]);
    assert_eq!([saved[3], saved[6], saved[7]], [(HOUR, 8.0), (PLAY_CREDITS, 0.0), (CHANGES, 20.0)]);

    // Another save begins anew.
    let globals = Globals::load(&player::Globals { values: Vec::new() }, &mut calendar, &forms);
    assert_eq!(get(&globals, &calendar, CHANGES), Some(1.5));
}

const RIFLE: FormId = FormId(0x800);
const HOLDER: FormId = FormId(0xff00_0801);

fn stack(count: u32, extra: Vec<Extra>) -> Stack {
    Stack { extra, count, flags: 1 }
}

fn save(items: &[(FormId, Vec<Stack>)]) -> LongList<inventory::Item> {
    let item =
        |(base, stacks): &(FormId, Vec<Stack>)| inventory::Item { base: *base, stacks: LongList(stacks.clone()) };
    LongList(items.iter().map(item).collect())
}

#[test]
fn stacks_keep_what_is_not_known_while_they_are_the_same() {
    let name = extra::ChangedName {
        source: extra::NameSource::Given(f4_save::Text(b"Pipe Pistol"[..].into())),
        flags: 0,
        replacements: Vec::new(),
    };
    let mods = extra::Mods {
        combination: 0xffff,
        mods: LongList(vec![extra::Mod { form: FormId(0x77), place: 1, rank: 2, is_disabled: true }]),
    };
    let first = vec![
        Extra::Interactions(Interactions::PLAYER_HAD_IT),
        Extra::Name(name),
        Extra::Mods(mods),
        Extra::UniqueId(extra::UniqueId { number: 3, base: FormId(7) }),
    ];
    let second = vec![
        Extra::Owner(extra::Owner { owner: FormId(7), reference: FormId(0), is_free_to_take: false }),
        Extra::Origin(extra::Origin { reference: FormId(0x99), container: HOLDER }),
        Extra::FromAlias(extra::Alias { quest: FormId(0x66), alias: 2 }),
        Extra::Interactions(Interactions::BLOCKED_FOR_PLAYER),
    ];
    let saved = save(&[(RIFLE, vec![stack(1, first.clone()), stack(4, second.clone())])]);
    let (mut inventory, rest) = SavedInventory::load(saved.clone(), &SavedPlugins::default());
    let [pistol, others] = inventory.get(RIFLE).unwrap().stacks() else { panic!("other stacks") };
    assert_eq!((pistol.marks, others.count, others.particulars.is_known), (Marks::FIRST_SLOT, 4, true));
    assert_eq!(pistol.particulars.assembly.as_ref().unwrap().template, None);
    assert_eq!(rest.saved(&inventory, HOLDER), saved);

    // Somebody takes one of each: how many there are does not matter for what is known of them.
    let forms = Forms::default();
    inventory.remove(RIFLE, 1, 1, Then::Wait, &forms);
    assert_eq!(rest.saved(&inventory, HOLDER), save(&[(RIFLE, vec![stack(1, first), stack(3, second.clone())])]));
    // Then the first is another one.
    inventory.remove(RIFLE, 0, 1, Then::Join, &forms);
    let left = rest.saved(&inventory, HOLDER).0.remove(0).stacks.0;
    let [Stack { extra, count: 3, .. }] = &left[..] else { panic!("{left:?}") };
    assert!(extra.len() == second.len() && second.iter().all(|one| extra.contains(one)), "{extra:?}");
}

#[test]
fn things_of_plugins_that_are_gone_are_gone() {
    let of_outfit = |outfit| vec![Extra::Outfit(FormId(outfit))];
    let saved = save(&[
        (FormId(0), vec![stack(5, Vec::new())]),
        (RIFLE, vec![stack(1, of_outfit(0)), stack(3, of_outfit(0)), stack(1, of_outfit(0x88))]),
        (FormId(0x801), vec![stack(1, of_outfit(0))]),
    ]);
    let (inventory, _) = SavedInventory::load(saved, &SavedPlugins::default());
    let [rifles] = inventory.held() else { panic!("{inventory:?}") };
    let stacks: Vec<_> = rifles.stacks().iter().map(|stack| (stack.count, stack.particulars.item.outfit)).collect();
    assert_eq!(stacks, [(2, None), (1, Some(FormId(0x88)))]);
}
