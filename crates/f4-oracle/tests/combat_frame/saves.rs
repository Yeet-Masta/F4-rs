//! What saves have of a fight: bytes that the game writes are read by ours, and the other way around.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_ai::{
    combat::{
        controller::{Class, Loaded, Saved, Thing, Things},
        state::State,
    },
    packages::places::Space,
};
use f4_core::random::Random;
use f4_formats::Result;
use f4_forms::{FormId, Link};
use f4_oracle::game::{Game, game};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use proptest::prelude::*;
use slotmap::{Key, KeyData};

use super::stage::{Actor, Object, replaced, set_time};

/// `BGSSaveGameBuffer`, with room for more than a test writes.
#[repr(C)]
pub struct Saving {
    functions: usize,
    data: *mut u8,
    size: u32,
    position: u32,
    /// What the buffer for changed forms has beside that.
    form: [usize; 3],
    room: Box<[u8]>,
}

impl Saving {
    pub fn new() -> Self {
        const ROOM: usize = 0x4000;
        let mut room = vec![0; ROOM].into_boxed_slice();
        Self { functions: 0, data: room.as_mut_ptr(), size: ROOM as u32, position: 0, form: [0; 3], room }
    }

    /// Writes as the game does.
    pub fn push(&mut self, bytes: &[u8]) {
        let start = self.position as usize;
        self.room[start..][..bytes.len()].copy_from_slice(bytes);
        self.position += bytes.len() as u32;
    }

    pub fn written(&self) -> &[u8] {
        &self.room[..self.position as usize]
    }
}

/// `BGSLoadFormBuffer`, for data of one version.
#[repr(C)]
pub struct Loading<'a> {
    functions: *const [*const c_void; 8],
    data: *const u8,
    _a: [usize; 2],
    size: u32,
    pub position: u32,
    /// What the buffer for changed forms has beside that, and the version for the function that is asked for it.
    _form: [usize; 5],
    version: u32,
    _data: &'a [u8],
}

extern "win64" fn version(buffer: &Loading<'_>) -> u32 {
    buffer.version
}

struct Functions([*const c_void; 8]);

// SAFETY: these are only addresses of functions.
unsafe impl Sync for Functions {}

static FUNCTIONS: Functions = {
    let mut functions = [ptr::null(); 8];
    functions[1] = version as *const c_void;
    Functions(functions)
};

impl<'a> Loading<'a> {
    pub fn new(data: &'a [u8], version: u8) -> Self {
        Self {
            functions: &raw const FUNCTIONS.0,
            data: data.as_ptr(),
            _a: [0; 2],
            size: data.len() as u32,
            position: 0,
            _form: [0; 5],
            version: version.into(),
            _data: data,
        }
    }

    /// Reads as the game does.
    pub fn take<const N: usize>(&mut self) -> [u8; N] {
        let start = self.position as usize;
        self.position += N as u32;
        self._data[start..][..N].try_into().unwrap()
    }
}

/// Gives the game what it looks at while it writes and reads numbers of forms: an object that says that nothing went
/// wrong, and that no number has a place in the list of the save.
pub fn prepare(game: &mut Game) {
    const SAVE_FILE: usize = 0x1_45a7_35c8;
    static NOTHING: [u64; 0x100] = [0; 0x100];

    extern "win64" fn no_number() -> u32 {
        0
    }

    // SAFETY: the game has a pointer there. The functions add a number to the list and look for one.
    unsafe {
        *game.global::<*const u64>(SAVE_FILE) = (&raw const NOTHING).cast();
        game.replace(0x1_40cd_b160, no_number as *const c_void);
        game.replace(0x1_40cd_b310, no_number as *const c_void);
    }
}

/// The number of the first thing in the world.
pub const FIRST: u32 = 0x101;
/// The number of a world.
const WORLD: u32 = 0x200;
/// The kind of form that a world is.
const WORLD_KIND: u8 = 0x4a;

/// People and things with the numbers that the game's have here: 0x101, 0x102 and so on. There are ten.
#[derive(Default)]
pub struct Names;

fn by_id(id: FormId) -> Option<KeyData> {
    let index = id.0.checked_sub(FIRST).filter(|&index| index < 10)?;
    Some(KeyData::from_ffi(1 << 32 | u64::from(index + 1)))
}

impl Things for Names {
    fn id(&self, reference: ReferenceKey) -> FormId {
        FormId(FIRST + reference.data().as_ffi() as u32 - 1)
    }

    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        by_id(id).map(ReferenceKey::from)
    }

    fn actor(&self, id: FormId) -> Option<ActorKey> {
        by_id(id).map(ActorKey::from)
    }

    fn space(&self, id: FormId) -> Option<Space> {
        (id.0 == WORLD).then(|| Space::World(Link::new(id)))
    }

    fn class(&self, _: Thing) -> Class {
        unreachable!("nothing here has things of a fight")
    }

    fn save(&self, _: Thing, _: &mut Saved, _: Clock, _: &mut Writer<'_>) {}

    fn create(&mut self, _: Class) -> Option<Thing> {
        None
    }

    fn load(&mut self, _: Thing, _: &mut Loaded, _: Clock, _: &mut Reader<'_>) -> Result<()> {
        unreachable!("nothing here has things of a fight")
    }
}

/// The bytes that we write for the state of a fight.
pub fn saved_state(state: &State, clock: Clock) -> Vec<u8> {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    state.save(&Names, clock, &mut writer);
    writer.finish()
}

/// The forms that the game finds by number, and the dangers that it finds.
#[derive(Default)]
struct World {
    people: Vec<usize>,
    world: usize,
    threats: Vec<usize>,
}

static WORLD_OF_GAME: Mutex<World> = Mutex::new(World { people: Vec::new(), world: 0, threats: Vec::new() });

fn world<R>(action: impl FnOnce(&mut World) -> R) -> R {
    action(&mut WORLD_OF_GAME.lock().unwrap_or_else(PoisonError::into_inner))
}

extern "win64" fn form_by_id(id: u32) -> usize {
    world(|world| match id {
        WORLD => world.world,
        _ => id.checked_sub(FIRST).and_then(|index| world.people.get(index as usize).copied()).unwrap_or(0),
    })
}

/// Everything is what it is asked for here.
extern "win64" fn cast(object: usize) -> usize {
    object
}

extern "win64" fn threat_by_id(_map: usize, id: u32) -> usize {
    world(|world| world.threats.get(id as usize).copied().unwrap_or(0))
}

/// People and a world that the game can find while it loads.
pub struct Forms {
    pub people: [Actor; 3],
    world: Object,
    _threats: Vec<Object>,
}

impl Forms {
    pub fn new(game: &Game) -> Self {
        let people = [1, 2, 3].map(|index| Actor::new(game, index));
        let mut place = Object::new(0x40);
        place.set(0x14, WORLD);
        place.set(0x1a, WORLD_KIND);
        let threats: Vec<_> = (0..4_u32)
            .map(|id| {
                let mut threat = Object::new(0x80);
                threat.set(8, 1000_u32);
                threat.set(0x10, id);
                threat
            })
            .collect();
        world(|world| {
            *world = World {
                people: people.iter().map(Actor::address).collect(),
                world: place.address(),
                threats: threats.iter().map(Object::address).collect(),
            };
            // No danger has the number 0.
            world.threats[0] = 0;
        });
        Self { people, world: place, _threats: threats }
    }

    /// Where the game has the world.
    pub fn world(&self) -> usize {
        self.world.address()
    }
}

/// The person whose data it is: the first one.
extern "win64" fn owner() -> usize {
    world(|world| world.people[0])
}

/// What the game calls instead while it loads.
pub fn finders() -> Vec<(usize, *const c_void)> {
    vec![
        (0x1_4015_2c90, form_by_id as *const c_void),
        (0x1_4293_6c62, cast as *const c_void),
        (0x1_410a_8630, threat_by_id as *const c_void),
        (0x1_40d0_64c0, owner as *const c_void),
    ]
}

/// Nothing about fights in saves has changed since this version.
pub const NEWEST: u8 = 24;

/// A state of a fight as it stands in a save of a version, put together from what the C++ reads.
fn made_up_state(random: &mut Random, version: u8) -> Vec<u8> {
    fn form(id: u32) -> [u8; 3] {
        // Numbers of the first plugin are written as they are, with a bit that says so.
        let [_, code @ ..] = if id == 0 { 0 } else { 0x40_0000 | id }.to_be_bytes();
        code
    }

    let mut data = Vec::new();
    let flags = if version >= 20 { 9 } else { 8 };
    data.extend((0..flags).map(|_| random.below(2) as u8));
    data.extend(random.below(5).to_le_bytes());
    let numbers = |count: usize, data: &mut Vec<u8>, random: &mut Random| {
        (0..count).for_each(|_| data.extend(random.between(-30.0, 30.0).to_le_bytes()));
    };
    // Two places, the visibility and how bad the dangers are.
    numbers(8, &mut data, random);
    data.extend([random.below(5) as u8, random.below(6) as u8]);
    // What chance adds to the confidence, and the odds.
    data.extend(random.between(-0.5, 0.5).to_le_bytes());
    data.extend(random.between(0.0, 3.0).to_le_bytes());
    data.push(random.below(2) as u8);
    numbers(1, &mut data, random);
    for _ in 0..8 {
        // Whole seconds are just as long as some settings.
        let time = match random.below(4) {
            0 => f32::MIN,
            1 => -(random.below(70) as f32),
            _ => -random.between(0.0, 70.0),
        };
        data.extend(time.to_le_bytes());
    }
    let place = |data: &mut Vec<u8>, random: &mut Random| {
        (0..3).for_each(|_| data.extend(random.between(-100.0, 100.0).to_le_bytes()));
        data.extend(form([0, WORLD][random.below(2) as usize]));
    };
    let count = random.below(3);
    data.push((count << 2) as u8);
    for index in 0..count {
        data.extend(form(FIRST + index));
        if version >= 8 {
            place(&mut data, random);
        }
        data.extend(random.between(1.0, 50.0).to_le_bytes());
        if version >= 8 {
            data.extend((-random.unit()).to_le_bytes());
        }
    }
    let count = random.below(3);
    data.push((count << 2) as u8);
    for _ in 0..count {
        place(&mut data, random);
        data.extend((-random.between(0.0, 20.0)).to_le_bytes());
    }
    let count = random.below(4);
    data.push((count << 2) as u8);
    (1..=count).for_each(|id| data.extend(form(id)));
    data.push(random.below(2) as u8);
    for _ in 0..2 {
        data.extend((-random.unit()).to_le_bytes());
        data.extend(random.unit().to_le_bytes());
    }
    data
}

/// A state of a fight that both have read from the same data.
pub struct LoadedState {
    pub ours: State,
    pub theirs: Object,
    /// The game keeps its fighter here.
    pub controller: Object,
    pub forms: Forms,
}

impl LoadedState {
    pub fn new(game: &mut Game, random: &mut Random, version: u8, clock: Clock) -> Self {
        prepare(game);
        let forms = Forms::new(game);
        let data = made_up_state(random, version);
        let numbers = FormNumbers::default();
        let mut reader = Reader::new(&data, &numbers, version);
        let ours = State::load(&Names, clock, &mut reader).unwrap();
        reader.finish().unwrap();

        let mut controller = Object::new(0x190);
        let theirs = Object::new(0xc0);
        controller.set(0x48, theirs.address());
        let pointer = ptr::from_ref(game);
        let mut buffer = Loading::new(&data, version);
        // SAFETY: the constructor and `LoadGame` of `CombatState`, and stand-ins with the signatures of what they
        // replace. The constructor asks for a timer of what is said, which needs more than there is.
        unsafe {
            let mut finders = finders();
            finders.push((0x1_4102_3410, nothing as *const c_void));
            replaced(game, &finders, || {
                let game = &*pointer;
                game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_4108_c6b0)(
                    theirs.address(),
                    controller.address(),
                );
                game.function::<unsafe extern "win64" fn(usize, *mut Loading<'_>)>(0x1_4108_f140)(
                    theirs.address(),
                    &mut buffer,
                );
            });
        }
        assert_eq!(buffer.position as usize, data.len());
        Self { ours, theirs, controller, forms }
    }

    /// What the game writes for it.
    pub fn their_save(&self, game: &Game) -> Vec<u8> {
        let mut buffer = Saving::new();
        // SAFETY: `CombatState::SaveGame`.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, *mut Saving)>(0x1_4108_ec60)(
                self.theirs.address(),
                &mut buffer,
            );
        }
        buffer.written().to_vec()
    }
}

extern "win64" fn nothing() {}

/// Runs as many cases, or as many as `PROPTEST_CASES` says.
pub fn cases(count: u32) -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(count);
    ProptestConfig { failure_persistence: None, cases, ..ProptestConfig::default() }
}

proptest! {
    #![proptest_config(cases(2_000))]

    /// Data of each version is read in the same way, and then written in the same way.
    #[test]
    #[ignore = "needs the game's executable"]
    fn states_in_saves(seed: u32, version in prop_oneof![Just(7_u8), Just(8), Just(19), Just(20), Just(NEWEST)]) {
        let mut game = game();
        let clock = set_time(&game, 100.0);
        let state = LoadedState::new(&mut game, &mut Random::new(seed), version, clock);
        prop_assert_eq!(saved_state(&state.ours, clock), state.their_save(&game));
    }
}
