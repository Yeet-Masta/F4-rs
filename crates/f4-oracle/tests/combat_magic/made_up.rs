//! A plugin with the magic that fights know how to use, which the owner's plugins have little of.

use f4_core::random::Random;
use f4_forms::magic::Archetype;

/// The first number of the forms of each kind.
const RESISTANCE: u32 = 0x1000;
const SKILL: u32 = 0x1001;
const PROJECTILES: u32 = 0x1100;
/// Nobody has the records of these. The tests give them a height.
const EXPLOSIONS: u32 = 0x1200;
const EFFECTS: u32 = 0x2000;
const ITEMS: u32 = 0x4000;

/// How often each kind of effect is there, each time with other numbers.
const VARIANTS: u32 = 8;
/// How many of each kind of magic there are.
const COUNT: u32 = 600;
const VERSION: u16 = 131;

/// Actor values of the game, and one that fights do not know.
mod value {
    pub const CONFIDENCE: u32 = 0x2bd;
    pub const HEALTH: u32 = 0x2d4;
    pub const ACTION_POINTS: u32 = 0x2d5;
    pub const STAMINA: u32 = 0x2d6;
    pub const DAMAGE_RESISTANCE: u32 = 0x2e3;
    pub const PARALYSIS: u32 = 0x2f2;
    pub const INVISIBILITY: u32 = 0x2f3;
    pub const WARD_POWER: u32 = 0x2fc;
    pub const ANOTHER: u32 = 0x2be;
}

/// The kinds of effects that fights know, and the actor value of each.
const KINDS: [(Archetype, u32); 23] = [
    (Archetype::ValueModifier, value::HEALTH),
    (Archetype::ValueModifier, value::ACTION_POINTS),
    (Archetype::ValueModifier, value::STAMINA),
    (Archetype::ValueModifier, value::WARD_POWER),
    (Archetype::ValueModifier, value::DAMAGE_RESISTANCE),
    (Archetype::DualValueModifier, value::HEALTH),
    (Archetype::AccumulatingMagnitude, value::HEALTH),
    (Archetype::Absorb, value::ACTION_POINTS),
    (Archetype::PeakValueModifier, value::WARD_POWER),
    (Archetype::Stimpak, value::HEALTH),
    (Archetype::Stagger, 0),
    (Archetype::Disarm, 0),
    (Archetype::CommandSummoned, 0),
    (Archetype::Banish, value::CONFIDENCE),
    (Archetype::TurnUndead, value::CONFIDENCE),
    (Archetype::Paralyze, value::PARALYSIS),
    (Archetype::Script, 0),
    (Archetype::SummonCreature, 0),
    (Archetype::Cloak, 0),
    (Archetype::Light, 0),
    (Archetype::Invisibility, value::INVISIBILITY),
    (Archetype::Chameleon, value::INVISIBILITY),
    (Archetype::BoundWeapon, 0),
];
/// Those that wake the dead, and some that fights do not know.
const OTHERS: [(Archetype, u32); 4] = [
    (Archetype::Reanimate, 0),
    (Archetype::PermanentReanimate, 0),
    (Archetype::ValueModifier, value::ANOTHER),
    (Archetype::Telekinesis, 0),
];

/// A field of a record.
pub fn field(tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
    [&tag[..], &u16::try_from(value.len()).unwrap().to_le_bytes(), value].concat()
}

/// A field with a text.
pub fn text(tag: &[u8; 4], text: &str) -> Vec<u8> {
    field(tag, &[text.as_bytes(), &[0]].concat())
}

fn numbers(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn record(tag: &[u8; 4], id: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let data = fields.concat();
    [&tag[..], &numbers(&[data.len() as u32, 0, id, 0, u32::from(VERSION)]), &data].concat()
}

fn group(tag: &[u8; 4], records: impl IntoIterator<Item = Vec<u8>>) -> Vec<u8> {
    let records: Vec<u8> = records.into_iter().flatten().collect();
    [b"GRUP", &(records.len() as u32 + 24).to_le_bytes()[..], tag, &[0; 12], &records].concat()
}

fn pick<T: Copy>(random: &mut Random, choices: &[T]) -> T {
    choices[random.below(choices.len() as u32) as usize]
}

/// A whole number that is often 0 or 1.
fn small(random: &mut Random) -> u32 {
    pick(random, &[0, 0, 1, 2, 10, 15, 16, 30, 31, 100])
}

fn strength(random: &mut Random) -> u32 {
    let strange = [0.0, 1.0, -3.0];
    (if random.below(6) == 0 { pick(random, &strange) } else { random.between(0.0, 60.0) }).to_bits()
}

/// The number of the archetype in records.
fn number(archetype: Archetype) -> u32 {
    archetype as u32
}

fn effect(random: &mut Random, place: u32, (archetype, value): (Archetype, u32)) -> Vec<u8> {
    const NO_DURATION: u32 = 1 << 9;
    const NO_MAGNITUDE: u32 = 1 << 10;
    const NO_AREA: u32 = 1 << 11;

    let mut flags = random.below(2);
    for flag in [NO_DURATION, NO_MAGNITUDE, NO_AREA] {
        flags |= if random.below(8) == 0 { flag } else { 0 };
    }
    let fades = random.below(3) == 0;
    let taper = [random.between(0.0, 2.0).to_bits(), if fades { random.between(0.0, 9.0).to_bits() } else { 0 }];
    // A projectile stands for a weapon out of nothing as well: only its number matters.
    let associated = if random.below(4) == 0 { 0 } else { PROJECTILES + random.below(3) };
    let skill = pick(random, &[0, 0, SKILL]);
    let resistance = pick(random, &[0, RESISTANCE, 0x2e5]);
    let all_values = KINDS.map(|(_, value)| value);
    let second = if random.below(3) == 0 { pick(random, &all_values) } else { 0 };
    let weight = random.between(0.0, 2.0).to_bits();
    let mut data = vec![flags, random.between(0.0, 3.0).to_bits(), associated, skill, resistance, 0, 0, taper[0]];
    data.extend([0, 0, random.below(60), 0, 0, 0, taper[1], weight, number(archetype), value]);
    let projectile = if random.below(4) == 0 { 0 } else { PROJECTILES + random.below(3) };
    // Most are for the caster or for one target, as magic that wakes the dead is.
    let delivery = pick(random, &[0, 0, 3, 3, 2, 1, 4]);
    let explosion = if random.below(3) == 0 { 0 } else { EXPLOSIONS + random.below(3) };
    data.extend([projectile, explosion, random.below(3), delivery, second]);
    data.extend([0; 13]);
    data.extend([strength(random), random.between(0.0, 20.0).to_bits()]);
    record(b"MGEF", EFFECTS + place, &[field(b"DATA", &numbers(&data))])
}

fn magic(random: &mut Random) -> Vec<Vec<u8>> {
    let count = (KINDS.len() + OTHERS.len()) as u32 * VARIANTS;
    let mut fields = Vec::new();
    for _ in 0..1 + random.below(3) {
        fields.push(field(b"EFID", &numbers(&[EFFECTS + random.below(count)])));
        fields.push(field(b"EFIT", &numbers(&[strength(random), small(random), small(random)])));
    }
    fields
}

/// Spells and the like work once or as long as they are held, and mostly for the caster or what they aim at.
fn ways(random: &mut Random) -> [u32; 2] {
    [pick(random, &[1, 1, 2]), pick(random, &[0, 0, 0, 2, 2, 3, 1, 4])]
}

fn flags(random: &mut Random) -> u32 {
    /// Costs what the record says, is cast at once, and goes through walls.
    const KNOWN: [u32; 3] = [1, 1 << 18, 1 << 19];
    KNOWN.iter().filter(|_| random.below(4) == 0).sum()
}

fn spell(random: &mut Random, id: u32) -> Vec<u8> {
    let [casting, delivery] = ways(random);
    let charge = random.between(0.0, 2.0).to_bits();
    let data = [random.below(50), flags(random), 0, charge, casting, delivery, 0, 0, 0];
    record(b"SPEL", id, &[magic(random), vec![field(b"SPIT", &numbers(&data))]].concat())
}

fn enchantment(random: &mut Random, id: u32) -> Vec<u8> {
    const FOR_STAFFS: u32 = 12;
    let [casting, delivery] = ways(random);
    let charge = random.between(0.0, 2.0).to_bits();
    let data = [random.below(50), flags(random), casting, 0, delivery, FOR_STAFFS, charge, 0, 0];
    record(b"ENCH", id, &[magic(random), vec![field(b"ENIT", &numbers(&data))]].concat())
}

fn potion(random: &mut Random, id: u32) -> Vec<u8> {
    let data = [random.below(50), flags(random) & 1, 0, 0, 0];
    record(b"ALCH", id, &[magic(random), vec![field(b"ENIT", &numbers(&data))]].concat())
}

/// The plugin, which is always the same.
pub fn plugin() -> Vec<u8> {
    let random = &mut Random::new(7);
    let value = |id, kind: u32| {
        let name = text(b"EDID", &format!("Value{id:x}"));
        record(b"AVIF", id, &[name, field(b"AVFL", &numbers(&[0])), field(b"NAM1", &numbers(&[kind]))])
    };
    let kinds = KINDS.into_iter().chain(OTHERS);
    let effects = kinds.flat_map(|kind| (0..VARIANTS).map(move |_| kind)).zip(0..);
    let effects: Vec<_> = effects.map(|(kind, place)| effect(random, place, kind)).collect();
    let mut items = |tag, first, make: fn(&mut Random, u32) -> Vec<u8>| {
        group(tag, (first..first + COUNT).map(|id| make(random, id)).collect::<Vec<_>>())
    };
    let magic = [
        items(b"SPEL", ITEMS, spell),
        items(b"ENCH", ITEMS + 0x1000, enchantment),
        items(b"ALCH", ITEMS + 0x2000, potion),
    ];
    [
        record(b"TES4", 0, &[field(b"HEDR", &numbers(&[1.0_f32.to_bits(), 0, 0x800]))]),
        group(b"AVIF", [value(RESISTANCE, 4), value(SKILL, 2)]),
        group(b"PROJ", (0..3).map(|place| record(b"PROJ", PROJECTILES + place, &[]))),
        group(b"MGEF", effects),
        magic.concat(),
    ]
    .concat()
}
