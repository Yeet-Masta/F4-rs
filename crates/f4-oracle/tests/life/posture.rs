//! What people do with their bodies, in the game's memory and in saves.

use std::cell::Cell;

use f4_ai::{
    life::{Gun, Immunity, LifeState, Movement, PlayerImmunity, Posture, Weapon, note_ghost},
    packages::rules::flags::Speed,
};
use f4_core::random::Random;
use f4_formats::{plugin::Tag, save::Save};
use f4_forms::FormId;
use f4_oracle::game::{Game, game};
use f4_save::{
    ChangedActor, FormNumbers, Reader, ReferenceChanges,
    actor::{ActorState, OnlyActor},
};

use super::{
    original::{Patch, at, place, prepare, write, zeros},
    stage::{Stage, chance, random_life, set_stage},
};

#[path = "../actor_values/buffer.rs"]
mod buffer;

/// The two words in which the game has a state, by where they are in an `ActorState`.
const WORDS: usize = 0x8;

/// What saves have of these words: a number of two bytes, then 20 bytes, each from some bits.
fn from_words([one, two]: [u32; 2]) -> ActorState {
    let bits = |word: u32, place: u32, count: u32| (word >> place & ((1 << count) - 1)) as u8;
    let bit = |word: u32, place: u32| word >> place & 1 == 1;
    ActorState {
        movement: (one & 0x3fff) as u16,
        flying: bits(one, 14, 3),
        life: bits(one, 17, 4),
        knocked: bits(one, 21, 4),
        melee_attack: bits(one, 25, 3),
        is_talking_to_player: bit(one, 28),
        is_forced_to_run: bit(one, 29),
        is_forced_to_sneak: bit(one, 30),
        is_tracking: bit(one, 31),
        is_reanimating: bit(two, 0),
        weapon: bits(two, 1, 3),
        wants_to_block: bit(two, 4),
        recoil: bits(two, 6, 2),
        may_fly: bit(two, 8),
        is_staggered: bit(two, 9),
        is_flight_blocked: bit(two, 5),
        stance: bits(two, 11, 3),
        gun: bits(two, 14, 4),
        interacting: bits(two, 18, 2),
        is_turning_to_look: bit(two, 20),
        is_paired: bit(two, 21),
    }
}

/// The bytes of a save, in the order in which `f4_save` has them.
fn bytes(state: &ActorState) -> Vec<u8> {
    let mut bytes = state.movement.to_le_bytes().to_vec();
    bytes.extend([
        state.flying,
        state.life,
        state.knocked,
        state.melee_attack,
        state.is_talking_to_player.into(),
        state.is_forced_to_run.into(),
        state.is_forced_to_sneak.into(),
        state.is_tracking.into(),
        state.is_reanimating.into(),
        state.weapon,
        state.wants_to_block.into(),
        state.recoil,
        state.may_fly.into(),
        state.is_staggered.into(),
        state.is_flight_blocked.into(),
        state.stance,
        state.gun,
        state.interacting,
        state.is_turning_to_look.into(),
        state.is_paired.into(),
    ]);
    bytes
}

/// Words with only such numbers as the game uses.
fn random_words(random: &mut Random) -> [u32; 2] {
    let mut below = |count: u32, place: u32| random.below(count) << place;
    let one = below(1 << 14, 0) | below(7, 14) | below(9, 17) | below(9, 21) | below(8, 25) | below(16, 28);
    let two = below(2, 0) | below(6, 1) | below(4, 4) | below(3, 6) | below(4, 8) | below(6, 11);
    [one, two | below(9, 14) | below(4, 18) | below(4, 20)]
}

/// An `ActorState` of the game with these words.
fn state(words: [u32; 2]) -> usize {
    thread_local!(static STATE: usize = zeros(0x10));
    STATE.with(|state| {
        // SAFETY: it has this size.
        unsafe { write(state + WORDS, words) };
        *state
    })
}

fn posture(state: usize) -> (Posture, LifeState) {
    // SAFETY: it has both words.
    Posture::from_saved(&from_words(unsafe { at(state + WORDS) }))
}

/// The version of saves of the newest game that is supported.
extern "win64" fn version(_: usize) -> u8 {
    67
}

static VERSION: [extern "win64" fn(usize) -> u8; 2] = [version; 2];

#[test]
#[ignore = "needs the game's executable"]
fn saves_have_the_same_posture() {
    let mut game = game();
    prepare(&mut game);
    buffer::prepare(&game);
    let mut random = Random::new(51);
    for case in 0..20_000 {
        let words = random_words(&mut random);
        let object = state(words);
        let mut saving = buffer::Saving::new();
        // SAFETY: the function has this signature.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, &mut buffer::Saving)>(0x1_40e2_30b0)(object, &mut saving);
        };
        let (ours, life) = posture(object);
        assert_eq!(saving.written(), bytes(&ours.saved(life)), "case {case}: {ours:?}");

        let mut loading = buffer::Loading::new(saving.written());
        let object = state([0; 2]);
        // SAFETY: a buffer begins with its table, in which the second function gives the version of the save. The
        // function has this signature.
        unsafe {
            write((&raw mut loading).addr(), VERSION.as_ptr());
            game.function::<unsafe extern "win64" fn(usize, &mut buffer::Loading<'_>)>(0x1_40e2_34d0)(
                object,
                &mut loading,
            );
        }
        assert_eq!(posture(object), (ours, life), "case {case}");
    }
    let object = state([0x1234_5678, 0x0aaa_aaaa]);
    // SAFETY: as above.
    unsafe { game.function::<unsafe extern "win64" fn(usize) -> u32>(0x1_40e2_3850)(object) };
    assert_eq!(posture(object), (Posture::default(), LifeState::Alive));
}

#[test]
#[ignore = "needs the game's executable"]
fn weapons_and_speeds_change_the_same() {
    const GUNS: [Gun; 9] = [
        Gun::None,
        Gun::Relaxed,
        Gun::Down,
        Gun::Alert,
        Gun::Reloading,
        Gun::Ready,
        Gun::Aiming,
        Gun::Firing,
        Gun::FiringAimed,
    ];
    let mut game = game();
    prepare(&mut game);
    let mut random = Random::new(53);
    for _ in 0..20_000 {
        let object = state(random_words(&mut random));
        let (mut ours, life) = posture(object);
        let before = ours;
        let begins = chance(&mut random, 2);
        match random.below(3) {
            0 => {
                let gun = GUNS[random.below(9) as usize];
                // SAFETY: the function has this signature.
                unsafe {
                    let set = game.function::<unsafe extern "win64" fn(usize, u32, bool)>(0x1_40e2_2eb0);
                    set(object, gun as u32, begins);
                }
                if begins { ours.gun.begin(gun) } else { ours.gun.end(gun) }
            }
            1 => {
                // SAFETY: as above.
                unsafe {
                    game.function::<unsafe extern "win64" fn(usize, bool) -> bool>(0x1_40e2_2df0)(object, begins)
                };
                ours.weapon.finish(begins);
            }
            _ => {
                let number = random.below(4) as u8;
                // SAFETY: as above.
                let theirs = unsafe {
                    let with_speed = game.function::<unsafe extern "win64" fn(usize, u8) -> u16>(0x1_40e2_2e60);
                    with_speed(object, number)
                };
                let speed = Speed::from_number(number).expect("a speed");
                assert_eq!(theirs, ours.movement.with_speed(speed).bits() & KNOWN_TO_GAME, "{:?}", ours.movement);
            }
        }
        assert_eq!(posture(object), (ours, life), "from {before:?}");
    }
    assert_eq!(Weapon::from_number(7), Weapon::Away);
    assert!(Movement::from_bits_truncate(u16::MAX).bits() == 0x3fff);
}

/// The game gives back 16 bits, of which it has taken two from the bits beside the movement and set them to 0.
const KNOWN_TO_GAME: u16 = 0x3fff;

/// Every actor in the saves of the owner who does not think, as `f4_save` cannot read others so far yet.
#[test]
#[ignore = "needs saves of the game"]
fn postures_of_saves_are_known() {
    let folder = std::env::var_os("F4_SAVES").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"),
        std::path::PathBuf::from,
    );
    let mut count = 0;
    for file in std::fs::read_dir(folder).expect("a folder with saves") {
        let path = file.expect("a file").path();
        if path.extension().is_none_or(|extension| extension != "fos") {
            continue;
        }
        let data = std::fs::read(path).expect("a save");
        let save = Save::read(&data).expect("a save");
        let numbers = FormNumbers::new(save.form_numbers.iter().copied().map(FormId).collect());
        for form in save.changed_forms.iter().filter(|form| form.kind.tag() == Tag(*b"ACHR")) {
            let id = Reader::new(&form.form, &numbers, form.layout).form().expect("a form");
            let (contents, changes) =
                (form.unpack().expect("its data"), ReferenceChanges::from_bits_retain(form.changes));
            let reader = Reader::new(&contents, &numbers, form.layout);
            let condition = match ChangedActor::read(id, changes, reader).expect("an actor").actor {
                Some(
                    OnlyActor::Moving { condition, .. }
                    | OnlyActor::Fighting { condition, .. }
                    | OnlyActor::Idle { condition, .. },
                ) => condition,
                Some(OnlyActor::Thinking { .. }) | None => continue,
            };
            let (posture, life) = Posture::from_saved(&condition.state);
            assert_eq!(posture.saved(life), condition.state);
            count += 1;
        }
    }
    assert!(count > 0);
    println!("{count} actors");
}

thread_local! {
    static GHOST: Cell<(Immunity, Option<bool>)> = Cell::default();
}

extern "win64" fn ghost_by_record(_: usize) -> bool {
    GHOST.get().0.is_ghost
}

extern "win64" fn immune_by_record(_: usize) -> bool {
    GHOST.get().0.by_record
}

extern "win64" fn is_child(_: usize) -> bool {
    GHOST.get().0.is_child
}

extern "win64" fn has_note(_: usize, kind: u8) -> bool {
    assert_eq!(kind, 0x1f);
    GHOST.get().1.is_some()
}

extern "win64" fn noted(_: usize) -> bool {
    GHOST.get().1.unwrap_or_default()
}

extern "win64" fn forget_note(_: usize, _: u8) -> bool {
    GHOST.set((GHOST.get().0, None));
    true
}

extern "win64" fn note(_: usize, is_ghost: bool) {
    GHOST.set((GHOST.get().0, Some(is_ghost)));
}

extern "win64" fn nothing() -> usize {
    0
}

fn ask(game: &Game, address: usize, object: usize) -> bool {
    // SAFETY: the function has this signature.
    unsafe { game.function::<unsafe extern "win64" fn(usize) -> bool>(address)(object) }
}

#[test]
#[ignore = "needs the game's executable"]
fn nothing_harms_the_same_people() {
    const CLOCK: usize = 0x1_45ac_7a08;
    const CHEAT: usize = 0x1_45ac_7bb4;
    const DIFFICULTY: usize = 0x1_4379_5c60;
    /// Where the record has what stands for it, and the player the moment until which nothing harms them.
    const RECORD: usize = 0x68;
    const UNTIL: usize = 0x110 + 0x90c;
    let mut game = game();
    let cast = prepare(&mut game);
    let _patch = Patch::stand_ins(
        &mut game,
        &[
            (0x1_4008_0710, has_note as _),
            (0x1_4008_b1d0, noted as _),
            (0x1_4008_04c0, forget_note as _),
            (0x1_4008_6c90, note as _),
        ],
    );
    let stage = Stage::random(&mut Random::new(5));
    set_stage(stage.clone());
    cast.set(&game, &stage, &random_life(&mut Random::new(5), &stage));
    let table = zeros(0x80);
    let actor = cast.actor();
    // The player is larger than an actor, so this is a copy with room behind it.
    let player = zeros(0x1000);
    // SAFETY: the sizes of both, and the places of the original's fields.
    let old_child = unsafe {
        write(table + 0x40, ghost_by_record as *const ());
        write(table + 0x48, immune_by_record as *const ());
        let base: usize = at(actor + place::BASE);
        write(base + RECORD, table);
        write(actor + place::PROCESS, 0usize);
        std::ptr::copy_nonoverlapping(actor as *const u8, player as *mut u8, 0x490);
        let functions: usize = at(actor);
        let old: usize = at(functions + 0x3f0);
        write(functions + 0x3f0, is_child as *const ());
        write(functions + 0x68, nothing as *const ());
        old
    };
    let mut random = Random::new(61);
    for bits in 0..1u32 << 7 {
        let bit = |place: u32| bits >> place & 1 == 1;
        let record = Immunity { by_record: bit(0), is_ghost: bit(1), is_child: bit(2) };
        let noted = bit(3).then(|| bit(4));
        GHOST.set((record, noted));
        let is_ghost = noted.unwrap_or(record.is_ghost);
        assert_eq!(ask(&game, 0x1_40d7_3f50, actor), is_ghost);
        let immunity = Immunity { is_ghost, ..record };
        assert_eq!(ask(&game, 0x1_40da_76c0, actor + place::MAGIC), immunity.holds(), "{immunity:?}");

        // Also the very moment at which it ends.
        let seconds = if bit(6) { 0.0 } else { random.between(-1.0, 1.0) };
        let ours = PlayerImmunity { by_cheat: bit(5), is_ghost, seconds };
        // SAFETY: as above, and numbers of the game.
        unsafe {
            *game.global::<f32>(CLOCK) = 0.0;
            *game.global::<bool>(CHEAT) = ours.by_cheat;
            *game.global::<u32>(DIFFICULTY) = 2;
            write(player + UNTIL, ours.seconds);
        }
        assert_eq!(ask(&game, 0x1_40ea_3c50, player + place::MAGIC), ours.holds(), "{ours:?}");

        // SAFETY: the function has this signature.
        unsafe { game.function::<unsafe extern "win64" fn(usize, bool)>(0x1_40d7_4000)(actor, bit(5)) };
        assert_eq!(GHOST.get().1, note_ghost(record.is_ghost, bit(5)));
    }
    // SAFETY: as above.
    unsafe {
        let functions: usize = at(actor);
        write(functions + 0x3f0, old_child);
        write(functions + 0x68, super::original::add_change as *const ());
        *game.global::<bool>(CHEAT) = false;
    }
}
