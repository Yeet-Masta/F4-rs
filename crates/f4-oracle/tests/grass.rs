//! Grass, compared with what the game itself lets grow on the same land.

use std::{
    array,
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    ffi::c_void,
    fs, slice,
    time::{Duration, Instant, SystemTime},
};

use f4_core::random::Random;
use f4_formats::plugin::{self, Header, Item, Items, Record};
use f4_forms::{
    FormType,
    cell::{Cell, CellKind, LandCell},
    form::{Form, FormId, Link},
    land::{Heights, Land, Layer, Quarter},
    landscape::{Grass, GroundTexture},
    load_order::{Found, LoadOrder, Plugin, Slot},
    record::Origin,
    world::World,
};
use f4_oracle::{
    data,
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_scene::grass::{Growth, Planting, Site, Visibility, grow};
use glam::Vec3;
use proptest::prelude::*;

const POINTS: usize = Quarter::POINTS;
/// How many numbers the game stores for a plant.
const NUMBERS: usize = 16;

thread_local! {
    /// The game's own shapes for the sorts that grow, with their numbers, in the order in which it asked for them.
    static SHAPES: RefCell<Vec<(FormId, usize)>> = const { RefCell::new(Vec::new()) };
    /// Where the game's objects for the sorts are.
    static SORTS: RefCell<HashMap<FormId, usize>> = RefCell::new(HashMap::new());
    /// Stands for the list of a cell's grass.
    static LIST: RefCell<Box<Memory>> = RefCell::new(Memory::new());
}

/// Stands for the function of the renderer that makes a buffer for plants. Gives the address of a copy.
unsafe extern "win64" fn keep_plants(_: usize, size: *const u32, plants: *const u16, _: u32, _: usize) -> usize {
    // SAFETY: the game passes the size of the plants in bytes and where they are.
    let plants = unsafe { slice::from_raw_parts(plants, *size as usize / 2) };
    Box::into_raw(Box::new(plants.to_vec())).expose_provenance()
}

/// Stands for `BGSGrassManager::LoadGrassType`, which would read a mesh. Gives an empty shape of the game for it.
unsafe extern "win64" fn shape(_: usize, sort: *const u32, x: i32, y: i32, key: *mut u64, _: usize) -> usize {
    /// The constructor of `BSMultiStreamInstanceTriShape`.
    const CREATE: usize = 0x141cc2fd0;
    const PLACE: usize = 0x60;
    const MOST_IN_GROUP: usize = 0x18c;
    // SAFETY: the number of the form is there, and the game has room for the key.
    let id = unsafe {
        key.write(0);
        FormId(*sort.byte_add(8))
    };
    SHAPES.with_borrow_mut(|shapes| {
        if let Some((_, shape)) = shapes.iter().find(|(known, _)| *known == id) {
            return *shape;
        }
        let mut shape = Memory::new();
        // SAFETY: the signature of the constructor, and the object has more than enough room.
        unsafe {
            std::mem::transmute::<usize, unsafe extern "win64" fn(*mut Memory) -> usize>(CREATE)(&raw mut *shape)
        };
        shape.set(PLACE, [x * 0xc000, y * 0xc000].map(|place| place as f32));
        shape.set(MOST_IN_GROUP, u32::MAX);
        shapes.push((id, Box::into_raw(shape).expose_provenance()));
        shapes[shapes.len() - 1].1
    })
}

/// Stands for `TESForm::GetFormByNumericID`.
extern "win64" fn form(id: u32) -> usize {
    SORTS.with_borrow(|sorts| sorts.get(&FormId(id)).copied().unwrap_or(0))
}

/// Stands for `ExtraDataList::GetGrassHandleArray`.
extern "win64" fn list(_: usize, _: bool) -> usize {
    LIST.with_borrow(|list| list.address())
}

/// Makes the game ready to let grass grow without a renderer.
fn prepare(game: &mut Game) {
    const REPLACED: [(usize, *const c_void); 7] = [
        (0x140192910, shape as *const c_void),
        (0x140152c90, form as *const c_void),
        (0x140099210, list as *const c_void),
        // The task that grass grows in is over.
        (0x1403c30b0, nothing as *const c_void),
        // Making index buffers, connecting triangles to a shape, and setting materials.
        (0x141d0d8c0, nothing as *const c_void),
        (0x141bb15e0, nothing as *const c_void),
        (0x1427bc560, nothing as *const c_void),
    ];
    /// What all land shares: `LoadedLandData::InitSDM`, and where its triangles are.
    const START_LAND: usize = 0x1403a7190;
    const TRIANGLES: usize = 0x1459d6b10;
    /// The table of cosines: `CreateSinTable`, which `NiMainSDM::Init` calls.
    const START_COSINES: usize = 0x141ba88a0;
    /// Whether groups of plants wait for another thread.
    const ARE_GROUPS_QUEUED: usize = 0x14384e520;
    /// Where the game has its renderer for such things, and the place of [`keep_plants`] among its functions.
    const RENDERER: usize = 0x145c08f08;
    const CREATE_BUFFER: usize = 40;

    // SAFETY: the replacements have the signatures of the originals, or do not look at what they get. The two functions
    // have no arguments, and the globals have these types.
    unsafe {
        for (address, function) in REPLACED {
            game.replace(address, function);
        }
        if (*game.global::<*const u16>(TRIANGLES)).is_null() {
            game.function::<unsafe extern "win64" fn()>(START_LAND)();
        }
        game.function::<unsafe extern "win64" fn()>(START_COSINES)();
        *game.global::<bool>(ARE_GROUPS_QUEUED) = false;
        if (*game.global::<usize>(RENDERER)) == 0 {
            let mut functions = [nothing as *const c_void; 64];
            functions[CREATE_BUFFER] = keep_plants as *const c_void;
            let functions: &'static _ = Box::leak(Box::new(functions));
            *game.global::<usize>(RENDERER) = Box::leak(Box::new([functions.as_ptr()])).as_ptr().expose_provenance();
        }
    }
}

/// A sort of grass as both read it.
struct Sort {
    ours: Form<Grass>,
    /// Where the game's form is.
    theirs: usize,
}

impl Sort {
    /// Lets both read a record.
    fn read(game: &Game, record: &Record<'_>, origin: Origin<'_>) -> Self {
        const NUMBER: usize = 0x14;
        let ours = Form::<Grass>::read(record, origin, None).unwrap().0;
        let theirs = game.load_form(Grass::TAG, record.version, &record.data().unwrap()).address;
        // SAFETY: all forms have their number there.
        unsafe { *((theirs + NUMBER) as *mut u32) = ours.id.0 };
        Self { ours, theirs }
    }
}

type Sorts = BTreeMap<FormId, Sort>;
type Grounds = BTreeMap<FormId, GroundTexture>;

/// What both let grow on a sort of ground.
fn sorts_on<'a>(sorts: &'a Sorts, grounds: &Grounds, ground: Link<GroundTexture>) -> Vec<&'a Sort> {
    let grasses = grounds.get(&ground.id).map_or(&[][..], |ground| &ground.grasses);
    grasses.iter().filter_map(|grass| sorts.get(&grass.id)).collect()
}

/// Objects of the game for a sort of ground: the ground itself, and the links of its list of grass.
fn ground_object(sorts: &[&Sort]) -> Vec<Box<Memory>> {
    const GRASSES: usize = 0x40;
    let mut objects = vec![Memory::new()];
    for (number, sort) in sorts.iter().enumerate() {
        // The first one is inside of the ground.
        if number > 0 {
            let next = Memory::new();
            let offset = if number == 1 { GRASSES } else { 0 };
            objects.last_mut().unwrap().set(offset + 8, next.address());
            objects.push(next);
        }
        objects.last_mut().unwrap().set(if number == 0 { GRASSES } else { 0 }, sort.theirs);
    }
    objects
}

/// Stands for `LoadedLandData`.
#[repr(C, align(16))]
struct Loaded([u8; 0x6580]);

impl Loaded {
    fn set<T>(&mut self, offset: usize, value: T) {
        assert!(offset + size_of::<T>() <= size_of::<Self>(), "outside of the object");
        // SAFETY: just checked that it is inside.
        unsafe { (&raw mut self.0).byte_add(offset).cast::<T>().write_unaligned(value) };
    }
}

/// A cell of a world with its land.
struct Place<'a> {
    cell: &'a Cell,
    land: &'a Land,
    world: &'a World,
}

/// A patch as the game has it: the numbers of its plants, and the middle and half the size of its box.
type Patch = (Vec<[u16; NUMBERS]>, [Vec3; 2]);

/// Fills the land as the game has it once it is loaded and has a geometry.
fn load_land(
    place: &Place<'_>,
    position: [i32; 2],
    node: &Memory,
    sorts: &Sorts,
    grounds: &Grounds,
) -> (Box<Loaded>, Vec<Box<Memory>>) {
    const UP: [i8; 3] = [0, 0, 127];
    let Place { land, world, .. } = place;
    let mut loaded = Box::new(Loaded([0; 0x6580]));
    let mut kept = Vec::new();
    let mut ground = |link: Option<Link<GroundTexture>>| {
        let sorts = link.map_or_else(Vec::new, |link| sorts_on(sorts, grounds, link));
        let objects = ground_object(&sorts);
        let address = objects[0].address();
        kept.extend(objects);
        address
    };
    let base = land.heights.as_ref().map_or(0.0, |heights| heights.base);
    for (quarter, source) in land.quarters.iter().enumerate() {
        let points: [usize; POINTS] = array::from_fn(|point| Land::point(quarter, point));
        let heights =
            points.map(|point| land.heights.as_ref().map_or(world.land_height, |heights| heights.points[point] - base));
        let normals = points.map(|point| land.normals.as_ref().map_or(UP, |normals| normals[point]));
        let colors = points.map(|point| land.colors.as_ref().map_or([255; 3], |colors| colors[point]));
        let mut amounts = [[0_u8; Quarter::LAYERS]; POINTS];
        // `CreateGeometry` closes gaps between layers in the loaded land itself.
        for (number, layer) in source.layers.iter().flatten().enumerate() {
            amounts.iter_mut().zip(*layer.amounts).for_each(|(point, amount)| point[number] = amount);
            loaded.set(0x63e0 + (quarter * Quarter::LAYERS + number) * 8, ground(layer.texture));
        }
        loaded.set(quarter * 8, node.address());
        loaded.set(0x20 + quarter * size_of_val(&heights), heights);
        loaded.set(0x1230 + quarter * size_of_val(&amounts), amounts);
        loaded.set(0x4860 + quarter * size_of_val(&colors), colors);
        loaded.set(0x55ec + quarter * size_of_val(&normals), normals);
        loaded.set(0x63c0 + quarter * 8, ground(source.texture));
    }
    loaded.set(0x6560, position);
    loaded.set(0x6568, base);
    (loaded, kept)
}

/// Lets the game's `BGSGrassManager::AddCellGrass` grow grass in a cell. Also gives the time that it takes.
fn original(game: &Game, place: &Place<'_>, sorts: &Sorts, grounds: &Grounds) -> (Vec<(FormId, Vec<Patch>)>, Duration) {
    const ADD_GRASS: usize = 0x14018ff20;
    /// Half the width of a bed in points.
    const BED: usize = 0x1436e9720;
    const ATTACHED: u8 = 8;
    /// Room for the plants of a bed if the rows are one unit apart.
    const ROOM: usize = 256 * 256 * NUMBERS;

    let Some(CellKind::Land(own)) = &place.cell.kind else { panic!("not a cell outside") };
    let geometry = Memory::new();
    let children = [geometry.address()];
    let mut node = Memory::new();
    node.set(0x128, children.as_ptr());
    node.set(0x132, 1_u16);
    let (loaded, _kept) = load_land(place, own.position, &node, sorts, grounds);
    let mut world = Memory::new();
    world.set(0x21c, place.world.water_height);
    let (mut cell, mut land, mut of_cell) = (Memory::new(), Memory::new(), Memory::new());
    of_cell.set(0, own.position);
    of_cell.set(0x24, own.hidden_quarters);
    cell.set(0x40, place.cell.flags);
    cell.set(0x44, ATTACHED);
    cell.set(0x50, of_cell.address());
    cell.set(0x58, land.address());
    cell.set(0x60, place.cell.water_height);
    cell.set(0xc8, world.address());
    land.set(0x30, cell.address());
    land.set(0x40, &raw const *loaded);

    // SAFETY: the type of the global.
    let bed = unsafe { *game.global::<i32>(BED) };
    let mut room = vec![0_u16; ROOM];
    let mut manager = Memory::new();
    manager.set(0x68, [bed, bed * bed, bed * 128]);
    manager.set(0x78, room.as_mut_ptr());
    manager.set(0x80, true);
    LIST.replace(Memory::new());
    SORTS.replace(sorts.iter().map(|(&id, sort)| (id, sort.theirs)).collect());
    SHAPES.take();
    let is_canceled = false;
    // SAFETY: the signature of the function. The objects have all that it reads.
    let time = unsafe {
        let add: unsafe extern "win64" fn(*mut Memory, *mut Memory, *const bool) = game.function(ADD_GRASS);
        let start = Instant::now();
        add(&raw mut *manager, &raw mut *cell, &raw const is_canceled);
        start.elapsed()
    };
    let shapes = SHAPES.take().into_iter().map(|(id, shape)| {
        // SAFETY: `shape` has made it, and the game does not use it any more.
        let shape = unsafe { Box::from_raw(std::ptr::with_exposed_provenance_mut::<Memory>(shape)) };
        // SAFETY: the game has its groups there, and how many they are.
        (id, unsafe { patches(&shape) })
    });
    (shapes.collect(), time)
}

/// The groups of plants in a shape.
///
/// # Safety
///
/// It must be a `BSMultiStreamInstanceTriShape` whose buffers are from [`keep_plants`], and nothing may use them later.
unsafe fn patches(shape: &Memory) -> Vec<Patch> {
    const GROUPS: usize = 0x170;
    const COUNT: usize = 0x180;
    let count = shape.get::<u32>(COUNT) as usize;
    if count == 0 {
        return Vec::new();
    }
    // SAFETY: the caller vouches for the shape.
    let groups = unsafe { slice::from_raw_parts(shape.get::<*const *const u8>(GROUPS), count) };
    let read = |&group: &*const u8| {
        // SAFETY: the places of these fields in a group.
        let (middle, half_size, plants, plants_in_group) = unsafe {
            let plants = group.byte_add(0x40).cast::<usize>().read();
            (
                group.byte_add(0x20).cast::<Vec3>().read(),
                group.byte_add(0x30).cast::<Vec3>().read(),
                Box::from_raw(std::ptr::with_exposed_provenance_mut::<Vec<u16>>(plants)),
                group.byte_add(0x4c).cast::<u32>().read(),
            )
        };
        let (plants, rest) = plants.as_chunks();
        assert!(rest.is_empty() && plants.len() == plants_in_group as usize, "other sizes than expected");
        (plants.to_vec(), [middle, half_size])
    };
    groups.iter().map(read).collect()
}

/// The place that both look at, as ours has it.
fn site<'a>(place: &Place<'a>) -> Site<'a> {
    Site::new(place.cell, place.land, place.world).expect("a cell outside")
}

/// Lets ours grow grass.
fn ours<'a>(
    place: &Place<'_>,
    planting: &Planting,
    sorts: &'a Sorts,
    grounds: &Grounds,
    random: &mut Random,
) -> Vec<Growth<'a>> {
    grow(&site(place), planting, |ground| sorts_on(sorts, grounds, ground).into_iter().map(|sort| &sort.ours), random)
}

/// How much grew, and how long both took.
#[derive(Debug, Default)]
struct Total {
    plants: usize,
    leaning: usize,
    ours: Duration,
    theirs: Duration,
}

/// Lets both grow grass with the same random numbers, and says where ours differs.
fn compare(
    game: &Game,
    place: &Place<'_>,
    planting: &Planting,
    sorts: &Sorts,
    grounds: &Grounds,
    seed: u32,
) -> Result<Total, String> {
    // SAFETY: the signature of `BSRandom::Init`.
    unsafe { game.function::<unsafe extern "win64" fn(u32)>(0x141b12b10)(seed) };
    let (theirs, time) = original(game, place, sorts, grounds);
    let theirs: Vec<_> = theirs.into_iter().filter(|(_, patches)| !patches.is_empty()).collect();
    let mut random = Random::new(seed);
    let start = Instant::now();
    let growths = ours(place, planting, sorts, grounds, &mut random);
    let mut total = Total { ours: start.elapsed(), theirs: time, ..Total::default() };

    // SAFETY: the signature of `BSRandom::Int`. Both must have used as many random numbers.
    let next = unsafe { game.function::<unsafe extern "win64" fn(i32, i32) -> i32>(0x141b12de0)(0, i32::MAX) };
    if random.integer_between(0, i32::MAX) != next {
        return Err("another number of random numbers".into());
    }
    let ids = |growths: &[Growth<'_>]| growths.iter().map(|growth| growth.grass.id).collect::<Vec<_>>();
    if ids(&growths) != theirs.iter().map(|(id, _)| *id).collect::<Vec<_>>() {
        return Err(format!("{:?} grow here, {} sorts in the game", ids(&growths), theirs.len()));
    }
    for (growth, (id, theirs)) in growths.iter().zip(&theirs) {
        if growth.patches.len() != theirs.len() {
            return Err(format!("{id:?} has {} patches, {} in the game", growth.patches.len(), theirs.len()));
        }
        for (ours, (plants, bounds)) in growth.patches.iter().zip(theirs) {
            let numbers: Vec<_> =
                ours.plants.iter().map(|plant| plant.numbers().map(|number| number.to_bits())).collect();
            if let Some(plant) = (0..numbers.len().max(plants.len())).find(|&at| numbers.get(at) != plants.get(at)) {
                let show = |plants: &[[u16; NUMBERS]]| plants.get(plant).map(|plant| format!("{plant:04x?}"));
                return Err(format!("plant {plant} of {id:?}:\n{:?}\n{:?}", show(&numbers), show(plants)));
            }
            if [ours.middle, ours.half_size] != *bounds {
                return Err(format!("box of {id:?}: {:?} {:?} {bounds:?}", ours.middle, ours.half_size));
            }
            total.plants += numbers.len();
            total.leaning += ours.plants.iter().filter(|plant| plant.axes[2][2].to_f32() < 1.0).count();
        }
    }
    Ok(total)
}

/// A cell of the owner's game.
struct Outside {
    cell: Cell,
    land: Land,
    /// The number of its world in [`Outdoors::worlds`].
    world: usize,
}

/// What plugins have outside.
#[derive(Default)]
struct Outdoors {
    worlds: Vec<World>,
    cells: Vec<Outside>,
    sorts: Sorts,
    grounds: Grounds,
}

impl Outdoors {
    /// Adds what a plugin has. Its groups have a world before its cells, and a cell before its land.
    fn add(&mut self, game: &Game, items: Items<'_>, plugin: &Plugin, cell: &mut Option<Cell>) {
        let origin = Origin { plugin, texts: None };
        for item in items {
            match item.unwrap() {
                Item::Group(group) => self.add(game, group.items, plugin, cell),
                Item::Record(record) => match record.tag {
                    World::TAG => self.worlds.push(Form::read(&record, origin, None).unwrap().0.data),
                    Cell::TAG => *cell = Some(Form::<Cell>::read(&record, origin, None).unwrap().0.data),
                    Grass::TAG => {
                        let sort = Sort::read(game, &record, origin);
                        self.sorts.insert(sort.ours.id, sort);
                    }
                    GroundTexture::TAG => {
                        let ground = Form::<GroundTexture>::read(&record, origin, None).unwrap().0;
                        self.grounds.insert(ground.id, ground.data);
                    }
                    Land::TAG => {
                        let land = Form::<Land>::read(&record, origin, None).unwrap().0.data;
                        let cell = cell.clone().expect("land is in a cell");
                        self.cells.push(Outside { cell, land, world: self.worlds.len() - 1 });
                    }
                    _ => {}
                },
            }
        }
    }
}

/// The land of the game and of the add-ons that have much of it.
fn outdoors(game: &Game) -> Outdoors {
    const PLUGINS: [&str; 3] = ["Fallout4.esm", "DLCCoast.esm", "DLCNukaWorld.esm"];
    let contents = PLUGINS.map(|name| fs::read(data::folder().join(name)).unwrap());
    let found = PLUGINS.iter().zip(&contents).map(|(&name, contents)| {
        let (header, _) = plugin::read(contents).unwrap();
        Found { name: name.into(), written: SystemTime::UNIX_EPOCH, header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let mut outdoors = Outdoors::default();
    for plugin in order.plugins() {
        let contents = &contents[PLUGINS.iter().position(|name| *name == plugin.name).unwrap()];
        outdoors.add(game, plugin::read(contents).unwrap().1, plugin, &mut None);
    }
    outdoors
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn the_same_grass_grows_in_real_cells() {
    let mut game = game();
    prepare(&mut game);
    let planting: Planting = game.settings(0);
    let Outdoors { worlds, cells, sorts, grounds } = outdoors(&game);
    let (mut total, mut with_grass, mut slowest) = (Total::default(), 0, Duration::ZERO);
    for (number, Outside { cell, land, world }) in cells.iter().enumerate() {
        let place = Place { cell, land, world: &worlds[*world] };
        let of_cell = compare(&game, &place, &planting, &sorts, &grounds, number as u32);
        let of_cell = of_cell.unwrap_or_else(|error| panic!("cell {:?}: {error}", site(&place).cell));
        with_grass += usize::from(of_cell.plants > 0);
        slowest = slowest.max(of_cell.ours);
        total.plants += of_cell.plants;
        total.leaning += of_cell.leaning;
        total.ours += of_cell.ours;
        total.theirs += of_cell.theirs;
    }
    println!(
        "{} sorts; {with_grass} of {} cells have grass; {total:?}; slowest cell {slowest:?}",
        sorts.len(),
        cells.len()
    );
    assert!(with_grass > 1000 && total.plants > 1_000_000 && total.leaning > 100_000, "too little: {total:?}");
}

/// The contents of a record for grass.
fn grass_record() -> impl Strategy<Value = Vec<u8>> {
    let water = (prop_oneof![Just(0_u16), 0_u16..600], 0_u32..9);
    let position_range = prop_oneof![4 => 15.0_f32..140.0, 1 => Just(0.0), 1 => 140.0_f32..400.0];
    let ranges = (position_range, -2.0_f32..2.0, -0.5_f32..1.5, 0.0_f32..100.0);
    let slopes = prop_oneof![3 => Just([0_u8, 90]), 1 => any::<[u8; 2]>()];
    (prop_oneof![Just(50_u8), Just(100), any::<u8>()], slopes, water, ranges, 0_u8..8).prop_map(
        |(density, [least, greatest], (distance, state), (position, height, color, wave), flags)| {
            let mut data = vec![density, least, greatest, 0];
            data.extend(distance.to_le_bytes());
            data.extend([0; 2]);
            data.extend(state.to_le_bytes());
            data.extend([position, height, color, wave].map(f32::to_le_bytes).as_flattened());
            data.extend([flags, 0, 0, 0]);
            let head = [&b"DATA"[..], &(data.len() as u16).to_le_bytes()].concat();
            [head, data].concat()
        },
    )
}

fn quarter() -> impl Strategy<Value = Quarter> {
    let amounts = prop_oneof![Just(0_u8), Just(255), 0_u8..60, any::<u8>()];
    let layer = (0_u32..7, prop::collection::vec(amounts, POINTS));
    let layer = prop::option::weighted(
        0.3,
        layer.prop_map(|(ground, amounts)| Layer {
            texture: FormId(ground).link(),
            amounts: amounts.into_boxed_slice().try_into().unwrap(),
        }),
    );
    (0_u32..7, prop::collection::vec(layer, Quarter::LAYERS))
        .prop_map(|(ground, layers)| Quarter { texture: FormId(ground).link(), layers: layers.try_into().unwrap() })
}

prop_compose! {
    fn land()(
        heights in prop::option::weighted(0.9, (prop::collection::vec(-60_i16..60, Land::POINTS), -100_i16..100)),
        normals in prop::option::weighted(0.8, prop::collection::vec(any::<[i8; 3]>(), Land::POINTS)),
        colors in prop::option::weighted(0.8, prop::collection::vec(any::<[u8; 3]>(), Land::POINTS)),
        quarters in prop::array::uniform4(quarter()),
    ) -> Land {
        let mut land = Land::default();
        land.heights = heights.map(|(points, base)| Heights {
            points: points.into_iter().map(|point| f32::from(point) * 8.0).collect(),
            base: f32::from(base) * 4.0,
        });
        (land.normals, land.colors, land.quarters) = (normals, colors, quarters);
        land
    }
}

prop_compose! {
    fn cell()(
        position in prop_oneof![[-30..30, -30..30], [-3..3, -3..3]],
        hidden_quarters in prop_oneof![3 => Just(0_u8), 1 => any::<u8>()],
        water_height in prop_oneof![-500.0_f32..500.0, Just(f32::MAX)],
        has_water in prop::bool::weighted(0.8),
    ) -> Cell {
        let flags = if has_water { Cell::HAS_WATER } else { 0 };
        let kind = Some(CellKind::Land(LandCell { position, hidden_quarters, ..LandCell::default() }));
        let mut cell = Cell::default();
        (cell.flags, cell.water_height, cell.kind) = (flags, water_height, kind);
        cell
    }
}

proptest! {
    #![proptest_config(ProptestConfig { max_shrink_iters: 60, ..ProptestConfig::with_cases(400) })]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_grass_grows_on_made_up_land(
        cell in cell(),
        land in land(),
        grasses in prop::collection::vec(grass_record(), 8),
        links in prop::collection::vec(prop::collection::vec(0_u32..8, 0..6), 6),
        heights in [-400.0_f32..400.0, -400.0_f32..400.0],
        least_cover in prop_oneof![Just(None), prop_oneof![Just(0.5_f32), Just(1.0), -0.5_f32..1.5].prop_map(Some)],
        seed in prop_oneof![Just(0_u32), any::<u32>()],
    ) {
        /// Where the game has `fTexturePctThreshold`.
        const LEAST_COVER: usize = 0x1436e97f8;
        let mut game = game();
        prepare(&mut game);
        let mut planting: Planting = game.settings(seed);
        if let Some(least_cover) = least_cover {
            // Other values of this setting are mostly close to its default, and it has several special cases.
            planting.least_cover = least_cover;
            // SAFETY: the value of the setting.
            unsafe { *game.global::<f32>(LEAST_COVER) = least_cover };
        }
        let plugin = Plugin {
            name: String::new(),
            header: Header::default(),
            slot: Slot::Normal(0),
            masters: vec![Slot::Normal(0)],
        };
        let origin = Origin { plugin: &plugin, texts: None };
        let sorts: Sorts = (0x800..).zip(&grasses).map(|(id, data)| {
            let sort = Sort::read(&game, &Record::new(Grass::TAG, id, 131, data), origin);
            (sort.ours.id, sort)
        }).collect();
        let ids: Vec<_> = sorts.keys().copied().collect();
        let ground = |links: &Vec<u32>| GroundTexture {
            grasses: links.iter().filter_map(|&link| ids[link as usize].link()).collect(),
            ..GroundTexture::default()
        };
        let grounds = (1..).map(FormId).zip(links.iter().map(ground)).collect();
        let [land_height, water_height] = heights;
        let mut world = World::default();
        (world.land_height, world.water_height) = (land_height, water_height);
        let place = Place { cell: &cell, land: &land, world: &world };
        let result = compare(&game, &place, &planting, &sorts, &grounds, seed);
        prop_assert!(result.is_ok(), "{}", result.unwrap_err());
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn grass_is_seen_from_as_far_away(seed: u32, loaded_cells in 0_u32..8) {
        /// `BGSGrassManager::UpdateGrassRadius` and `SetEnabled`, and what they set.
        const UPDATE: usize = 0x140191d60;
        const ENABLE: usize = 0x140191d20;
        const GONE: usize = 0x58;
        const IS_ENABLED: usize = 0x80;
        /// Where grass begins to fade for shaders, and how far that goes.
        const FADE: usize = 0x146722d88;
        /// Where the game has `uGridsToLoad`.
        const LOADED_CELLS: usize = 0x1436d9b50;
        let game = game();
        // More cells than usual are never the limit.
        let visibility = Visibility { loaded_cells, ..game.settings(seed) };
        // SAFETY: the value of the setting.
        unsafe { *game.global::<u32>(LOADED_CELLS) = loaded_cells };
        let mut manager = Memory::new();
        // SAFETY: the signatures of the functions, which only write to the manager and to shaders' numbers.
        let [start, range] = unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(UPDATE)(&raw mut *manager);
            game.function::<unsafe extern "win64" fn(*mut Memory, bool)>(ENABLE)(&raw mut *manager, true);
            *game.global::<[f32; 2]>(FADE)
        };
        let fade = visibility.fade();
        prop_assert_eq!([fade.end, fade.start, fade.end - fade.start], [manager.get::<f32>(GONE), start, range]);
        prop_assert_eq!(visibility.shows_grass(), manager.get::<u8>(IS_ENABLED) != 0);
    }
}
