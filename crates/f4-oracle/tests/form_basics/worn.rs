//! Where things are worn and held, and what armor looks like when it lies around.

use std::{collections::BTreeMap, ffi::c_char};

use f4_forms::{
    FormId, FormType, Link,
    combat::EquipSlot,
    equipment::{Armor, Weapon},
};

use super::{
    ID, Object, alone, call, memory, read,
    samples::{SAMPLES, can_be_alone},
    shared::{same_file, text},
    write,
};

#[test]
#[ignore = "needs the game's executable and files"]
fn things_take_the_same_slots() {
    const SLOT: usize = 0x1_4013_f4c0;
    const SLOT_OF_OBJECT: usize = 0x1_4013_f670;
    const BASE_SLOT: usize = 0x1_4013_f6b0;
    const PLACE: usize = 0x1_4013_f710;
    const USE_NUMBER: usize = 0x1_4013_f770;
    /// Where the part with the slot has it, and where a slot has the list of what it is made of and its length.
    const LINK: usize = 8;
    const PARENTS: (usize, usize) = (0x20, 0x30);
    /// Where what changes a weapon has its slot.
    const CHANGED_SLOT: usize = 0x70;

    let samples = &*SAMPLES;
    let game = alone();
    let slots: BTreeMap<u32, Object> =
        samples.of(|tag| tag == EquipSlot::TAG).map(|raw| (raw.id.0, raw.load(&game))).collect();
    // The game has only read numbers so far.
    for &slot in slots.values() {
        for place in 0..read::<u32>(slot, PARENTS.1) as usize {
            let list: Object = read(slot, PARENTS.0);
            write(list, place * 8, slots[&read(list, place * 8)]);
        }
    }
    let id_of = |slot: Object| (slot != 0).then(|| FormId(read(slot, ID)));
    let mut numbers = BTreeMap::new();
    let mut with_two = 0;
    for raw in samples.of(can_be_alone) {
        let form = raw.load(&game);
        let who = format!("{} {}", raw.tag, raw.id);
        let number = call!(game, USE_NUMBER, fn(Object) -> u16, form);
        assert_eq!(samples.forms.use_number(raw.id), number, "{who}");
        *numbers.entry(number).or_insert(0) += 1;

        let part = call!(game, SLOT, fn(Object) -> Object, form);
        if part != 0 {
            let slot: u32 = read(part, LINK);
            write(part, LINK, slots.get(&slot).copied().unwrap_or(0));
        }
        // An object is a form and what its parts change, which is nothing here.
        let object = memory(0x10);
        write(object, 0, form);
        let own = samples.forms.parts(raw.id).unwrap().slot.map(|slot| slot.id);
        assert_eq!(own, id_of(call!(game, SLOT_OF_OBJECT, fn(Object) -> Object, object)), "{who}");
        let ours = samples.forms.slots_taken(raw.id, None);
        with_two += usize::from(ours.len() > 1);
        for place in 0..3_u32 {
            let theirs = id_of(call!(game, BASE_SLOT, fn(Object, u32) -> Object, object, place));
            assert_eq!(ours.get(place as usize).map(|slot| slot.id), theirs, "{who} {place}");
        }
        for (&id, &slot) in &slots {
            let place = samples.forms.place_of_slot(raw.id, None, Link::new(FormId(id)));
            let theirs = call!(game, PLACE, fn(Object, Object) -> i32, object, slot);
            assert_eq!(place.map_or(-1, |place| place as i32), theirs, "{who} {id:#x}");
        }

        // A weapon that was changed can have another slot.
        if raw.tag != Weapon::TAG {
            continue;
        }
        let change = memory(0x200);
        write(object, 8, change);
        for (&instead, &slot) in &slots {
            write(change, CHANGED_SLOT, slot);
            let instead = Some(Link::new(FormId(instead)));
            let ours = samples.forms.slots_taken(raw.id, instead);
            for place in 0..3_u32 {
                let theirs = id_of(call!(game, BASE_SLOT, fn(Object, u32) -> Object, object, place));
                assert_eq!(ours.get(place as usize).map(|slot| slot.id), theirs, "{who} {instead:?} {place}");
            }
            for (&id, &slot) in &slots {
                let place = samples.forms.place_of_slot(raw.id, instead, Link::new(FormId(id)));
                let theirs = call!(game, PLACE, fn(Object, Object) -> i32, object, slot);
                assert_eq!(place.map_or(-1, |place| place as i32), theirs, "{who} {instead:?} {id:#x}");
            }
        }
    }
    println!("{numbers:?}, {with_two} take two slots");
    assert!(numbers.len() >= 8 && with_two > 0, "{numbers:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn armor_covers_and_looks_the_same() {
    const COVERED: usize = 0x1_4015_4e40;
    const COVERING: usize = 0x1_4013_8af0;
    const COVERS: usize = 0x1_4013_8aa0;
    const COVERS_SAME: usize = 0x1_4013_8a90;
    const WORN_MODELS: usize = 0x1_4014_d840;
    const MODEL_FOR: usize = 0x1_4014_db90;
    const MODEL_OF_FORM: usize = 0x1_4014_dad0;
    const MODEL_NAME: usize = 0x1_4014_da10;
    /// Where a model has the name of its file.
    const FILE: usize = 8;

    let samples = &*SAMPLES;
    let game = alone();
    let (mut armors, mut for_women) = (0, 0);
    let mut before: Option<(Object, u32)> = None;
    for raw in samples.of(can_be_alone) {
        let form = raw.load(&game);
        let covered = samples.forms.body_parts_covered(raw.id);
        if let Some(covered) = covered {
            assert_eq!(covered, call!(game, COVERED, fn(Object) -> u32, form), "{} {}", raw.tag, raw.id);
        }
        let part = call!(game, COVERING, fn(Object) -> Object, form);
        assert_eq!(covered.is_some(), part != 0);
        if let Some(covered) = covered {
            for place in 0..40 {
                let covers = covered.checked_shr(place).is_some_and(|bits| bits & 1 != 0);
                assert_eq!(covers, call!(game, COVERS, fn(Object, u32) -> bool, part, place));
            }
            if let Some((other, others)) = before.replace((part, covered)) {
                assert_eq!(covered & others != 0, call!(game, COVERS_SAME, fn(Object, Object) -> bool, part, other));
            }
        }

        let models = call!(game, WORN_MODELS, fn(Object) -> Object, form);
        assert_eq!(raw.tag == Armor::TAG, models != 0);
        if models == 0 {
            continue;
        }
        let armor = &samples.forms.armor.get(raw.id).unwrap().data;
        let file = |is_female| armor.model(is_female).model.path.as_deref().unwrap_or_default();
        for is_female in [false, true] {
            let model = call!(game, MODEL_FOR, fn(Object, i32) -> Object, models, is_female.into());
            // SAFETY: a model has the name of its file there.
            assert!(same_file(file(is_female), &unsafe { game.text(model + FILE) }));
        }
        let model = call!(game, MODEL_OF_FORM, fn(Object, Object) -> Object, form, 0);
        // SAFETY: as above.
        assert!(same_file(file(false), &unsafe { game.text(model + FILE) }));
        assert!(same_file(file(false), &text(call!(game, MODEL_NAME, fn(Object, Object) -> *const c_char, form, 0))));
        armors += 1;
        for_women += usize::from(file(false) != file(true));
    }
    println!("{armors} armors, {for_women} look other for women");
    assert!(armors > 20);

    // Few or none of the owner's have two models, so these are made up.
    let field =
        |tag: &[u8; 4], path: &str| [tag, &(path.len() as u16 + 1).to_le_bytes()[..], path.as_bytes(), b"\0"].concat();
    for (male, female) in [("a.nif", "b.nif"), ("a.nif", ""), ("", "b.nif"), ("", "")] {
        let data = [field(b"MOD2", male), field(b"MOD4", female)].concat();
        let models = call!(game, WORN_MODELS, fn(Object) -> Object, game.load_form(Armor::TAG, 131, &data).address);
        let mut ours = Armor::default();
        ours.models[0].model.path = Some(male.to_owned());
        ours.models[1].model.path = Some(female.to_owned());
        for is_female in [false, true] {
            let model = call!(game, MODEL_FOR, fn(Object, i32) -> Object, models, is_female.into());
            // SAFETY: as above.
            assert_eq!(ours.model(is_female).model.path.as_deref(), Some(&*unsafe { game.text(model + FILE) }));
        }
    }
}
