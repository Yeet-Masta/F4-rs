//! `f4_gameplay::projectile` against the game's own projectiles.

#[path = "projectiles/crowd.rs"]
mod crowd;
#[path = "projectiles/hits.rs"]
mod hits;
#[path = "projectiles/ours.rs"]
mod ours;
#[path = "projectiles/stage.rs"]
mod stage;
#[path = "projectiles/thrown.rs"]
mod thrown;

use std::{collections::BTreeMap, f32::consts::TAU, fs, sync::LazyLock};

use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, Item, Items, Tag};
use f4_forms::{FormType, projectile::Projectile as Record};
use f4_gameplay::projectile::{Flames, Kind, Moment, Muzzle, OnHit, Projectile, Rules, Shot, State};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};
use glam::Vec3;

use crate::{
    ours::{Around, seen_by_ours},
    stage::{Owner, Seen, Traits, Wall, at, bit, get, put},
};

/// The fields of each projectile of the owner that say how it behaves.
static RECORDS: LazyLock<Vec<Vec<u8>>> = LazyLock::new(|| {
    fn find(items: Items<'_>, found: &mut Vec<Vec<u8>>) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) if record.tag == Record::TAG => {
                    let data = record.data().unwrap();
                    let fields = Fields::new(&data).map(Result::unwrap);
                    let field = fields.into_iter().find(|field| field.tag == Tag(*b"DNAM")).unwrap();
                    let size = (field.data.len() as u16).to_le_bytes();
                    found.push([b"DNAM".as_slice(), &size, field.data].concat());
                }
                Item::Record(_) => {}
                Item::Group(group) => find(group.items, found),
            }
        }
    }
    let mut found = Vec::new();
    for path in data::files("esm") {
        let data = fs::read(&path).unwrap();
        find(plugin::read(&data).unwrap().1, &mut found);
    }
    assert!(found.len() > 100, "only {} projectiles", found.len());
    found
});

/// Two projectiles from one record.
struct Pair {
    record: Record,
    form: GameForm,
}

impl Pair {
    fn set_flags(&mut self, flags: u32) {
        const FLAGS: usize = 0xc0;
        self.record.flags = flags;
        put(self.form.address, FLAGS, flags);
    }
}

/// A record of the owner, often with numbers and flags that it does not have.
fn pair(game: &Game, random: &mut Random, motions: &[u32]) -> Pair {
    let bytes = &RECORDS[random.below(RECORDS.len() as u32) as usize];
    let form = game.load_form(Record::TAG, 131, bytes);
    let mut record = ours::record_of(form.address);
    let other_flags = Record::EXPLODES
        | Record::HAS_OTHER_TRIGGER
        | Record::CAN_BE_PICKED_UP
        | Record::PINS_LIMBS
        | Record::PASSES_TRANSPARENT
        | Record::SEEKS_TARGET
        | Record::HITS_AT_ONCE
        | Record::IS_UPDATED_ALWAYS;
    record.flags = record.flags & !Record::MOTION | motions[random.below(motions.len() as u32) as usize];
    if random.below(2) == 0 {
        record.flags ^= random.number() & random.number() & other_flags;
    }
    if random.below(3) == 0 {
        record.gravity = [0.0, 1.0, random.between(0.0, 2.0)][random.below(3) as usize];
        record.speed = random.between(200.0, 20_000.0);
        record.range = random.between(100.0, 20_000.0);
    }
    record.explosion_distance = [0.0, random.between(10.0, 500.0)][random.below(2) as usize];
    record.explosion_time = [0.0, random.between(0.1, 3.0)][random.below(2) as usize];
    for (offset, value) in [
        (0xc4, record.gravity),
        (0xc8, record.speed),
        (0xcc, record.range),
        (0xe0, record.explosion_distance),
        (0xe4, record.explosion_time),
    ] {
        put(form.address, offset, value);
    }
    // These are numbers of forms, and the game takes them for pointers: the explosion, the sounds and the layer.
    for offset in [0xe8, 0xf0, 0x108, 0x110, 0x118, 0x130, 0x138] {
        put(form.address, offset, 0_usize);
    }
    let mut pair = Pair { record, form };
    pair.set_flags(pair.record.flags);
    pair
}

/// What the original gets to launch a projectile.
fn launch_data(pair: &Pair, place: Vec3, [heading, pitch]: [f32; 2], shooter: usize, target: usize) -> usize {
    let data = stage::zeros(0xa0);
    put(data, 0x0, place.to_array());
    put(data, 0x18, pair.form.address);
    put(data, 0x20, shooter);
    put(data, 0x4c, heading);
    put(data, 0x50, pitch);
    put(data, 0x58, target);
    put(data, 0x60, stage::cell());
    put(data, 0x70, 4_u32);
    put(data, 0x84, 1.0_f32);
    put(data, 0x88, 1.0_f32);
    put(data, 0x8c, 1.0_f32);
    put(data, 0x90, -1_i32);
    put(data, 0x9c, true);
    data
}

fn traits(random: &mut Random) -> Traits {
    let mut is_rare = || random.below(8) == 0;
    Traits {
        is_dead: is_rare(),
        is_ghost: is_rare(),
        carries_shooter: is_rare(),
        is_child: is_rare(),
        is_of_owner: is_rare(),
        is_friend: is_rare(),
        is_commanded: is_rare(),
    }
}

fn place(random: &mut Random, size: f32) -> Vec3 {
    Vec3::from_array([(); 3].map(|()| random.between(-size, size)))
}

/// Walls, objects and people, most of them where a shot goes by.
fn walls(random: &mut Random, origin: Vec3, way: Vec3, references: &[bool]) -> Vec<Wall> {
    const LAYERS: [u32; 10] = [1, 4, 5, 11, 12, 20, 23, 26, 28, 33];
    (0..random.below(7))
        .map(|index| {
            let owner = random.below(references.len() as u32 + 1) as usize;
            let owner = match references.get(owner) {
                None => Owner::World,
                Some(false) => Owner::Object(owner),
                Some(true) => Owner::Person(owner),
            };
            let distance = random.unit() * random.unit();
            let normal = place(random, 1.0).normalize();
            Wall {
                point: origin + way * distance,
                normal,
                layer: LAYERS[random.below(LAYERS.len() as u32) as usize],
                owner,
                piece: random.below(2) + index / 4,
                is_trigger: random.below(8) == 0,
                is_weapon: random.below(6) == 0,
                is_movable: random.below(2) == 0,
                is_shield: random.below(3) == 0,
                material: random.below(3) as u8,
            }
        })
        .collect()
}

/// How far two numbers may be apart.
///
/// What flies or falls by itself is the same bit for bit. Where the original looks along a line or turns towards a
/// target, it uses a fast sine, and a wall at a flat angle makes more of the difference. Then both sides go on with the
/// numbers of the original after each frame, so that differences do not add up.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Precision {
    Exact,
    /// A part of the largest of the numbers, and of 1.
    Near(f32),
}

impl Precision {
    fn assert_same(self, what: &str, ours: &[f32], theirs: &[f32], case: &str) {
        let largest = ours.iter().chain(theirs).fold(1.0_f32, |largest, number| largest.max(number.abs()));
        let is_same = |(ours, theirs): (&f32, &f32)| match self {
            Self::Exact => ours == theirs,
            Self::Near(part) => ours == theirs || (ours - theirs).abs() <= part * largest,
        };
        let is_same = ours.len() == theirs.len() && ours.iter().zip(theirs).all(is_same);
        assert!(is_same, "{what}: ours {ours:?}, theirs {theirs:?}, {case}");
    }

    fn assert_same_events(self, ours: &[Seen], theirs: &[Seen], case: &str) {
        let same_kinds = ours.iter().map(Seen::kind).eq(theirs.iter().map(Seen::kind));
        assert!(same_kinds, "ours {ours:?}, theirs {theirs:?}, {case}");
        for (ours, theirs) in ours.iter().zip(theirs) {
            // What goes to physics was converted to its units and back.
            let is_converted = matches!(ours, Seen::Thrown { .. } | Seen::Spun { .. });
            let precision = if is_converted && self == Self::Exact { Self::Near(1e-6) } else { self };
            precision.assert_same(ours.kind().0, &ours.numbers(), &theirs.numbers(), case);
        }
    }
}

/// Compares both sides after the same frame.
fn assert_same_state(ours: &Projectile, theirs: usize, precision: Precision, case: &str) {
    for (name, ours, offset) in [("position", ours.position, at::PLACE), ("velocity", ours.velocity, at::VELOCITY)] {
        precision.assert_same(name, &ours.to_array(), &get::<[f32; 3]>(theirs, offset), case);
    }
    for (name, ours, offset) in [
        ("age", ours.age, at::AGE),
        ("timer", ours.timer.unwrap_or(f32::MAX), at::TIMER),
        ("blink", ours.blink, at::BLINK),
    ] {
        precision.assert_same(name, &[ours], &[get::<f32>(theirs, offset)], case);
    }
    // Lengths are differences between places, and no better than these.
    let lengths = [ours.step, ours.distance, ours.range, ours.position.length()];
    let theirs_lengths = [at::STEP, at::DISTANCE, at::RANGE].map(|offset| get::<f32>(theirs, offset));
    let place = Vec3::from_array(get(theirs, at::PLACE)).length();
    precision.assert_same("lengths", &lengths, &[&theirs_lengths[..], &[place]].concat(), case);
    let direction = stage::direction_of(Vec3::from_array(get(theirs, at::DIRECTION)));
    precision.assert_same("direction", &ours.direction.to_array(), &direction.to_array(), case);
    // Some of the original's headings are below 0. What turns towards something may have it a whole turn apart.
    let heading: f32 = get(theirs, at::ANGLE + 8);
    let turns = if precision == Precision::Exact { 0.0 } else { ((ours.heading - heading) / TAU).round() };
    precision.assert_same("heading", &[ours.heading], &[heading + turns * TAU], case);
    // The angle by which something falls comes from an arccosine near 1, which makes much of a last bit.
    let for_pitch = if precision == Precision::Exact { precision } else { Precision::Near(2e-3) };
    for_pitch.assert_same("pitch", &[ours.pitch], &[get(theirs, at::ANGLE)], case);
    let flags: u64 = get(theirs, at::FLAGS);
    for (name, ours_bit, theirs_bit) in [
        ("ended", State::ENDED, bit::ENDED),
        ("settled", State::SETTLED, bit::SETTLED),
        ("in water", State::WAS_IN_WATER, bit::WAS_IN_WATER),
    ] {
        assert_eq!(ours.state.contains(ours_bit), flags & theirs_bit != 0, "{name}, {case}");
    }
    assert_eq!(ours.impacts.len(), get::<u32>(theirs, at::IMPACT_COUNT) as usize, "hits, {case}");
    if let Kind::Missile(on_hit) | Kind::Arrow(on_hit) = ours.kind {
        let results = [OnHit::Undecided, OnHit::Vanishes, OnHit::Bounces, OnHit::Impales, OnHit::Sticks];
        assert_eq!(on_hit, results[get::<u32>(theirs, at::ON_HIT) as usize], "after the hit, {case}");
    }
}

/// Takes over what may differ a little, so that the next frame begins with the same.
fn take_over(ours: &mut Projectile, theirs: usize) {
    ours.position = Vec3::from_array(get(theirs, at::PLACE));
    ours.reached = stage::place_of_body(get(theirs, at::BODY));
    ours.velocity = Vec3::from_array(get(theirs, at::VELOCITY));
    ours.direction = stage::direction_of(Vec3::from_array(get(theirs, at::DIRECTION)));
    ours.heading = get(theirs, at::ANGLE + 8);
    ours.pitch = get(theirs, at::ANGLE);
    ours.distance = get(theirs, at::DISTANCE);
    ours.range = get(theirs, at::RANGE);
    ours.step = get(theirs, at::STEP);
}

/// How many flights of each kind are compared, more in release.
const FLIGHTS: u32 = if cfg!(debug_assertions) { 3_000 } else { 20_000 };
/// For how many frames each is followed at most.
const FRAMES: usize = 300;

/// `Projectile::Update`, which looks at its second argument only if there is a model.
const UPDATE: usize = 0x140fcc3b0;
/// `Projectile::CalcVelocityVector`.
const RESET_VELOCITY: usize = 0x140fd0d40;
/// Where the game has how long the frame takes.
const FRAME_TIME: usize = 0x145b5b6d0;

fn seconds_of_frame(random: &mut Random) -> f32 {
    [1.0 / 60.0, 1.0 / 30.0, random.between(0.001, 0.1)][random.below(3) as usize]
}

/// One of the game's classes of projectiles that fly by themselves.
struct Class {
    motion: u32,
    /// The constructor from what is known about the launch.
    construct: usize,
    /// What sets its flags once its model is there.
    prepare: usize,
    /// What has to come up in the comparison.
    does: &'static [&'static str],
}

impl Class {
    /// As many bytes as the largest class has.
    const SIZE: usize = 0x380;

    /// Lets the projectiles of the original and ours fly through the same places.
    fn compare(&self) {
        const SHAPE_OF_CONE: usize = 0x290;
        const ANGLE_OF_FLAMES: usize = 0x274;
        /// The place of `RunTargetPick` among the functions of a projectile.
        const PICK: usize = 0x6d8;
        /// What `Projectile::Launch` calls if a shot only feeds flames or a beam.
        const FEED_FLAMES: usize = 0x140fb6f20;
        const FEED_BEAM: usize = 0x140fa4f60;
        const IS_INITIALIZED: u32 = 1 << 3;

        let mut game = game();
        stage::prepare(&mut game);
        let _starts = stage::note_hits(&mut game);
        let known = [false, true].map(|is_person| [(); 4].map(|()| stage::reference(&game, is_person)));
        let rules = Rules::default();
        let mut random = Random::new(1);
        let mut kinds = BTreeMap::<&str, usize>::new();
        for flight in 0..FLIGHTS {
            let pair = pair(&game, &mut random, &[self.motion]);
            let origin = place(&mut random, 5_000.0);
            let angles = [random.angle(), random.between(-1.4, 1.4)];
            // The last one is the player.
            let is_person = [random.below(2) == 0, random.below(2) == 0, random.below(2) == 0, true];
            let references: Vec<_> = (0..4).map(|index| known[usize::from(is_person[index])][index]).collect();
            for &reference in &references {
                put(reference, at::PLACE, (origin + place(&mut random, 3_000.0)).to_array());
            }
            let shooter = [None, Some(0)][random.below(2) as usize];
            let target = [None, Some(1), Some(1), Some(0)][random.below(4) as usize];
            let address = |index: Option<usize>| index.map_or(0, |index| references[index]);
            let data = launch_data(&pair, origin, angles, address(shooter), address(target));

            let theirs = stage::zeros(Self::SIZE);
            // SAFETY: the signature of the constructors.
            unsafe { game.function::<unsafe extern "win64" fn(usize, usize) -> usize>(self.construct)(theirs, data) };
            if self.motion == Record::CONE {
                // `GetCollisionShape` makes a ball with the radius of the record.
                put(theirs, SHAPE_OF_CONE, stage::ball(pair.record.radius));
            }
            let mut around = Around::new(&game, &is_person, references.clone());
            let damage = [0.0, 10.0][random.below(2) as usize];
            let options = [
                (bit::ALWAYS_HITS, State::ALWAYS_HITS, 6),
                (bit::MISSES, State::MISSES_ON_PURPOSE, 6),
                (bit::ONLY_TARGET, State::ONLY_TARGET, 6),
                (bit::PENETRATES, State::PENETRATES, 3),
                (0, State::KEEPS_POWER, 3),
                (bit::IGNORES_NEAR, State::IGNORES_NEAR, 4),
            ];
            let chosen: Vec<_> = options.into_iter().filter(|(.., one_in)| random.below(*one_in) == 0).collect();
            let theirs_state = chosen.iter().fold(0, |all, (bit, ..)| all | bit);
            let mut state = chosen.iter().fold(State::empty(), |all, (_, state, _)| all | *state);
            // That is a perk, and so of somebody.
            state.set(
                State::KEEPS_POWER,
                state.contains(State::KEEPS_POWER) && shooter.is_some_and(|index| is_person[index]),
            );

            let [heading, pitch] = angles;
            let forward = Vec3::new(heading.sin() * pitch.cos(), heading.cos() * pitch.cos(), -pitch.sin());
            let reach = pair.record.range.min(pair.record.speed * 3.0).max(100.0);
            around.walls = walls(&mut random, origin, forward * reach, &is_person);
            around.has_lost_limb = random.below(2) == 0;
            around.traits = is_person.iter().map(|_| traits(&mut random)).collect();
            around.has_person_as_shooter = shooter.is_some_and(|index| is_person[index]);
            around.player_chance = [0.0, 50.0, 100.0][random.below(3) as usize];
            around.shield_chance = [0.0, 50.0, 200.0][random.below(3) as usize];
            around.water = (random.below(2) == 0).then(|| origin.z + random.between(-600.0, 600.0));
            around.ground = (random.below(2) == 0).then(|| random.unit());
            if shooter.is_some() || self.motion != Record::FLAMES {
                around.muzzle = Some(Muzzle { position: origin, heading, pitch });
            }
            around.area =
                (random.below(4) == 0).then(|| [-1.0, 1.0].map(|sign| origin + sign * random.between(10.0, 3_000.0)));
            let body = stage::set(&game, around.walls.clone(), references.clone(), around.has_lost_limb);
            stage::set_area(around.area);
            stage::STAGE.with_borrow_mut(|stage| {
                stage.traits.clone_from(&around.traits);
                let keeps_power = state.contains(State::KEEPS_POWER);
                stage.perks = vec![
                    (MINE_NOTICES, 1, around.player_chance),
                    (SHIELD_BOUNCES, 0, around.shield_chance),
                    (KEEPS_POWER, 1, f32::from(u8::from(keeps_power))),
                ];
                stage.flying = theirs;
                stage.shooter = stage::handle(&game, address(shooter));
                stage.water = around.water;
                stage.muzzle = Some((origin, angles));
                stage.with_model = if matches!(self.motion, Record::BEAM | Record::FLAMES) { theirs } else { 0 };
                stage.ground = around.ground;
            });
            let people: Vec<_> = (0..3).filter(|&index| is_person[index]).map(|index| references[index]).collect();
            stage::meet(&game, &people, references[3]);
            stage::place_body(body, origin);
            let has_explosion = random.below(3) == 0;
            let power = [1.0, random.between(0.1, 1.0)][random.below(2) as usize];
            put(theirs, at::CELL, stage::cell());
            put(theirs, at::BODY, body);
            put(theirs, at::DAMAGE, damage);
            put(theirs, at::POWER, power);
            put(theirs, at::TARGET, target.map_or(0, |index| stage::handle(&game, references[index])));
            put(theirs, at::EXPLOSION, if has_explosion { around.explosion } else { 0 });
            // SAFETY: the signatures of these functions.
            unsafe {
                game.function::<unsafe extern "win64" fn(usize)>(self.prepare)(theirs);
                game.function::<unsafe extern "win64" fn(usize)>(RESET_VELOCITY)(theirs);
            }
            let prepared: u64 = get(theirs, at::FLAGS);
            put(theirs, at::FLAGS, prepared | theirs_state | bit::IS_LOADED);
            put(theirs, at::FLAGS_OF_FORM, get::<u32>(theirs, at::FLAGS_OF_FORM) | IS_INITIALIZED);
            if pair.record.flags & Record::HAS_OTHER_TRIGGER == 0 || pair.record.explosion_distance <= 0.0 {
                put(theirs, at::TIMER, pair.record.explosion_time);
            }
            if self.motion == Record::FLAMES {
                put(theirs, ANGLE_OF_FLAMES, Flames::angle_of_model(0.5));
            }
            let is_line = prepared & bit::IS_LINE != 0;
            if is_line {
                let pick: usize = get(get(theirs, 0), PICK);
                // SAFETY: the signature of `RunTargetPick`.
                unsafe { game.function::<unsafe extern "win64" fn(usize)>(pick)(theirs) };
            }

            let shot = Shot { power, ..around.shot(origin, angles, shooter, target, damage, state) };
            let mut events = Vec::new();
            let mut own_random = game.random(flight);
            let design = around.design(&pair.record, has_explosion);
            let mut moment = Moment {
                seconds: 0.0,
                rules: &rules,
                surroundings: &around,
                random: &mut own_random,
                events: &mut events,
            };
            let mut ours = Projectile::launch(design, &shot, &mut moment).expect("a projectile");
            if let Kind::Flames(flames) = &mut ours.kind {
                flames.angle = Flames::angle_of_model(0.5);
            }
            let looks_along = is_line || self.motion == Record::FLAMES;

            let seconds = seconds_of_frame(&mut random);
            // SAFETY: a number of the game.
            unsafe { *game.global(FRAME_TIME) = seconds };
            for frame in 0..FRAMES {
                if looks_along && random.below(4) == 0 {
                    // The weapon moves.
                    let angles = angles.map(|angle| angle + random.between(-0.1, 0.1));
                    let position = origin + place(&mut random, 50.0);
                    around.muzzle = around.muzzle.map(|_| Muzzle { position, heading: angles[0], pitch: angles[1] });
                    stage::STAGE.with_borrow_mut(|stage| stage.muzzle = Some((position, angles)));
                }
                let is_continuous = pair.record.flags & Record::IS_UPDATED_ALWAYS != 0;
                let fed = match self.motion {
                    Record::FLAMES => Some(FEED_FLAMES),
                    Record::BEAM if is_continuous => Some(FEED_BEAM),
                    _ => None,
                };
                if let Some(feed) = fed.filter(|_| random.below(5) == 0) {
                    // SAFETY: both only get the projectile.
                    unsafe { game.function::<unsafe extern "win64" fn(usize)>(feed)(theirs) };
                    if self.motion == Record::BEAM {
                        // `Launch` does this itself.
                        put(theirs, at::AGE, 0.0_f32);
                    }
                    ours.feed(&shot, &mut own_random);
                }
                let case = format!(
                    "flight {flight}, frame {frame}, flags {:x}, {shooter:?} at {target:?} of {is_person:?}, {state:?}",
                    pair.record.flags
                );
                // SAFETY: the signature of `Update`, which looks at its second argument only if there is a model.
                unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(UPDATE)(theirs, stage::cell()) };
                ours.update(&mut Moment {
                    seconds,
                    rules: &rules,
                    surroundings: &around,
                    random: &mut own_random,
                    events: &mut events,
                });
                // A mine finds its target on the way.
                let precision = match (looks_along, ours.target) {
                    (true, _) => Precision::Near(1e-3),
                    (false, Some(_)) => Precision::Near(1e-4),
                    (false, None) => Precision::Exact,
                };
                let ours_seen = seen_by_ours(&around, &events);
                let theirs_seen = stage::seen();
                events.clear();
                precision.assert_same_events(&ours_seen, &theirs_seen, &case);
                assert_same_state(&ours, theirs, precision, &case);
                if precision != Precision::Exact {
                    take_over(&mut ours, theirs);
                }
                for seen in &ours_seen {
                    *kinds.entry(seen.kind().0).or_default() += 1;
                }
                if ours.is_finished() {
                    break;
                }
            }
        }
        println!("{kinds:?}");
        for kind in self.does {
            assert!(kinds.get(kind).is_some_and(|&count| count > 10), "{kind} is not tested: {kinds:?}");
        }
    }
}

/// What perks are asked about: whether a mine notices the player, and how often shields let arrows fall down.
const MINE_NOTICES: u32 = 3;
const SHIELD_BOUNCES: u32 = 0x28;
/// And whether a shot gets weaker with what it goes through.
const KEEPS_POWER: u32 = 0x93;

const MISSILES: [&str; 10] =
    ["Ended", "Shown", "Pushed", "Hurt", "Splashed", "Triggered", "Exploded", "Stuck", "Dropped", "Impaled"];

#[test]
#[ignore = "needs the game's executable and files"]
fn missiles_fly_and_hit_the_same() {
    let class = Class { motion: Record::MISSILE, construct: 0x140fc3220, prepare: 0x140fc46c0, does: &MISSILES };
    class.compare();
}

#[test]
#[ignore = "needs the game's executable and files"]
fn arrows_fly_and_hit_the_same() {
    let class = Class { motion: Record::ARROW, construct: 0x140fa20c0, prepare: 0x140fa25c0, does: &MISSILES };
    class.compare();
}

#[test]
#[ignore = "needs the game's executable and files"]
fn cones_fly_and_push_the_same() {
    let does = &["Ended", "Hurt", "Triggered", "Exploded", "Thrown", "Spun", "Shown", "Sprayed"];
    Class { motion: Record::CONE, construct: 0x140fa77b0, prepare: 0x140fa89a0, does }.compare();
}

#[test]
#[ignore = "needs the game's executable and files"]
fn beams_hit_the_same() {
    let does = &["Ended", "Hurt", "Triggered", "Exploded", "Shown", "Pushed", "Splashed"];
    Class { motion: Record::BEAM, construct: 0x140fa4350, prepare: 0x140fa4ef0, does }.compare();
}

#[test]
#[ignore = "needs the game's executable and files"]
fn flames_burn_the_same() {
    let does = &["Ended", "Hurt", "Triggered", "Exploded", "Shown", "Pushed", "Splashed", "Stretched"];
    Class { motion: Record::FLAMES, construct: 0x140fb6e90, prepare: 0x140fb80c0, does }.compare();
}
