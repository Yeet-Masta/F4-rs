//! `f4_gameplay::projectile` against the game's own projectiles.

#[path = "projectiles/crowd.rs"]
mod crowd;
#[path = "projectiles/hits.rs"]
mod hits;
#[path = "projectiles/ours.rs"]
mod ours;
#[path = "projectiles/stage.rs"]
mod stage;
#[path = "projectiles/thrown_back.rs"]
mod thrown_back;
#[path = "projectiles/thrown.rs"]
mod thrown;

use std::{collections::BTreeMap, f32::consts::TAU, fs, sync::LazyLock};

use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, Item, Items, Tag};
use f4_forms::{FormType, projectile::Projectile as Record};
use f4_gameplay::projectile::{Event, Flames, Kind, Muzzle, OnHit, Projectile, Rules, Shot, State};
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

    /// Makes it a cone that hits at once what it only seems to reach later, and that may fade on the way.
    fn hit_at_once(&mut self, random: &mut Random) {
        self.set_flags(self.record.flags | Record::HITS_AT_ONCE);
        self.record.speed = random.between(500.0, 3_000.0);
        self.record.range = self.record.speed * random.between(0.1, 1.0);
        self.record.fade_time = [0.0, random.between(0.1, 0.5)][random.below(2) as usize];
        self.record.lifetime = random.between(0.1, 1.5);
        for (offset, value) in [
            (0xc8, self.record.speed),
            (0xcc, self.record.range),
            (0xfc, self.record.fade_time),
            (0x128, self.record.lifetime),
        ] {
            put(self.form.address, offset, value);
        }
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
    // Hardly any of the owner's does, and only then does something impale somebody.
    if random.below(4) == 0 {
        record.flags |= Record::PINS_LIMBS;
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
                is_away: false,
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
            if let (Some(ours), Some(theirs)) = (ours.place(), theirs.place()) {
                // What comes from far away is no better near the middle of the world than where it began.
                const FAR: f32 = 1_000.0;
                precision.assert_same("place", &ours.extend(FAR).to_array(), &theirs.extend(FAR).to_array(), case);
            }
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
const FLIGHTS: u32 = if cfg!(debug_assertions) { 2_000 } else { 20_000 };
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

/// Calls a function of the game that only gets the projectile.
fn call(game: &Game, address: usize, projectile: usize) {
    // SAFETY: all addresses here are those of such functions.
    unsafe { game.function::<unsafe extern "win64" fn(usize)>(address)(projectile) };
}

/// Makes a projectile of the game from what is known about the launch.
fn construct(game: &Game, constructor: usize, data: usize) -> usize {
    /// As many bytes as the largest class has.
    const SIZE: usize = 0x380;
    let projectile = stage::zeros(SIZE);
    // SAFETY: the signature of the constructors.
    unsafe { game.function::<unsafe extern "win64" fn(usize, usize) -> usize>(constructor)(projectile, data) };
    projectile
}

/// Lets one frame pass for a projectile of the game.
fn update(game: &Game, projectile: usize) {
    // SAFETY: the signature of `Update`.
    unsafe { game.function::<unsafe extern "win64" fn(usize, usize)>(UPDATE)(projectile, stage::cell()) };
}

/// What makes a projectile of the game fly, once its model is there.
fn let_fly(game: &Game, projectile: usize, prepare: usize, flags: u64) {
    const IS_INITIALIZED: u32 = 1 << 3;
    call(game, prepare, projectile);
    call(game, RESET_VELOCITY, projectile);
    put(projectile, at::FLAGS, get::<u64>(projectile, at::FLAGS) | flags | bit::IS_LOADED);
    put(projectile, at::FLAGS_OF_FORM, get::<u32>(projectile, at::FLAGS_OF_FORM) | IS_INITIALIZED);
}

/// The direction of a heading and a pitch.
fn forward([heading, pitch]: [f32; 2]) -> Vec3 {
    Vec3::new(heading.sin() * pitch.cos(), heading.cos() * pitch.cos(), -pitch.sin())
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

/// The same projectile of the original and of ours, in the same place.
struct Flight {
    pair: Pair,
    origin: Vec3,
    angles: [f32; 2],
    shot: Shot,
    around: Around,
    theirs: usize,
    ours: Projectile,
    /// The random numbers that the original gets, too.
    random: Random,
    /// What ours did and was not compared yet.
    events: Vec<Event>,
    /// Whether it looks along a line.
    looks_along: bool,
    /// What fed it, if it goes on for as long as somebody does that.
    feed: Option<usize>,
}

impl Class {
    /// Lets the projectiles of the original and ours fly through the same places.
    fn compare(&self) {
        let mut game = game();
        stage::prepare(&mut game);
        let _starts = stage::note_hits(&mut game);
        let known = [false, true].map(|is_person| [(); 4].map(|()| stage::reference(&game, is_person)));
        let mut random = Random::new(1);
        let mut kinds = BTreeMap::<&str, usize>::new();
        let mut close_calls = 0;
        for number in 0..FLIGHTS {
            let mut flight = self.begin(&game, number, &known, &mut random);
            let seconds = seconds_of_frame(&mut random);
            // SAFETY: a number of the game.
            unsafe { *game.global(FRAME_TIME) = seconds };
            for frame in 0..FRAMES {
                let case = format!(
                    "flight {number}, frame {frame}, flags {:x}, {:?}, {:?}",
                    flight.pair.record.flags, flight.shot, flight.around
                );
                flight.disturb(&game, &mut random);
                let Some(seen) = flight.advance(&game, seconds, &case) else {
                    close_calls += 1;
                    break;
                };
                for seen in seen {
                    *kinds.entry(seen.kind().0).or_default() += 1;
                }
                if flight.ours.is_finished() {
                    break;
                }
            }
        }
        println!("{kinds:?}, {close_calls} close calls");
        assert!(close_calls < FLIGHTS / 5, "{close_calls} of {FLIGHTS} flights were not compared to their end");
        for kind in self.does {
            assert!(kinds.get(kind).is_some_and(|&count| count > 10), "{kind} is not tested: {kinds:?}");
        }
    }

    /// Begins a flight with anything around it. `known` are four objects and four people.
    fn begin(&self, game: &Game, number: u32, known: &[[usize; 4]; 2], random: &mut Random) -> Flight {
        let mut pair = pair(game, random, &[self.motion]);
        if self.motion == Record::CONE && random.below(2) == 0 {
            pair.hit_at_once(random);
        }
        let origin = place(random, 5_000.0);
        let angles = [random.angle(), random.between(-1.4, 1.4)];
        // The last one is the player.
        let is_person = [random.below(2) == 0, random.below(2) == 0, random.below(2) == 0, true];
        let references: Vec<_> = (0..4).map(|index| known[usize::from(is_person[index])][index]).collect();
        for &reference in &references {
            put(reference, at::PLACE, (origin + place(random, 3_000.0)).to_array());
        }
        let shooter = [None, Some(0)][random.below(2) as usize];
        let target = [None, Some(1), Some(1), Some(0)][random.below(4) as usize];
        let address = |index: Option<usize>| index.map_or(0, |index| references[index]);
        let data = launch_data(&pair, origin, angles, address(shooter), address(target));
        let theirs = construct(game, self.construct, data);

        let has_person_as_shooter = shooter.is_some_and(|index| is_person[index]);
        let (flags, state) = options(random, has_person_as_shooter);
        let around = Around {
            has_person_as_shooter,
            muzzle: (shooter.is_some() || self.motion != Record::FLAMES).then_some(Muzzle {
                position: origin,
                heading: angles[0],
                pitch: angles[1],
            }),
            ..surroundings(game, random, &pair.record, [origin, forward(angles)], &is_person, references.clone())
        };
        self.set_stage(game, &around, theirs, address(shooter), state);
        stage::STAGE.with_borrow_mut(|stage| stage.muzzle = Some((origin, angles)));

        let has_explosion = random.below(3) == 0;
        let damage = [0.0, 10.0][random.below(2) as usize];
        let power = [1.0, random.between(0.1, 1.0)][random.below(2) as usize];
        put(theirs, at::DAMAGE, damage);
        put(theirs, at::POWER, power);
        put(theirs, at::TARGET, target.map_or(0, |index| stage::handle(game, references[index])));
        put(theirs, at::EXPLOSION, if has_explosion { around.explosion } else { 0 });
        let is_line = self.prepare(game, theirs, &pair.record, flags);

        let shot = Shot { power, ..around.shot(origin, angles, shooter, target, damage, state) };
        let mut own_random = game.random(number);
        let design = around.design(&pair.record, has_explosion);
        // Lines hit at once.
        let mut events = Vec::new();
        let mut ours =
            Projectile::launch(design, &shot, &mut around.moment(0.0, &Rules::default(), &mut own_random, &mut events))
                .expect("a projectile");
        if let Kind::Flames(flames) = &mut ours.kind {
            flames.angle = Flames::angle_of_model(0.5);
        }
        if ours.state.contains(State::HIDES_TRAIL) {
            // That comes with the model.
            put(theirs, at::FLAGS, get::<u64>(theirs, at::FLAGS) | bit::HIDES_TRAIL);
        }
        Flight {
            looks_along: is_line || self.motion == Record::FLAMES,
            feed: self.feed(&pair.record),
            pair,
            origin,
            angles,
            shot,
            around,
            theirs,
            ours,
            random: own_random,
            events,
        }
    }

    /// Gives the original the same table as ours.
    fn set_stage(&self, game: &Game, around: &Around, theirs: usize, shooter: usize, state: State) {
        let references = &around.references;
        let body = stage::set(game, around.walls.clone(), references.clone(), around.has_lost_limb);
        stage::set_area(around.area);
        stage::STAGE.with_borrow_mut(|stage| {
            stage.traits.clone_from(&around.traits);
            stage.perks = vec![
                (MINE_NOTICES, 1, around.player_chance),
                (SHIELD_BOUNCES, 0, around.shield_chance),
                (KEEPS_POWER, 1, if state.contains(State::KEEPS_POWER) { 1.0 } else { 0.0 }),
            ];
            stage.flying = theirs;
            stage.shooter = stage::handle(game, shooter);
            stage.water = around.water;
            stage.with_model = if matches!(self.motion, Record::BEAM | Record::FLAMES) { theirs } else { 0 };
            stage.ground = around.ground;
        });
        let people: Vec<_> = (0..3).filter(|&index| around.is_person[index]).map(|index| references[index]).collect();
        stage::meet(game, &people, references[3]);
        stage::place_body(body, Vec3::from_array(get(theirs, at::PLACE)));
        put(theirs, at::CELL, stage::cell());
        put(theirs, at::BODY, body);
    }

    /// Makes the original's fly. Gives back whether it is a line.
    fn prepare(&self, game: &Game, theirs: usize, record: &Record, flags: u64) -> bool {
        const SHAPE_OF_CONE: usize = 0x290;
        const ANGLE_OF_FLAMES: usize = 0x274;
        /// The place of `RunTargetPick` among the functions of a projectile.
        const PICK: usize = 0x6d8;

        if self.motion == Record::CONE {
            // `GetCollisionShape` makes a ball with the radius of the record.
            put(theirs, SHAPE_OF_CONE, stage::ball(record.radius));
        }
        let_fly(game, theirs, self.prepare, flags);
        if record.flags & Record::HAS_OTHER_TRIGGER == 0 || record.explosion_distance <= 0.0 {
            put(theirs, at::TIMER, record.explosion_time);
        }
        if self.motion == Record::FLAMES {
            put(theirs, ANGLE_OF_FLAMES, Flames::angle_of_model(0.5));
        }
        let is_line = get::<u64>(theirs, at::FLAGS) & bit::IS_LINE != 0;
        if is_line {
            call(game, get(get(theirs, 0), PICK), theirs);
        }
        is_line
    }

    /// What `Projectile::Launch` calls if a shot only feeds flames or a beam.
    fn feed(&self, record: &Record) -> Option<usize> {
        const FEED_FLAMES: usize = 0x140fb6f20;
        const FEED_BEAM: usize = 0x140fa4f60;
        match self.motion {
            Record::FLAMES => Some(FEED_FLAMES),
            Record::BEAM if record.flags & Record::IS_UPDATED_ALWAYS != 0 => Some(FEED_BEAM),
            _ => None,
        }
    }
}

/// What is special about a shot, as flags of the original and ours.
fn options(random: &mut Random, has_person_as_shooter: bool) -> (u64, State) {
    let options = [
        (bit::ALWAYS_HITS, State::ALWAYS_HITS, 6),
        (bit::MISSES, State::MISSES_ON_PURPOSE, 6),
        (bit::ONLY_TARGET, State::ONLY_TARGET, 6),
        (bit::PENETRATES, State::PENETRATES, 3),
        (bit::IGNORES_NEAR, State::IGNORES_NEAR, 4),
        // A perk, and so only of somebody.
        (0, if has_person_as_shooter { State::KEEPS_POWER } else { State::empty() }, 3),
    ];
    let chosen = options.into_iter().filter(|(.., one_in)| random.below(*one_in) == 0);
    chosen.fold((0, State::empty()), |(flags, all), (bit, state, _)| (flags | bit, all | state))
}

/// Anything that can be around a shot.
fn surroundings(
    game: &Game,
    random: &mut Random,
    record: &Record,
    [origin, forward]: [Vec3; 2],
    is_person: &[bool],
    references: Vec<usize>,
) -> Around {
    let reach = record.range.min(record.speed * 3.0).max(100.0);
    let mut walls = walls(random, origin, forward * reach, is_person);
    walls.iter_mut().for_each(|wall| wall.is_away = random.below(4) == 0);
    Around {
        walls,
        has_lost_limb: random.below(2) == 0,
        traits: is_person.iter().map(|_| traits(random)).collect(),
        player_chance: [0.0, 50.0, 100.0][random.below(3) as usize],
        shield_chance: [0.0, 50.0, 200.0][random.below(3) as usize],
        water: (random.below(2) == 0).then(|| origin.z + random.between(-600.0, 600.0)),
        ground: (random.below(2) == 0).then(|| random.unit()),
        area: (random.below(4) == 0).then(|| [-1.0, 1.0].map(|sign| origin + sign * random.between(10.0, 3_000.0))),
        ..Around::new(game, is_person, references)
    }
}

impl Flight {
    /// Now and then lets the rest of the walls come, moves the weapon of what looks along a line, or feeds it.
    fn disturb(&mut self, game: &Game, random: &mut Random) {
        if random.below(4) == 0 {
            self.around.walls.iter_mut().for_each(|wall| wall.is_away = false);
            stage::STAGE.with_borrow_mut(|stage| stage.walls.clone_from(&self.around.walls));
        }
        if self.looks_along && random.below(4) == 0 {
            let angles = self.angles.map(|angle| angle + random.between(-0.1, 0.1));
            let position = self.origin + place(random, 50.0);
            self.around.muzzle = self.around.muzzle.map(|_| Muzzle { position, heading: angles[0], pitch: angles[1] });
            stage::STAGE.with_borrow_mut(|stage| stage.muzzle = Some((position, angles)));
        }
        if let Some(feed) = self.feed.filter(|_| random.below(5) == 0) {
            call(game, feed, self.theirs);
            if matches!(self.ours.kind, Kind::Beam(_)) {
                // `Launch` does this itself.
                put(self.theirs, at::AGE, 0.0_f32);
            }
            self.ours.feed(&self.shot, &mut self.random);
        }
    }

    /// Lets a frame pass on both sides, and compares them. Gives back what happened, or nothing
    /// if the last bits of a line decided what it meets.
    fn advance(&mut self, game: &Game, seconds: f32, case: &str) -> Option<Vec<Seen>> {
        update(game, self.theirs);
        let mut events = std::mem::take(&mut self.events);
        self.ours.update(&mut self.around.moment(seconds, &Rules::default(), &mut self.random, &mut events));
        // A mine finds its target on the way.
        let precision = match (self.looks_along, self.ours.target) {
            (true, _) => Precision::Near(1e-3),
            (false, Some(_)) => Precision::Near(1e-4),
            (false, None) => Precision::Exact,
        };
        let seen = seen_by_ours(&self.around, &events);
        let theirs_seen = stage::seen();
        if stage::was_close() && self.looks_along {
            return None;
        }
        precision.assert_same_events(&seen, &theirs_seen, case);
        assert_same_state(&self.ours, self.theirs, precision, case);
        let hides_trail = get::<u64>(self.theirs, at::FLAGS) & bit::HIDES_TRAIL != 0;
        assert_eq!(self.ours.state.contains(State::HIDES_TRAIL), hides_trail, "trail, {case}");
        if precision != Precision::Exact {
            take_over(&mut self.ours, self.theirs);
        }
        Some(seen)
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

/// What goes into a barrier and out of it, physics says. Only how long it stands is its own.
#[test]
#[ignore = "needs the game's executable and files"]
fn barriers_stand_as_long() {
    let class = Class { motion: Record::BARRIER, construct: 0x140fa2e60, prepare: 0x140fa3fa0, does: &["Ended"] };
    class.compare();
}
