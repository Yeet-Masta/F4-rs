//! The words for what a companion would do.

use std::{
    ffi::{c_char, c_void},
    ptr,
    sync::Mutex,
};

use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_ui::hud::rollover::command::{Errand, Purpose, Use, Words};
use f4_world::CommandKind;

use super::{
    cases, once_in, one_of,
    player::Replaced,
    world::{Address, Given, World, call, lock, memory, set, text_at},
};

/// What the game is told about a thing.
#[derive(Clone, Copy, Debug, Default)]
struct Facts {
    has_companion: bool,
    has_race: bool,
    is_furniture: bool,
    has_place: bool,
    is_bed: bool,
    is_seat: bool,
    leads_elsewhere: bool,
    is_open: bool,
    /// Whether there is a lock, and whether it is locked.
    lock: Option<bool>,
    is_owner: bool,
    has_container: bool,
    is_crime: bool,
    takes_kits: bool,
    has_kits: bool,
}

static FACTS: Mutex<(Facts, [usize; 3])> = Mutex::new((
    Facts {
        has_companion: false,
        has_race: false,
        is_furniture: false,
        has_place: false,
        is_bed: false,
        is_seat: false,
        leads_elsewhere: false,
        is_open: false,
        lock: None,
        is_owner: false,
        has_container: false,
        is_crime: false,
        takes_kits: false,
        has_kits: false,
    },
    [0; 3],
));

/// Makes functions of the game that say whether something is so.
macro_rules! facts {
    ($($name:ident),*) => {$(
        extern "win64" fn $name() -> bool {
            lock(&FACTS).0.$name
        }
    )*};
}
facts!(is_furniture, has_place, is_bed, is_seat, is_owner, is_crime, takes_kits, has_kits);

extern "win64" fn companion() -> usize {
    let (facts, [companion, ..]) = *lock(&FACTS);
    if facts.has_companion { companion } else { 0 }
}

extern "win64" fn race(_: Address) -> usize {
    usize::from(lock(&FACTS).0.has_race)
}

/// `TESObjectREFR::HasContainer`, which gives the container.
extern "win64" fn container(_: Address) -> usize {
    usize::from(lock(&FACTS).0.has_container)
}

extern "win64" fn door_behind(_: Address) -> usize {
    usize::from(lock(&FACTS).0.leads_elsewhere)
}

/// `BGSOpenCloseForm::GetOpenState`, where 1 is open and 3 closed.
extern "win64" fn open_state(_: Address) -> u32 {
    if lock(&FACTS).0.is_open { 1 } else { 3 }
}

extern "win64" fn lock_of(_: Address) -> usize {
    let (facts, [_, open, locked]) = *lock(&FACTS);
    facts.lock.map_or(0, |is_locked| if is_locked { locked } else { open })
}

extern "win64" fn nothing() -> usize {
    0
}

fn stand_ins(game: &mut Game) -> Replaced {
    // SAFETY: the signatures of the functions, but for arguments and results that nobody looks at.
    unsafe {
        Replaced::new(
            game,
            [
                (0x1_40eb_5ce0, companion as *const c_void),
                (0x1_4047_c9a0, is_furniture as *const c_void),
                (0x1_4019_b1c0, has_place as *const c_void),
                (0x1_4031_5110, is_bed as *const c_void),
                (0x1_4031_50f0, is_seat as *const c_void),
                (0x1_4047_fc20, door_behind as *const c_void),
                (0x1_4014_39b0, open_state as *const c_void),
                (0x1_4047_fee0, lock_of as *const c_void),
                (0x1_4047_f770, is_owner as *const c_void),
                (0x1_4040_11f0, container as *const c_void),
                (0x1_4041_0140, is_crime as *const c_void),
                (0x1_40ca_56f0, takes_kits as *const c_void),
                (0x1_40ca_5760, has_kits as *const c_void),
                (0x1_40d7_4630, nothing as *const c_void),
            ],
        )
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn companions_are_told_the_same() {
    /// `UIUtils::GetHUDTextForCommandOnTarget`
    const TEXT: usize = 0x1_412b_e630;
    const DOOR: u8 = 0x20;
    const TERMINAL: u8 = 0x37;
    const FURNITURE: u8 = 0x2a;
    const MISC: u8 = 0x23;

    let mut game = game();
    let _stand_ins = stand_ins(&mut game);
    let _world = World::new(Given::default());
    let (somebody, table, thing, base) = (memory(0x600), memory(0x800), memory(0x200), memory(0x200));
    set(table, 0x488, race as *const c_void);
    set(somebody, 0, table);
    set(thing, 0xe0, base);
    let [open, locked] = [0_u8, 1].map(|flags| {
        let lock = memory(0x20);
        set(lock, 0x10, flags);
        lock as usize
    });
    let words = Words::default();
    let random = &mut Random::new(5);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..cases(20_000) {
        let mut is = || once_in(2, random);
        let mut facts = Facts {
            has_companion: is(),
            has_race: is() || is(),
            is_furniture: is(),
            has_place: is() || is(),
            is_bed: is(),
            is_seat: is(),
            leads_elsewhere: is(),
            is_open: is(),
            lock: is().then(&mut is),
            is_owner: is(),
            has_container: is(),
            is_crime: is(),
            takes_kits: is(),
            has_kits: is(),
        };
        let form = if facts.is_furniture {
            one_of(&[FURNITURE, TERMINAL], random)
        } else {
            one_of(&[DOOR, DOOR, MISC], random)
        };
        let is_person = !facts.is_furniture && once_in(6, random);
        facts.leads_elsewhere &= form == DOOR;
        set(thing, 0x1a, if is_person { 0x41_u8 } else { 0x40 });
        set(base, 0x1a, form);
        *lock(&FACTS) = (facts, [somebody as usize, open, locked]);

        let has_thing = !once_in(5, random);
        // The original wants to know about a thing before it says that somebody has to be healed.
        let number = loop {
            let number = random.below(14);
            if has_thing || number != 9 {
                break number;
            }
        };
        let used_as = match form {
            FURNITURE | TERMINAL => Use::Furniture {
                has_place: facts.has_companion && facts.has_race && facts.has_place,
                purpose: if facts.is_bed {
                    Purpose::Bed
                } else if form == TERMINAL {
                    Purpose::Terminal
                } else if facts.is_seat {
                    Purpose::Seat
                } else {
                    Purpose::Other
                },
            },
            DOOR if !is_person && !facts.leads_elsewhere => Use::Door { is_open: facts.is_open },
            _ => Use::Other,
        };
        let errand = Errand {
            used_as,
            has_container: facts.has_container,
            is_locked: facts.lock == Some(true) && facts.has_companion && !facts.is_owner,
            is_crime: facts.is_crime,
            is_repaired: facts.takes_kits && facts.has_kits,
        };
        let theirs = call!(
            TEXT,
            (u32, Address) -> *const c_char,
            number,
            if has_thing { thing } else { ptr::null_mut() }
        );
        let theirs = (!theirs.is_null()).then(|| text_at(theirs));
        let ours = CommandKind::from_number(number)
            .and_then(|command| words.of_command(command, has_thing.then_some(&errand)));
        assert_eq!(ours.as_deref(), theirs.as_deref(), "{number} {has_thing} {facts:?}");
        seen.extend(theirs);
    }
    // All words but those for water, pockets and mines.
    assert_eq!(seen.len(), Words::SETTINGS.len() - 3, "{seen:?}");
}
