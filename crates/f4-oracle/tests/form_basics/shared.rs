//! What forms of many types have in common, asked of any form.

use std::{
    collections::BTreeMap,
    ffi::{CStr, c_char},
};

use f4_forms::{FormId, FormType, Link, activator::Activator, part::Recipe, sound::Sound};

use super::{
    ID, Object, alone, call, read,
    samples::{SAMPLES, can_be_alone},
    write,
};

/// A text that the game gives, which is empty if there is none.
pub fn text(text: *const c_char) -> String {
    f4_formats::reader::text(bytes(text)).into_owned()
}

fn bytes<'a>(text: *const c_char) -> &'a [u8] {
    if text.is_null() {
        return &[];
    }
    // SAFETY: the game's functions give text that ends with a zero, and no test frees it.
    unsafe { CStr::from_ptr(text) }.to_bytes()
}

/// Whether two names mean the same file. The game has each name only once, in the case in which it saw it first.
pub fn same_file(ours: &str, theirs: &str) -> bool {
    ours.eq_ignore_ascii_case(theirs)
}

/// The number that the game has in the place of a pointer as long as it has not looked for the form.
fn link(part: Object) -> Option<FormId> {
    /// Where small parts of forms, which have one link, have it.
    const LINK: usize = 8;
    let id = if part == 0 { 0 } else { read::<u32>(part, LINK) };
    (id != 0).then_some(FormId(id))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn forms_have_the_same_parts() {
    const TITLE: usize = 0x1_4015_99b0;
    const TITLE_LENGTH: usize = 0x1_4015_98c0;
    const KEYWORDS: usize = 0x1_4014_14e0;
    const KEYWORDS_TOO: usize = 0x1_4014_14d0;
    const MODEL: usize = 0x1_4016_05e0;
    const MODEL_LENGTH: usize = 0x1_4016_0560;
    const DESTRUCTIBLE: usize = 0x1_4013_a360;
    const CAN_BREAK: usize = 0x1_4013_a2f0;
    const SLOT: usize = 0x1_4013_f4c0;
    const SLOT_OF_FORM: usize = 0x1_4013_f630;
    const PICK_UP: usize = 0x1_4014_6f40;
    const PUT_DOWN: usize = 0x1_4014_7050;
    const CRAFTING_SOUND: usize = 0x1_4004_99f0;
    const MENU_OBJECT: usize = 0x1_4014_2280;
    /// Where the keywords of a form have their list and its length.
    const LIST: usize = 0x10;
    const COUNT: usize = 0x18;

    /// Where activators have the kind of water that they are.
    const WATER: usize = 0x138;

    let samples = &*SAMPLES;
    let game = alone();
    let mut waters = 0;
    let mut found: BTreeMap<&str, usize> = BTreeMap::new();
    for raw in samples.of(can_be_alone) {
        let theirs = raw.load(&game);
        let Some(ours) = samples.forms.parts(raw.id) else { panic!("{} {} is missing", raw.tag, raw.id) };
        let who = format!("{} {}", raw.tag, raw.id);
        let ask = |address: usize| call!(game, address, fn(Object) -> Object, theirs);

        if raw.tag == Activator::TAG {
            waters += usize::from(read::<Object>(theirs, WATER) != 0);
            // It is a number so far.
            let water = samples.forms.activators.get(raw.id).unwrap().data.water;
            let kind = water.and_then(|water| samples.records.iter().find(|raw| raw.id == water.id));
            write(theirs, WATER, kind.map_or(0, |kind| kind.load(&game)));
        }
        let title = text(ask(TITLE) as *const c_char);
        assert_eq!(samples.forms.title(raw.id).unwrap_or_default(), title, "{who}");
        // The game counts bytes, which can be more than the letters.
        let length = call!(game, TITLE_LENGTH, fn(Object) -> u32, theirs) as usize;
        assert_eq!(length, bytes(ask(TITLE) as *const c_char).len(), "{who}");

        let keywords = ask(KEYWORDS);
        assert_eq!(keywords, ask(KEYWORDS_TOO));
        let keywords = (keywords != 0).then(|| {
            let list = (0..read::<u32>(keywords, COUNT) as usize).map(|place| place * 8);
            let forms = list.map(|place| read::<Object>(read(keywords, LIST), place));
            forms.map(|form| Link::new(FormId(read(form, ID)))).collect::<Vec<_>>()
        });
        assert_eq!(ours.keywords.map(<[_]>::to_vec), keywords, "{who}");

        // People have that of their race, which the game looks for.
        if raw.tag.0 != *b"NPC_" {
            let model = ours.model.and_then(|model| model.path.as_deref()).unwrap_or_default();
            let theirs_too = text(ask(MODEL) as *const c_char);
            assert!(same_file(model, &theirs_too), "{who} {model} {theirs_too}");
            assert_eq!(model.len(), call!(game, MODEL_LENGTH, fn(Object) -> u32, theirs) as usize, "{who}");
        }

        // For recipes, the game takes another number for the address of what breaks. They are nowhere in the world.
        let is_recipe = raw.tag == Recipe::TAG;
        let health = match ask(DESTRUCTIBLE) {
            _ if is_recipe => None,
            0 => None,
            part => Some(read::<Object>(part, 8)).filter(|&data| data != 0).map(|data| read::<u32>(data, 0)),
        };
        assert_eq!(ours.destructible.map(|thing| thing.health), health, "{who}");
        let can_break = ours.destructible.is_some_and(|thing| !thing.stages.is_empty());
        assert_eq!(can_break, !is_recipe && call!(game, CAN_BREAK, fn(Object) -> bool, theirs), "{who}");

        let slot = ours.slot.map(|slot| slot.id);
        assert_eq!(slot, link(ask(SLOT)), "{who}");
        let theirs_too = call!(game, SLOT_OF_FORM, fn(Object, Object) -> u64, theirs, 0);
        assert_eq!(slot.map_or(0, |slot| u64::from(slot.0)), theirs_too, "{who}");

        for (sound, address) in
            [(ours.sounds.map(|sounds| sounds.pick_up), PICK_UP), (ours.sounds.map(|sounds| sounds.put_down), PUT_DOWN)]
        {
            let sound = sound.flatten().map_or(0, |sound| u64::from(sound.id.0));
            assert_eq!(sound, call!(game, address, fn(Object, bool) -> u64, theirs, false), "{who}");
        }
        let crafting = ours.crafting_sound.map_or(0, |sound| sound.id.0 as usize);
        assert_eq!(crafting, ask(CRAFTING_SOUND), "{who}");
        // Books have one as well, but the game asks them in another way.
        if raw.tag.0 != *b"BOOK" {
            assert_eq!(ours.menu_object, link(ask(MENU_OBJECT)), "{who}");
        }

        for (name, is_there) in [
            ("title", !title.is_empty()),
            ("keywords", keywords.is_some_and(|keywords| !keywords.is_empty())),
            ("model", ours.model.is_some_and(|model| model.path.is_some())),
            ("destructible", can_break),
            ("slot", slot.is_some()),
            ("sounds", ours.sounds.is_some_and(|sounds| sounds.pick_up.is_some() && sounds.put_down.is_some())),
            ("crafting sound", ours.crafting_sound.is_some()),
            ("menu object", ours.menu_object.is_some()),
        ] {
            *found.entry(name).or_default() += usize::from(is_there);
        }
    }
    println!("{} forms: {found:?}, {waters} are water", samples.records.len());
    assert!(waters > 0);
    assert!(found.values().all(|&count| count >= 5), "{found:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn forms_sound_the_same_when_taken() {
    const PICK_UP: usize = 0x1_4014_6f40;
    const PUT_DOWN: usize = 0x1_4014_7050;
    /// `BGSDefaultObjectManager::QInstance`, and where it has the usual sounds.
    const DEFAULT_OBJECTS: usize = 0x1_4006_b2a0;
    const USUAL: [([u8; 4], usize); 10] = [
        (*b"PUSG", 0x518),
        (*b"PDSG", 0x520),
        (*b"PUSW", 0x528),
        (*b"PDSW", 0x530),
        (*b"PUSA", 0x538),
        (*b"PDSA", 0x540),
        (*b"PUSB", 0x548),
        (*b"PDSB", 0x550),
        (*b"PUSI", 0x558),
        (*b"PDSI", 0x560),
    ];

    let samples = &*SAMPLES;
    let game = alone();
    let objects = call!(game, DEFAULT_OBJECTS, fn() -> Object);
    for (letters, offset) in USUAL {
        let sound = samples.forms.needed::<Sound>(letters).unwrap();
        write(objects, offset, u64::from(sound.id.0));
    }
    let mut usual = 0;
    for raw in samples.of(can_be_alone) {
        let theirs = raw.load(&game);
        let ask = |address: usize| call!(game, address, fn(Object, bool) -> u64, theirs, true);
        let ours = [samples.forms.pick_up_sound(raw.id), samples.forms.put_down_sound(raw.id)];
        assert_eq!(
            ours.map(|sound| sound.map_or(0, |sound| sound.id.0.into())),
            [ask(PICK_UP), ask(PUT_DOWN)],
            "{}",
            raw.tag
        );
        usual +=
            usize::from(samples.forms.parts(raw.id).unwrap().sounds.is_some_and(|sounds| sounds.pick_up.is_none()));
    }
    println!("{usual} have the usual sounds");
    assert!(usual > 20);
}
