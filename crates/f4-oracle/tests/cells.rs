//! Which cells are there around the player: the game's own grid loads, attaches, detaches and forgets the same cells in
//! the same order.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
};

use f4_core::random::Random;
use f4_formats::plugin::Tag;
use f4_forms::{Form, FormId, Link, world::World};
use f4_oracle::game::{Game, game};
use f4_world::cells::{CellSettings, Nearby, Place, Step};
use glam::Vec2;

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
    /// What stands for the land of every cell.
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

extern "win64" fn hours_passed(_: Object) -> u32 {
    100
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
    write(form, CELL_LOADED_DATA, nobody());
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
const LEFT_OUT: [usize; 97] = [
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
    0x1_4011_b060,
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
