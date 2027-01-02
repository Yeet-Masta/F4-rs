//! A plugin with what the owner's do not have: odd slots, speeds of races for types that do not exist, and the like.

use f4_core::random::Random;
use f4_formats::plugin::{self, Item, Tag};
use f4_forms::{FormType, body::BodyParts, combat::EquipSlot, load_order::Plugin, movement::MovementType, race::Race};

/// How many forms of each type are made up.
const COUNT: u32 = 60;
/// The number of a form that does not exist, in the first plugin.
const MISSING: u32 = 0xff_fff0;

fn field(tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
    [&tag[..], &u16::try_from(value.len()).unwrap().to_le_bytes(), value].concat()
}

fn numbers(tag: &[u8; 4], numbers: &[u32]) -> Vec<u8> {
    field(tag, numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>().as_slice())
}

/// A group of records. Some types have a few that are deleted.
fn group(tag: Tag, records: &[(u32, Vec<u8>)], has_deleted: bool) -> Vec<u8> {
    const IS_DELETED: u32 = 1 << 5;

    let records = records.iter().enumerate().flat_map(|(place, (id, data))| {
        // The last one is among them.
        let flags = if has_deleted && place % 7 == 3 { IS_DELETED } else { 0 };
        let head = [data.len() as u32, flags, *id, 0, 131];
        [&tag.0[..], head.map(u32::to_le_bytes).as_flattened(), data].concat()
    });
    let records: Vec<u8> = records.collect();
    let head = [24 + records.len() as u32, u32::from_le_bytes(tag.0), 0, 0, 0];
    [&b"GRUP"[..], head.map(u32::to_le_bytes).as_flattened(), &records].concat()
}

fn one<T: Copy>(random: &mut Random, all: &[T]) -> T {
    all[random.below(all.len() as u32) as usize]
}

/// The contents of the plugin. It comes after `plugins`, whose forms it uses.
pub fn contents(plugins: &[(Plugin, Vec<u8>)], random: &mut Random) -> Vec<u8> {
    let of_first = |wanted: &[u8; 4]| {
        let items = plugin::read(&plugins[0].1).unwrap().1.map(Result::unwrap);
        let groups = items.filter_map(|item| match item {
            Item::Group(group) if matches!(group.kind, plugin::GroupKind::Type(Tag(tag)) if tag == *wanted) => {
                Some(group)
            }
            _ => None,
        });
        let records = groups.flat_map(|group| group.items).map(Result::unwrap);
        records
            .filter_map(|item| if let Item::Record(record) = item { Some(record.id) } else { None })
            .collect::<Vec<_>>()
    };
    let own = (plugins.len() as u32) << 24 | 0x800;
    let [slots, movements, bodies, races] = [0, 1, 2, 3].map(|kind| own + kind * COUNT);
    let old_slots = of_first(b"EQUP");
    let old_movements = of_first(b"MOVT");
    // Conditions of limbs among them, a form of another type, and none.
    let values = [0x36c, 0x36d, 0x36e, 0x36f, 0x370, 0x371, 0x2d4, old_slots[0], MISSING, 0];

    let types = [b"VTYP", b"MATT", b"ARTO", b"TXST", b"SNDR", b"WEAP", b"RACE", b"QUST"];
    let any: Vec<_> = types.iter().map(|tag| of_first(tag)[0]).chain([MISSING]).collect();

    let slot = |place: u32, random: &mut Random| {
        // Only earlier ones, so that none is made of itself.
        let parents: Vec<_> = (0..random.below(4))
            .map(|_| match random.below(8) {
                0 => one(random, &old_slots),
                1 => MISSING,
                2 => old_movements[0],
                _ if place > 0 => slots + random.below(place),
                _ => 0,
            })
            .collect();
        [numbers(b"PNAM", &parents), numbers(b"DATA", &[random.below(8)]), numbers(b"ANAM", &[one(random, &values)])]
            .concat()
    };
    let speeds = |random: &mut Random| {
        numbers(b"SPED", &(0..28).map(|_| (random.below(900) as f32 / 4.0).to_bits()).collect::<Vec<_>>())
    };
    let movement = |place: u32, random: &mut Random| {
        // Few names, so that some are there twice, also in other cases.
        let name =
            one(random, &[&b"NPCDefault\0"[..], b"npcdefault\0", b"Made up\0", b"MADE UP\0", b"Other\0", b"Gone\0"]);
        let name = if place == COUNT - 1 { b"Gone\0" } else { name };
        [field(b"MNAM", name), speeds(random), numbers(b"JNAM", &[2.5_f32.to_bits()])].concat()
    };
    let body = |_: u32, random: &mut Random| {
        let part = |random: &mut Random| {
            let mut data = vec![0; 101];
            // The kind, and the condition after the health.
            data[65] = random.below(28) as u8;
            data[67..71].copy_from_slice(&one(random, &values).to_le_bytes());
            // The original wants all of these, in this order.
            let texts = |tags: &[&[u8; 4]]| tags.iter().flat_map(|tag| field(tag, b"Bone\0")).collect::<Vec<_>>();
            let first = [texts(&[b"BPTN", b"BPNN", b"BPNT"]), field(b"BPND", &data)].concat();
            [first, texts(&[b"NAM1", b"NAM4"]), field(b"NAM5", &[]), texts(&[b"ENAM", b"FNAM", b"DNAM"])].concat()
        };
        (0..=random.below(8)).flat_map(|_| part(random)).collect()
    };
    let race = |_: u32, random: &mut Random| {
        let movement = |random: &mut Random| match random.below(6) {
            0 => MISSING,
            1 => old_slots[0],
            2 => one(random, &old_movements),
            _ => movements + random.below(COUNT),
        };
        let mut data = race_numbers(random);
        for tag in [b"WKMV", b"SWMV", b"FLMV", b"SNMV"] {
            if random.below(3) > 0 {
                data.extend(numbers(tag, &[movement(random)]));
            }
        }
        // Twice for some types, of which the first counts.
        for _ in 0..random.below(9) {
            let few = [movements, movements + 1, movements + 2, MISSING, old_slots[0], movement(random)];
            data.extend(numbers(b"MTYP", &[one(random, &few)]));
            data.extend(speeds(random));
        }
        if random.below(3) > 0 {
            data.extend(numbers(b"GNAM", &[one(random, &[bodies + 1, bodies + 2, MISSING, old_slots[0]])]));
        }
        data.extend(numbers(b"VNAM", &[random.number()]));
        for _ in 0..random.below(5) {
            data.extend(numbers(b"QNAM", &[one(random, &[slots, slots + 1, old_slots[1], MISSING, old_movements[0]])]));
            data.extend(field(b"ZNAM", b"Bone\0"));
        }
        // Forms of all types that races link to, so that most are of a wrong one.
        for tag in [b"VTCK", b"NAM4", b"NAM7", b"CNAM", b"NAM2", b"ONAM", b"LNAM", b"UNWP", b"NAM8", b"RNAM", b"QSTI"] {
            let count = if tag == b"VTCK" { 2 } else { 1 };
            data.extend(numbers(tag, &[(); 2].map(|()| one(random, &any))[..count]));
        }
        data.extend(numbers(b"RBPC", &[(); 32].map(|()| one(random, &values))));
        data.extend(files(random));
        data.extend(face(random));
        data.extend(bones(random));
        data
    };
    let all = |first: u32, make: &dyn Fn(u32, &mut Random) -> Vec<u8>, random: &mut Random| {
        (0..COUNT).map(|place| (first + place, make(place, random))).collect::<Vec<_>>()
    };
    [
        [&b"TES4"[..], &[0; 20]].concat(),
        group(EquipSlot::TAG, &all(slots, &slot, random), false),
        group(MovementType::TAG, &all(movements, &movement, random), true),
        group(BodyParts::TAG, &all(bodies, &body, random), false),
        group(Race::TAG, &all(races, &race, random), false),
    ]
    .concat()
}

/// `PRPS`, which the original needs, and `DATA` with any flags.
fn race_numbers(random: &mut Random) -> Vec<u8> {
    let mut data = vec![0; 200];
    // Races that can change faces would read files.
    let flags = random.number() & !2;
    data[32..36].copy_from_slice(&flags.to_le_bytes());
    data[88..92].copy_from_slice(&random.number().to_le_bytes());
    [field(b"PRPS", &[0; 8]), field(b"DATA", &data)].concat()
}

/// Files with skeletons and movements for none, one or both sexes.
fn files(random: &mut Random) -> Vec<u8> {
    let mut data = Vec::new();
    for sex in [b"MNAM", b"FNAM"] {
        data.extend(field(sex, &[]));
        if random.below(3) > 0 {
            data.extend(field(b"ANAM", one(random, &[&b"Actors\\A\\Skeleton.nif\0"[..], b"B.nif\0", b"\0"])));
        }
    }
    data.extend(field(b"NAM3", &[]));
    for sex in [b"MNAM", b"FNAM"] {
        data.extend(field(sex, &[]));
        let paths =
            [&b"Actors\\A\\Project.hkx\0"[..], b"Actors/B/Two.Dots.hkx\0", b"C\\.hkx\0", b"None\0", b"D\\\0", b"\0"];
        if random.below(5) > 0 {
            data.extend(field(b"MODL", one(random, &paths)));
        }
    }
    data
}

/// Changes of the face with few numbers, so that some are there twice and for both sexes.
fn face(random: &mut Random) -> Vec<u8> {
    let mut data = Vec::new();
    for id in 0..random.below(5) {
        data.extend(numbers(b"MSID", &[id]));
        data.extend([field(b"MSM0", b"Down\0"), field(b"MSM1", b"Up\0")].concat());
    }
    data.extend(field(b"NAM0", &[]));
    for sex in [b"MNAM", b"FNAM"] {
        data.extend(field(sex, &[]));
        for group in 0..random.below(4) {
            data.extend(field(b"MPGN", &[b'A' + group as u8, 0]));
            for _ in 0..random.below(4) {
                data.extend(numbers(b"MPPI", &[random.below(9)]));
                data.extend([field(b"MPPN", b"Name\0"), field(b"MPPM", b"Shape\0")].concat());
            }
            data.extend(numbers(b"MPGS", &[random.below(6), random.below(6)]));
        }
        for _ in 0..random.below(4) {
            data.extend(numbers(b"FMRI", &[random.below(9)]));
            data.extend(field(b"FMRN", one(random, &[&b"Nose\0"[..], b"NOSE\0", b"Chin\0"])));
        }
    }
    data
}

/// How bones differ, for some bones of none, one or both sexes.
fn bones(random: &mut Random) -> Vec<u8> {
    let mut data = Vec::new();
    for sex in 0..2 {
        for (tag, count) in [(b"BSMP", 9), (b"BMMP", 4)] {
            if random.below(2) == 0 {
                continue;
            }
            data.extend(numbers(tag, &[sex]));
            for name in [&b"Head\0"[..], b"Arm\0", b"HEAD\0"].into_iter().take(random.below(4) as usize) {
                data.extend(field(b"BSMB", name));
                let values: Vec<_> = (0..count).map(|_| (random.below(99) as f32).to_bits()).collect();
                data.extend(numbers(b"BSMS", &values));
            }
        }
    }
    data
}
