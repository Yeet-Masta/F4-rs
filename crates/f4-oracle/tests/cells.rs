//! Which cells are there around the player: the game's own grid loads, attaches, detaches and forgets the same cells in
//! the same order.

use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    fs::{self, File},
    io,
    ops::Range,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU32, Ordering},
    },
    time::Duration,
};

use f4_core::random::Random;
use f4_formats::plugin::{self, GroupKind, Item, Items, Record, Tag};
use f4_forms::{
    Form, FormId, Forms, Link,
    load_order::{Found, LoadOrder, Plugin, Slot},
    world::World,
};
use f4_oracle::{
    data,
    game::{Game, game},
};
use f4_save::ReferenceChanges;
use f4_world::{
    Reference, ReferenceKey, References,
    cells::{
        self, CellRecords, CellSettings, Cells, Change, Clock, Moved, Nearby, Place, PluginData, ResetHours, Step,
        square_at,
    },
};
use glam::{Vec2, Vec3};

/// An object of the game.
type Object = usize;

/// How wide a cell is.
const CELL: f32 = 4096.0;
/// The places of fields in the game's cells.
const CELL_FLAGS: usize = 0x40;
const CELL_STATE: usize = 0x44;
const CELL_LOADED_DATA: usize = 0xd0;
/// The flag of a cell whose contents are there.
const HAS_CONTENTS: u16 = 1 << 4;

thread_local! {
    /// What happened in the game.
    static THEIRS: RefCell<Vec<Step>> = const { RefCell::new(Vec::new()) };
    /// The cells of the game, which it finds by their place, and the other way around.
    static CELLS: RefCell<BTreeMap<Place, Object>> = const { RefCell::new(BTreeMap::new()) };
    static PLACES: RefCell<BTreeMap<Object, Place>> = const { RefCell::new(BTreeMap::new()) };
    /// Squares that the game reads in the background.
    static ASKED: RefCell<Vec<(Object, [i16; 2])>> = const { RefCell::new(Vec::new()) };
    /// What stands for the land of every cell, and for what only loaded ones have.
    static LAND: Cell<Object> = const { Cell::new(0) };
}

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($address:literal, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe {
            std::mem::transmute::<usize, unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*)
        }
    };
}

fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// Memory for an object that is only asked for its functions, which do nothing, and for fields, which are 0.
fn nobody() -> Object {
    const SIZE: usize = 0x2000;
    static FUNCTIONS: [extern "win64" fn() -> usize; 256] = [nothing; 256];
    let object = Box::leak(Box::new([0_u64; SIZE])).as_mut_ptr().expose_provenance();
    write(object, 0, FUNCTIONS.as_ptr());
    object
}

/// Stands for functions whose work is not looked at here.
extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn land(_: Object) -> Object {
    LAND.get()
}

/// The time in the game.
static HOURS: AtomicU32 = AtomicU32::new(100);

extern "win64" fn hours_passed(_: Object) -> u32 {
    HOURS.load(Ordering::Relaxed)
}

fn note(step: fn(Place) -> Step, cell: Object) {
    let place = PLACES.with_borrow(|places| places[&cell]);
    THEIRS.with_borrow_mut(|steps| steps.push(step(place)));
}

/// Stands for `CellAttachDetachEventSource::NotifyCellAttachDetach`, which tells everybody.
extern "win64" fn tell(event: &(Object, u32)) {
    const ATTACHED: u32 = 1;
    const DETACHED: u32 = 3;
    match event.1 {
        ATTACHED => note(Step::Attached, event.0),
        DETACHED => note(Step::Detached, event.0),
        _ => {}
    }
}

fn read_contents(cell: Object) {
    let flags: u16 = read(cell, CELL_FLAGS);
    if flags & HAS_CONTENTS == 0 {
        write(cell, CELL_FLAGS, flags | HAS_CONTENTS);
        note(Step::Loaded, cell);
    }
}

/// Stands for `TESObjectCELL::LoadAllTempData`, which reads what is in a room.
extern "win64" fn load_room(cell: Object) -> bool {
    read_contents(cell);
    true
}

/// Stands for `TESObjectCELL::UnLoadAllTempData`.
extern "win64" fn unload_contents(cell: Object) {
    let flags: u16 = read(cell, CELL_FLAGS);
    if flags & HAS_CONTENTS != 0 {
        write(cell, CELL_FLAGS, flags & !HAS_CONTENTS);
        note(Step::Unloaded, cell);
    }
}

fn number(form: Object) -> FormId {
    FormId(read(form, 0x14))
}

/// Stands for `TESWorldSpace::LoadCell`, which looks for the cell in plugins. Here each square has one.
extern "win64" fn load_square(world: Object, x: i32, y: i32) -> Object {
    const IS_LOADED: u8 = 3;
    let at = [x as i16, y as i16];
    let place = Place::Square(Link::new(number(world)), at);
    let cell = CELLS.with_borrow_mut(|cells| *cells.entry(place).or_insert_with(|| make_cell(place)));
    let there = call!(0x1_4006_6950, fn(Object, u32) -> Object, world, key(at));
    if there == 0 {
        write(cell, CELL_STATE, IS_LOADED);
        assert!(call!(0x1_4049_3f20, fn(Object, Object) -> bool, world, cell));
    }
    read_contents(cell);
    cell
}

/// Stands for `TESWorldSpace::UnLoadCell`, which also gives the memory of the cell back.
extern "win64" fn unload_square(world: Object, cell: Object) {
    call!(0x1_4049_40f0, fn(Object, Object), world, cell);
}

fn key([x, y]: [i16; 2]) -> u32 {
    (i32::from(x) as u32) << 16 | u32::from(y as u16)
}

/// Makes a form, for which the object with all forms is another one.
fn load_form(game: &Game, tag: Tag, fields: &[u8]) -> Object {
    const VERSION: u16 = 131;
    const ALL_FORMS: usize = 0x1_458c_f080;
    let all_forms: Object = read(ALL_FORMS, 0);
    let form = game.load_form(tag, VERSION, fields).address;
    write(ALL_FORMS, 0, all_forms);
    form
}

fn make_cell(place: Place) -> Object {
    const IS_INITIALIZED: u32 = 1 << 3;
    let field = |tag: &[u8], data: &[u8]| [tag, &(data.len() as u16).to_le_bytes(), data].concat();
    let fields = match place {
        Place::Room(_) => field(b"DATA", &[1, 0]),
        Place::Square(_, at) => {
            let at = at.map(|place| i32::from(place).to_le_bytes());
            [field(b"DATA", &[0, 0]), field(b"XCLC", &[at[0], at[1], [0; 4]].concat())].concat()
        }
    };
    // SAFETY: the caller has the game, and this is the thread that it is used on.
    let form = GAME.with(|game| load_form(unsafe { &*game.get() }, Tag(*b"CELL"), &fields));
    write(form, 0x10, read::<u32>(form, 0x10) | IS_INITIALIZED);
    // What belongs to drawing and physics, of which nothing is looked at.
    write(form, CELL_LOADED_DATA, LAND.get());
    PLACES.with_borrow_mut(|places| places.insert(form, place));
    form
}

thread_local! {
    /// The game, for stand-ins that make cells.
    static GAME: Cell<*const Game> = const { Cell::new(std::ptr::null()) };
}

/// Stands for what lets the cell loader of the game read a square in the background.
extern "win64" fn ask(_: Object, world: Object, x: i16, y: i16, _: bool) {
    let cell = call!(0x1_4006_6950, fn(Object, u32) -> Object, world, key([x, y]));
    let surroundings = read(SURROUNDINGS, 0);
    if cell != 0 && call!(0x1_4010_0720, fn(Object, Object) -> bool, surroundings, cell) {
        arrive(surroundings, cell);
    } else {
        ASKED.with_borrow_mut(|asked| {
            if !asked.contains(&(world, [x, y])) {
                asked.push((world, [x, y]));
            }
        });
    }
}

/// What the game does with a cell that was read: `ExteriorCellLoader::AttachLoadedCell`.
fn arrive(surroundings: Object, cell: Object) {
    call!(0x1_4010_0500, fn(Object, Object), surroundings, cell);
    let slot = call!(0x1_400f_8a60, fn(Object, Object) -> Object, surroundings, cell);
    if slot != 0 && read::<Object>(slot, 0) == 0 {
        write(slot, 0, cell);
    }
}

extern "win64" fn cancel_asked(_: Object) -> u32 {
    ASKED.take();
    0
}

/// Where the game has the address of its `TES`, which has the cells around the player.
const SURROUNDINGS: usize = 0x1_45aa_4288;

/// Functions whose work is for drawing, sound, physics, people or ways, and those that this test has no objects for.
const LEFT_OUT: [usize; 96] = [
    0x1_4009_4f80,
    0x1_4009_9440,
    0x1_4009_b710,
    0x1_400e_3d80,
    0x1_400e_4240,
    0x1_400e_51a0,
    0x1_400f_4420,
    0x1_400f_6590,
    0x1_400f_8b00,
    0x1_400f_8ef0,
    0x1_400f_9460,
    0x1_400f_a240,
    0x1_400f_ad80,
    0x1_400f_b020,
    0x1_400f_b180,
    0x1_400f_b360,
    0x1_400f_eb60,
    0x1_400f_ec00,
    0x1_4010_0a60,
    0x1_4010_0b60,
    0x1_4011_86f0,
    0x1_4012_1740,
    0x1_4018_c5b0,
    0x1_4018_c890,
    0x1_4018_ff20,
    0x1_4019_15b0,
    0x1_4019_1b20,
    0x1_401d_3230,
    0x1_4035_db90,
    0x1_4037_2df0,
    0x1_4037_5120,
    0x1_4037_54a0,
    0x1_4037_f750,
    0x1_4039_2500,
    0x1_4039_2af0,
    0x1_4039_2f80,
    0x1_4039_f810,
    0x1_403a_08f0,
    0x1_403a_1880,
    0x1_403a_18f0,
    0x1_403a_22c0,
    0x1_403a_3b70,
    0x1_403a_5f30,
    0x1_403a_f4d0,
    0x1_403a_f540,
    0x1_403a_f760,
    0x1_403b_1e80,
    0x1_403b_3110,
    0x1_403b_3400,
    0x1_403b_3b70,
    0x1_403b_3c20,
    0x1_403b_42e0,
    0x1_403b_46b0,
    0x1_403b_4830,
    0x1_403b_49c0,
    0x1_403b_85e0,
    0x1_403b_8e10,
    0x1_403b_8ee0,
    0x1_403b_8fb0,
    0x1_403b_9530,
    0x1_403b_95f0,
    0x1_403b_e530,
    0x1_403b_e5f0,
    0x1_403c_2110,
    0x1_403c_2980,
    0x1_403c_51b0,
    0x1_403c_55d0,
    0x1_403c_5670,
    0x1_4049_2cc0,
    0x1_4049_3330,
    0x1_4049_3450,
    0x1_4049_49c0,
    0x1_4049_49d0,
    0x1_4049_4d50,
    0x1_4049_4f90,
    0x1_4049_4ff0,
    0x1_4049_5050,
    0x1_4049_6360,
    0x1_4049_68a0,
    0x1_4049_7150,
    0x1_4049_72a0,
    0x1_4063_66a0,
    0x1_4063_7140,
    0x1_4064_c980,
    0x1_4064_d320,
    0x1_4075_7260,
    0x1_4075_7710,
    0x1_4075_78d0,
    0x1_4075_7fe0,
    0x1_407c_1800,
    0x1_407c_2490,
    0x1_407c_2690,
    0x1_407c_26d0,
    0x1_407d_12f0,
    0x1_407d_6c80,
    0x1_40cb_cfe0,
];
const ALSO_LEFT_OUT: [usize; 30] = [
    0x1_40cd_c280,
    0x1_40cd_d070,
    0x1_40eb_12e0,
    0x1_40eb_9380,
    0x1_40eb_93f0,
    0x1_40f0_3a20,
    0x1_40f0_5d90,
    0x1_40f0_6020,
    0x1_40f0_6090,
    0x1_40f0_d960,
    0x1_40f0_f740,
    0x1_41ba_3be0,
    0x1_41c9_7840,
    0x1_41ca_3a10,
    0x1_41ca_40a0,
    0x1_41ca_4100,
    0x1_427a_f250,
    0x1_427a_f590,
    0x1_427a_f6c0,
    0x1_427a_fb90,
    0x1_427a_fbd0,
    0x1_427d_6100,
    0x1_427d_70d0,
    0x1_4281_01e0,
    0x1_4281_0740,
    0x1_4281_3310,
    0x1_41cb_ce60,
    0x1_41cb_d1b0,
    0x1_424d_8240,
    0x1_403c_31d0,
];

/// The game's own cells around the player.
struct Original {
    surroundings: Object,
}

impl Original {
    fn prepare(game: &mut Game) {
        /// Where the game has the addresses of objects that take no part here.
        const OTHERS: [usize; 20] = [
            0x1_458c_ee90,
            0x1_458c_ee98,
            0x1_458c_f080,
            0x1_458d_0888,
            0x1_458d_0a90,
            0x1_458d_0a98,
            0x1_458d_0aa8,
            0x1_458d_0ab0,
            0x1_458d_0ab8,
            0x1_458d_0ac0,
            0x1_458d_0af8,
            0x1_458e_0ae8,
            0x1_459d_66b0,
            0x1_45a7_3360,
            0x1_45aa_4278,
            0x1_45aa_4358,
            0x1_45aa_4388,
            0x1_45ff_f088,
            0x1_4672_1b70,
            0x1_45a7_3360,
        ];
        let stand_ins: [(usize, *const c_void); 14] = [
            (0x1_4010_0e00, tell as *const c_void),
            (0x1_403b_d6a0, load_room as *const c_void),
            (0x1_403b_dd10, unload_contents as *const c_void),
            (0x1_4049_2560, load_square as *const c_void),
            (0x1_4049_2870, unload_square as *const c_void),
            (0x1_4039_2250, ask as *const c_void),
            (0x1_4039_22a0, cancel_asked as *const c_void),
            (0x1_403b_1530, land as *const c_void),
            (0x1_403b_2140, land as *const c_void),
            (0x1_4049_3070, land as *const c_void),
            (0x1_40d1_db40, hours_passed as *const c_void),
            (0x1_403b_4d40, nothing as *const c_void),
            (0x1_403b_5990, nothing as *const c_void),
            (0x1_403c_32d0, nothing as *const c_void),
        ];
        let left_out = LEFT_OUT.iter().chain(&ALSO_LEFT_OUT).map(|&address| (address, nothing as *const c_void));
        for (address, function) in left_out.chain(stand_ins) {
            // SAFETY: the replacements have the signatures of the originals, or do not look at what they get.
            unsafe { game.replace(address, function) };
        }
        LAND.set(nobody());
        for address in OTHERS {
            write(address, 0, nobody());
        }
        // What gives the place of the camera: four objects in a row.
        let camera = nobody();
        write(read(0x1_45aa_4358, 0), 0x140, camera);
        // What physics has for all squares together.
        write(read(0x1_458d_0a90, 0), 0, nobody());
    }

    fn new(game: &Game, settings: &CellSettings) -> Self {
        /// The value of each setting of [`CellSettings`], in the same order.
        const SETTINGS: [usize; 8] = [
            0x1_436d_9b50,
            0x1_436d_4870,
            0x1_436d_4888,
            0x1_436d_9b78,
            0x1_436e_92e0,
            0x1_436d_4df8,
            0x1_436d_48b8,
            0x1_436d_4858,
        ];
        const NOWHERE: i32 = i32::MAX;
        GAME.set(game);
        THEIRS.take();
        ASKED.take();
        CELLS.take();
        PLACES.take();
        for (address, value) in
            SETTINGS.into_iter().zip([settings.grid_size, settings.kept_rooms, settings.kept_squares])
        {
            write(address, 0, value);
        }
        let switches = [
            settings.is_one_at_a_time,
            settings.reads_ahead,
            settings.forgets_squares,
            settings.forgets_squares_at_once,
            settings.forgets_on_the_way,
        ];
        SETTINGS[3..].iter().zip(switches).for_each(|(&address, value)| write(address, 0, value));
        let surroundings = nobody();
        write(SURROUNDINGS, 0, surroundings);
        write(surroundings, 0x20, nobody());
        write(surroundings, 0x28, nobody());
        write(surroundings, 0x48, [NOWHERE; 4]);
        write(surroundings, 0x60, nobody());
        write(surroundings, 0x78, [NOWHERE; 2]);
        write(surroundings, 0x98, nobody());
        let rooms: Object = read(surroundings, 0x60);
        write(rooms, 0, 0_usize);
        call!(0x1_400f_cd90, fn(Object, bool), surroundings, false);
        call!(0x1_400f_ce20, fn(Object), surroundings);
        Self { surroundings }
    }

    fn make_world(game: &Game, world: &Form<World>) -> Object {
        let form = load_form(game, Tag(*b"WRLD"), &[]);
        write(form, 0x14, world.id.0);
        write(form, 0x88, world.data.flags);
        write(form, 0x8e, world.data.center);
        form
    }

    /// A frame of the game with the player at this place.
    fn update(&self, position: Vec2) -> Vec<Step> {
        let asked = ASKED.take();
        let read: Vec<_> = asked.iter().map(|&(world, [x, y])| load_square(world, x.into(), y.into())).collect();
        read.into_iter().for_each(|cell| arrive(self.surroundings, cell));
        let position = [position.x, position.y, 0.0];
        call!(0x1_400f_57c0, fn(Object, &[f32; 3], bool, Object), self.surroundings, &position, true, 0);
        call!(0x1_400f_5d60, fn(Object), self.surroundings);
        THEIRS.take()
    }

    fn enter_room(&self, room: Link<f4_forms::cell::Cell>) -> Vec<Step> {
        let place = Place::Room(room);
        let cell = CELLS.with_borrow_mut(|cells| *cells.entry(place).or_insert_with(|| make_cell(place)));
        call!(0x1_400f_7d50, fn(Object, Object, &[f32; 3]), self.surroundings, cell, &[0.0; 3]);
        THEIRS.take()
    }

    /// What `PlayerCharacter::HandlePositionPlayerRequest` does with cells.
    fn enter_world(&self, world: Object, mut position: Vec2) -> Vec<Step> {
        if !call!(0x1_4049_2f70, fn(Object, &[f32; 3]) -> bool, world, &[position.x, position.y, 0.0]) {
            position = Vec2::from(read::<[i16; 2]>(world, 0x8e).map(f32::from)) * CELL;
        }
        let at = position.to_array().map(|place| (place / CELL).floor() as i32);
        let there = call!(0x1_4006_6950, fn(Object, u32) -> Object, world, key(at.map(|place| place as i16)));
        let is_ready = there != 0
            && call!(0x1_400f_f410, fn(Object, Object, i32, i32) -> bool, self.surroundings, world, at[0], at[1]);
        if !is_ready {
            call!(0x1_400f_68f0, fn(Object, bool, bool), self.surroundings, true, false);
        }
        call!(0x1_400f_7a90, fn(Object, Object, bool), self.surroundings, world, true);
        call!(0x1_400f_8250, fn(Object, &[f32; 3]), self.surroundings, &[position.x, position.y, 0.0]);
        THEIRS.take()
    }
}

/// Our cells, which are read as soon as the next frame begins.
struct Ours {
    nearby: Nearby,
    asked: Vec<Place>,
    /// Squares that were read before they were needed.
    early: BTreeSet<Place>,
}

impl Ours {
    /// What the original would have done, which has no step for asking and loads what was asked for at once.
    fn steps(&mut self, go_on: impl FnOnce(&mut Nearby) -> Vec<Step>, is_frame: bool) -> Vec<Step> {
        let mut steps = Vec::new();
        if is_frame {
            self.early.extend(&self.asked);
            steps.extend(self.asked.drain(..).map(Step::Loaded));
        }
        for step in go_on(&mut self.nearby) {
            match step {
                Step::Asked(place) => self.asked.push(place),
                Step::Loaded(place) if self.early.remove(&place) => {}
                Step::Unloaded(place) if self.asked.contains(&place) => self.asked.retain(|&other| other != place),
                Step::Unloaded(place) => {
                    self.early.remove(&place);
                    steps.push(step);
                }
                Step::Loaded(_) | Step::Attached(_) | Step::Detached(_) => steps.push(step),
            }
        }
        steps
    }
}

/// Goes a random way on both sides, through worlds, rooms and doors, and compares after each step.
fn compare(settings: CellSettings, seed: u32, frames: u32) -> usize {
    const ROOMS: u32 = 8;
    let mut game = game();
    Original::prepare(&mut game);
    let random = &mut Random::new(seed);
    let mut small = Form::<World> { id: FormId(0x200), ..Form::default() };
    (small.data.flags, small.data.center) = (0x40, [3, -2]);
    let mut worlds = [0x3c, 0x201].map(|id| Form::<World> { id: FormId(id), ..Form::default() }).to_vec();
    worlds.iter_mut().for_each(|world| world.data.flags = 0);
    worlds.push(small);
    let original = Original::new(&game, &settings);
    let theirs: Vec<_> = worlds.iter().map(|world| Original::make_world(&game, world)).collect();
    let mut ours = Ours { nearby: Nearby::new(settings), asked: Vec::new(), early: BTreeSet::new() };
    let mut count = 0;
    let (mut loaded, mut attached) = (BTreeSet::new(), BTreeSet::new());
    let mut check = |ours: Vec<Step>, theirs: Vec<Step>, what: &str| {
        count += theirs.len();
        for &step in &ours {
            let is_possible = match step {
                Step::Asked(_) => false,
                Step::Loaded(place) => loaded.insert(place),
                Step::Attached(place) => loaded.contains(&place) && attached.insert(place),
                Step::Detached(place) => attached.remove(&place),
                Step::Unloaded(place) => !attached.contains(&place) && loaded.remove(&place),
            };
            assert!(is_possible, "seed {seed}, {what}: {step:?}");
        }
        if ours != theirs {
            let same = ours.iter().zip(&theirs).take_while(|(ours, theirs)| ours == theirs).count();
            let rest = |steps: &[Step]| steps[same..].iter().take(6).copied().collect::<Vec<_>>();
            panic!("seed {seed}, {what}: after {same} steps\nours {:?}\ntheirs {:?}", rest(&ours), rest(&theirs));
        }
    };

    let (mut world, mut position, mut goal) = (0, Vec2::ZERO, Vec2::ZERO);
    let mut speed = 0.0;
    let anywhere = |random: &mut Random| Vec2::new(random.between(-90.0, 90.0), random.between(-90.0, 90.0)) * CELL;
    let mut is_in_room = false;
    check(
        ours.steps(|nearby| nearby.enter_world(&worlds[0], position), false),
        original.enter_world(theirs[0], position),
        "the start",
    );
    for frame in 0..frames {
        let what = &format!("frame {frame} at {position}");
        if ours.asked.is_empty() && random.below(150) == 0 {
            if random.below(3) > 0 {
                let room = Link::new(FormId(0x1000 + random.below(ROOMS)));
                check(ours.steps(|nearby| nearby.enter_room(room), false), original.enter_room(room), what);
                is_in_room = true;
            } else {
                // Mostly through the same door, otherwise to somewhere else.
                if random.below(2) == 0 {
                    world = random.below(3) as usize;
                }
                if random.below(3) == 0 {
                    (position, goal) = (anywhere(random), anywhere(random));
                }
                let steps = ours.steps(|nearby| nearby.enter_world(&worlds[world], position), false);
                check(steps, original.enter_world(theirs[world], position), what);
                is_in_room = false;
            }
        }
        if !is_in_room {
            if position.distance(goal) <= speed {
                goal = if random.below(3) == 0 { anywhere(random) } else { position + anywhere(random) * 0.03 };
                speed = random.between(20.0, 2500.0);
            }
            position += (goal - position).clamp_length_max(speed);
        }
        check(ours.steps(|nearby| nearby.update(position), true), original.update(position), what);
    }
    count
}

#[test]
#[ignore = "needs the game's executable"]
fn random_ways_have_the_same_cells() {
    let steps: usize = (0..20).map(|seed| compare(CellSettings::default(), seed, 3000)).sum();
    assert!(steps > 50_000, "only {steps} steps");
}

#[test]
#[ignore = "needs the game's executable"]
fn other_settings_have_the_same_cells() {
    for seed in 100..160 {
        let mut random = Random::new(seed);
        let mut is_on = || random.below(2) == 0;
        let mut settings = CellSettings {
            is_one_at_a_time: is_on(),
            reads_ahead: is_on(),
            forgets_squares: is_on(),
            forgets_squares_at_once: is_on(),
            forgets_on_the_way: is_on(),
            ..CellSettings::default()
        };
        settings.grid_size = [3, 5, 6, 7, 9][random.below(5) as usize];
        settings.kept_rooms = 1 + random.below(5);
        settings.kept_squares = random.below(150);
        compare(settings, seed, 1000);
    }
}

/// What is in the owner's plugins.
struct Plugins {
    forms: Forms,
    records: Arc<CellRecords>,
    order: LoadOrder,
    contents: BTreeMap<String, Vec<u8>>,
}

fn plugins() -> &'static Plugins {
    /// The game and its add-ons. Others on the same computer would change the numbers.
    const NAMES: [&str; 7] = [
        "Fallout4.esm",
        "DLCRobot.esm",
        "DLCworkshop01.esm",
        "DLCCoast.esm",
        "DLCworkshop02.esm",
        "DLCworkshop03.esm",
        "DLCNukaWorld.esm",
    ];
    static PLUGINS: OnceLock<Plugins> = OnceLock::new();
    PLUGINS.get_or_init(|| {
        let paths = data::files("esm").into_iter().filter(|path| {
            path.file_name().is_some_and(|name| NAMES.iter().any(|known| name.eq_ignore_ascii_case(known)))
        });
        let mut contents = BTreeMap::new();
        let found: Vec<_> = paths
            .map(|path| {
                let data = fs::read(&path).unwrap();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                let header = plugin::read(&data).unwrap().0;
                contents.insert(name.clone(), data);
                Found { name, written: path.metadata().unwrap().modified().unwrap(), header }
            })
            .collect();
        let order = LoadOrder::new(found, &[], "").unwrap();
        let mut forms = Forms::default();
        for plugin in order.plugins() {
            forms.load(plugin, &contents[&plugin.name], None).unwrap();
        }
        let mut records = CellRecords::default();
        for plugin in order.plugins() {
            let data = &contents[&plugin.name];
            let file = File::open(data::folder().join(&plugin.name)).unwrap();
            records.add(plugin, data, Box::new(Mutex::new(file)), &forms).unwrap();
        }
        Plugins { forms, records: Arc::new(records), order, contents }
    })
}

/// Where a plugin puts things: the cell or the world of their group, and whether they are always there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Group {
    cell: FormId,
    is_always_there: bool,
}

/// Finds the last record of everything that is in cells, and gives the group of those that are not deleted.
fn find_things(items: Items<'_>, plugin: &Plugin, group: Option<Group>, found: &mut BTreeMap<FormId, Option<Group>>) {
    for item in items {
        match item.unwrap() {
            Item::Record(record) => {
                let is_thing = matches!(&record.tag.0, b"REFR" | b"ACHR" | b"PGRE" | b"PMIS" | b"PHZD");
                if is_thing && record.flags & Record::IGNORED == 0 {
                    let group = group.filter(|_| record.flags & Record::DELETED == 0);
                    found.insert(plugin.form_id(record.id), group);
                }
            }
            Item::Group(inner) => {
                let group = match inner.kind {
                    GroupKind::CellPersistent(id) => Some(Group { cell: plugin.form_id(id), is_always_there: true }),
                    GroupKind::CellTemporary(id) => Some(Group { cell: plugin.form_id(id), is_always_there: false }),
                    _ => group,
                };
                find_things(inner.items, plugin, group, found);
            }
        }
    }
}

/// Our cells with the owner's plugins, and what came and went.
struct Walk {
    cells: Cells,
    references: References,
    /// The references that are in cells which are loaded now.
    there: BTreeMap<ReferenceKey, FormId>,
    /// Everything that was there at some time.
    seen: BTreeSet<FormId>,
    hours: u32,
}

impl Walk {
    fn new() -> Self {
        Self::with(Arc::clone(&plugins().records))
    }

    fn with(records: Arc<CellRecords>) -> Self {
        let Plugins { forms, .. } = plugins();
        let mut cells = Cells::new(CellSettings::default(), ResetHours::default());
        let mut references = References::default();
        cells.start(records, &mut references, forms);
        Self { cells, references, there: BTreeMap::new(), seen: BTreeSet::new(), hours: 1 }
    }

    /// Does something with the cells, and checks that nothing comes twice or goes without having come.
    fn go(&mut self, go_on: impl FnOnce(&mut Cells, &mut cells::Game<'_>) -> Vec<Change>) -> Vec<Change> {
        let clock = Clock { hours: self.hours, is_cleared: &|_| false, factors: None };
        let mut game = cells::Game { references: &mut self.references, forms: &plugins().forms, clock };
        let changes = go_on(&mut self.cells, &mut game);
        for change in &changes {
            match change {
                Change::Loaded { came, .. } => {
                    for &key in came {
                        // It can be gone again already.
                        if let Some(reference) = self.references.get(key) {
                            self.seen.insert(reference.id());
                            assert_eq!(self.there.insert(key, reference.id()), None);
                        }
                    }
                }
                Change::Unloaded { gone, .. } => {
                    for key in gone {
                        self.there.remove(key).expect("something that came before");
                        assert_eq!(self.references.get(*key), None);
                    }
                }
                Change::Attached(_) | Change::Detached(_) => {}
            }
        }
        changes
    }
}

const COMMONWEALTH: FormId = FormId(0x3c);

/// A way over all squares of a world that plugins put something into, row by row.
fn way(world: Link<World>) -> Vec<Vec2> {
    /// How many rows are in the grid, and how many steps a cell is long.
    const ROWS: usize = 5;
    const STEPS: i32 = 3;
    let squares: Vec<[i16; 2]> = plugins().records.places().filter_map(|place| place.square_in(world)).collect();
    let [west, south] = [0, 1].map(|axis| squares.iter().map(|at| i32::from(at[axis])).min().unwrap());
    let [east, north] = [0, 1].map(|axis| squares.iter().map(|at| i32::from(at[axis])).max().unwrap());
    let mut way = Vec::new();
    for (number, row) in (south + 2..north + 3).step_by(ROWS).enumerate() {
        let line = (west * STEPS..=east * STEPS).map(|x| (x as f32 + 0.5) / STEPS as f32);
        let mut line: Vec<Vec2> = line.map(|x| Vec2::new(x, row as f32 + 0.5) * CELL).collect();
        if number % 2 == 1 {
            line.reverse();
        }
        way.extend(line);
    }
    way
}

/// The things of a world by their number: whether they are always there, and where the others are.
fn things_of(world: Link<World>) -> BTreeMap<FormId, Option<Place>> {
    let Plugins { forms, order, contents, .. } = plugins();
    let mut groups = BTreeMap::new();
    for plugin in order.plugins() {
        find_things(plugin::read(&contents[&plugin.name]).unwrap().1, plugin, None, &mut groups);
    }
    let things = groups.into_iter().filter_map(|(id, group)| {
        const IS_PERSISTENT: u32 = 0x400;
        let Group { cell, is_always_there } = group?;
        let cell = forms.cells.get(cell)?;
        let at = cell.data.position().filter(|_| cell.data.world == Some(world))?;
        let is_always_there = is_always_there || cell.flags & IS_PERSISTENT != 0;
        Some((id, (!is_always_there).then(|| Place::Square(world, at.map(|place| place as i16)))))
    });
    things.collect()
}

/// What a change to a reference was, to look for it later.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Expected {
    At { place: Place, position: Vec3, is_disabled: bool },
    Nowhere,
}

impl Walk {
    /// Lets something happen to a reference that is there, and gives what has to be true from then on.
    fn change(&mut self, key: ReferenceKey, random: &mut Random) -> Expected {
        let reference = self.references.get_mut(key).unwrap();
        match random.below(3) {
            0 => {
                self.cells.delete(key, &mut self.references);
                self.there.remove(&key);
                return Expected::Nowhere;
            }
            1 => reference.set_disabled(!reference.is_disabled()),
            _ => {
                // Mostly to another cell, also to one that is not loaded.
                let way = [(); 2].map(|()| random.between(-4.0, 4.0) * CELL);
                reference.position += Vec2::from(way).extend(0.0);
                reference.changes |= ReferenceChanges::MOVED;
            }
        }
        let (position, is_disabled) = (reference.position, reference.is_disabled());
        let clock = Clock { hours: self.hours, is_cleared: &|_| false, factors: None };
        let mut game = cells::Game { references: &mut self.references, forms: &plugins().forms, clock };
        let Some(Place::Square(world, _)) = self.cells.place(key) else { panic!("{key:?} is in no world") };
        let place = Place::Square(world, square_at(position.truncate()));
        match self.cells.follow(key, &mut game) {
            Moved::Stays if self.cells.place(key) == Some(place) => {}
            Moved::Gone if self.references.get(key).is_none() => drop(self.there.remove(&key)),
            moved => panic!("{key:?} {moved:?} {position} {:?}", self.cells.place(key)),
        }
        Expected::At { place, position, is_disabled }
    }

    /// Everything that is in the world or remembered, and how often.
    fn count(&self) -> BTreeMap<FormId, usize> {
        let mut counts = BTreeMap::new();
        let ids = self.references.iter().map(|(_, reference)| reference.id());
        for id in ids.chain(self.cells.kept().map(|kept| kept.reference.id())) {
            *counts.entry(id).or_default() += 1;
        }
        counts
    }
}

#[test]
#[ignore = "needs the game's files"]
fn nothing_is_lost_on_a_way_through_the_commonwealth() {
    const ONE_IN: usize = 500;
    let link = Link::new(COMMONWEALTH);
    let world = plugins().forms.worlds.get(COMMONWEALTH).unwrap();
    let things = things_of(link);
    let always_there: BTreeSet<_> = things.iter().filter(|(_, place)| place.is_none()).map(|(&id, _)| id).collect();
    let mut walk = Walk::new();
    let all_from_start = walk.count();
    assert!(always_there.iter().all(|id| all_from_start.contains_key(id)));
    assert!(things.iter().all(|(id, place)| place.is_none() || !all_from_start.contains_key(id)));

    let random = &mut Random::new(1);
    let mut changed = BTreeMap::new();
    let way = way(link);
    let mut number = 0;
    for (step, &position) in way.iter().enumerate() {
        let changes = walk.go(|cells, game| match step {
            0 => cells.enter_world(world, position, game),
            _ => cells.update(position, game),
        });
        for change in changes {
            let Change::Loaded { place, came, .. } = change else { continue };
            for key in came {
                let Some(id) = walk.references.get(key).map(|reference| reference.id()) else { continue };
                if !changed.contains_key(&id) {
                    assert_eq!(things.get(&id), Some(&Some(place)), "{id}");
                }
                number += 1;
                if number % ONE_IN == 0 {
                    changed.insert(id, walk.change(key, random));
                }
            }
        }
    }
    let temporary = things.iter().filter(|(_, place)| place.is_some()).map(|(&id, _)| id);
    let missed: Vec<_> = temporary.filter(|id| !walk.seen.contains(id)).collect();
    assert!(missed.is_empty(), "{} never came, such as {:?}", missed.len(), &missed[..missed.len().min(9)]);

    // Leaves, until nothing of it is kept.
    for room in 0x1000..0x1004 {
        walk.go(|cells, game| cells.enter_room(Link::new(FormId(room)), game));
        (0..100).for_each(|_| drop(walk.go(|cells, game| cells.update(Vec2::ZERO, game))));
    }
    let world_of_robots = plugins().forms.worlds.iter().find(|world| world.id != COMMONWEALTH).unwrap();
    walk.go(|cells, game| cells.enter_world(world_of_robots, Vec2::ZERO, game));
    walk.go(|cells, game| cells.enter_room(Link::new(FormId(0x1000)), game));
    let counts = walk.count();
    assert!(counts.values().all(|&count| count == 1));
    let remembered: BTreeSet<_> = walk.cells.kept().map(|kept| kept.reference.id()).collect();
    assert_eq!(remembered, changed.keys().copied().collect(), "only what is different is remembered");
    let is_gone = |id: &FormId| walk.references.key(*id).is_none();
    assert!(things.iter().all(|(id, place)| place.is_none() != is_gone(id)), "only the room is left");

    // What is different is still so after coming back.
    for (&id, &expected) in changed.iter().step_by(changed.len().div_ceil(150)) {
        let Expected::At { place: place @ Place::Square(_, at), position, is_disabled } = expected else {
            assert!(walk.cells.kept().any(|kept| kept.reference.id() == id && kept.is_deleted()));
            continue;
        };
        let middle = (Vec2::from(at.map(f32::from)) + 0.5) * CELL;
        walk.go(|cells, game| cells.enter_world(world, middle, game));
        let key = walk.references.key(id).unwrap();
        let reference = walk.references.get(key).unwrap();
        assert_eq!((reference.position, reference.is_disabled()), (position, is_disabled));
        assert_eq!(walk.cells.place(key), Some(place));
        assert!(walk.cells.contents(place).contains(&key));
    }
    assert!(walk.cells.problems.is_empty(), "{:?}", walk.cells.problems);
    println!("{} things, {} always there, {} changed", things.len(), always_there.len(), changed.len());
    assert!(things.len() > 600_000 && changed.len() > 1000);
}

#[test]
#[ignore = "needs the game's files"]
fn land_is_found_as_by_looking_through_all_plugins() {
    const ONE_IN: usize = 101;
    let Plugins { forms, records, order, contents } = plugins();
    let mut cells: Vec<_> =
        forms.worlds.iter().flat_map(|world| world.data.cells.iter().map(move |at| (world, at))).collect();
    cells.sort_unstable_by_key(|(world, (at, _))| (world.id, **at));
    let mut found = 0;
    for (world, (&at, cell)) in cells.into_iter().step_by(ONE_IN) {
        let all = order.plugins().iter().map(|plugin| (plugin, &*contents[&plugin.name]));
        let expected = f4_scene::cell::land(all, cell.id).unwrap();
        let land = records.land(Place::Square(Link::new(world.id), at)).unwrap();
        let [ours, theirs] = [&land, &expected].map(|land| land.as_ref().map(|land| (land.id, &land.data)));
        assert!(ours == theirs, "{at:?} in {:?}", world.name);
        found += usize::from(land.is_some());
    }
    println!("{found} pieces of land");
    assert!(found > 100, "{found}");
}

/// A plugin that takes its time.
struct Slow {
    data: &'static [u8],
    random: Mutex<Random>,
}

impl PluginData for Slow {
    fn part(&self, part: Range<usize>) -> io::Result<Cow<'_, [u8]>> {
        let time = self.random.lock().unwrap().below(3000);
        std::thread::sleep(Duration::from_micros(time.into()));
        Ok(self.data[part].into())
    }
}

#[test]
#[ignore = "needs the game's files"]
fn slow_files_change_nothing() {
    let Plugins { forms, order, contents, .. } = plugins();
    let world = forms.worlds.get(COMMONWEALTH).unwrap();
    let way = way(Link::new(COMMONWEALTH));
    let walk = |walk: &mut Walk| -> Vec<Vec<Change>> {
        let part = &way[way.len() / 2..][..250];
        let first = walk.go(|cells, game| cells.enter_world(world, part[0], game));
        let others = part.iter().map(|&position| walk.go(|cells, game| cells.update(position, game)));
        std::iter::once(first).chain(others).collect()
    };
    let expected = walk(&mut Walk::new());
    for seed in 0..2 {
        let mut records = CellRecords::default();
        for plugin in order.plugins() {
            let data = contents[&plugin.name].as_slice();
            let slow = Slow { data, random: Mutex::new(Random::new(seed)) };
            records.add(plugin, data, Box::new(slow), forms).unwrap();
        }
        let mut slow = Walk::with(Arc::new(records));
        let changes = walk(&mut slow);
        assert!(changes == expected, "seed {seed}");
    }
}

/// Makes a plugin with these records, each in a group of its own, and reads it.
fn made_up_forms(records: &[(Tag, u32, Vec<u8>)]) -> Forms {
    let part = |tag: &[u8; 4], size: usize, numbers: [u32; 4]| {
        let numbers = numbers.into_iter().flat_map(u32::to_le_bytes);
        tag.iter().copied().chain((size as u32).to_le_bytes()).chain(numbers).collect::<Vec<u8>>()
    };
    let mut plugin = part(b"TES4", 0, [1, 0, 0, 131]);
    for (tag, id, fields) in records {
        plugin.extend(part(b"GRUP", 48 + fields.len(), [u32::from_le_bytes(tag.0), 0, 0, 0]));
        plugin.extend(part(&tag.0, fields.len(), [0, *id, 0, 131]));
        plugin.extend(fields);
    }
    let header = plugin::Header::default();
    let made_up = Plugin { name: "made up.esm".to_owned(), header, slot: Slot::Normal(0), masters: Vec::new() };
    let mut forms = Forms::default();
    forms.load(&made_up, &plugin, None).unwrap();
    forms
}

fn field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [tag, &(data.len() as u16).to_le_bytes()[..], data].concat()
}

#[test]
#[ignore = "needs the game's executable"]
fn areas_are_reset_at_the_same_time() {
    const TIMES: usize = 0x38;
    const LEVEL: usize = 0x44;
    const LOCATION: usize = 0x28;
    const IS_CLEARED: usize = 0x134;
    const FLAGS: usize = 0x32;
    /// Where the game has the two default objects with factors.
    const FACTORS: [usize; 2] = [0x1_459d_6ca8, 0x1_459d_6ce0];
    let mut game = game();
    Original::prepare(&mut game);
    // SAFETY: what notes that a form has to be saved gives nothing that is looked at.
    unsafe { game.replace(0x1_4015_2950, nothing as *const c_void) };
    let mut resets = 0;
    for seed in 0..2000 {
        let random = &mut Random::new(seed);
        let hours: ResetHours = game.settings(if seed % 2 == 0 { 0 } else { seed });
        let factors = (random.below(3) == 0).then(|| [(); 2].map(|()| random.between(-0.5, 3.0)));
        let objects = factors.map(|factors| {
            factors.map(|factor| {
                let global = nobody_small();
                write(global, 0x30, factor);
                global
            })
        });
        FACTORS.iter().zip(objects.unwrap_or_default()).for_each(|(&address, object)| write(address, 0, object));
        let flags = [(); 2].map(|()| u8::from(random.below(5) == 0));
        let cleared = [(); 2].map(|()| random.below(2) == 0);
        let records: Vec<_> = (0..2_u32)
            .map(|zone| {
                let numbers = [0, 0x900 + zone].map(u32::to_le_bytes);
                let data = [numbers.as_flattened(), &[0, 1, flags[zone as usize], 0]].concat();
                (Tag(*b"ECZN"), 0x800 + zone, field(b"DATA", &data))
            })
            .collect();
        let forms = made_up_forms(&records);
        let theirs = [0, 1].map(|zone: usize| {
            let form = load_form(&game, Tag(*b"ECZN"), &[]);
            let location = nobody_small();
            write(location, IS_CLEARED, cleared[zone]);
            write(form, LOCATION, location);
            write(form, FLAGS, flags[zone]);
            form
        });
        let link = |zone: usize| Link::new(FormId(0x800 + zone as u32));
        let mut ours = cells::Zones::default();
        let (mut now, mut here) = (1, None);
        for _ in 0..12 {
            now += random.below(200);
            HOURS.store(now, Ordering::Relaxed);
            let is_cleared = |location: Link<_>| cleared[location.id.0 as usize - 0x900];
            let clock = Clock { hours: now, is_cleared: &is_cleared, factors };
            let next = [None, Some(0), Some(1)][random.below(3) as usize];
            if random.below(8) == 0 {
                let zone = random.below(2) as usize;
                ours.reset_at_once(link(zone));
                call!(0x1_4037_2c90, fn(Object, u32), theirs[zone], u32::MAX);
            }
            ours.enter(next.map(link), &hours, &forms, clock);
            // What `SetZoneAttachDetachTimes` does.
            if next != here {
                here.into_iter().for_each(|old: usize| call!(0x1_4037_2c90, fn(Object, u32), theirs[old], now));
                if let Some(zone) = next {
                    call!(0x1_4037_2cb0, fn(Object, u32), theirs[zone], now);
                    write(theirs[zone], LEVEL, 1_u16);
                }
                here = next;
            }
            for zone in [0, 1] {
                let [left, entered, reset]: [u32; 3] = read(theirs[zone], TIMES);
                let times = ours.times(link(zone)).copied().unwrap_or_default();
                assert_eq!((times.left, times.entered, times.reset), (left, entered, reset), "seed {seed}");
                let is_over = call!(0x1_4037_2e30, fn(Object) -> bool, theirs[zone]);
                assert_eq!(ours.is_over(link(zone), &hours, &forms, clock), is_over, "seed {seed}");
                resets += usize::from(is_over);
            }
        }
    }
    FACTORS.iter().for_each(|&address| write(address, 0, 0_usize));
    assert!((10_000..40_000).contains(&resets), "{resets}");
}

/// The same as [`nobody`] for many of them.
fn nobody_small() -> Object {
    Box::leak(Box::new([0_u64; 64])).as_mut_ptr().expose_provenance()
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_are_reset() {
    const BASE: usize = 0xe0;
    let stats = |flags: u32| field(b"ACBS", &[&flags.to_le_bytes()[..], &[0; 16]].concat());
    let bases = [
        (Tag(*b"CONT"), 0x800, field(b"DATA", &[0; 5])),
        (Tag(*b"CONT"), 0x801, field(b"DATA", &[2, 0, 0, 0, 0])),
        (Tag(*b"CONT"), 0x802, field(b"DATA", &[0xfd, 0, 0, 0, 0])),
        (Tag(*b"NPC_"), 0x803, stats(0)),
        (Tag(*b"NPC_"), 0x804, stats(1 << 3)),
        (Tag(*b"NPC_"), 0x805, stats(!(1 << 3))),
        (Tag(*b"DOOR"), 0x806, Vec::new()),
        (Tag(*b"MISC"), 0x807, Vec::new()),
        (Tag(*b"FLOR"), 0x808, Vec::new()),
    ];
    let forms = made_up_forms(&bases);
    let game = game();
    let theirs = game.create_form(Tag(*b"REFR")).unwrap().address;
    for (tag, id, fields) in &bases {
        let base = load_form(&game, *tag, fields);
        for (id_of_thing, flags) in
            [(0x0100_0900, 0), (0x0100_0900, 1 << 30), (0xff00_0900, 0), (0x0100_0900, !(1 << 30))]
        {
            write(theirs, 0x14, id_of_thing);
            write(theirs, 0x10, flags);
            write(theirs, BASE, base);
            let mut ours = Reference::object(FormId(id_of_thing));
            (ours.flags, ours.base) = (flags, Some(Link::new(FormId(*id))));
            let respawns = call!(0x1_4040_ec60, fn(Object) -> bool, theirs);
            assert_eq!(cells::reset::respawns(&ours, &forms), respawns, "{tag} {id:x} {flags:x}");
        }
    }
}
