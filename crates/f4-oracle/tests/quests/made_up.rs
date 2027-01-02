//! A made-up plugin whose quests have much of what few of the owner's have: objectives of which one is enough, entries
//! that lead to another quest, variables in texts, and lists in which quests have their turn again.

use f4_core::random::Random;
use f4_forms::{FormId, Forms};

use crate::{
    facts::{once_in, pick},
    original::field,
};

/// Its name.
pub const NAME: &str = "Made up.esm";

/// How many quests it has.
const QUESTS: u32 = 60;
/// Where the numbers of its own forms begin, as it writes them.
const FIRST_QUEST: u32 = 0x0100_0800;
const FIRST_EVENT: u32 = 0x0100_0900;
const FIRST_BRANCH: u32 = 0x0100_0910;
const FIRST_LIST: u32 = 0x0100_0920;
/// Events that no quest of the owner begins with.
pub const EVENTS: [[u8; 4]; 3] = [*b"CURE", *b"ARRT", *b"PICK"];
/// The number for the player where records name an alias.
const PLAYER_ALIAS: u32 = u32::MAX - 1;
/// `TimeScale`, `GameHour` and `GameYear`.
const VARIABLES: [u32; 3] = [0x3a, 0x38, 0x35];

const BOTTLECAPS: u32 = 0xf;

/// Whether a quest is one of these. The plugin is the last.
pub fn is_made_up(quest: FormId, forms: &Forms) -> bool {
    forms.quests.iter().last().is_some_and(|last| last.id.0 >> 24 == quest.0 >> 24)
}

fn record(tag: &[u8; 4], flags: u32, id: u32, data: &[u8]) -> Vec<u8> {
    let numbers = [data.len() as u32, flags, id, 0, 131].map(u32::to_le_bytes);
    [&tag[..], numbers.as_flattened(), data].concat()
}

fn number(tag: &[u8; 4], number: u32) -> Vec<u8> {
    field(tag, &number.to_le_bytes())
}

/// At times a condition. The made-up world only looks at its function.
fn condition(random: &mut Random, one_of: u32) -> Vec<u8> {
    /// Functions that conditions of the owner use without parameters. The game leaves out some that it does not know.
    const FUNCTIONS: [u32; 20] =
        [566, 77, 544, 46, 300, 18, 391, 249, 774, 289, 415, 799, 430, 50, 159, 255, 709, 747, 555, 515];
    if !once_in(random, one_of) {
        return Vec::new();
    }
    let data = [0, 0, pick(random, &FUNCTIONS), 0, 0, 0, 0, u32::MAX].map(u32::to_le_bytes);
    field(b"CTDA", data.as_flattened())
}

fn flags(random: &mut Random, flags: &[u32]) -> u32 {
    flags.iter().filter(|_| once_in(random, 3)).fold(0, |all, flag| all | flag)
}

fn stages(random: &mut Random) -> Vec<u8> {
    const START: u32 = 1 << 1;
    const END: u32 = 1 << 2;
    const KEEPS_TEXTS: u32 = 1 << 3;
    let mut data = Vec::new();
    for stage in 1..2 + random.below(6) {
        let flags = flags(random, &[START, END, KEEPS_TEXTS]);
        data.extend(number(b"INDX", (stage * 10) | (flags << 16)));
        for entry in 0..random.below(4) {
            data.extend(field(b"QSDT", &[pick(random, &[0, 0, 0, 1, 2])]));
            // The game reads on for ever if this comes later.
            if once_in(random, 3) {
                data.extend(number(b"NAM0", FIRST_QUEST + random.below(QUESTS)));
            }
            data.extend(condition(random, 2));
            data.extend(field(b"CNAM", format!("Entry {entry}\0").as_bytes()));
        }
    }
    data
}

fn objectives(random: &mut Random, aliases: u32) -> Vec<u8> {
    let mut data = Vec::new();
    for objective in 1..2 + random.below(9) {
        data.extend(field(b"QOBJ", &(objective as u16 * 10).to_le_bytes()));
        data.extend(number(b"FNAM", random.below(2)));
        data.extend(field(b"NNAM", b"Do it\0"));
        for _ in 0..random.below(3) {
            let target = [random.below(aliases + 1), 0, 0].map(u32::to_le_bytes);
            data.extend(field(b"QSTA", target.as_flattened()));
            data.extend(condition(random, 2));
        }
    }
    data
}

/// Aliases that can nearly always be filled.
fn aliases(random: &mut Random, count: u32) -> Vec<u8> {
    const RESERVES: u32 = 1;
    const OPTIONAL: u32 = 1 << 1;
    const TAKES_USED: u32 = 1 << 3;
    const TAKES_DEAD: u32 = 1 << 4;
    const STORES_NAME: u32 = 1 << 8;
    const TAKES_RESERVED: u32 = 1 << 9;
    const ONLY_ACTORS: u32 = 1 << 18;
    /// Something is put into the other alias.
    const IS_INSIDE: u32 = 1 << 31;
    const KINDS: [u32; 6] = [RESERVES, TAKES_USED, TAKES_DEAD, STORES_NAME, TAKES_RESERVED, ONLY_ACTORS];
    let mut data = number(b"ANAM", count);
    for alias in 0..count {
        let is_for_several = once_in(random, 2);
        data.extend(number(if is_for_several { b"ALCS" } else { b"ALST" }, alias));
        if is_for_several {
            data.extend(field(b"ALMI", &[pick(random, &[0, 2, 5, 9])]));
            data.extend(number(b"ALST", alias));
        }
        data.extend(field(b"ALID", format!("Alias{alias}\0").as_bytes()));
        data.extend(number(b"FNAM", OPTIONAL | flags(random, &KINDS)));
        let kind = random.below(4);
        // Behind all others is one that they fill. What is made would get an entry for nobody there.
        if !is_for_several && kind != 0 && once_in(random, 2) {
            data.extend(number(b"ALFI", count));
        }
        match kind {
            0 => {
                let at = pick(random, &[PLAYER_ALIAS, 0, 1, IS_INSIDE, IS_INSIDE | 1]);
                data.extend([number(b"ALCO", BOTTLECAPS), number(b"ALCA", at), number(b"ALCL", 0)].concat());
            }
            1 => data.extend(number(b"ALCC", PLAYER_ALIAS)),
            // Without anything, only scripts could fill it.
            _ => data.extend(condition(random, 1)),
        }
        data.extend(condition(random, 2));
        data.extend(number(b"VTCK", 0));
        data.extend(field(b"ALED", &[]));
    }
    data.extend([number(b"ALCS", count), field(b"ALMI", &[0]), number(b"ALST", count)].concat());
    data.extend([number(b"FNAM", OPTIONAL | flags(random, &KINDS)), number(b"VTCK", 0), field(b"ALED", &[])].concat());
    data
}

fn quest(random: &mut Random, id: u32) -> Vec<u8> {
    const REPEATS_STAGES: u32 = 1 << 3;
    const RUNS_ONCE: u32 = 1 << 8;
    const MISCELLANEOUS: u8 = 6;
    let [low, high, ..] = flags(random, &[REPEATS_STAGES, RUNS_ONCE]).to_le_bytes();
    let (priority, kind) = (random.below(4) as u8 * 20, pick(random, &[0, 1, MISCELLANEOUS]));
    let mut data = field(b"DNAM", &[low, high, priority, 0, 0, 0, 0, 0, kind, 0, 0, 0]);
    if !once_in(random, 4) {
        data.extend(field(b"ENAM", &pick(random, &EVENTS)));
    }
    for variable in VARIABLES {
        if once_in(random, 2) {
            data.extend(number(b"QTGL", variable));
        }
    }
    data.extend(field(b"NEXT", &[]));
    data.extend(condition(random, 3));
    let count = 1 + random.below(5);
    data.extend([stages(random), objectives(random, count), aliases(random, count)].concat());
    record(b"QUST", 0, id, &data)
}

fn node(random: &mut Random, parent: u32, previous: Option<u32>) -> Vec<u8> {
    const RANDOM: u32 = 1;
    const ALL_BEFORE_REPEATING: u32 = 1 << 16;
    const SHARES_EVENT: u32 = 1 << 17;
    const COUNTS_QUESTS: u32 = 1 << 18;
    let mut data = number(b"PNAM", parent);
    data.extend(previous.map(|previous| number(b"SNAM", previous)).unwrap_or_default());
    data.extend(number(b"DNAM", flags(random, &[RANDOM, ALL_BEFORE_REPEATING, SHARES_EVENT, COUNTS_QUESTS])));
    data.extend(number(b"XNAM", pick(random, &[0, 0, 1, 3])));
    data
}

/// For each event a branch, and lists of quests below it.
fn story(random: &mut Random) -> Vec<u8> {
    const LISTS: u32 = 4;
    let mut records = Vec::new();
    for (event, letters) in (0..).zip(EVENTS) {
        records.extend(record(b"SMEN", 0, FIRST_EVENT + event, &field(b"ENAM", &letters)));
        records.extend(record(b"SMBN", 0, FIRST_BRANCH + event, &node(random, FIRST_EVENT + event, None)));
        for list in 0..LISTS {
            let id = FIRST_LIST + event * LISTS + list;
            let mut data = node(random, FIRST_BRANCH + event, (list > 0).then(|| id - 1));
            data.extend(number(b"MNAM", 1 + random.below(3)));
            if once_in(random, 3) {
                data.extend(field(b"HNAM", &(random.below(5) as f32).to_le_bytes()));
            }
            let count = 2 + random.below(8);
            data.extend(number(b"QNAM", count));
            for _ in 0..count {
                data.extend(number(b"NNAM", FIRST_QUEST + random.below(QUESTS)));
                if once_in(random, 2) {
                    data.extend(field(b"RNAM", &(random.below(50) as f32).to_le_bytes()));
                }
            }
            records.extend(record(b"SMQN", 0, id, &data));
        }
    }
    records
}

/// The bytes of the plugin.
pub fn plugin() -> Vec<u8> {
    const MASTER: u32 = 1;
    let random = &mut Random::new(2);
    let start = [1.0_f32.to_le_bytes(), 0_u32.to_le_bytes(), 0x1000_u32.to_le_bytes()];
    let start = [field(b"HEDR", start.as_flattened()), field(b"MAST", b"Fallout4.esm\0"), field(b"DATA", &[0; 8])];
    let mut records = record(b"TES4", MASTER, 0, &start.concat());
    (0..QUESTS).for_each(|number| records.extend(quest(random, FIRST_QUEST + number)));
    records.extend(story(random));
    records
}
