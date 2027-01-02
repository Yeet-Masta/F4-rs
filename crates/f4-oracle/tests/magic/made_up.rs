//! A plugin with magic that is made up, for what the owner's plugins do not have.

use f4_core::random::Random;

/// The first number of the forms of each kind.
const SKILLS: u32 = 0x1000;
const RESISTANCES: u32 = 0x1100;
const KEYWORDS: u32 = 0x1200;
const GLOBALS: u32 = 0x1300;
const DAMAGE_TYPES: u32 = 0x1400;
const PROJECTILES: u32 = 0x1500;
const EXPLOSIONS: u32 = 0x1600;
const EFFECTS: u32 = 0x2000;
const ITEMS: u32 = 0x4000;
const ADDICTIONS: u32 = 0x3000;
const LIGHTS: u32 = 0x1700;
const HAZARDS: u32 = 0x1800;
/// Nobody has a record. These are only the numbers of who is summoned.
const PEOPLE: u32 = 0x1900;
/// How many lights, hazards and people there are. Hazards have all combinations of two of their flags.
const ASSOCIATED_COUNT: u32 = 4;
/// The effect that the game itself makes. Plugins have a record for it too.
const USAGE_MONITOR: u32 = 0x14b;

/// How many effects there are, and how many of each kind of magic.
const COUNT: u32 = 500;
/// How many archetypes there are.
const ARCHETYPES: u32 = 50;
/// The number of the archetype that does damage.
const DAMAGE: u32 = 45;
/// The number of the archetype of which only the strongest counts, among those with the same keyword.
const STRONGEST: u32 = 34;
/// The numbers of archetypes that work with a light, a person, a hazard, a spell or an enchantment.
const LIGHT: u32 = 12;
const SUMMONS: u32 = 18;
const GUIDE: u32 = 25;
const CLOAK: u32 = 35;
const ENCHANTS: u32 = 39;
const SPAWNS_HAZARD: u32 = 40;
const KEYWORD_COUNT: u32 = 5;
const ADDICTION_COUNT: u32 = 10;
const VERSION: u16 = 131;

/// A field of a record.
pub fn field(tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
    [&tag[..], &u16::try_from(value.len()).unwrap().to_le_bytes(), value].concat()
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

/// One of several things.
fn one_of<T: Copy>(random: &mut Random, choices: &[T]) -> T {
    choices[random.below(choices.len() as u32) as usize]
}

/// A number for a strength, a cost or a time.
fn strength(random: &mut Random) -> u32 {
    let special = [0.0, 1.0, -1.0, 0.5, -20.0, 1e6, 3e9, 1e10, 1e19, -3e9];
    let value = if random.below(5) == 0 { one_of(random, &special) } else { random.between(0.0, 200.0) };
    value.to_bits()
}

/// An area or a duration.
fn whole(random: &mut Random) -> u32 {
    let special = [0, 1, u32::MAX, i32::MIN as u32, 0x0100_0001, 100_000];
    if random.below(5) == 0 { one_of(random, &special) } else { random.below(120) }
}

/// Some of these bits, and seldom some of all others.
fn bits(random: &mut Random, known: &[u32]) -> u32 {
    let some = known.iter().filter(|_| random.below(4) == 0).fold(0, |bits, bit| bits | 1 << bit);
    if random.below(10) == 0 { some | 1 << random.below(32) } else { some }
}

fn description(random: &mut Random) -> String {
    const PARTS: [&str; 30] = [
        "<mag>",
        "<dur>",
        "<area>",
        "<MAG>",
        "<Dur>",
        "<50>",
        "<mag.Cap>",
        "<word.Cap>",
        "<word.cap>",
        "<>",
        "<",
        ">",
        "<global=Price>",
        "<global=price>",
        "<Global=Much>",
        "<global=Nothing>",
        "<global>",
        "<global=Less>",
        "<global.Cap=Price>",
        "<global=Price.Cap>",
        "<word=x.Cap>",
        "<.Cap>",
        "<a<mag>",
        "$Text",
        "%Text",
        "é",
        " ",
        " points ",
        "<9.Cap>",
        "= . ",
    ];
    (0..random.below(6)).map(|_| one_of(random, &PARTS)).collect()
}

/// A field with a text.
pub fn text(tag: &[u8; 4], text: &str) -> Vec<u8> {
    field(tag, &[text.as_bytes(), &[0]].concat())
}

fn actor_values() -> Vec<Vec<u8>> {
    const SKILL: u32 = 2;
    const RESISTANCE: u32 = 4;
    let value = |id, kind: u32, flags: u32| {
        let name = text(b"EDID", &format!("Value{id:x}"));
        record(b"AVIF", id, &[name, field(b"AVFL", &numbers(&[flags])), field(b"NAM1", &numbers(&[kind]))])
    };
    // Bits 20 to 22 limit a value, 23 shows it in percent, 24 is for resistances in percent, 26 turns damage around.
    let skills = (0..8).map(|place| value(SKILLS + place, SKILL, place << 20));
    let others = (0..4).map(|place| value(SKILLS + 8 + place, 0, place << 23 | place << 26));
    let resistances = (0..4).map(|place| value(RESISTANCES + place, RESISTANCE, place << 24));
    skills.chain(others).chain(resistances).collect()
}

/// The number of an actor value that may protect from something, or 0.
fn resistance(random: &mut Random) -> u32 {
    const FIRST_BUILT_IN: u32 = 0x2e3;
    match random.below(4) {
        0 => 0,
        1 => RESISTANCES + random.below(4),
        _ => FIRST_BUILT_IN + random.below(9),
    }
}

fn keywords(random: &mut Random) -> Vec<Vec<u8>> {
    let keywords: Vec<_> = (0..random.below(3)).map(|_| KEYWORDS + random.below(KEYWORD_COUNT)).collect();
    vec![field(b"KSIZ", &numbers(&[keywords.len() as u32])), field(b"KWDA", &numbers(&keywords))]
}

fn effect(random: &mut Random, place: u32) -> Vec<u8> {
    // Each archetype comes often.
    let archetype = place % ARCHETYPES;
    let associated = match random.below(3) {
        _ if archetype == STRONGEST => KEYWORDS + place % 2,
        // The game does not look whether these are of the right type.
        _ if archetype == LIGHT => LIGHTS + place / ARCHETYPES % ASSOCIATED_COUNT,
        _ if [GUIDE, SPAWNS_HAZARD].contains(&archetype) => HAZARDS + place / ARCHETYPES % ASSOCIATED_COUNT,
        _ if archetype == SUMMONS => PEOPLE + place / ARCHETYPES % ASSOCIATED_COUNT,
        _ if archetype == CLOAK => ITEMS + place,
        _ if archetype == ENCHANTS => ITEMS + 0x1000 + place,
        0 => 0,
        // The game takes what a damaging effect works with for a kind of damage without looking.
        1 if archetype != DAMAGE => KEYWORDS + random.below(KEYWORD_COUNT),
        _ => DAMAGE_TYPES + random.below(4),
    };
    let value = |random: &mut Random| one_of(random, &[0, 0, 0x2bc, 0x2d4, 0x2f4, SKILLS, SKILLS + 9, SKILLS + 11]);
    let any_skill = SKILLS + random.below(8);
    let skill = one_of(random, &[0, 0x2d4, any_skill, SKILLS + 1, SKILLS + 7]);
    let mut data = vec![bits(random, &[0, 1, 2, 9, 10, 11, 15, 19, 20, 21, 22, 24]), strength(random)];
    data.extend([associated, skill, resistance(random), 0, 0, 0, 0, 0, 0, 0]);
    data.extend([strength(random), 0, 0, 0, archetype, value(random)]);
    let explosion = match place / ARCHETYPES % 4 {
        0 => 0,
        other => EXPLOSIONS + other - 1,
    };
    data.extend([one_of(random, &[0, PROJECTILES]), explosion, random.below(3), random.below(5), value(random)]);
    data.extend([0, 0, 0, strength(random)]);
    data.extend([0; 11]);
    let mut fields = vec![text(b"DNAM", &description(random))];
    fields.extend(keywords(random));
    fields.push(field(b"DATA", &numbers(&data)));
    record(b"MGEF", EFFECTS + place, &fields)
}

/// An explosion that goes off so much of somebody's height above their feet.
fn explosion((place, height): (u32, f32)) -> Vec<u8> {
    let mut data = [0; 21];
    data[11] = height.to_bits();
    record(b"EXPL", EXPLOSIONS + place, &[field(b"DATA", &numbers(&data))])
}

/// A hazard that takes its time, its size, both or neither from the magic that made it.
fn hazard(place: u32) -> Vec<u8> {
    let mut data = [0; 13];
    data[5] = (place & 1) << 1 | (place & 2) << 2;
    record(b"HAZD", HAZARDS + place, &[field(b"DNAM", &numbers(&data))])
}

fn usage_monitor() -> Vec<u8> {
    let mut data = [0; 38];
    // The flag of an effect whose changes are undone when it ends.
    data[0] = 2;
    // The archetype of scripts, which needs nothing. The game takes for granted that others have a value.
    data[16] = 1;
    record(b"MGEF", USAGE_MONITOR, &[text(b"DNAM", "Used <mag>"), field(b"DATA", &numbers(&data))])
}

/// What all kinds of magic have.
fn magic(random: &mut Random) -> Vec<Vec<u8>> {
    let mut fields = keywords(random);
    // Few effects, so that magic with just one kind of them is there too.
    for _ in 0..random.below(6) {
        let effect = match random.below(50) {
            // It does not exist.
            0 => EFFECTS + COUNT,
            1..5 => USAGE_MONITOR,
            _ => EFFECTS + random.below(COUNT),
        };
        fields.push(field(b"EFID", &numbers(&[effect])));
        fields.push(field(b"EFIT", &numbers(&[strength(random), whole(random), whole(random)])));
        if effect != EFFECTS + COUNT && effect % 4 == 0 {
            // Somebody has to be dead for it. The tests that need conditions answer them themselves.
            const IS_DEAD: u32 = 46;
            fields.push(field(b"CTDA", &numbers(&[0, 0, IS_DEAD, 0, 0, 0, 0, 0])));
        }
    }
    fields
}

fn cost(random: &mut Random) -> u32 {
    one_of(random, &[0, 1, 50, 100_000, u32::MAX, i32::MIN as u32, i32::MAX as u32])
}

fn spell(random: &mut Random, id: u32) -> Vec<u8> {
    let mut data = vec![cost(random), bits(random, &[0, 17, 19, 20, 21, 23]), random.below(14), strength(random)];
    data.extend([random.below(3), random.below(5), strength(random), strength(random), 0]);
    let fields = [magic(random), vec![field(b"SPIT", &numbers(&data))]].concat();
    record(b"SPEL", id, &fields)
}

fn enchantment(random: &mut Random, id: u32) -> Vec<u8> {
    let mut data = vec![cost(random), bits(random, &[0, 2]), random.below(3), 0, random.below(5)];
    data.extend([one_of(random, &[6, 6, 12, 12, 5]), strength(random), 0, 0]);
    let fields = [magic(random), vec![field(b"ENIT", &numbers(&data))]].concat();
    record(b"ENCH", id, &fields)
}

/// What a drug makes of somebody: it is always with them, and has no area. The first one claims to be an ability, which
/// the game does not give to anybody who gets addicted.
fn addiction(random: &mut Random, place: u32) -> Vec<u8> {
    const ABILITY: u32 = 4;
    const ADDICTION: u32 = 10;
    let mut fields = Vec::new();
    for _ in 0..1 + random.below(3) {
        fields.push(field(b"EFID", &numbers(&[EFFECTS + random.below(COUNT)])));
        fields.push(field(b"EFIT", &numbers(&[strength(random), 0, whole(random)])));
    }
    let kind = if place == 0 { ABILITY } else { ADDICTION };
    fields.push(field(b"SPIT", &numbers(&[0, 0, kind, 0, 0, 0, 0, 0, 0])));
    record(b"SPEL", ADDICTIONS + place, &fields)
}

fn ingestible(random: &mut Random, id: u32) -> Vec<u8> {
    let addiction = if random.below(2) == 0 { ADDICTIONS + random.below(ADDICTION_COUNT) } else { 0 };
    let chance = one_of(random, &[0, 0.1_f32.to_bits(), 0.25_f32.to_bits(), 1.0_f32.to_bits()]);
    let data = [cost(random), bits(random, &[0, 1, 16, 17]), addiction, chance, 0];
    record(b"ALCH", id, &[magic(random), vec![field(b"ENIT", &numbers(&data))]].concat())
}

fn ingredient(random: &mut Random, id: u32) -> Vec<u8> {
    let data = [cost(random), bits(random, &[0, 1])];
    record(b"INGR", id, &[magic(random), vec![field(b"ENIT", &numbers(&data))]].concat())
}

/// The plugin, which is always the same.
pub fn plugin() -> Vec<u8> {
    let random = &mut Random::new(1);
    let globals = [("Price", 12.9_f32), ("Much", 5e9), ("Less", -3.5)];
    let global = |(place, (name, value)): (usize, (&str, f32))| {
        record(b"GLOB", GLOBALS + place as u32, &[text(b"EDID", name), field(b"FLTV", &value.to_le_bytes())])
    };
    let keyword = |place| record(b"KYWD", KEYWORDS + place, &[text(b"EDID", &format!("Keyword{place}"))]);
    let damage_type =
        |place, resistance| record(b"DMGT", DAMAGE_TYPES + place, &[field(b"DNAM", &numbers(&[resistance, 0]))]);
    let damage_types: Vec<_> =
        [0, 0x2e5, 0x2eb, RESISTANCES].into_iter().zip(0..).map(|(value, at)| damage_type(at, value)).collect();
    let mut items = |tag, first, make: fn(&mut Random, u32) -> Vec<u8>| {
        group(tag, (first..first + COUNT).map(|id| make(random, id)).collect::<Vec<_>>())
    };
    let magic = [
        items(b"MGEF", 0, effect),
        items(b"SPEL", ITEMS, spell),
        items(b"ENCH", ITEMS + 0x1000, enchantment),
        items(b"ALCH", ITEMS + 0x2000, ingestible),
        items(b"INGR", ITEMS + 0x3000, ingredient),
    ];
    let addictions = (0..ADDICTION_COUNT).map(|place| addiction(random, place)).collect::<Vec<_>>();
    let head = record(b"TES4", 0, &[field(b"HEDR", &numbers(&[1.0_f32.to_bits(), 0, 0x800]))]);
    [
        head,
        group(b"AVIF", actor_values()),
        group(b"KYWD", (0..KEYWORD_COUNT).map(keyword)),
        group(b"GLOB", globals.into_iter().enumerate().map(global)),
        group(b"DMGT", damage_types),
        group(b"PROJ", [record(b"PROJ", PROJECTILES, &[])]),
        group(b"EXPL", (0..).zip([0.0, 0.3, 1.5]).map(explosion)),
        group(b"LIGH", (0..ASSOCIATED_COUNT).map(|place| record(b"LIGH", LIGHTS + place, &[]))),
        group(b"HAZD", (0..ASSOCIATED_COUNT).map(hazard)),
        group(b"MGEF", [usage_monitor()]),
        magic.concat(),
        group(b"SPEL", addictions),
    ]
    .concat()
}
