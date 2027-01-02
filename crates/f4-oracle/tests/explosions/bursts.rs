//! The owner's explosions in a made-up room, over many frames, in ours and in the game.

use f4_core::random::Random;
use f4_forms::{Any, FormId, Link, explosion::Explosion as Record, projectile::Projectile};
use f4_gameplay::explosion::{
    Carried, Design, Event, ExplosionKey, Explosions, FadeStep, Frame, MagicArea, Mark, Moment, Owner, Push, Rules,
    Spawn,
};
use f4_oracle::{
    game::{Game, game},
    numbers::same,
};
use glam::Vec3;

use super::{
    Address, Changes,
    blasting::{self, FADES, Kept, MATERIALS, Stage, TO_GAME, at},
    call,
    impacts::Both,
    people::{self, key},
    read,
    room::{self, Done, OBJECTS, Ours, PEOPLE, PLAYER, ROOM, Room, SHOT, Shown, address_of, form, number_of, origin},
    rounds, write, zeros,
};

/// Where the game has its random numbers.
const GENERATOR: Address = 0x1_4384_4430;
/// How long the last frame took.
const FRAME_TIME: Address = 0x1_45b5_b6d0;

/// Chance for the situations, apart from that of the game.
struct Dice(Random);

impl Dice {
    fn is(&mut self, one_in: u32) -> bool {
        self.0.below(one_in) == 0
    }

    fn of<T: Copy>(&mut self, things: &[T]) -> T {
        things[self.0.below(things.len() as u32) as usize]
    }

    fn vector(&mut self, most: f32) -> Vec3 {
        Vec3::from_array([(); 3].map(|()| self.0.between(-most, most)))
    }
}

/// Everything that stays the same in all rooms.
struct Theater {
    both: &'static Both,
    stage: Stage,
    materials: Vec<FormId>,
    records: Vec<FormId>,
    projectiles: Vec<Link<Any>>,
    /// Whether many explosions are chains.
    has_chains: bool,
    things: Vec<(u32, Address)>,
    to_game: f32,
    _changes: Changes,
}

impl Theater {
    fn new(game: &mut Game, has_chains: bool) -> Self {
        let both = Both::get(game);
        // The game's own forms have the numbers of their plugins.
        both.theirs.iter().for_each(|(id, &address)| write(address, at::ID, id.0));
        let (stage, _changes) = blasting::prepare(game);
        let things = blasting::things();
        people::set_player(game, things[0].1);
        // SAFETY: a number of the game.
        unsafe { *game.global(people::PLAYER_HANDLE) = PLAYER };
        MATERIALS.set(both.theirs.iter().map(|(id, &address)| (id.0, address)).collect());
        let materials = both.ours.material_types.iter().map(|form| form.id).collect();
        let records = both.ours.explosions.iter().map(|form| form.id).collect();
        let projectiles = both.ours.projectiles.iter().map(|form| Link::new(form.id)).collect();
        Self { both, stage, materials, records, projectiles, has_chains, things, to_game: read(TO_GAME, 0), _changes }
    }

    /// Another room, with the same settings for both.
    fn room(&self, game: &Game, seed: u32) -> Rules {
        let rules = game.settings(if seed.is_multiple_of(4) { 0 } else { seed });
        ROOM.set(Room::new(seed, &self.materials, self.to_game, self.things.iter().copied().collect()));
        ROOM.with_borrow_mut(|room| {
            let beams = self.both.ours.projectiles.iter().filter(|form| form.data.flags & Projectile::BEAM != 0);
            room.beams = beams.map(|form| form.id.0).collect();
        });
        self.stage.furnish();
        rules
    }
}

/// An explosion before it is there, as ours and as the game gets it.
struct Planned {
    design: Design,
    spawn: Spawn,
    data: Address,
}

impl Theater {
    /// The record of an explosion as the game has it.
    fn record(&self, design: &Design) -> Address {
        let record = room::object(0x200, &[]);
        write(record, 0x78, read::<Address>(room::object(8, &[]), 0));
        write(record, at::ID, design.record.id.0);
        let link = |place: usize, id: Option<FormId>| {
            write(record, place, id.map_or(0, |id| blasting::thing(id.0, 0x200)));
        };
        link(0xb0, design.enchantment.map(|link| link.id));
        link(0xd0, design.image_modifier.map(|link| link.id));
        link(0xd8, design.light.map(|link| link.id));
        link(0xe0, design.sounds[0].map(|link| link.id));
        link(0xe8, design.sounds[1].map(|link| link.id));
        link(0xf8, design.placed.map(|link| link.id));
        link(0x100, design.projectile.map(|link| link.id));
        write(record, 0xf0, self.both.their(design.impacts));
        write(record, 0x108, design.throw.direction);
        write(record, 0x114, design.throw.spread);
        write(record, 0x118, design.throw.count);
        write(record, 0x11c, [design.force, design.damage, design.inner_radius, design.outer_radius]);
        write(record, 0x12c, design.image_radius);
        write(record, 0x134, design.flags);
        write(record, 0x13c, design.fade_delay);
        write(record, 0x140, design.stagger);
        if let Some(light) = design.light {
            let light_record: Address = read(record, 0xd8);
            assert_eq!(room::id(light_record), light.id.0);
            write(light_record, 0x180, LIGHT);
        }
        record
    }

    /// One of the owner's explosions, sometimes with other flags, caused by anybody.
    fn plan(&self, dice: &mut Dice) -> Planned {
        let id = dice.of(&self.records);
        let link = Link::<Record>::new(id);
        let record = &self.both.ours.get(link).unwrap().data;
        let mut design = Design::new(link, record);
        if dice.is(3) {
            design.flags ^= dice.0.number() & 0x77e;
        }
        let is_chain = design.is(Record::CHAIN) || self.has_chains && dice.is(2);
        design.flags &= !Record::CHAIN;
        if is_chain {
            design.flags |= Record::CHAIN;
            design.projectile = (!dice.is(8)).then(|| dice.of(&self.projectiles));
            design.throw.count = 0;
            design.outer_radius = dice.of(&[400.0, 800.0, 2000.0]);
        }
        if dice.is(3) {
            design.force = dice.of(&[0.0, 100.0, 2000.0]);
        }
        if dice.is(4) {
            design.outer_radius = dice.of(&[0.0, 200.0, 800.0]);
        }
        let any = |dice: &mut Dice, range: std::ops::RangeInclusive<u32>| {
            dice.is(2).then(|| range.start() + dice.0.below(range.end() - range.start() + 1))
        };
        let owner = match dice.0.below(5) {
            0 => Some(PLAYER),
            1 | 2 => any(dice, PEOPLE),
            3 => any(dice, OBJECTS),
            _ => None,
        };
        let shot = dice.is(3);
        let exploded = any(dice, *PEOPLE.start()..=*OBJECTS.end());
        let weapon = dice.is(2);
        let effect = dice.is(3).then(|| MagicArea { feet: dice.0.integer_between(-1, 30), is_hostile: dice.is(2) });
        let is_shot_in_vats = dice.is(2);
        let rotation = f4_core::maths::rotation::from_angles(
            f4_core::maths::AngleOrder::Zxy,
            dice.vector(std::f32::consts::FRAC_PI_2 * 0.9),
        );
        let is_from_player = !shot && dice.is(4);
        let spawn = Spawn {
            place: dice.vector(300.0),
            rotation,
            scale: dice.of(&[1.0, 1.0, 0.5, 2.0]),
            owner: owner.map(|who| Owner { key: key(who), is_person: PEOPLE.contains(&who), is_player: who == PLAYER }),
            exploded: exploded.map(key),
            is_from_player,
            is_shot_in_vats: shot && is_shot_in_vats,
            origin: weapon.then(origin),
            effect,
            is_distant: false,
            chain: is_chain.then(|| Carried {
                projectile: shot.then(|| Link::new(dice.of(&self.projectiles).id)),
                spell: dice.is(2).then(|| Link::new(FormId(form::SPELL))),
                source: Some(if shot { dice.0.below(5) } else { NO_SOURCE }),
                power: if shot { dice.0.between(0.0, 2.0) } else { 1.0 },
                first: exploded.filter(|who| PEOPLE.contains(who)).map(key),
            }),
        };
        let data = self.spawn_data(&design, &spawn, shot);
        Planned { design, spawn, data }
    }

    fn spawn_data(&self, design: &Design, spawn: &Spawn, shot: bool) -> Address {
        const SHOT_IN_VATS: u64 = 1 << 37;
        let data = zeros(0x90);
        let number = |key| address_of(number_of(key));
        write(data, 0, self.record(design));
        write(data, 0x8, self.stage.cell);
        write(data, 0x10, spawn.owner.map_or(0, |owner| number(owner.key)));
        write(data, 0x18, spawn.exploded.map_or(0, number));
        let source = if shot {
            address_of(SHOT)
        } else if spawn.is_from_player {
            address_of(PLAYER)
        } else {
            0
        };
        write(data, 0x20, source);
        write(address_of(SHOT), 0x260, if spawn.is_shot_in_vats { SHOT_IN_VATS } else { 0 });
        let effect = spawn.effect.map_or(0, |effect| {
            let item = zeros(0x80);
            write(item, 0x40, effect.feet);
            write(item, 0x44, effect.is_hostile);
            item
        });
        write(data, 0x30, effect);
        if let Some(chain) = spawn.chain {
            write(data, 0x28, chain.spell.map_or(0, |spell| blasting::thing(spell.id.0, 0x40)));
            write(address_of(SHOT), 0x1d0, chain.source.unwrap_or(NO_SOURCE));
            write(address_of(SHOT), 0x218, chain.power);
            write(address_of(SHOT), at::BASE, chain.projectile.map_or(0, |link| blasting::thing(link.id.0, 0x200)));
        }
        blasting::write_vector(data, 0x40, spawn.place);
        for (row, axis) in spawn.rotation.to_cols_array_2d().into_iter().enumerate() {
            write(data, 0x50 + row * 0x10, [axis[0], axis[1], axis[2], 0.0]);
        }
        write(data, 0x80, spawn.scale);
        data
    }
}

/// Where a spell comes from that nobody cast.
const NO_SOURCE: u32 = 4;
/// How bright the light of each explosion is in the game.
const LIGHT: f32 = 2.5;

/// What one of both did.
#[derive(Debug, Default)]
struct Account {
    log: Vec<(u32, Event)>,
    asked: Vec<Done>,
    /// Its next random number.
    number: u32,
}

impl Account {
    /// What happened since the last one.
    fn take(number: u32) -> Self {
        ROOM.with_borrow_mut(|room| {
            room.looks = 0;
            room.current = None;
            Self { log: std::mem::take(&mut room.log), asked: std::mem::take(&mut room.asked), number }
        })
    }
}

/// Whether two numbers are the same but for the last digits.
fn near(a: f32, b: f32) -> bool {
    const TOLERANCE: f32 = 2.0e-5;
    same(a, b) || (a - b).abs() <= TOLERANCE * a.abs().max(1.0)
}

fn near_vector(a: Vec3, b: Vec3) -> bool {
    /// Differences of places lose digits.
    const TOLERANCE: f32 = 5.0e-4;
    a.to_array() == b.to_array() || a.distance(b) <= TOLERANCE * a.length().max(1.0) || a.is_nan() && b.is_nan()
}

/// Whether ours and the game did the same.
fn is_same_event(ours: &Event, theirs: &Event, to_game: f32) -> bool {
    match (ours, theirs) {
        (Event::Pushed(ours), Event::Pushed(theirs)) => is_same_push(ours, theirs, to_game),
        (Event::Marked(ours), Event::Marked(theirs)) => is_same_mark(ours, theirs),
        (Event::Appeared { scale: a, is_hidden: c }, Event::Appeared { scale: b, is_hidden: d }) => {
            near(*a, *b) && c == d
        }
        // With settings of 0, something can be undefined in both.
        (ours, theirs) => ours == theirs || format!("{ours:?}") == format!("{theirs:?}"),
    }
}

/// Whether ours and the game asked the same.
fn is_same_question(ours: &Done, theirs: &Done) -> bool {
    match (ours, theirs) {
        (Done::Looked(ours), Done::Looked(theirs)) => ours.iter().zip(theirs).all(|(&a, &b)| near_vector(a, b)),
        (
            Done::Threw { projectile, origin, angles },
            Done::Threw { projectile: their_projectile, origin: their_origin, angles: their_angles },
        ) => {
            // Straight up and down, any heading is the same.
            let direction = |[heading, pitch]: [f32; 2]| {
                let (sine, cosine) = heading.sin_cos();
                Vec3::new(sine * pitch.cos(), cosine * pitch.cos(), pitch.sin())
            };
            projectile == their_projectile
                && origin == their_origin
                && direction(*angles).distance(direction(*their_angles)) < 1.0e-3
        }
        (ours, theirs) => ours == theirs,
    }
}

/// Ours is in game units, and physics makes spins smaller than it was told.
fn is_same_push(ours: &Push, theirs: &Push, to_game: f32) -> bool {
    let spin = (ours.spin / to_game).clamp_length_max(Push::MOST_SPIN);
    ours.body == theirs.body
        && near_vector(ours.impulse / to_game, theirs.impulse)
        && near_vector(spin, theirs.spin)
        && ((ours.top_speed / to_game).abs() - theirs.top_speed).abs() < 1.0e-3 * theirs.top_speed.max(1.0)
}

fn is_same_mark(ours: &Mark, theirs: &Mark) -> bool {
    /// The whole picture, and not a quarter of it.
    const ALL: u8 = 0xff;
    let decal = match (ours.decal, theirs.decal) {
        (Some(ours), Some(theirs)) => {
            ours.size == theirs.size
                && ours.angle == theirs.angle
                && (ours.quarter == theirs.quarter || theirs.quarter == ALL)
        }
        (None, None) => true,
        _ => false,
    };
    let effect = match (ours.effect, theirs.effect) {
        (Some(ours), Some(theirs)) => near_vector(ours, theirs),
        (None, None) => true,
        _ => false,
    };
    let Mark { impact, place, normal, body, material, .. } = *ours;
    (impact, body, material) == (theirs.impact, theirs.body, theirs.material)
        && near_vector(place, theirs.place)
        && (near_vector(normal, theirs.normal))
        && decal
        && effect
}

#[track_caller]
fn compare(what: &str, ours: &Account, theirs: &Account, to_game: f32) {
    let all = [&ours.log, &theirs.log];
    for index in 0..ours.asked.len().max(theirs.asked.len()) {
        let (ours, theirs) = (ours.asked.get(index), theirs.asked.get(index));
        let is_same = matches!((ours, theirs), (Some(a), Some(b)) if is_same_question(a, b));
        assert!(is_same, "{what}, question {index}: ours {ours:?}\ntheirs {theirs:?}");
    }
    for index in 0..ours.log.len().max(theirs.log.len()) {
        let (ours, theirs) = (ours.log.get(index), theirs.log.get(index));
        let is_same = matches!((ours, theirs), (Some(a), Some(b)) if a.0 == b.0 && is_same_event(&a.1, &b.1, to_game));
        assert!(is_same, "{what}, event {index}: ours {ours:?}\ntheirs {theirs:?}\n{:?}\n{:?}", all[0], all[1]);
    }
    assert_eq!(ours.number, theirs.number, "{what}: random numbers");
}

fn is_same_kept(ours: &Kept, theirs: &Kept) -> bool {
    let numbers = ours.numbers.iter().zip(&theirs.numbers).all(|(&a, &b)| near(a, b));
    let surface = ours.surface.iter().zip(&theirs.surface).all(|(&a, &b)| near_vector(a, b));
    let targets = ours.targets.len() == theirs.targets.len()
        && ours.targets.iter().zip(&theirs.targets).all(|(a, b)| {
            (a.0, a.1, a.2) == (b.0, b.1, b.2)
                // Places come from physics, which has other units.
                && (a.3 - b.3).abs() <= 1.0e-4 * a.3.max(100.0)
                && a.4.len() == b.4.len()
                && a.4.iter().zip(&b.4).all(|(a, b)| (a.0, a.1) == (b.0, b.1) && near(a.2, b.2))
        });
    numbers
        && surface
        && targets
        && ours.chain == theirs.chain
        && (ours.frames, ours.state) == (theirs.frames, theirs.state)
}

/// Who explodes in ours and in the game.
#[derive(Clone, Copy)]
struct Pair {
    key: ExplosionKey,
    address: Address,
    number: u32,
}

/// A show in one room.
struct Show<'a> {
    theater: &'a Theater,
    game: &'a Game,
    rules: Rules,
    ours: Explosions,
    random: Random,
    pairs: Vec<Pair>,
}

impl Show<'_> {
    fn next_number(&self) -> u32 {
        call!(self.game, 0x1_41b1_3390, fn(Address) -> u32, GENERATOR)
    }

    /// Gives both the same random numbers.
    fn seed(&mut self, seed: u32) {
        self.random = Random::new(seed);
        self.game.random(seed);
    }

    /// Lets both explode the same.
    fn begin(&mut self, dice: &mut Dice) {
        let planned = self.theater.plan(dice);
        let number = ROOM.with_borrow(|room| room::FIRST_EXPLOSION + room.explosions.len() as u32);
        let seed = dice.0.number();
        self.seed(seed);
        let weapon = if planned.spawn.origin.is_some() { self.weapon() } else { 0 };
        let address = blasting::explode(self.game, planned.data);
        let theirs = Account::take(self.next_number());
        write(address, at::WEAPON, weapon);
        self.theater.stage.give_caster(address);
        let shown = Shown {
            address,
            number,
            place: planned.spawn.place,
            loads_at: (!dice.is(12)).then(|| ROOM.with_borrow(|room| room.frame) + dice.of(&[0, 0, 1, 3])),
            blast_radius: dice.is(2).then(|| dice.0.between(1.0, 300.0)),
            seconds: dice.is(2).then(|| dice.0.between(0.0, 5.0)),
            reaches_at: dice.of(&[0.0, 0.0, 0.05, 0.3]),
            sounds_at: ROOM.with_borrow(|room| room.frame) + dice.0.below(20),
        };
        // What is asked for is loading as long as there is no model. Without this, there never will be one.
        write(address, at::MODEL, shown.loads_at.map_or(0, |_| zeros(0x20)));
        let mut events = Vec::new();
        let mut surroundings = Ours { to_game: self.theater.to_game };
        let (key, thrown) = self.ours.explode(
            planned.design,
            &planned.spawn,
            &mut Moment {
                seconds: 0.0,
                forms: &self.theater.both.ours,
                rules: &self.rules,
                surroundings: &mut surroundings,
                random: &mut self.random,
                events: &mut events,
            },
        );
        ROOM.with_borrow_mut(|room| {
            for thrown in thrown {
                let angles = [thrown.heading, thrown.pitch];
                room.ask(Done::Threw { projectile: thrown.projectile.id.0, origin: thrown.origin, angles });
            }
            for event in events {
                if let Event::Placed { fades_after: Some(seconds), .. } = event {
                    self.ours.let_fade(key_of_left(room), seconds);
                }
                room.event(event);
            }
        });
        let ours = Account::take(self.random.number());
        compare(&format!("{number} begins"), &ours, &theirs, self.theater.to_game);
        ROOM.with_borrow_mut(|room| room.explosions.push(shown));
        let explosion = self.ours.get(key).unwrap();
        let rotations = [explosion.rotation, explosion.shown_rotation()];
        for (ours, theirs) in rotations.into_iter().zip(blasting::rotations_of(address)) {
            let is_same = (0..3).all(|axis| ours.col(axis).distance(theirs.col(axis)) < 2.0e-3);
            assert!(is_same, "{number}: {ours:?} here, {theirs:?} in the game");
        }
        self.pairs.push(Pair { key, address, number });
        self.compare_kept();
    }

    /// The weapon that the explosions came from, with the skill that the room says.
    fn weapon(&self) -> Address {
        let weapon = blasting::thing(form::WEAPON, 0x400);
        let kind = ROOM.with_borrow(Room::skill_kind);
        let skill = blasting::thing(form::SKILL, 0x200);
        write(skill, 0x170, kind);
        write(weapon, 0x2b8, if kind == 0 { 0 } else { skill });
        weapon
    }

    fn compare_kept(&self) {
        for pair in &self.pairs {
            let Some(explosion) = self.ours.get(pair.key) else { continue };
            let (ours, theirs) = (Kept::of(explosion), Kept::read(pair.address));
            let number = pair.number;
            assert!(is_same_kept(&ours, &theirs), "{number}: ours {ours:?}\ntheirs {theirs:?}\n{:?}", explosion.design);
        }
    }

    /// Lets some of the beams arrive that chains wait for.
    fn arrive(&mut self, dice: &mut Dice) {
        for pair in self.pairs.clone() {
            let Some(explosion) = self.ours.get_mut(pair.key) else { continue };
            let Some(chain) = explosion.chain.as_mut().filter(|chain| chain.waits) else { continue };
            if dice.is(8) {
                let (place, event) = (dice.vector(400.0), zeros(0x20));
                blasting::write_vector(event, 8, place);
                chain.arrive(place, &self.rules.explosions, |who| {
                    ROOM.with_borrow(|room| room.is_there(number_of(who)))
                });
                let chain = pair.address + at::EVENTS;
                call!(self.game, 0x1_40d2_0990, fn(Address, Address, Address) -> u32, chain, event, 0);
            }
        }
        self.compare_kept();
    }

    /// Lets a frame pass in both.
    fn frame(&mut self, seconds: f32, seed: u32) -> Account {
        self.seed(seed);
        write(FRAME_TIME, 0, seconds);
        ROOM.with_borrow_mut(|room| room.lines.clear());
        let manager = self.theater.stage.manager;
        // The game says itself whose turn it is.
        call!(self.game, 0x1_40fa_a160, fn(Address, f32), manager, seconds);
        let theirs = Account::take(self.next_number());
        let their_fades = FADES.take();

        let mut surroundings = Ours { to_game: self.theater.to_game };
        let pairs = &self.pairs;
        let mut frame = Frame { seconds, forms: &self.theater.both.ours, rules: &self.rules, random: &mut self.random };
        let mut dimmed = Vec::new();
        self.ours.update(&mut frame, &mut surroundings, |key, explosion, event| {
            let number = pairs.iter().find(|pair| pair.key == key).unwrap().number;
            let has_pieces = |what| ROOM.with_borrow(|room: &Room| room.has_pieces(number_of(what)));
            match event {
                Event::Dimmed(part) => dimmed.push((number, part)),
                Event::Noticed if !explosion.owner.is_some_and(can_be_blamed) => {}
                Event::DamagedPiece { what, .. } if !has_pieces(what) => {}
                event => ROOM.with_borrow_mut(|room| {
                    let index = room.explosions.iter().position(|shown| shown.number == number);
                    room.current = index;
                    room.event(event);
                }),
            }
        });
        let ours = Account::take(self.random.number());
        let mut fades = Vec::new();
        self.ours.fade(
            seconds,
            |what| ROOM.with_borrow(|room| room.fade(number_of(what))),
            |what, step| {
                if step == FadeStep::Remove {
                    fades.push(number_of(what));
                }
            },
        );
        compare(&format!("frame {}", ROOM.with_borrow(|room| room.frame)), &ours, &theirs, self.theater.to_game);
        assert_eq!(fades, their_fades, "what is gone after it faded");
        for (number, part) in dimmed {
            let pair = self.pairs.iter().find(|pair| pair.number == number).unwrap();
            let light: f32 = read(read(pair.address, at::LIGHT), 0x144);
            assert!(near(part * LIGHT, light), "{number}: {part} here, {light} in the game");
        }
        self.compare_kept();
        ROOM.with_borrow_mut(|room| room.frame += 1);
        ours
    }
}

/// Whether others notice an explosion of somebody: that is asked of a mind that is still there.
fn can_be_blamed(owner: Owner) -> bool {
    owner.is_person && ROOM.with_borrow(|room| room.is_there(number_of(owner.key)))
}

/// The last thing that the game left behind.
fn key_of_left(room: &Room) -> f4_world::ReferenceKey {
    let count = room::LEFT.end() - room::LEFT.start() + 1;
    key(room::LEFT.start() + (room.left - 1) % count)
}

/// Explosions of the owner one after the other and at once, over hundreds of frames in each room.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn explosions_do_the_same() {
    show(false, 150).check(&[
        "Appeared",
        "ChangedImage",
        "Damaged",
        "DamagedPiece",
        "Enchanted",
        "Ended",
        "FilledImage",
        "Hit",
        "Hurt",
        "KnockedDown",
        "Lit",
        "Looked",
        "Marked",
        "Noticed",
        "Played",
        "Pushed",
        "Reflected",
        "Shook",
        "Splashed",
        "ThrewDebris",
    ]);
}

/// The same with many chains, whose beams arrive, or do not.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn chains_go_on_the_same() {
    show(true, 150).check(&["Aimed", "Ended", "Sent"]);
}

fn show(has_chains: bool, usual: u32) -> Seen {
    const FRAMES: u32 = 300;

    let mut game = game();
    let theater = Theater::new(&mut game, has_chains);
    let mut dice = Dice(Random::new(7));
    let mut seen = Seen::default();
    for round in 0..rounds(usual) {
        let rules = theater.room(&game, round);
        let manager = theater.stage.manager;
        write(manager, 0x20, 0_u32);
        write(manager, 0x38, 0_u32);
        let mut show = Show {
            theater: &theater,
            game: &game,
            rules,
            ours: Explosions::default(),
            random: Random::new(0),
            pairs: Vec::new(),
        };
        for _ in 0..FRAMES {
            if dice.is(12) {
                show.begin(&mut dice);
            }
            let (seconds, seed) = (dice.of(&[0.016, 0.033, 0.033, 0.05, 0.2]), dice.0.number());
            let has_vats = dice.is(6);
            let camera = has_vats.then(|| dice.vector(500.0));
            write(read(people::VATS, 0), 0x40, u32::from(has_vats));
            ROOM.with_borrow_mut(|room| room.vats_camera = camera);
            show.arrive(&mut dice);
            seen.count(&show.frame(seconds, seed));
        }
    }
    println!("{seen:?}");
    seen
}

/// How often each thing happened, so that a test does not pass because nothing did.
#[derive(Debug, Default)]
struct Seen(std::collections::BTreeMap<String, u32>);

impl Seen {
    fn count(&mut self, account: &Account) {
        let name = |text: String| text.split(['(', ' ', '{']).next().unwrap_or_default().to_owned();
        let events = account.log.iter().map(|(_, event)| name(format!("{event:?}")));
        let asked = account.asked.iter().map(|done| name(format!("{done:?}")));
        events.chain(asked).for_each(|name| *self.0.entry(name).or_default() += 1);
    }

    fn check(&self, needed: &[&str]) {
        for &name in needed {
            assert!(self.0.get(name).is_some_and(|&count| count > 20), "{name} is rare: {self:?}");
        }
    }
}
