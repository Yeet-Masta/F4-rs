//! Whole lives of projectiles of each record of the owner, from the launch until they are gone: the same requests to
//! light, sound, effects and explosions in the same order, and the same bytes in saves at any time.

use std::{collections::BTreeMap, fs, sync::LazyLock};

use f4_core::{
    maths::{AngleOrder, Transform, rotation},
    random::Random,
};
use f4_formats::{
    plugin::{self, Fields, Item, Items, Tag},
    save::Kind as KindOfForm,
};
use f4_forms::{FormId, FormType, Link, projectile::Projectile as Record};
use f4_gameplay::projectile::{
    Event, FiredWith, Flames, Kind, Known, Muzzle, OnHit, Pinned, Projectile, Rules, Shot, Stance, State, Struck,
    contact::Material, saved::PlaceOfBody,
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
    shading::Memory,
};
use f4_physics::BodyKey;
use f4_save::{
    ChangedForm, FormNumbers, Reader, Writer,
    projectile::{Flight, FlightKind},
};
use f4_world::ReferenceKey;
use glam::Vec3;

use crate::{
    assert_near, call,
    ours::{Around, record_of},
    rotation_of, rows,
    stage::{self, Owner, Traits, Wall, at, bit, get, put},
    trace::{self, Trace},
};

/// Where nodes of the scene have how they are turned and where they are, as their parent sees it.
pub const LOCAL: usize = 0x30;

/// Places of more fields of the game's `Projectile`.
pub mod more {
    pub const ID: usize = 0x14;
    pub const BASE: usize = 0xe0;
    pub const LOADED: usize = 0xf0;
    /// The model of the flash at the weapon.
    pub const FLASH: usize = 0x1f0;
    pub const HOLD: usize = 0x130;
    pub const CARGO: usize = 0x178;
    pub const WEAPON: usize = 0x238;
    pub const AMMO: usize = 0x248;
    pub const SLOT: usize = 0x250;
    pub const PINNED: usize = 0x270;
    pub const PINNED_AT: usize = 0x2a0;
    /// These two are in what it hit.
    pub const STRUCK: usize = 0x20;
    pub const MATERIAL: usize = 0x30;
    pub const POISON: usize = 0x2c0;
}

/// The fields of each projectile of the owner that say how it behaves.
static RECORDS: LazyLock<Vec<Vec<u8>>> = LazyLock::new(|| {
    fn find(items: Items<'_>, found: &mut Vec<Vec<u8>>) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) if record.tag == Record::TAG => {
                    let data = record.data().unwrap();
                    let field = Fields::new(&data).map(Result::unwrap).find(|field| field.tag == Tag(*b"DNAM"));
                    let data = field.unwrap().data;
                    found.push([b"DNAM".as_slice(), &(data.len() as u16).to_le_bytes(), data].concat());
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

/// A class of the game's projectiles.
struct Class {
    motion: u32,
    /// The constructor from what is known about the launch, and the one for what a save has.
    construct: usize,
    construct_empty: usize,
    tag: [u8; 4],
}

const CLASSES: [Class; 7] = [
    Class { motion: Record::MISSILE, construct: 0x140fc3220, construct_empty: 0x140fc3130, tag: *b"PMIS" },
    Class { motion: Record::ARROW, construct: 0x140fa20c0, construct_empty: 0x140fa2030, tag: *b"PARW" },
    Class { motion: Record::GRENADE, construct: 0x140fb8880, construct_empty: 0x140fb8760, tag: *b"PGRE" },
    Class { motion: Record::BEAM, construct: 0x140fa4350, construct_empty: 0x140fa4220, tag: *b"PBEA" },
    Class { motion: Record::FLAMES, construct: 0x140fb6e90, construct_empty: 0x140fb6e00, tag: *b"PFLA" },
    Class { motion: Record::CONE, construct: 0x140fa77b0, construct_empty: 0x140fa7700, tag: *b"PCON" },
    Class { motion: Record::BARRIER, construct: 0x140fa2e60, construct_empty: 0x140fa2db0, tag: *b"PBAR" },
];

/// Where the game keeps the state of loading, and the bit that says that a save is being loaded.
const SAVE_LOAD: usize = 0x145a73360;
const LOADING: usize = 0x360;
const IS_LOADING: u32 = 1 << 1;
/// Where the game has how long the frame takes.
const FRAME_TIME: usize = 0x145b5b6d0;
/// `Projectile::Update`, which looks at its second argument only if there is a model.
const UPDATE: usize = 0x140fcc3b0;
/// `Projectile::Do3DLoaded`.
const START: usize = 0x140fd2ff0;
/// The places of these among the functions of each form.
const SAVE: usize = 17 * 8;
const LOAD: usize = 18 * 8;
const FINISH_LOADING: usize = 20 * 8;

/// The numbers of the forms of the test. All are of the first plugin.
const FIRST_REFERENCE: u32 = 0x1000;
const EXPLOSION: FormId = FormId(0x2000);
const AMMO: FormId = FormId(0x2001);
const POISON: FormId = FormId(0x2002);
const CARGO: FormId = FormId(0x2003);
const WEAPON: FormId = FormId(0x2004);
/// That of all materials, as [`Around`] has it.
const MATERIAL: u32 = 3;
/// That of projectiles, which the game makes while it runs.
const MADE_BY_GAME: u32 = 0xff00_0800;

/// Our side of the references that both know by number.
struct Registry<'a> {
    around: &'a Around,
    cargo: ReferenceKey,
}

impl Known for Registry<'_> {
    fn id(&self, key: ReferenceKey) -> FormId {
        if key == self.cargo { CARGO } else { FormId(FIRST_REFERENCE + self.around.index(key) as u32) }
    }

    fn key(&self, id: FormId) -> Option<ReferenceKey> {
        if id == CARGO { Some(self.cargo) } else { self.around.keys.get((id.0 - FIRST_REFERENCE) as usize).copied() }
    }

    fn struck(&self, key: ReferenceKey, limb: Option<u32>) -> Struck {
        f4_gameplay::projectile::Target { limb, ..self.around.target(self.around.index(key)) }.into()
    }

    fn material(&self, id: FormId, _fired_with: &FiredWith) -> Option<Material> {
        let material = Material { kind: Link::new(id), holds_arrows: false, result: None, mark_widths: None };
        (id == FormId(MATERIAL)).then_some(material)
    }

    /// Nothing in the test has a model to count bodies in.
    fn place_of_body(&self, _owner: ReferenceKey, _body: BodyKey) -> Option<PlaceOfBody> {
        None
    }

    fn body_at(&self, _owner: ReferenceKey, _place: PlaceOfBody) -> Option<BodyKey> {
        None
    }
}

/// What a save of the original says about a projectile, read by our reader.
fn saved_by_game(game: &Game, class: &Class, projectile: usize) -> (Flight, FlightKind) {
    let bytes = bytes_of_game(game, projectile);
    let mut numbers = FormNumbers::new(Vec::new());
    let kind = KindOfForm::from_tag(Tag(class.tag)).unwrap();
    let read = ChangedForm::read(kind, FormId(1), 0, Reader::new(&bytes, &numbers, 68)).unwrap();
    let mut writer = Writer::new(&mut numbers);
    read.write(&mut writer);
    assert_eq!(writer.finish(), bytes);
    match read {
        ChangedForm::Projectile(projectile) => projectile.flight.unwrap(),
        other => panic!("{other:?} is no projectile"),
    }
}

/// The bytes that the original writes, without those that all references share.
fn bytes_of_game(game: &Game, projectile: usize) -> Vec<u8> {
    const CONSTRUCT: usize = 0x140d09300;
    let bytes = vec![0_u8; 0x10000];
    let mut buffer = Memory::new();
    // SAFETY: the constructor fills an object that is large enough, and `SaveGame` has this signature. There is more
    // room than is needed, so the game does not look for more.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(CONSTRUCT)(&raw mut *buffer);
        buffer.set(0x08, bytes.as_ptr());
        buffer.set(0x10, bytes.len() as u32);
        buffer.set(0x14, 0_u32);
        let save: unsafe extern "win64" fn(usize, *mut Memory) = game.function(get(get(projectile, 0), SAVE));
        save(projectile, &raw mut *buffer);
    }
    let length = buffer.get::<u32>(0x14) as usize;
    bytes[..length].to_vec()
}

/// Lets the original read what it wrote about one into another one.
fn load_by_game(game: &Game, bytes: &[u8], projectile: usize) {
    const CONSTRUCT: usize = 0x140123f00;
    const POSITION: usize = 0x24;
    const LAYOUT: usize = 0x4b;
    let mut buffer = Memory::new();
    // SAFETY: as for saving. The buffer has the bytes and their number.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(CONSTRUCT)(&raw mut *buffer);
        buffer.set(0x08, bytes.as_ptr());
        buffer.set(0x20, bytes.len() as u32);
        buffer.set(LAYOUT, 68_u8);
        for function in [LOAD, FINISH_LOADING] {
            let load: unsafe extern "win64" fn(usize, *mut Memory) = game.function(get(get(projectile, 0), function));
            load(projectile, &raw mut *buffer);
        }
    }
    assert_eq!(buffer.get::<u32>(POSITION) as usize, bytes.len(), "the game read another number of bytes");
}

/// All numbers of a flight that may differ in their last bits, and the flight without them.
fn split(saved: &(Flight, FlightKind)) -> (Vec<f32>, (Flight, FlightKind)) {
    let (mut flight, mut kind) = saved.clone();
    let mut numbers = Vec::new();
    let mut take = |some: &mut [f32]| {
        numbers.extend_from_slice(some);
        some.fill(0.0);
    };
    take(&mut flight.direction);
    take(&mut flight.velocity);
    take(&mut flight.offset.rotation);
    take(&mut flight.offset.translation);
    take(std::slice::from_mut(&mut flight.distance));
    take(std::slice::from_mut(&mut flight.range));
    for impact in &mut flight.impacts {
        take(&mut impact.position);
        take(&mut impact.normal);
    }
    if let FlightKind::Cone(cone) = &mut kind {
        take(&mut cone.origin);
    }
    (numbers, (flight, kind))
}

/// One projectile on both sides.
struct Life<'a> {
    game: &'a Game,
    class: &'static Class,
    form: GameForm,
    record: Record,
    around: Around,
    cargo: ReferenceKey,
    cargo_of_game: usize,
    theirs: usize,
    ours: Projectile,
    random: Random,
    /// Whether it looks along lines, whose last bits differ.
    looks_along: bool,
}

/// What is the same for all lives.
struct Setting {
    /// Four objects and four people.
    known: [[usize; 4]; 2],
    /// The stand-ins for ammunition, poison and what is shot.
    ammo: usize,
    poison: usize,
    weapon: usize,
    cargo: usize,
}

fn place(random: &mut Random, size: f32) -> Vec3 {
    Vec3::from_array([(); 3].map(|()| random.between(-size, size)))
}

/// A record of the owner. The game would take the numbers of other forms in it for pointers.
fn load_record(game: &Game, bytes: &[u8]) -> (GameForm, Record) {
    const SOUND: usize = 0xf0;
    let form = game.load_form(Record::TAG, 131, bytes);
    for offset in [0xe8, 0x108, 0x110, 0x118, 0x130, 0x138] {
        put(form.address, offset, 0_usize);
    }
    put(form.address, SOUND, trace::any_sound());
    let record = record_of(form.address);
    (form, record)
}

/// Walls, things and people around a shot.
fn walls(random: &mut Random, origin: Vec3, way: Vec3, is_person: &[bool]) -> Vec<Wall> {
    const LAYERS: [u32; 6] = [1, 4, 5, 11, 12, 33];
    (0..random.below(5))
        .map(|_| {
            let owner = random.below(is_person.len() as u32 + 1) as usize;
            Wall {
                point: origin + way * random.unit() * random.unit(),
                normal: place(random, 1.0).normalize(),
                layer: LAYERS[random.below(LAYERS.len() as u32) as usize],
                owner: match is_person.get(owner) {
                    None => Owner::World,
                    Some(false) => Owner::Object(owner),
                    Some(true) => Owner::Person(owner),
                },
                piece: random.below(1_000),
                is_movable: random.below(2) == 0,
                is_shield: random.below(2) == 0,
                material: random.below(3) as u8,
                ..Wall::default()
            }
        })
        .collect()
}

/// What the original gets to launch a projectile.
fn launch_data(form: usize, origin: Vec3, [heading, pitch]: [f32; 2], shooter: usize, target: usize) -> usize {
    let data = stage::zeros(0xa0);
    put(data, 0x0, origin.to_array());
    put(data, 0x18, form);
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

impl<'a> Life<'a> {
    /// Launches one on both sides, and compares what comes of that.
    #[expect(clippy::too_many_lines, reason = "it is one step after the other, on both sides")]
    fn begin(game: &'a Game, setting: &Setting, class: &'static Class, record: &[u8], random: &mut Random) -> Self {
        const FLAGS: usize = 0xc0;

        let (form, mut record) = load_record(game, record);
        record.flags = record.flags & !Record::MOTION | class.motion;
        put(form.address, FLAGS, record.flags);
        let origin = place(random, 5_000.0);
        let angles = [random.angle(), random.between(-1.4, 1.4)];
        let is_person = [random.below(2) == 0, random.below(2) == 0, false, true];
        let references: Vec<_> = (0..4).map(|index| setting.known[usize::from(is_person[index])][index]).collect();
        for (index, &reference) in references.iter().enumerate() {
            put(reference, at::PLACE, (origin + place(random, 2_000.0)).to_array());
            put(reference, at::ANGLE, [random.between(-1.4, 1.4), 0.0, random.angle()]);
            put(reference, more::ID, FIRST_REFERENCE + index as u32);
        }
        let shooter = (random.below(3) > 0).then_some(0);
        let target = (random.below(3) == 0 && class.motion != Record::GRENADE).then_some(1);
        let address = |index: Option<usize>| index.map_or(0, |index| references[index]);

        let data = launch_data(form.address, origin, angles, address(shooter), address(target));
        let theirs = construct(game, |projectile| {
            // SAFETY: the signature of the constructors.
            unsafe {
                game.function::<unsafe extern "win64" fn(usize, usize, i32) -> usize>(class.construct)(
                    projectile, data, AREA,
                )
            };
        });
        let reach = record.range.clamp(100.0, 20_000.0);
        let level = angles[1].cos();
        let forward = Vec3::new(angles[0].sin() * level, angles[0].cos() * level, -angles[1].sin());
        let mut around = Around {
            // The player, who comes last, listens and is not hit.
            walls: walls(random, origin, forward * reach, &is_person[..3]),
            traits: vec![Traits::default(); 4],
            muzzle: Some(Muzzle { position: origin, heading: angles[0], pitch: angles[1] }),
            shield_chance: [0.0, 50.0, 200.0][random.below(3) as usize],
            has_person_as_shooter: shooter.is_some_and(|index| is_person[index]),
            water: (random.below(3) == 0).then(|| origin.z + random.between(-600.0, 600.0)),
            ..Around::new(game, &is_person, references.clone())
        };
        // What a weapon does to people is compared elsewhere, and how fast its arrows are hangs on its animation.
        let meets_people = around.walls.iter().any(|wall| matches!(wall.owner, Owner::Person(_)))
            || target.is_some_and(|index| is_person[index]);
        let has_weapon = !meets_people && class.motion != Record::ARROW && random.below(2) == 0;
        if has_weapon {
            let (result, least) = (random.below(5), random.unit());
            let widths = [least, least + random.between(0.0, 10.0)];
            around.of_weapon = Some((OnHit::of_number(result), widths));
            trace::set_impact(result as u8, widths);
            put(theirs, more::WEAPON, setting.weapon);
        }
        put(around.explosion, more::ID, EXPLOSION.0);
        trace::listen(origin + forward * reach * random.unit() + place(random, 400.0));
        set_stage(game, class, &around, theirs, address(shooter));
        stage::turn_model(&rotation::from_angles(AngleOrder::Zxy, Vec3::new(angles[1], 0.0, angles[0])));
        let life_data = LifeData::any(random, class, shooter.is_some() && record.flags & Record::EXPLODES != 0);
        life_data.give_to(theirs, &around, setting, target.map(|index| stage::handle(game, around.references[index])));
        if class.motion == Record::CONE {
            const SHAPE: usize = 0x290;
            put(theirs, SHAPE, stage::ball(record.radius));
        }
        if record.flags & Record::HAS_MUZZLE_LIGHT != 0 {
            put(theirs, more::FLASH, stage::node(0));
        }
        trace::watch(theirs);

        let seed = random.number();
        let mut own_random = game.random(seed);
        let cargo = ReferenceKey::default();
        let state = if class.motion == Record::GRENADE { State::empty() } else { life_data.state };
        let shot = Shot {
            fired_with: FiredWith {
                weapon: has_weapon.then_some(WEAPON),
                ammo: Some(AMMO),
                slot: life_data.slot,
                poison: (class.motion == Record::ARROW).then_some(POISON),
                ..FiredWith::default()
            },
            cargo: life_data.has_cargo.then_some(cargo),
            area: AREA,
            ..around.shot(origin, angles, shooter, target, life_data.damage, state)
        };
        let mut design = around.design(&record, life_data.explodes);
        if let Some(charge) = &mut design.explosion {
            charge.explosion = Link::new(EXPLOSION);
        }
        let (mut events, rules) = (Vec::new(), Rules::default());
        let mut moment = around.moment(0.0, &rules, &mut own_random, &mut events);
        let ours = Projectile::launch(design, &shot, &mut moment).expect("a projectile");
        let mut life = Self {
            game,
            class,
            form,
            record,
            looks_along: class.motion == Record::FLAMES || ours.state.contains(State::IS_LINE),
            around,
            cargo,
            cargo_of_game: setting.cargo,
            theirs,
            ours,
            random: own_random,
        };
        put(theirs, at::FLAGS, get::<u64>(theirs, at::FLAGS) | life_data.bits);
        life.start(None);
        let traces = trace::of_ours(&life.around, &events);
        life.compare_traces(&traces, &format!("launch of {:?}", life.ours));
        if let Some(hold) = life_data.hold {
            life.ours.hold = hold;
        }
        life.ours.pinned = life_data.pinned;
        if let Kind::Flames(flames) = &mut life.ours.kind {
            const ANGLE: usize = 0x274;
            flames.angle = Flames::angle_of_model(0.5);
            put(theirs, ANGLE, flames.angle);
        }
        if life.ours.state.contains(State::HIDES_TRAIL) {
            // That comes with the model.
            put(theirs, at::FLAGS, get::<u64>(theirs, at::FLAGS) | bit::HIDES_TRAIL);
        }
        life
    }

    /// Lets the original do what it does when the model is there. `loading` is whether that is after a save was read.
    fn start(&self, loading: Option<()>) {
        /// `Projectile::Initialize` adds it to the list of all, and says so here.
        const IS_LISTED: u64 = 1 << 16;
        let state: usize = get(SAVE_LOAD, 0);
        put(state, LOADING, if loading.is_some() { IS_LOADING } else { 0 });
        if self.class.motion == Record::BEAM && loading.is_none() {
            // The first thing that `Initialize` calls.
            const INITIALIZE: usize = 0x710;
            call(self.game, get(get(self.theirs, 0), INITIALIZE), self.theirs);
        }
        call(self.game, START, self.theirs);
        put(state, LOADING, 0_u32);
        // From now on, others notice a grenade only if they have it in their pocket.
        stage::STAGE.with_borrow_mut(|stage| stage.has_grenade = self.class.motion == Record::GRENADE);
        put(self.theirs, at::FLAGS, get::<u64>(self.theirs, at::FLAGS) | IS_LISTED);
    }

    fn tolerance(&self) -> f32 {
        match (self.looks_along, self.class.motion) {
            (true, _) => 1e-3,
            (_, Record::GRENADE) => 1e-5,
            _ if self.ours.target.is_some() => 1e-4,
            _ => 0.0,
        }
    }

    fn compare_traces(&self, ours: &[Trace], case: &str) {
        let theirs = trace::theirs();
        let same_kinds = ours.iter().map(Trace::kind).eq(theirs.iter().map(Trace::kind));
        assert!(same_kinds, "ours {ours:?}, theirs {theirs:?}, {case}");
        for (ours, theirs) in ours.iter().zip(&theirs) {
            // What goes to physics was converted to its units and back.
            assert_near(ours.kind().0, &ours.numbers(), &theirs.numbers(), self.tolerance().max(1e-6), case);
        }
    }

    /// What both sides write into a save, which has to be the same.
    fn compare_saves(&self, case: &str) {
        let registry = Registry { around: &self.around, cargo: self.cargo };
        let ours = self.ours.saved(&registry);
        for index in 0..get::<u32>(self.theirs, at::IMPACT_COUNT) as usize {
            const IS_BACK: usize = 0x5b;
            if !self.looks_along {
                // For what is in no cell, as all things here and the ground anywhere, the original never sets this, and
                // saves what was there before.
                put(self.impact(index), IS_BACK, false);
            }
            let material: usize = get(self.impact(index), more::MATERIAL);
            if material != 0 {
                put(material, more::ID, MATERIAL);
            }
        }
        let theirs = saved_by_game(self.game, self.class, self.theirs);
        if self.tolerance() == 0.0 {
            assert_eq!(ours, theirs, "{case}");
            return;
        }
        let ((ours, our_rest), (theirs, their_rest)) = (split(&ours), split(&theirs));
        assert_eq!(our_rest, their_rest, "{case}");
        assert_near("save", &ours, &theirs, self.tolerance(), case);
    }

    /// What the original has about something that it hit.
    fn impact(&self, index: usize) -> usize {
        const SIZE: usize = 0x60;
        get::<usize>(self.theirs, at::IMPACTS) + index * SIZE
    }

    /// Lets a frame pass on both sides, and compares them. Gives back what happened, or nothing if the last bits of a
    /// line decided what it meets.
    fn advance(&mut self, seconds: f32, case: &str) -> Option<Vec<Trace>> {
        // SAFETY: the signature of `Update`.
        unsafe { self.game.function::<unsafe extern "win64" fn(usize, usize)>(UPDATE)(self.theirs, stage::cell()) };
        let (mut events, rules) = (Vec::<Event>::new(), Rules::default());
        self.ours.update(&mut self.around.moment(seconds, &rules, &mut self.random, &mut events));
        if stage::was_close() && self.looks_along {
            return None;
        }
        let traces = trace::of_ours(&self.around, &events);
        self.compare_traces(&traces, case);
        if let Some(Event::Left(left)) = events.iter().find(|event| matches!(event, Event::Left(_))) {
            let [pitch, _, heading] = get::<[f32; 3]>(self.cargo_of_game, at::ANGLE);
            let place: [f32; 3] = get(self.cargo_of_game, at::PLACE);
            assert_near("place of cargo", &left.position.to_array(), &place, self.tolerance(), case);
            // The angle by which something falls comes from an arccosine near 1, which makes much of a last bit.
            assert_near("angles of cargo", &left.angles, &[heading, pitch], self.tolerance() * 20.0, case);
            assert_eq!((left.thing, left.owner), (self.cargo, self.ours.shooter), "{case}");
        }
        self.compare_saves(case);
        if let Some(drawn) = self.ours.drawn() {
            let model = stage::model_node();
            let rotation = rotation_of(get(model, LOCAL));
            // Turned with fast sines and square roots from a table.
            assert_near("model", &drawn.rotation.to_cols_array(), &rotation.to_cols_array(), 5e-3, case);
            let place: [f32; 3] = get(model, LOCAL + 0x30);
            assert_near("place of model", &drawn.position.to_array(), &place, 1e-5, case);
        }
        if self.tolerance() > 0.0 {
            self.take_over();
        }
        Some(traces)
    }

    /// Lets physics say that it does not roll any more.
    fn come_to_rest(&mut self, case: &str) -> Vec<Trace> {
        /// `GrenadeProjectile::ReportHavokDeactivation`.
        const REST: usize = 0x140fb9580;
        call(self.game, REST, self.theirs);
        let (mut events, rules) = (Vec::new(), Rules::default());
        self.ours.come_to_rest(&mut self.around.moment(0.0, &rules, &mut self.random, &mut events));
        let traces = trace::of_ours(&self.around, &events);
        self.compare_traces(&traces, case);
        self.compare_saves(case);
        traces
    }

    /// Takes over what may differ a little, so that the next frame begins with the same.
    fn take_over(&mut self) {
        let vector = |offset| Vec3::from_array(get(self.theirs, offset));
        self.ours.position = vector(at::PLACE);
        self.ours.reached = stage::place_of_body(get(self.theirs, at::BODY));
        self.ours.velocity = vector(at::VELOCITY);
        if self.ours.state.contains(State::IS_LINE) {
            self.ours.reach = vector(at::DIRECTION).length();
            self.ours.direction = vector(at::DIRECTION).normalize_or_zero();
        } else {
            self.ours.direction = vector(at::DIRECTION);
        }
        self.ours.heading = get(self.theirs, at::ANGLE + 8);
        self.ours.pitch = get(self.theirs, at::ANGLE);
        self.ours.distance = get(self.theirs, at::DISTANCE);
        self.ours.range = get(self.theirs, at::RANGE);
        self.ours.step = get(self.theirs, at::STEP);
    }

    /// Saves it, and goes on with another one on each side that was made of the save.
    fn load(&mut self, case: &str) {
        let bytes = bytes_of_game(self.game, self.theirs);
        let stance = Stance { position: self.ours.position, heading: self.ours.heading, pitch: self.ours.pitch };
        let theirs = construct(self.game, |projectile| call(self.game, self.class.construct_empty, projectile));
        put(theirs, more::BASE, self.form.address);
        put(theirs, at::CELL, stage::cell());
        put(theirs, at::PLACE, stance.position.to_array());
        put(theirs, at::ANGLE, [stance.pitch, 0.0, stance.heading]);
        load_by_game(self.game, &bytes, theirs);
        let shooter = self.ours.shooter.map_or(0, |key| self.around.references[self.around.index(key)]);
        set_stage(self.game, self.class, &self.around, theirs, shooter);
        if self.class.motion == Record::CONE {
            const SHAPE: usize = 0x290;
            put(theirs, SHAPE, stage::ball(self.record.radius));
        }
        // The game looks these up by their numbers, for which it has nothing here.
        for (offset, size) in [(at::EXPLOSION, 8), (at::TARGET, 4), (0x1a8, 4)] {
            if size == 8 {
                put(theirs, offset, get::<usize>(self.theirs, offset));
            } else {
                put(theirs, offset, get::<u32>(self.theirs, offset));
            }
        }
        for offset in [more::WEAPON, more::AMMO, more::CARGO] {
            put(theirs, offset, get::<usize>(self.theirs, offset));
        }
        if self.class.motion == Record::ARROW {
            put(theirs, more::POISON, get::<usize>(self.theirs, more::POISON));
        }
        let count: u32 = get(theirs, at::IMPACT_COUNT);
        let olds: Vec<_> = (0..count as usize).map(|index| self.impact(index)).collect();
        self.theirs = theirs;
        for (index, old) in olds.into_iter().enumerate() {
            put(self.impact(index), more::STRUCK, get::<u32>(old, more::STRUCK));
            put(self.impact(index), more::MATERIAL, get::<usize>(old, more::MATERIAL));
        }
        trace::watch(theirs);

        let registry = Registry { around: &self.around, cargo: self.cargo };
        let saved = self.ours.saved(&registry);
        self.ours = Projectile::load(&saved, stance, self.ours.design, self.ours.charge, &registry);
        self.compare_saves(&format!("loaded, {case}"));
        self.start(Some(()));
        let (mut events, rules) = (Vec::new(), Rules::default());
        self.ours.resume(&mut self.around.moment(0.0, &rules, &mut self.random, &mut events));
        if let Kind::Flames(flames) = &mut self.ours.kind {
            // The spread comes from the model again, which has no particles here.
            flames.angle = Flames::angle_of_model(0.0);
        }
        // What lay around does so again once it has a model, which the original does not have here.
        events.retain(|event| !matches!(event, Event::Dropped(_)));
        let traces = trace::of_ours(&self.around, &events);
        self.compare_traces(&traces, &format!("started again, {case}"));
        if self.ours.state.contains(State::HIDES_TRAIL) {
            put(theirs, at::FLAGS, get::<u64>(theirs, at::FLAGS) | bit::HIDES_TRAIL);
        }
        self.compare_saves(&format!("started again, {case}"));
    }
}

/// What is made up for one life, besides its record.
struct LifeData {
    damage: f32,
    explodes: bool,
    has_cargo: bool,
    slot: u32,
    hold: Option<Transform>,
    pinned: Pinned,
    bits: u64,
    state: State,
}

impl LifeData {
    fn any(random: &mut Random, class: &Class, explodes: bool) -> Self {
        let options = [
            (bit::ALWAYS_HITS, State::ALWAYS_HITS, 6),
            (bit::MISSES, State::MISSES_ON_PURPOSE, 6),
            (bit::ONLY_TARGET, State::ONLY_TARGET, 6),
            (bit::PENETRATES, State::PENETRATES, 3),
            (bit::IGNORES_NEAR, State::IGNORES_NEAR, 4),
        ];
        let chosen = options.into_iter().filter(|(.., one_in)| random.below(*one_in) == 0);
        let (bits, state) = chosen.fold((0, State::empty()), |(bits, all), (bit, state, _)| (bits | bit, all | state));
        let mut turned = || {
            let angles = Vec3::new(random.between(-1.5, 1.5), random.between(-3.0, 3.0), random.between(-3.0, 3.0));
            rotation::from_angles(AngleOrder::Zxy, angles)
        };
        let is_missile = matches!(class.motion, Record::MISSILE | Record::ARROW);
        // Beams turn with what they hold, which a test of its own compares.
        let holds = !matches!(class.motion, Record::BEAM | Record::FLAMES);
        let rotations = [turned(), turned()];
        Self {
            damage: [0.0, 10.0][random.below(2) as usize],
            explodes,
            has_cargo: (is_missile || class.motion == Record::GRENADE) && random.below(3) == 0,
            slot: random.below(4),
            hold: holds.then(|| Transform {
                rotation: rotations[0],
                translation: place(random, 100.0),
                scale: random.between(0.5, 2.0),
            }),
            pinned: if is_missile {
                Pinned { rotation: rotations[1], offset: place(random, 20.0) }
            } else {
                Pinned::default()
            },
            bits: if class.motion == Record::GRENADE { 0 } else { bits },
            state,
        }
    }

    fn give_to(&self, theirs: usize, around: &Around, setting: &Setting, target: Option<u32>) {
        put(theirs, at::DAMAGE, self.damage);
        put(theirs, at::TARGET, target.unwrap_or(0));
        put(theirs, at::EXPLOSION, if self.explodes { around.explosion } else { 0 });
        put(theirs, more::AMMO, setting.ammo);
        put(theirs, more::SLOT, self.slot);
        if let Some(hold) = self.hold {
            put(theirs, more::HOLD, rows(&hold.rotation));
            put(theirs, more::HOLD + 0x30, hold.translation.extend(hold.scale).to_array());
        }
        if self.has_cargo {
            /// How many hold on to it. Each projectile lets go of it once.
            const USERS: usize = 0x28;
            put(setting.cargo, USERS, 1_000_u32);
            put(theirs, more::CARGO, setting.cargo);
        }
        // Only missiles and arrows have these.
        if self.pinned != Pinned::default() {
            put(theirs, more::PINNED, rows(&self.pinned.rotation));
            put(theirs, more::PINNED_AT, self.pinned.offset.to_array());
        }
        if get::<u8>(theirs, 0x1a) == 0x43 {
            put(theirs, more::POISON, setting.poison);
        }
    }
}

/// Makes a projectile of the game, without giving it a number that saves would have to know.
fn construct(game: &Game, fill: impl FnOnce(usize)) -> usize {
    /// As many bytes as the largest class has.
    const SIZE: usize = 0x380;
    let projectile = stage::zeros(SIZE);
    game.with_actor_values(|| fill(projectile));
    put(projectile, more::ID, MADE_BY_GAME);
    projectile
}

/// Gives the original the same surroundings as ours.
fn set_stage(game: &Game, class: &Class, around: &Around, theirs: usize, shooter: usize) {
    let body = stage::set(game, around.walls.clone(), around.references.clone(), around.has_lost_limb);
    stage::set_area(around.area);
    stage::STAGE.with_borrow_mut(|stage| {
        stage.traits.clone_from(&around.traits);
        // How often a shield lets arrows fall down, and how fast somebody throws.
        stage.perks = vec![(0x28, 0, around.shield_chance), (0x67, 0, 1.0)];
        stage.flying = theirs;
        stage.shooter = stage::handle(game, shooter);
        stage.water = around.water;
        let has_model = matches!(class.motion, Record::BEAM | Record::FLAMES | Record::GRENADE);
        stage.with_model = if has_model { theirs } else { 0 };
        stage.muzzle = around.muzzle.map(|muzzle| (muzzle.position, [muzzle.heading, muzzle.pitch]));
    });
    /// The number that the game holds on to the player with.
    const PLAYER: usize = 0x145aa4390;
    stage::meet(game, &[], around.references[3]);
    put(PLAYER, 0, stage::handle(game, around.references[3]));
    stage::place_body(body, Vec3::from_array(get(theirs, at::PLACE)));
    put(theirs, at::CELL, stage::cell());
    put(theirs, at::BODY, body);
    if class.motion == Record::GRENADE {
        // That it has a model, which goes into physics.
        put(theirs, more::LOADED, stage::zeros(0x40));
    }
}

/// Makes what the game asks whether it loads a save, and its list of projectiles.
fn prepare_saves(game: &Game) {
    const PROJECTILES: usize = 0x1458d32f0;
    const CONSTRUCT_LIST: usize = 0x140fc8fa0;
    /// The groups of things that do not collide with each other.
    const GROUPS: usize = 0x1458e0ad8;
    /// What fills the table for fast square roots.
    const MAKE_TABLE: usize = 0x141bc5530;
    const MANAGER: usize = 0x145a735c8;
    const CONSTRUCT: usize = 0x140cdb990;
    const LAYOUT: usize = 0x364;
    let [state, manager] = [0x4000, 0x4000].map(stage::zeros);
    call(game, CONSTRUCT, state);
    put(state, LAYOUT, 68_u8);
    let projectiles = stage::zeros(0x100);
    call(game, CONSTRUCT_LIST, projectiles);
    put(PROJECTILES, 0, projectiles);
    put(GROUPS, 0, stage::zeros(0x100));
    // SAFETY: a function without arguments, and pointers of the game to these objects, which are large enough and stay.
    unsafe {
        game.function::<unsafe extern "win64" fn()>(MAKE_TABLE)();
        *game.global(SAVE_LOAD) = state;
        *game.global(MANAGER) = manager;
    }
}

fn form(game: &Game, tag: &[u8; 4], id: FormId) -> usize {
    let form = game.create_form(Tag(*tag)).unwrap().address;
    put(form, more::ID, id.0);
    form
}

/// How many feet wide walls are.
const AREA: i32 = 15;
/// How often each record flies, more in release.
const ROUNDS: u32 = if cfg!(debug_assertions) { 15 } else { 150 };
/// For how many frames each is followed at most.
const FRAMES: u32 = 300;

/// What each kind has to do in the test, so that it is compared.
const EXPECTED: [(&str, &[&str]); 7] = [
    ("PMIS", &["Ended", "Exploded", "Hurt", "Shown", "Pushed", "Splashed", "Dropped", "Stuck", "Left", "Blinked"]),
    ("PARW", &["Ended", "Exploded", "Hurt", "Poisoned", "Attacked", "Dropped", "Stuck", "Left", "Silenced"]),
    ("PGRE", &["Ended", "Exploded", "Blinked", "Parted", "Left", "Fixed"]),
    ("PBEA", &["Ended", "Exploded", "Hurt", "Shown", "Pushed", "Splashed", "SoundsFrom"]),
    ("PFLA", &["Ended", "Hurt", "Shown", "Pushed", "Splashed", "Stretched", "SoundsFrom"]),
    ("PCON", &["Ended", "Hurt", "Sprayed", "Spun", "Thrown", "Triggered"]),
    ("PBAR", &["Ended"]),
];

#[test]
#[ignore = "needs the game's executable and files"]
fn they_live_and_are_saved_the_same() {
    let mut game = game();
    stage::prepare(&mut game);
    stage::prepare_thrown(&mut game);
    let _starts = stage::note_hits(&mut game);
    trace::prepare(&mut game);
    prepare_saves(&game);
    let setting = Setting {
        known: [false, true].map(|is_person| [(); 4].map(|()| stage::reference(&game, is_person))),
        ammo: form(&game, b"AMMO", AMMO),
        poison: form(&game, b"ALCH", POISON),
        weapon: {
            const IMPACTS: usize = 0x1f0;
            let weapon = form(&game, b"WEAP", WEAPON);
            put(weapon, IMPACTS, stage::zeros(0x10));
            weapon
        },
        cargo: {
            let cargo = stage::reference(&game, false);
            put(cargo, more::ID, CARGO.0);
            cargo
        },
    };
    let mut random = Random::new(11);
    let mut seen = BTreeMap::<&str, BTreeMap<&str, usize>>::new();
    let (mut lives, mut close, mut loaded) = (0, 0, BTreeMap::<&str, usize>::new());
    for round in 0..ROUNDS {
        for (number, bytes) in RECORDS.iter().enumerate() {
            let (_, record) = load_record(&game, bytes);
            let class = CLASSES.iter().find(|class| record.flags & class.motion != 0).expect("a kind");
            // Bows do that. And the owner has no walls, and not many cones and arrows.
            let class = match random.below(8) {
                0 | 1 if class.motion == Record::MISSILE => &CLASSES[1],
                2 => &CLASSES[5],
                3 => &CLASSES[6],
                _ => class,
            };
            let name = str::from_utf8(&class.tag).unwrap();
            let mut life = Life::begin(&game, &setting, class, bytes, &mut random);
            lives += 1;
            let seconds = [1.0 / 60.0, 1.0 / 30.0, random.between(0.001, 0.1)][random.below(3) as usize];
            // SAFETY: a number of the game.
            unsafe { *game.global(FRAME_TIME) = seconds };
            let [loads_at, rests_at] = [40, 100].map(|most| random.below(most));
            for frame in 0..FRAMES {
                let case = format!(
                    "round {round}, record {number}, frame {frame}, flags {:x}, {:?}, {:?}",
                    life.record.flags, life.ours, life.around.walls
                );
                let Some(mut traces) = life.advance(seconds, &case) else {
                    close += 1;
                    break;
                };
                if frame == rests_at && class.motion == Record::GRENADE && !life.ours.is_finished() {
                    traces.extend(life.come_to_rest(&case));
                }
                for trace in traces {
                    *seen.entry(name).or_default().entry(trace.kind().0).or_default() += 1;
                }
                if life.ours.is_finished() {
                    break;
                }
                // The original has no beam any more that stays on after it was loaded.
                let stays_on = class.motion == Record::BEAM && life.record.flags & Record::IS_UPDATED_ALWAYS != 0;
                // And what pins limbs looks for them only if it has a model.
                let pins = matches!(life.ours.kind, Kind::Missile(OnHit::Impales) | Kind::Arrow(OnHit::Impales));
                if frame == loads_at && !stays_on && !pins {
                    life.load(&case);
                    *loaded.entry(name).or_default() += 1;
                }
            }
        }
    }
    println!("{lives} lives, {close} close calls, loaded {loaded:?}, {seen:?}");
    for (kind, does) in EXPECTED {
        for does in does {
            let count = seen.get(kind).and_then(|seen| seen.get(does)).copied().unwrap_or(0);
            assert!(count >= 3, "{kind} did {does} only {count} times");
        }
        assert!(loaded.get(kind).is_some_and(|&count| count > 20), "{kind} was hardly loaded: {loaded:?}");
    }
    assert!(close < lives / 10, "{close} of {lives} were not compared to their end");
}
