//! What both sides see: the same people, and the same answer to each question, which follows from a seed.

use std::{
    collections::HashMap,
    fmt::Debug,
    hash::{Hash, Hasher},
    sync::{LazyLock, Mutex, PoisonError},
};

use f4_ai::combat::{
    magic::{KnownEffect, KnownMagic, Progress, Source, With},
    weapons::magic::Vessel,
};
use f4_forms::{
    FormId, Link,
    magic::{Delivery, MagicEffect},
};
use f4_gameplay::magic::{Costs, MagicItem, Source as Record, Traits};
use f4_world::ActorKey;
use glam::Vec3;
use proptest::test_runner::Config;
use slotmap::{Key, KeyData};

use super::{original::write, stage::Object};
use crate::world::World;

/// How many people there are. The first one is the fighter.
pub const PEOPLE: usize = 6;
/// The fighter.
pub const ME: usize = 0;

/// Runs as many cases, or as many as `PROPTEST_CASES` says.
pub fn cases(count: u32) -> Config {
    let cases = std::env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(count);
    Config { failure_persistence: None, cases, ..Config::default() }
}

/// The key of somebody by their place.
pub fn person(place: usize) -> ActorKey {
    KeyData::from_ffi(1 << 32 | (place as u64 + 1)).into()
}

/// The place of somebody.
pub fn place_of(person: ActorKey) -> usize {
    (person.data().as_ffi() as u32 - 1) as usize
}

/// The number that somebody has in saves: one that the game itself gives.
pub fn number_of(place: usize) -> FormId {
    FormId(0xff00_0800 + place as u32)
}

/// Who has such a number.
pub fn who_has_number(id: FormId) -> Option<usize> {
    (0..PEOPLE).find(|&place| number_of(place) == id)
}

/// How far up an explosion happens, which its record would say.
pub fn height_of(explosion: FormId) -> f32 {
    (explosion.0 % 5) as f32 * 0.25
}

/// The magic of both plugins.
pub struct Book {
    pub world: &'static World,
    pub items: HashMap<FormId, MagicItem<'static>>,
    /// The numbers of all of it, in order.
    pub all: Vec<FormId>,
    spells: Vec<FormId>,
    /// Spells that fly at somebody and hurt them.
    attacks: Vec<FormId>,
    enchantments: Vec<FormId>,
    potions: Vec<FormId>,
    /// Where the game has magic and other forms, and which form is where.
    addresses: HashMap<FormId, usize>,
    numbers: HashMap<usize, FormId>,
    costs: Costs,
}

impl Book {
    fn new(world: &'static World) -> Self {
        let forms = &world.forms;
        let mut addresses = HashMap::new();
        macro_rules! add {
            ($($list:ident),*) => { $(for form in forms.$list.iter() { addresses.insert(form.id, world.theirs(form)); })* };
        }
        add!(spells, enchantments, ingestibles, magic_effects, projectiles, actor_values);
        let mut items = HashMap::new();
        items.extend(forms.spells.iter().map(|form| (form.id, MagicItem::new(&form.data, forms))));
        items.extend(forms.enchantments.iter().map(|form| (form.id, MagicItem::new(&form.data, forms))));
        items.extend(forms.ingestibles.iter().map(|form| (form.id, MagicItem::new(&form.data, forms))));
        let mut all: Vec<_> = items.iter().filter(|(_, item)| !item.effects.is_empty()).map(|(&id, _)| id).collect();
        all.sort_unstable();
        // Nobody reads the records of explosions here. So each effect gets one with nothing but a height.
        for form in forms.magic_effects.iter() {
            const EXPLOSION: usize = 0x70 + 0x78;
            const HEIGHT: usize = 0xd8 + 0x58;
            if let Some(explosion) = form.data.explosion {
                let mut place = Object::new(HEIGHT + 16);
                place.set(HEIGHT, height_of(explosion.id));
                write(addresses[&form.id], EXPLOSION, place.address());
                std::mem::forget(place);
            }
        }
        let numbers = addresses.iter().map(|(&id, &address)| (address, id)).collect();
        let of = |is_kind: fn(&Record<'_>) -> bool| {
            all.iter().copied().filter(|id| is_kind(&items[id].source)).collect::<Vec<_>>()
        };
        let spells = of(|source| matches!(source, Record::Spell(_)));
        let enchantments = of(|source| matches!(source, Record::Enchantment(_)));
        let potions = of(|source| matches!(source, Record::Ingestible(_)));
        let costs = Costs::default();
        let is_attack = |id: &FormId| {
            let item = &items[id];
            let flies = item.delivery() == Some(Delivery::Aimed) && item.main_effect(&costs).is_some();
            flies && item.effects.iter().any(|effect| effect.base.data.flags & MagicEffect::IS_HOSTILE != 0)
        };
        let attacks = spells.iter().copied().filter(is_attack).collect();
        Self { world, items, all, spells, attacks, enchantments, potions, addresses, numbers, costs }
    }

    /// The owner's plugins.
    pub fn real() -> &'static Self {
        static BOOK: LazyLock<Book> = LazyLock::new(|| Book::new(World::real()));
        &BOOK
    }

    /// Magic that is made up.
    pub fn made_up() -> &'static Self {
        static BOOK: LazyLock<Book> = LazyLock::new(|| Book::new(World::made_up()));
        &BOOK
    }

    /// Where the game has a form.
    pub fn address(&self, id: FormId) -> usize {
        self.addresses[&id]
    }

    /// The number of the form at an address.
    pub fn number(&self, address: usize) -> FormId {
        if address == 0 { FormId(0) } else { *self.numbers.get(&address).expect("the address of a form") }
    }

    /// Whether one of its effects counts more than the others. That has to cost something.
    pub fn has_main_effect(&self, magic: FormId) -> bool {
        self.items[&magic].main_effect(&self.costs).is_some()
    }

    /// The magic that can be in something. Nobody has records of scrolls any more, so enchantments stand for them.
    pub fn magic_for(&self, vessel: Vessel) -> &[FormId] {
        match vessel {
            Vessel::Spell => &self.spells,
            Vessel::Staff | Vessel::Scroll => &self.enchantments,
            Vessel::Potion => &self.potions,
        }
    }

    /// The record of an effect of some magic.
    pub fn effect(&self, magic: FormId, place: usize) -> FormId {
        self.items[&magic].effects[place].base.id
    }

    /// What `f4_gameplay` knows of some magic, as fights want it.
    pub fn known(&self, id: FormId) -> KnownMagic<'static> {
        const IS_INSTANT: u32 = 1 << 18;

        let item = &self.items[&id];
        let flags = match item.source {
            Record::Spell(spell) => spell.flags,
            Record::Enchantment(enchantment) => enchantment.flags,
            Record::Ingestible(potion) => potion.flags,
            Record::Ingredient(ingredient) => ingredient.flags,
        };
        let effects = item.effects.iter().map(|effect| KnownEffect {
            base: &effect.base.data,
            changes_value: effect.nature().is_some_and(|nature| nature.traits.contains(Traits::CHANGES_VALUE)),
            value: effect.value.map(|value| Link::new(value.id)),
            second_value: effect.second_value.map(|value| Link::new(value.id)),
            resistance: effect.resistance.map(|value| Link::new(value.id)),
            magnitude: effect.magnitude(),
            area: effect.area(),
            duration: effect.duration(),
            cost: effect.cost(&self.costs, None),
        });
        KnownMagic {
            form: Link::new(id),
            casting: item.casting(),
            delivery: item.delivery(),
            charge_seconds: item.charge_seconds(),
            is_instant: flags & IS_INSTANT != 0,
            ignores_walls: item.ignores_walls(),
            projectile: item.main_effect(&self.costs).and_then(|effect| effect.base.data.projectile),
            effects: effects.collect(),
        }
    }
}

/// Chance that follows from what was hashed. A test asks for it some hundred times in each step, so it has to be fast
/// without optimization as well.
struct Dice(u64);

impl Hasher for Dice {
    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..part.len()].copy_from_slice(part);
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(word)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

impl Dice {
    /// SplitMix64.
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ mixed >> 31
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1 << 24) as f32
    }

    fn below(&mut self, limit: u32) -> u32 {
        (self.next() % u64::from(limit)) as u32
    }

    fn between(&mut self, least: f32, most: f32) -> f32 {
        least + self.unit() * (most - least)
    }
}

/// What both sides see.
pub struct Scene {
    pub book: &'static Book,
    seed: u32,
    /// Answers change with each step.
    pub step: u32,
    /// Whom the fighter fights.
    pub target: Option<usize>,
    /// Who is the player.
    pub player: usize,
    pub is_fleeing: bool,
    /// From which sources the fighter has begun to cast in this moment.
    pub begun: [bool; 4],
    /// What is done, and questions that come with numbers.
    pub log: Vec<String>,
}

static SCENE: Mutex<Option<Scene>> = Mutex::new(None);

/// Does something with the scene.
pub fn scene<R>(action: impl FnOnce(&mut Scene) -> R) -> R {
    action(SCENE.lock().unwrap_or_else(PoisonError::into_inner).as_mut().expect("there is a scene"))
}

/// What is done once.
pub fn note(what: impl Debug) {
    scene(|scene| scene.log.push(format!("{what:?}")));
}

/// What was done since the last time.
pub fn take_log() -> Vec<String> {
    scene(|scene| std::mem::take(&mut scene.log))
}

impl Scene {
    /// Puts up a scene for everybody to see.
    pub fn begin(book: &'static Book, seed: u32) {
        let mut this = Self {
            book,
            seed,
            step: 0,
            target: None,
            player: 1,
            is_fleeing: false,
            begun: [false; 4],
            log: Vec::new(),
        };
        let mut random = this.dice("cast");
        this.player = random.below(PEOPLE as u32) as usize;
        this.turn(0);
        *SCENE.lock().unwrap_or_else(PoisonError::into_inner) = Some(this);
    }

    /// Goes on to the next moment.
    pub fn turn(&mut self, step: u32) {
        self.step = step;
        self.begun = [false; 4];
        let mut random = self.dice("turn");
        self.target = (random.below(12) != 0).then_some(1);
        self.is_fleeing = random.below(6) == 0;
    }

    fn dice(&self, key: impl Hash) -> Dice {
        let mut hasher = Dice(0);
        (self.seed, self.step).hash(&mut hasher);
        key.hash(&mut hasher);
        hasher
    }

    fn dice_for_all(&self, key: impl Hash) -> Dice {
        let mut hasher = Dice(0);
        self.seed.hash(&mut hasher);
        key.hash(&mut hasher);
        hasher
    }

    /// Yes as often as `part` says.
    pub fn yes(&self, question: &str, part: f32, about: impl Hash) -> bool {
        self.dice((question, about)).unit() < part
    }

    /// A number.
    pub fn number(&self, question: &str, [least, most]: [f32; 2], about: impl Hash) -> f32 {
        self.dice((question, about)).between(least, most)
    }

    /// One of some things.
    pub fn one<T: Copy>(&self, question: &str, all: &[T], about: impl Hash) -> T {
        all[self.dice((question, about)).below(all.len() as u32) as usize]
    }

    /// How often nothing keeps the fighter from using magic. Otherwise most cases would end at the first question.
    const MOSTLY: f32 = 0.85;

    pub fn suits(&self, effect: FormId, target: Option<usize>, part: u32) -> bool {
        // Nobody at all can be asked about, too.
        self.yes("suits", Self::MOSTLY, (effect.0, target.unwrap_or(99), part))
    }

    pub fn is_under(&self, person: usize) -> bool {
        self.yes("under", 1.0 - Self::MOSTLY, person)
    }

    pub fn cost(&self, magic: FormId) -> f32 {
        self.price("cost", [-5.0, 60.0], &[Self::COST], magic.0)
    }

    /// What the magic costs that the fighter casts right now.
    pub fn cost_now(&self, source: usize) -> f32 {
        self.price("cost now", [0.0, 50.0], &[Self::COST], source)
    }

    /// What magic often costs, and how many times that is what both hands need.
    const COST: f32 = 20.0;
    pub const FOR_BOTH: f32 = 2.5;

    /// A number that is often one of some others, so that somebody now and then has exactly what something costs.
    fn price(&self, question: &str, range: [f32; 2], exact: &[f32], about: impl Hash + Copy) -> f32 {
        let is_exact = self.yes("exact", 0.4, (question, about));
        if is_exact { self.one(question, exact, about) } else { self.number(question, range, about) }
    }

    /// The actor value from which magic is paid, and whether it is the charge of something.
    pub fn purse(&self, magic: FormId, source: u32) -> Option<FormId> {
        const VALUES: [u32; 3] = [0x2d5, 0x2d6, 0x2f4];
        self.one("purse", &[None, Some(VALUES[0]), Some(VALUES[1]), Some(VALUES[2])], (magic.0, source)).map(FormId)
    }

    pub fn is_paid_while_held(&self, magic: FormId) -> bool {
        self.yes("held", 0.5, magic.0)
    }

    pub fn let_through(&self, person: usize, magic: FormId, effect: FormId) -> f32 {
        self.number("resists", [-0.2, 1.2], (person, magic.0, effect.0))
    }

    pub fn value(&self, person: usize, value: FormId) -> f32 {
        self.price("value", [0.0, 90.0], &[Self::COST, Self::COST * Self::FOR_BOTH], (person, value.0))
    }

    pub fn part(&self, person: usize, value: FormId) -> f32 {
        // These are the limits of wards and of what is worth to be taken away.
        self.one("part", &[0.0, 0.2, 0.21, 0.25, 0.4, 0.5, 0.51, 0.8, 1.0], (person, value.0))
    }

    pub fn base_value(&self, person: usize, value: FormId) -> f32 {
        self.number("base", [0.0, 150.0], (person, value.0))
    }

    /// How much the fighter attacks and protects themselves.
    pub fn temper(&self) -> [f32; 2] {
        ["offense", "defense"].map(|what| self.number(what, [0.0, 1.0], ()))
    }

    pub fn place(&self, person: usize) -> Vec3 {
        let mut random = self.dice_for_all(("place", person));
        Vec3::from_array([(); 3].map(|()| random.between(-500.0, 500.0)))
    }

    /// The square of a distance that is often near one of the limits.
    pub fn distance_squared(&self, about: impl Hash) -> f32 {
        let distance = self.number("distance", [0.0, 1600.0], about);
        distance * distance
    }

    pub fn extents(&self, one: usize, other: usize) -> f32 {
        self.number("extents", [10.0, 120.0], (one, other))
    }

    pub fn faces(&self, person: usize, place: Vec3, cone: f32) -> bool {
        self.yes("faces", 0.8, (person, bits(place), cone.to_bits()))
    }

    pub fn aims(&self, person: usize, arc: f32) -> bool {
        self.yes("aims", 0.7, (person, arc.to_bits()))
    }

    pub fn range(&self, attacker: usize, victim: usize, with: With) -> f32 {
        let is_none = self.yes("unarmed", 0.2, (attacker, victim, with));
        if is_none { 0.0 } else { self.number("range", [50.0, 1500.0], (attacker, victim, with)) }
    }

    pub fn wanted_range(&self, attacker: usize, victim: usize) -> f32 {
        self.number("wanted", [50.0, 2500.0], (attacker, victim))
    }

    pub fn is_in_range(&self, attacker: usize, victim: usize, margin: f32) -> bool {
        self.yes("in range", 0.8, (attacker, victim, margin.to_bits()))
    }

    pub fn flight_range(&self, projectile: FormId) -> f32 {
        self.number("flight", [0.0, 1600.0], projectile.0)
    }

    /// A question about somebody.
    pub fn is(&self, question: &str, person: usize) -> bool {
        self.yes(question, 0.4, person)
    }

    /// How alive somebody is, as the number that saves have.
    pub fn life(&self, person: usize) -> u32 {
        self.one("life", &[0, 2, 2, 2, 4, 8], person)
    }

    pub fn level(&self, person: usize) -> u16 {
        self.one("level", &[0, 1, 5, 5, 20], person)
    }

    pub fn height(&self, person: usize) -> f32 {
        self.number("height", [50.0, 150.0], person)
    }

    /// The stage of the blow, of which there are seven.
    pub fn blow(&self, person: usize) -> u32 {
        self.one("blow", &[0, 1, 1, 2, 5], person)
    }

    /// The stages of what somebody holds.
    pub fn attack_stages(&self, person: usize) -> Vec<u32> {
        const STAGES: [u32; 14] = [0, 0, 1, 6, 7, 8, 9, 11, 12, 14, 15, 16, 17, 10];
        (0..self.one("arms", &[0, 1, 2], person)).map(|at| self.one("stage", &STAGES, (person, at))).collect()
    }

    /// Whom somebody fights.
    pub fn target_of(&self, person: usize) -> Option<usize> {
        self.one("fights", &[Some(ME), Some(ME), None, Some(3)], person)
    }

    /// People in some order.
    fn people(&self, question: &str) -> Vec<usize> {
        (0..PEOPLE).filter(|&person| self.yes(question, 0.6, person)).collect()
    }

    pub fn opponents(&self) -> Vec<usize> {
        self.people("opponents")
    }

    /// Those near the player. The player is never among them.
    pub fn neighbors(&self) -> Vec<usize> {
        self.people("neighbors").into_iter().filter(|&person| person != self.player).collect()
    }

    /// The dangers near the fighter, of which each is somebody here.
    pub fn dangers(&self) -> Vec<usize> {
        (0..PEOPLE).filter(|&person| self.yes("dangers", 0.1, person)).collect()
    }

    pub fn flies(&self, danger: usize) -> bool {
        self.yes("flies", 0.5, danger)
    }

    /// What somebody casts.
    pub fn casts(&self, person: usize, source: usize) -> (Option<FormId>, Progress) {
        let has_any = self.yes("casts", 0.5, (person, source));
        // Wards are against magic that flies, of which there would be little by chance.
        let attacks = &self.book.attacks;
        let is_attack = person != ME && !attacks.is_empty() && self.yes("attacks", 0.6, (person, source));
        let all = if is_attack { attacks } else { &self.book.all };
        let magic = has_any.then(|| self.one("casts what", all, (person, source)));
        let is_begun = person == ME && self.begun[source];
        // The fighter often has free hands. Otherwise they would rarely cast anything.
        if person == ME && !is_begun && self.yes("rests", 0.6, source) {
            return (None, Progress::Idle);
        }
        (magic, if is_begun { Progress::Charging } else { self.progress(person, source) })
    }

    fn progress(&self, person: usize, source: usize) -> Progress {
        const ALL: [Progress; 7] = [
            Progress::Idle,
            Progress::Ready,
            Progress::Charging,
            Progress::Hitting,
            Progress::Starting,
            Progress::Ready,
            Progress::Idle,
        ];
        self.one("progress", &ALL, (person, source))
    }

    /// The fighter wants to cast something. Says whether that works.
    pub fn begin_cast(&mut self, source: usize) -> bool {
        let begins = self.yes("begins", 0.9, ());
        self.begun[source] |= begins;
        begins
    }

    /// For how long the fighter has held something.
    pub fn held_seconds(&self, source: usize) -> f32 {
        self.one("held for", &[0.0, 1.0, 2.5, 2.6, 9.0], source)
    }

    /// What the fighter knows of their weapons: the least distance, the longest range, the kind and the best score.
    pub fn arms(&self) -> (f32, f32, u32, f32) {
        (
            self.number("nearest", [0.0, 2500.0], ()),
            self.number("farthest", [0.0, 1500.0], ()),
            self.one("best", &[0, 1, 1, 2, 4], ()),
            self.number("best score", [0.0, 100.0], ()),
        )
    }

    /// The source for the item.
    pub fn source(&self) -> Source {
        let sources = [Source::Left, Source::Left, Source::Right, Source::Other];
        sources[self.dice_for_all("source").below(4) as usize]
    }
}

/// A place as something that can be compared.
pub fn bits(place: Vec3) -> [u32; 3] {
    place.to_array().map(f32::to_bits)
}
