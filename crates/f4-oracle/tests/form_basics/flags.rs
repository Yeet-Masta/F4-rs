//! Flags of forms, and what a save has to know of them.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicU16, AtomicU32, Ordering::Relaxed},
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::form::flags::{FormFlags, GameFlags};

use super::{FLAGS, GAME_FLAGS, Object, TOLD, alone, call, locked, memory, read, write};

/// What the game reads from a save: first the flags of the form, and then those of the running game.
static SAVED: (AtomicU32, AtomicU16) = (AtomicU32::new(0), AtomicU16::new(0));

pub const STAND_INS: [(usize, *const c_void); 1] = [(0x1_40d0_6e20, load as *const c_void)];

/// Stands in for what reads a number of this size from a save.
extern "win64" fn load(_: Object, to: Object, size: u32, _: u32) {
    match size {
        4 => write(to, 0, SAVED.0.load(Relaxed)),
        _ => write(to, 0, SAVED.1.load(Relaxed)),
    }
}

/// A form of a type without a model of its own. `has_model` makes it answer that it has one.
fn form_with(game: &f4_oracle::game::Game, tag: Tag, has_model: bool) -> Object {
    /// How many functions forms have at least, and the place of the one that gives the model of something in the world.
    const FUNCTIONS: usize = 72;
    const MODEL: usize = 0x198 / 8;

    extern "win64" fn some_model(form: Object) -> Object {
        form
    }

    let form = game.create_form(tag).unwrap().address;
    if has_model {
        let mut functions: [usize; FUNCTIONS] = read(read(form, 0), 0);
        functions[MODEL] = some_model as *const () as usize;
        write(form, 0, Box::leak(Box::new(functions)).as_ptr().expose_provenance());
    }
    form
}

#[test]
#[ignore = "needs the game's executable"]
fn flags_switch_the_same() {
    /// Functions that set or clear a flag.
    const SWITCHES: [(usize, FormFlags); 21] = [
        (0x1_4015_3ae0, FormFlags::CHANGES_PROCESS),
        (0x1_4015_3b00, FormFlags::HAS_SPOKEN),
        (0x1_4015_3b50, FormFlags::DIED_BY_PHYSICS),
        (0x1_4015_3ba0, FormFlags::HAS_SPOKEN),
        (0x1_4015_3c60, FormFlags::KEEPS_NUMBER),
        (0x1_4015_3d00, FormFlags::IS_FROM_MASTER),
        (0x1_4015_3d20, FormFlags::IS_DELETED),
        (0x1_4015_3d70, FormFlags::IS_LINKED),
        (0x1_4015_3d90, FormFlags::IS_ALTERED),
        (0x1_4015_3e00, FormFlags::HAS_SPOKEN),
        (0x1_4015_3ee0, FormFlags::IS_OFF),
        (0x1_4015_3f80, FormFlags::IGNORES_FRIENDLY_HITS),
        (0x1_4015_3fa0, FormFlags::IS_OBSTACLE),
        (0x1_4015_4060, FormFlags::IS_PERSISTENT),
        (0x1_4015_4080, FormFlags::IS_DISABLED),
        (0x1_4015_40d0, FormFlags::IS_EMPTY),
        (0x1_4015_40f0, FormFlags::IS_EMPTY),
        (0x1_4015_4110, FormFlags::IS_DESTROYED),
        (0x1_4015_4160, FormFlags::IS_DESTRUCTIBLE),
        (0x1_4015_4180, FormFlags::IS_VATS_TARGET),
        // This one is about what is shown, and the flag about what is not.
        (SET_ON_MAP, FormFlags::IS_HIDDEN_ON_MAP),
    ];
    const SET_ON_MAP: usize = 0x1_4015_3c10;
    const SAVES_FLAGS: u32 = 1;

    let game = alone();
    let forms = [false, true].map(|has_model| form_with(&game, Tag(*b"GLOB"), has_model));
    let mut random = Random::new(1);
    for (address, flag) in SWITCHES {
        for _ in 0..500 {
            let (before, is_on) = (random.number(), random.below(2) == 0);
            let has_model = random.below(2) == 0;
            let form = forms[usize::from(has_model)];
            write(form, FLAGS, before);
            locked(&TOLD).clear();
            call!(game, address, fn(Object, bool), form, is_on != (address == SET_ON_MAP));

            let mut ours = FormFlags::from_bits_retain(before);
            let is_saved = ours.switch(flag, is_on, has_model);
            assert_eq!(ours.bits(), read::<u32>(form, FLAGS), "{address:#x}: {before:#x}, {is_on}");
            let told = std::mem::take(&mut *locked(&TOLD));
            assert_eq!(told, if is_saved { vec![(form, SAVES_FLAGS)] } else { Vec::new() }, "{address:#x}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn other_flags_are_the_same() {
    const SET_GAME_FLAGS: usize = 0x1_4015_47a0;
    const SET_TEMPORARY: usize = 0x1_4015_3f00;
    const IS_DETAILED_IN_FIRST_PERSON: usize = 0x1_4015_3bf0;
    const SAVES_FLAGS: u32 = 1;

    let game = alone();
    let mut random = Random::new(2);
    let form = form_with(&game, Tag(*b"GLOB"), false);
    for _ in 0..1_000 {
        let (before, flags, is_on) = (random.number() as u16, random.number() as u16, random.below(2) == 0);
        write(form, GAME_FLAGS, before);
        locked(&TOLD).clear();
        call!(game, SET_GAME_FLAGS, fn(Object, u16, bool), form, flags, is_on);
        let mut ours = GameFlags(before);
        ours.switch(GameFlags(flags), is_on);
        assert_eq!(ours.0, read::<u16>(form, GAME_FLAGS));
        assert_eq!(*locked(&TOLD), [(form, SAVES_FLAGS)]);
    }

    call!(game, SET_TEMPORARY, fn(Object), form);
    assert!(FormFlags::from_bits_retain(read(form, FLAGS)).contains(FormFlags::IS_TEMPORARY));

    for (tag, can_have) in [(b"ARMO", false), (b"ARMA", true), (b"WEAP", true), (b"GLOB", false)] {
        let form = form_with(&game, Tag(*tag), false);
        for _ in 0..100 {
            let flags = random.number();
            write(form, FLAGS, flags);
            let has = FormFlags::from_bits_retain(flags).contains(FormFlags::IS_DETAILED_IN_FIRST_PERSON);
            let theirs = call!(game, IS_DETAILED_IN_FIRST_PERSON, fn(Object) -> bool, form);
            assert_eq!(theirs, has && can_have, "{}", Tag(*tag));
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn saves_change_the_same_flags() {
    const LOAD_GAME: usize = 0x1_4015_2a90;
    /// Where the object that reads a changed form has what changed about it.
    const CHANGES: usize = 0x40;

    let game = alone();
    let buffer = memory(0x100);
    write(buffer, CHANGES, 1_u32);
    let mut random = Random::new(3);
    for has_model in [false, true] {
        let form = form_with(&game, Tag(*b"GLOB"), has_model);
        for _ in 0..5_000 {
            let [before, saved] = [(); 2].map(|()| random.number());
            let [game_before, game_saved] = [(); 2].map(|()| random.number() as u16);
            write(form, FLAGS, before);
            write(form, GAME_FLAGS, game_before);
            SAVED.0.store(saved, Relaxed);
            SAVED.1.store(game_saved, Relaxed);
            call!(game, LOAD_GAME, fn(Object, Object), form, buffer);

            let (mut flags, mut game_flags) = (FormFlags::from_bits_retain(before), GameFlags(game_before));
            flags.load(FormFlags::from_bits_retain(saved), has_model);
            game_flags.load(GameFlags(game_saved));
            assert_eq!(
                (flags.bits(), game_flags.0),
                (read(form, FLAGS), read(form, GAME_FLAGS)),
                "{before:#x} {saved:#x}"
            );
        }
    }
}
