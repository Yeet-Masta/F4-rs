//! Launching projectiles, and many of them at once, against the game's `Projectile::Launch` and
//! `Projectile::Manager`.

use std::{cell::RefCell, collections::HashMap, ffi::c_void};

use f4_core::random::Random;
use f4_forms::projectile::Projectile as Record;
use f4_gameplay::projectile::{
    Design, Event, Kind, Moment, Projectile, ProjectileKey, Projectiles, Rules, Shot, SpellCarried, State, Surface,
    Tracer, next_tracer, power_of_charge,
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use crate::{
    FRAME_TIME, Pair, Precision, RESET_VELOCITY, UPDATE, assert_same_state, launch_data,
    ours::{Around, seen_by_ours},
    pair, place, seconds_of_frame,
    stage::{self, Wall, at, bit, get, put},
    walls,
};

/// Where the game keeps its list of projectiles.
const MANAGER: usize = 0x1458d32f0;

thread_local! {
    /// What `initialize` has to know: the record of each of the game's projectiles, and the explosion of all.
    static LAUNCHED: RefCell<Vec<usize>> = RefCell::default();
}

/// Stands in for `Projectile::Initialize`, which loads the model: lets it be there at once.
extern "win64" fn initialize(projectile: usize) {
    /// The places of `Handle3DLoaded` and `InitializeImpl` among the functions of a projectile, and of `Add`.
    const HANDLE_MODEL: usize = 0x740;
    const INITIALIZE: usize = 0x710;
    const ADD: usize = 0x140fc91f0;
    const BASE: usize = 0xe0;
    const USERS: usize = 0x28;
    const IS_BEAM: u32 = Record::BEAM;
    const SHAPE_OF_CONE: usize = 0x290;

    type Step = unsafe extern "win64" fn(usize);
    // SAFETY: the addresses are those of functions with a projectile as their only argument that counts.
    let step = |address: usize| unsafe { std::mem::transmute::<usize, Step>(address) };

    let base: usize = get(projectile, BASE);
    let flags: u32 = get(base, 0xc0);
    put(projectile, USERS, get::<u32>(projectile, USERS) + 100);
    put(projectile, at::CELL, stage::cell());
    let body = stage::add_body();
    put(projectile, at::BODY, body);
    stage::place_body(body, Vec3::from_array(get(projectile, at::PLACE)));
    if flags & Record::MOTION == Record::CONE {
        put(projectile, SHAPE_OF_CONE, stage::ball(get(base, 0x124)));
    }
    let functions: usize = get(projectile, 0);
    let prepare = if flags & Record::MOTION == IS_BEAM { INITIALIZE } else { HANDLE_MODEL };
    // SAFETY: as above.
    unsafe {
        step(get(functions, prepare))(projectile);
        step(RESET_VELOCITY)(projectile);
    }
    put(projectile, at::FLAGS, get::<u64>(projectile, at::FLAGS) | bit::IS_LOADED);
    let (distance, time): (f32, f32) = (get(base, 0xe0), get(base, 0xe4));
    if flags & Record::HAS_OTHER_TRIGGER == 0 || distance <= 0.0 {
        put(projectile, at::TIMER, time);
    }
    LAUNCHED.with_borrow_mut(|launched| launched.push(projectile));
    // SAFETY: the signature of `Projectile::Manager::Add`.
    unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize)>(ADD)(get(MANAGER, 0), projectile) };
}

/// Stands in for what makes a job of the update of a projectile.
extern "win64" fn update_now(projectile: usize) {
    // SAFETY: the signature of `Projectile::Update`.
    unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn(usize, usize)>(UPDATE)(projectile, stage::cell()) };
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn yes() -> bool {
    true
}

/// The charge of every weapon, and how much each does.
const CHARGE: f32 = 0.625;
const DAMAGE: f32 = 12.5;

extern "win64" fn charge_of_weapon() -> f32 {
    CHARGE
}

extern "win64" fn damage_of_weapon() -> f32 {
    DAMAGE
}

/// Where all spells come from.
const CAST_FROM: Vec3 = Vec3::new(100.0, -200.0, 300.0);

/// Whoever carries a spell has somebody who cast it.
extern "win64" fn caster(projectile: usize) -> usize {
    const SPELL: usize = 0x1c8;
    get(projectile, SPELL)
}

extern "win64" fn place_of_caster(_caster: usize, place: *mut [f32; 3]) {
    // SAFETY: the game wants to have the place there.
    unsafe { *place = CAST_FROM.to_array() };
}

extern "win64" fn whole() -> f32 {
    1.0
}

/// Prepares the game to launch projectiles, with an empty list of them.
fn prepare(game: &mut Game) {
    const CREATE_MANAGER: usize = 0x140fc8fa0;
    const ANSWERED: [(usize, *const c_void); 20] = [
        (0x140fd0850, caster as *const c_void),
        (0x140c66dd0, place_of_caster as *const c_void),
        (0x140fcb6d0, initialize as *const c_void),
        (0x140fd9aa0, update_now as *const c_void),
        (0x140fd1ee0, nothing as *const c_void), // Projectile::PreCacheCollisionShapes
        (0x1403df920, nothing as *const c_void), // TESObjectCELL::AddReference
        (0x1403b6420, nothing as *const c_void), // TESObjectCELL::RemoveReference
        (0x14011b060, yes as *const c_void),     // whether the game made something, and no plugin has it
        (0x1403f4da0, nothing as *const c_void), // whether it has to stay
        (0x140d5b420, nothing as *const c_void), // TaskQueueInterface::QueueSet3DNull
        (0x140d241c0, nothing as *const c_void), // what deletes things later
        (0x140fc8c20, nothing as *const c_void), // Projectile::WobbleControl::Update
        (0x1406617f0, charge_of_weapon as *const c_void),
        (0x14065f030, damage_of_weapon as *const c_void),
        (0x140e00170, whole as *const c_void),   // the health of the weapon
        (0x140713bf0, yes as *const c_void),     // AIProcess::GetEquippedWeapon
        (0x140078040, nothing as *const c_void), // the effect of a spell
        (0x140e13a10, nothing as *const c_void), // whether somebody uses both hands
        (0x140dff2b0, nothing as *const c_void), // whether somebody fights
        (0x140699ae0, nothing as *const c_void), // who is to blame
    ];
    stage::prepare(game);
    for (address, function) in ANSWERED {
        // SAFETY: each has as many arguments as it looks at, in the places of the original's.
        unsafe { game.replace(address, function) };
    }
    let manager = stage::zeros(0x100);
    // SAFETY: the signature of the constructor, and the place of the pointer to what it makes.
    unsafe { game.function::<unsafe extern "win64" fn(usize) -> usize>(CREATE_MANAGER)(manager) };
    put(MANAGER, 0, manager);
    LAUNCHED.take();
}

/// Lets the game launch a projectile, and gives it.
fn launch(game: &Game, data: usize) -> usize {
    const LAUNCH: usize = 0x140fca260;
    const RESOLVE: usize = 0x14000ac90;
    let (mut handle, mut projectile) = (0_u32, 0_usize);
    // SAFETY: the signatures of `Projectile::Launch` and `GetSmartPointer`.
    unsafe {
        let launch: unsafe extern "win64" fn(*mut u32, usize) -> *mut u32 = game.function(LAUNCH);
        launch(&raw mut handle, data);
        let resolve: unsafe extern "win64" fn(*const u32, *mut usize) -> bool = game.function(RESOLVE);
        resolve(&raw const handle, &raw mut projectile);
    }
    projectile
}

/// A weapon of the game with these numbers.
struct Weapon {
    form: usize,
    kind: u8,
    pellets: u8,
    least_power: f32,
    can_be_charged: bool,
    speed: f32,
}

impl Weapon {
    const BOW: u8 = 7;

    fn new(game: &Game, random: &mut Random) -> Self {
        const SHOOTING: usize = 0x230;
        let form = game.create_form(f4_formats::plugin::Tag(*b"WEAP")).unwrap().address;
        let weapon = Self {
            form,
            kind: [Self::BOW, 9, 9, 1][random.below(4) as usize],
            pellets: [0, 1, 1, 6, 255][random.below(5) as usize],
            least_power: random.unit(),
            can_be_charged: random.below(2) == 0,
            speed: random.between(0.3, 1.5),
        };
        let shooting = stage::zeros(0x80);
        put(shooting, 0x2c, weapon.pellets);
        put(form, SHOOTING, shooting);
        put(form, 0x260, weapon.speed);
        put(form, 0x290, if weapon.can_be_charged { 1.0_f32 } else { 0.0 });
        put(form, 0x294, weapon.least_power);
        put(form, 0x2a8, 0_u32);
        put(form, 0x2cf, weapon.kind);
        weapon
    }
}

/// A shot that the original and ours get to launch.
struct Launched<'a> {
    pair: Pair,
    design: Design,
    shooter: usize,
    source: Option<u32>,
    angles: [f32; 2],
    origin: Vec3,
    /// What fired it, if it was no spell and nobody forgot it.
    weapon: Option<&'a Weapon>,
    spell: Option<SpellCarried>,
    power: f32,
    scale: f32,
}

/// What is launched again now and then, so that flames and beams are fed.
type Recent = (Pair, Design, usize, Option<u32>);

impl<'a> Launched<'a> {
    fn new(
        game: &Game,
        around: &Around,
        weapons: &'a [Weapon],
        recent: Option<Recent>,
        number: u32,
        random: &mut Random,
    ) -> Self {
        let (pair, design, shooter, source) = match recent {
            Some((pair, design, shooter, source)) if random.below(3) > 0 => {
                let source = if random.below(4) == 0 { Some(random.below(3)) } else { source };
                let shooter = if random.below(4) == 0 { random.below(3) as usize } else { shooter };
                (pair, design, shooter, source)
            }
            _ => anything(game, around, number, random),
        };
        let carries_spell = random.below(3) == 0;
        let normal = match random.below(4) {
            0 => Vec3::Z,
            1 => Vec3::new(random.signed_unit(), random.signed_unit(), 0.0).normalize(),
            _ => place(random, 1.0).normalize(),
        };
        let surface = Some(Surface { normal, cast_from: CAST_FROM });
        Self {
            pair,
            design,
            shooter,
            source,
            angles: [random.angle(), random.between(-1.4, 1.4)],
            origin: place(random, 5_000.0),
            weapon: (!carries_spell && random.below(2) == 0)
                .then(|| &weapons[random.below(weapons.len() as u32) as usize]),
            spell: carries_spell.then_some(SpellCarried { surface, explosion: None }),
            // Only spells have a power of their own.
            power: if carries_spell { random.unit() } else { 1.0 },
            scale: random.between(0.5, 2.0),
        }
    }

    /// What the original gets.
    fn data(&self, references: &[usize]) -> usize {
        const NORMAL: usize = 0xc;
        const WEAPON: usize = 0x30;
        const SPELL: usize = 0x68;
        const SOURCE: usize = 0x70;
        const AREA_OF_SPELL: usize = 0x80;
        const POWER: usize = 0x84;
        const SCALE: usize = 0x88;
        const NO_SOURCE: u32 = 4;

        let data = launch_data(&self.pair, self.origin, self.angles, references[self.shooter], 0);
        put(data, WEAPON, self.weapon.map_or(0, |weapon| weapon.form));
        put(data, SPELL, if self.spell.is_some() { stage::node(0) } else { 0 });
        put(data, SOURCE, self.source.unwrap_or(NO_SOURCE));
        put(data, AREA_OF_SPELL, AREA);
        put(data, SCALE, self.scale);
        if let Some(surface) = self.spell.and_then(|spell| spell.surface) {
            put(data, NORMAL, surface.normal.to_array());
        }
        put(data, POWER, self.power);
        data
    }

    /// What ours gets. `shots_since_tracer` is of those who are looked at closely.
    fn shot(&self, around: &Around, shots_since_tracer: &mut [u8; 2]) -> Shot {
        let charged = self.weapon.filter(|weapon| {
            around.is_person[self.shooter]
                && (7..=9).contains(&weapon.kind)
                && (weapon.can_be_charged || weapon.kind == Weapon::BOW)
        });
        let damage = self.weapon.map_or(0.0, |_| DAMAGE);
        Shot {
            power: self.power,
            scale: self.scale,
            pellets: self.weapon.map_or(1, |weapon| weapon.pellets),
            charge: charged.map_or(1.0, |weapon| power_of_charge(CHARGE, weapon.least_power)),
            bow_speed: self.weapon.filter(|weapon| weapon.kind == Weapon::BOW).map(|weapon| weapon.speed),
            spell: self.spell,
            source: self.source,
            area: AREA,
            tracer: match shots_since_tracer.get_mut(self.shooter) {
                Some(shots) => next_tracer(shots, &self.design),
                None => Tracer::ByChance,
            },
            ..around.shot(self.origin, self.angles, Some(self.shooter), None, damage, State::empty())
        }
    }

    /// Compares what both sides made of it.
    fn compare(&self, ours: &Projectile, theirs: usize, case: &str) {
        const WIDTH_OF_BARRIER: usize = 0x270;
        assert_eq!(ours.impacts.len(), 0);
        let is_arrow = matches!(ours.kind, Kind::Arrow(_));
        // How fast arrows of other weapons fly would hang on their animation.
        if self.weapon.is_none_or(|weapon| weapon.kind == Weapon::BOW || !is_arrow) {
            let is_laid = matches!(ours.kind, Kind::Grenade { .. }) && self.design.is_mine() && self.spell.is_some();
            let precision = if is_laid { Precision::Near(1e-3) } else { Precision::Exact };
            assert_same_state(ours, theirs, precision, case);
        }
        let numbers = [ours.power, ours.damage, ours.scale];
        let theirs_numbers = [at::POWER, at::DAMAGE, at::SCALE].map(|offset| get::<f32>(theirs, offset));
        Precision::Near(1e-6).assert_same("power", &numbers, &theirs_numbers, case);
        if let Kind::Barrier { width } = ours.kind {
            assert_eq!(width, get::<f32>(theirs, WIDTH_OF_BARRIER), "{case}");
        }
    }
}

/// A projectile of any kind that somebody may fire.
fn anything(game: &Game, around: &Around, number: u32, random: &mut Random) -> Recent {
    const MOTIONS: [u32; 7] =
        [Record::MISSILE, Record::ARROW, Record::GRENADE, Record::BEAM, Record::FLAMES, Record::CONE, Record::BARRIER];
    const TRACER_INTERVAL: usize = 0x148;
    let mut pair = pair(game, random, &MOTIONS);
    // What they hit at once is compared elsewhere.
    pair.set_flags(pair.record.flags & !Record::HITS_AT_ONCE);
    let tracer_interval = [0_u8, 1, 3, 200][random.below(4) as usize];
    put(pair.form.address, TRACER_INTERVAL, tracer_interval);
    let record = Record { tracer_interval, ..pair.record.clone() };
    let design = around.design_numbered(&record, false, number + 10);
    (pair, design, random.below(3) as usize, [None, Some(random.below(3))][random.below(2) as usize])
}

/// The area of the spells, in feet.
const AREA: i32 = 15;

#[test]
#[ignore = "needs the game's executable and files"]
fn shots_become_the_same_projectiles() {
    const SHOTS: u32 = 4_000;
    const PROCESS: usize = 0x300;

    let mut game = game();
    prepare(&mut game);
    let mut random = Random::new(2);
    let rules = Rules::default();
    let is_person = [true, true, false, true];
    let references: Vec<_> = is_person.iter().map(|&is_person| stage::reference(&game, is_person)).collect();
    for &person in &references[..2] {
        // Only those who are looked at closely count their shots.
        let process = stage::zeros(0x400);
        put(process, 0x10, stage::zeros(0x600));
        put(person, PROCESS, process);
    }
    let around = Around::new(&game, &is_person, references.clone());
    stage::set(&game, Vec::new(), references.clone(), false);
    stage::meet(&game, &[], references[3]);
    let weapons: Vec<_> = (0..20).map(|_| Weapon::new(&game, &mut random)).collect();
    let mut shots_since_tracer = [0_u8; 2];
    let mut ours = Projectiles::default();
    let mut keys = HashMap::<usize, ProjectileKey>::new();
    let mut fed = 0;
    let mut recent = None;
    for number in 0..SHOTS {
        let launched = Launched::new(&game, &around, &weapons, recent.take(), number, &mut random);
        let Launched { shooter, source, design, .. } = launched;
        let case = format!("shot {number} of {shooter} from {source:?}, flags {:x}", design.flags);
        let mut own_random = game.random(random.number());
        let theirs = launch(&game, launched.data(&references));
        // The spin of grenades comes from the same numbers, but later in the original.
        stage::seen();

        let shot = launched.shot(&around, &mut shots_since_tracer);
        let mut events = Vec::new();
        let key = ours
            .launch(design, &shot, &mut around.moment(0.0, &rules, &mut own_random, &mut events))
            .expect("all kinds are known");
        let projectile = ours.get(key).unwrap();
        if let Some(before) = keys.insert(theirs, key) {
            assert_eq!(before, key, "{case}");
            fed += 1;
        } else {
            assert!(!keys.iter().any(|(&other, &known)| other != theirs && known == key), "{case}");
            launched.compare(projectile, theirs, &case);
        }
        let is_tracer = get::<u64>(theirs, at::FLAGS) & bit::IS_TRACER != 0;
        assert_eq!(projectile.state.contains(State::TRACER), is_tracer, "{case}");
        recent = Some((launched.pair, design, shooter, source));
    }
    assert!(fed > 200, "only {fed} were fed");
}

/// Walls on both sides, for shots in all directions.
fn walls_around(random: &mut Random, is_person: &[bool]) -> Vec<Wall> {
    let mut all = Vec::new();
    while all.len() < 15 {
        let way = place(random, 8_000.0);
        all.extend(walls(random, Vec3::ZERO, way, is_person));
    }
    all.truncate(15);
    all
}

#[test]
#[ignore = "needs the game's executable and files"]
fn many_move_in_the_same_order() {
    const ROUNDS: u32 = if cfg!(debug_assertions) { 30 } else { 150 };
    const FRAMES: u32 = 200;
    const MANAGE: usize = 0x140fc9330;
    const MOTIONS: [u32; 4] = [Record::MISSILE, Record::ARROW, Record::CONE, Record::ARROW];

    let mut game = game();
    prepare(&mut game);
    let _starts = stage::note_hits(&mut game);
    let mut random = Random::new(3);
    let rules = Rules::default();
    let is_person = [true, false, true, true];
    let references: Vec<_> = is_person.iter().map(|&is_person| stage::reference(&game, is_person)).collect();
    let mut most_sticking = 0;
    for round in 0..ROUNDS {
        prepare(&mut game);
        let mut around = Around::new(&game, &is_person, references.clone());
        around.walls = walls_around(&mut random, &is_person);
        // Most things hold arrows.
        around.walls.iter_mut().for_each(|wall| wall.material = if random.below(4) == 0 { 1 } else { 2 });
        for &reference in &references {
            put(reference, at::PLACE, place(&mut random, 3_000.0).to_array());
        }
        stage::set(&game, around.walls.clone(), references.clone(), false);
        stage::meet(&game, &[], references[3]);
        let mut own_random = game.random(round);
        let mut ours = Projectiles::default();
        let mut keys = HashMap::<usize, ProjectileKey>::new();
        let seconds = seconds_of_frame(&mut random);
        // SAFETY: a number of the game.
        unsafe { *game.global(FRAME_TIME) = seconds };
        let parameters = stage::zeros(0x100);
        for frame in 0..FRAMES {
            let mut events = Vec::<Event>::new();
            let mut moment =
                Moment { seconds, rules: &rules, surroundings: &around, random: &mut own_random, events: &mut events };
            if frame < FRAMES / 2 && random.below(2) == 0 {
                let mut pair = pair(&game, &mut random, &MOTIONS);
                pair.set_flags(
                    pair.record.flags & !(Record::HITS_AT_ONCE | Record::HAS_OTHER_TRIGGER | Record::SEEKS_TARGET),
                );
                put(pair.form.address, 0x148, 0_u8);
                let record = Record { tracer_interval: 0, ..pair.record.clone() };
                let angles = [random.angle(), random.between(-1.4, 1.4)];
                let origin = place(&mut random, 1_000.0);
                let theirs = launch(&game, launch_data(&pair, origin, angles, references[1], 0));
                let shot = around.shot(origin, angles, Some(1), None, 0.0, State::empty());
                let design = around.design_numbered(&record, false, 10);
                keys.insert(theirs, ours.launch(design, &shot, &mut moment).unwrap());
            }
            // SAFETY: the signature of `Projectile::Manager::Update`.
            unsafe {
                game.function::<unsafe extern "win64" fn(usize, usize)>(MANAGE)(get(MANAGER, 0), parameters);
            }
            let mut ours_events = Vec::new();
            ours.update(&mut moment, |_, event| ours_events.push(event));
            let case = format!("round {round}, frame {frame}");
            Precision::Exact.assert_same_events(&seen_by_ours(&around, &ours_events), &stage::seen(), &case);
            let count = |offset: usize| get::<u32>(get(MANAGER, 0), offset) as usize;
            let (flying, sticking) = (count(0x8 + 0x10), count(0x20 + 0x10));
            assert_eq!(ours.iter().count(), flying + sticking, "{case}");
            most_sticking = most_sticking.max(sticking);
            for (&theirs, &key) in &keys {
                if let Some(projectile) = ours.get(key) {
                    assert_same_state(projectile, theirs, Precision::Exact, &case);
                }
            }
        }
    }
    assert_eq!(most_sticking, 15, "the limit was never reached");
}
