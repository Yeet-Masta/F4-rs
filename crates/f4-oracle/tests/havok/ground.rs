//! The ground outside: the game makes bodies of the owner's land, and ours have to be met at the same places.

use std::{cell::RefCell, env, ffi::c_void, fs, ptr, sync::LazyLock};

use f4_core::{maths::Transform, random::Random};
use f4_formats::plugin::{self, Item, Items};
use f4_forms::{
    FormType,
    cell::{Cell, CellKind, LandCell},
    form::{Form, Link},
    land::{Land, Quarter},
    landscape::GroundTexture,
    load_order::{Plugin, Slot},
    record::Origin,
};
use f4_oracle::{
    data,
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{Body, BodyKey, Bounds, Hit, METER, Near, Ray, Shape, Sought, Sweep, System, World};
use f4_scene::collision;
use glam::Vec3;

use super::{
    any_rotation, any_vector,
    original::{self, Collision, Squares},
    shapes::{Visitors, each_collision, layers, pose},
};

/// The height of land that does not say how high it is.
pub const HEIGHT: f32 = -2048.0;

/// What a cell outside has for its ground.
#[derive(Clone)]
pub struct Ground {
    pub cell: LandCell,
    pub land: Land,
}

/// Adds the cells with land in a part of a plugin.
fn add_grounds(items: Items<'_>, plugin: &Plugin, cell: &mut Option<LandCell>, grounds: &mut Vec<Ground>) {
    let origin = Origin { plugin, texts: None };
    for item in items {
        match item.unwrap() {
            Item::Group(group) => add_grounds(group.items, plugin, cell, grounds),
            Item::Record(record) if record.tag == Cell::TAG => {
                let (form, _) = Form::<Cell>::read(&record, origin, None).unwrap();
                *cell = if let Some(CellKind::Land(land)) = form.data.kind { Some(land) } else { None };
            }
            Item::Record(record) if record.tag == Land::TAG => {
                let Some(cell) = cell.clone() else { continue };
                let (form, _) = Form::<Land>::read(&record, origin, None).unwrap();
                grounds.push(Ground { cell, land: form.data });
            }
            Item::Record(_) => {}
        }
    }
}

/// The ground of the main plugin. To read it takes long, so call this before taking the game, for which others wait.
pub fn grounds() -> &'static [Ground] {
    static GROUNDS: LazyLock<Vec<Ground>> = LazyLock::new(|| {
        let contents = fs::read(data::folder().join("Fallout4.esm")).unwrap();
        let (header, items) = plugin::read(&contents).unwrap();
        let masters = (0..=0xff).map(Slot::Normal).collect();
        let plugin = Plugin { name: String::new(), header, slot: Slot::Normal(0), masters };
        let mut grounds = Vec::new();
        add_grounds(items, &plugin, &mut None, &mut grounds);
        grounds
    });
    &GROUNDS
}

/// Stands for the number of a sort of ground's material. Some have the same.
pub fn surface(ground: Option<Link<GroundTexture>>) -> u32 {
    ground.map_or(7, |ground| ground.id.0 % 5 + 100)
}

thread_local! {
    /// What `TESFile::GetChunkData` reads.
    static FIELD: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// What `ExtraDataList::GetCellHfCollision` finds.
    static COLLISION: RefCell<usize> = const { RefCell::new(0) };
}

/// Stands for `TESFile::GetChunkData`.
unsafe extern "win64" fn field(_: usize, place: *mut u8, size: u32) -> bool {
    FIELD.with_borrow(|field| {
        assert_eq!(field.len(), size as usize);
        // SAFETY: the game passes a place for so many bytes.
        unsafe { place.copy_from_nonoverlapping(field.as_ptr(), field.len()) };
    });
    true
}

extern "win64" fn collision_of_cell(_: usize) -> usize {
    COLLISION.with_borrow(|collision| *collision)
}

/// Stands for `IsGeometry` of a geometry.
extern "win64" fn itself(object: usize) -> usize {
    object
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

/// Lets `TESObjectLAND::CreateCellHfCollision` make the ground of a cell. What it makes stays as long as the process.
pub fn original(game: &mut Game, ground: &Ground) -> Collision {
    const FINER: u32 = 0x20;
    const IS_GEOMETRY: usize = 8;
    /// The place of `LoadedLandData::SaveLoadHfDataA`.
    const SHAPES: usize = 0x6378;
    static FUNCTIONS: [extern "win64" fn(usize) -> usize; 0x40] = {
        let mut functions: [extern "win64" fn(usize) -> usize; 0x40] = [collision_of_cell; 0x40];
        functions[IS_GEOMETRY] = itself;
        functions
    };

    let Ground { cell, land } = ground;
    let mut loaded = Box::new(Loaded([0; 0x6580]));
    let base = land.heights.as_ref().map_or(HEIGHT, |heights| heights.base);
    loaded.set(0x6568, base);
    for (number, quarter) in land.quarters.iter().enumerate() {
        let heights: [f32; Quarter::POINTS] = std::array::from_fn(|point| {
            land.heights.as_ref().map_or(HEIGHT, |heights| heights.points[Land::point(number, point)]) - base
        });
        loaded.set(0x20 + number * size_of_val(&heights), heights);
        // The game asks for the material of each object. Here the object is its number.
        let object = |ground| surface(ground) as usize;
        loaded.set(0x63c0 + number * 8, object(quarter.texture));
        let mut amounts = [[0_u8; Quarter::LAYERS]; Quarter::POINTS];
        for (place, layer) in quarter.layers.iter().flatten().enumerate() {
            amounts.iter_mut().zip(*layer.amounts).for_each(|(point, amount)| point[place] = amount);
            loaded.set(0x63e0 + (number * Quarter::LAYERS + place) * 8, object(layer.texture));
        }
        loaded.set(0x1230 + number * size_of_val(&amounts), amounts);
    }

    // The meshes of the quarters, which get the bodies.
    let [nodes, mut shapes] = [(); 2].map(|()| [(); 4].map(|()| Box::leak(Memory::new())));
    for (number, (node, shape)) in nodes.into_iter().zip(&mut shapes).enumerate() {
        shape.set(0, FUNCTIONS.as_ptr());
        let list = Box::leak(Box::new(shape.address()));
        node.set(0x128, ptr::from_ref(list));
        node.set(0x130, [1_u16; 3]);
        loaded.set(number * 8, node.address());
    }

    let mut data = Memory::new();
    data.set(0, cell.position);
    data.set(0x24, cell.hidden_quarters);
    let mut place = Memory::new();
    place.set(0x50, data.address());
    let mut object = Memory::new();
    object.set(0x28, if land.collision.is_empty() { 0 } else { FINER });
    object.set(0x30, place.address());
    object.set(0x40, (&raw const *loaded).addr());

    let collision = Box::leak(Memory::new());
    COLLISION.set(collision.address());
    // SAFETY: the signatures of `CellHfCollision::LoadChunkData`, of `hknpBSMaterialProperties::AddTagForMaterial`, of
    // `TESObjectLAND::GetMainTexture`, of the constructor of `CellHfCollision` and of `CreateCellHfCollision`. They use
    // nothing else of the objects than what is set here. The list of materials starts empty.
    unsafe {
        for shape in &land.collision {
            let mut file = Memory::new();
            file.set(0x2b8, shape.len() as u32);
            FIELD.set(shape.clone());
            let shapes = (&raw mut loaded.0).byte_add(SHAPES).cast::<c_void>();
            game.with_replaced(0x1_4013_17f0, field as *const c_void, |game| {
                game.function::<unsafe extern "win64" fn(*const Memory, *mut c_void)>(0x1_4005_cb90)(
                    &raw const *file,
                    shapes,
                );
            });
        }
        let materials = Box::leak(Memory::new());
        materials.set(0, game.global::<c_void>(0x1_42c8_6148));
        // It is never freed.
        materials.set(0x08, 0xffff_u32);
        materials.set(0x1c, 1_u32 << 31);
        let mut tags = [[0_u16; Quarter::POINTS]; 4];
        for (quarter, tags) in tags.iter_mut().enumerate() {
            for (point, tag) in tags.iter_mut().enumerate() {
                let main: unsafe extern "win64" fn(*const Memory, u8, u16) -> usize = game.function(0x1_4039_d7b0);
                let main = main(&raw const *object, quarter as u8, point as u16);
                let add: unsafe extern "win64" fn(*mut Memory, u32) -> u16 = game.function(0x1_41d8_c200);
                *tag = add(&raw mut *materials, main as u32);
            }
        }
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4005_b740)(&raw mut *collision);
        game.with_replaced(0x1_4009_5130, collision_of_cell as *const c_void, |game| {
            type Create = unsafe extern "win64" fn(*mut Memory, *const f32, *const u16, *const Memory, u32, bool);
            let create: Create = game.function(0x1_403a_6a60);
            create(&raw mut *object, ptr::null(), tags.as_ptr().cast(), &raw const *materials, 1156, false);
        });
        const OBJECTS: usize = 0x10;
        const SYSTEM: usize = 0x20;
        const DATA: usize = 0x10;
        let first = *collision.get::<*const *const c_void>(OBJECTS);
        let system = first.byte_add(SYSTEM).cast::<*const c_void>().read();
        Collision(system.byte_add(DATA).cast::<*const c_void>().read())
    }
}

/// The ground of a cell in both worlds.
struct Both<'a> {
    system: System,
    ours: World,
    theirs: original::World<'a>,
    /// The squares of each body of the game.
    squares: Vec<Squares>,
    /// The smallest step between two heights that the game can tell apart, in meters.
    precision: f32,
    /// Where the cell is, in meters.
    low: Vec3,
    high: Vec3,
}

/// An answer of one of the worlds, in meters.
#[derive(Clone, Copy, Debug)]
struct Answer {
    /// The quarter and the triangle.
    piece: (usize, u32),
    point: Vec3,
    normal: Vec3,
    distance: f32,
    surface: u32,
}

impl<'a> Both<'a> {
    fn new(game: &'a Game, ground: &Ground, collision: Collision) -> Self {
        let Ground { cell, land } = ground;
        let system = collision::ground(cell, land, HEIGHT, surface).unwrap();
        let mut ours = World::new(layers());
        let key = ours.add(&system, &Transform::IDENTITY);
        let bounds = ours.bodies(key).iter().map(|&body| ours.bounds(body).unwrap()).reduce(|all, own| all.with(own));
        let bounds = bounds.unwrap();
        let mut theirs = original::World::new(game);
        theirs.add(collision, &Transform::IDENTITY);
        let squares = collision.shapes().into_iter().map(original::Shape::squares).collect();
        let (low, high) = (bounds.min / METER, bounds.max / METER);
        Self { system, ours, theirs, squares, precision: (high.z - low.z) / 65535.0, low, high }
    }

    /// A place above or below the ground, not far from it.
    fn any_place(&self, random: &mut Random) -> Vec3 {
        let part = Vec3::from_array(std::array::from_fn(|_| random.unit()));
        let place = self.low + (self.high - self.low) * part;
        let down = Ray {
            from: place.with_z(self.high.z + 1.0) * METER,
            to: place.with_z(self.low.z - 1.0) * METER,
            sought: Sought::default(),
        };
        let ground = self.ours.ray(&down).expect("there is ground everywhere").point / METER;
        ground + Vec3::Z * random.signed_unit()
    }

    fn their_answers(&self, hits: &[original::Hit]) -> Vec<Answer> {
        let answer = |hit: &original::Hit| {
            let original::Hit { body, key, point, normal, distance, surface, .. } = *hit;
            Answer { piece: (body, self.squares[body].triangle(key)), point, normal, distance, surface }
        };
        hits.iter().map(answer).collect()
    }

    /// Our quarters, in the order of the game.
    fn all_bodies(&self) -> Vec<BodyKey> {
        let mut bodies = Vec::new();
        let all = Bounds { min: Vec3::MIN, max: Vec3::MAX };
        self.ours.bodies_in(all, Sought::default(), &mut bodies);
        bodies
    }

    fn our_answers(&self, hits: &[Hit], unit: f32) -> Vec<Answer> {
        let bodies = self.all_bodies();
        let answer = |hit: &Hit| {
            let Hit { body, point, normal, distance, surface, .. } = *hit;
            let body = bodies.iter().position(|&own| own == body).unwrap();
            let piece = (body, hit.triangle.unwrap());
            Answer { piece, point: point / METER, normal, distance: distance / unit, surface }
        };
        hits.iter().map(answer).collect()
    }

    /// How far beyond the edges of a triangle a ray passes, as a part of how far it can be for the game.
    ///
    /// That is 0.2 mm and what rounding can do, which grows with how far the ray starts from the corner that the other
    /// triangle of the square does not have. But the game measures it where a square is 1 wide and heights are in its own
    /// units, so it is much more for steep ground. Its edges can also be a step of its heights higher or lower than ours.
    fn beyond(&self, (quarter, triangle): (usize, u32), from: Vec3, to: Vec3) -> f32 {
        const LEAST: f32 = 2e-4;
        let Body { shape, pose, .. } = &self.system.bodies[quarter];
        let Shape::Heights(ground) = &**shape else { panic!("no ground") };
        let width = ground.width;
        let (row, column) = (triangle / 2 / (width - 1), triangle / 2 % (width - 1));
        let corner = |east: u32, north: u32| {
            let (column, row) = (column + east, row + north);
            Vec3::new(column as f32, row as f32, ground.heights[(row * width + column) as usize])
        };
        let other = if triangle % 2 == 0 { corner(0, 1) } else { corner(1, 0) };
        let corners = [corner(0, 0), other, corner(1, 1)];
        let [from, to] = [from, to].map(|place| (place * METER - pose.position) / ground.spacing.extend(1.0));
        let way = to - from;
        let rounding = (from - corners[1]).length() * f32::EPSILON;
        let step = self.precision * METER;
        let sides = [[0, 1], [1, 2], [2, 0]].map(|edge| {
            let [start, end] = edge.map(|corner| corners[corner]);
            let side = (end - start).cross(way);
            let reach = (LEAST + rounding) * (end - start).length() * way.length() + step * side.z.abs();
            side.dot(from - start) / reach
        });
        // All on one side of the ray if it goes through.
        let [most, least] = [sides.into_iter().fold(f32::MIN, f32::max), sides.into_iter().fold(f32::MAX, f32::min)];
        most.min(-least)
    }

    /// What is within a distance of a shape at a place, by our world.
    fn near(&self, visitor: &Shape, place: &Transform, distance: f32) -> Vec<Answer> {
        let near = Near { shape: visitor, pose: pose(place), distance: distance * METER, sought: Sought::default() };
        let mut hits = Vec::new();
        self.ours.closest(&near, &mut hits);
        self.our_answers(&hits, METER)
    }
}

/// How well both agree.
#[derive(Clone, Copy, Debug, Default)]
struct Found {
    both: u32,
    /// How far apart both answers are at the most, in meters.
    farthest: f32,
    /// How many of both have another normal.
    turned: u32,
    /// Only one of them found the triangle: ours, and theirs.
    one: [u32; 2],
    /// How far the other one was from finding it at the most.
    missed_by: f32,
}

impl Found {
    /// Checks it against how far apart and how far from found answers may be, in meters.
    fn check(&self, farthest: f32, missed_by: f32) {
        println!("{self:?}");
        assert!(self.both > 200, "too little was found");
        assert!(self.farthest <= farthest && self.missed_by <= missed_by, "{self:?}");
        assert!((self.one[0] + self.one[1]) * 20 <= self.both && self.turned * 500 <= self.both, "{self:?}");
    }
}

/// Goes through the triangles that either of both has found. Both have to say the same surface.
fn each_piece(ours: &[Answer], theirs: &[Answer], mut each: impl FnMut(Option<&Answer>, Option<&Answer>)) {
    for own in ours {
        let their = theirs.iter().find(|their| their.piece == own.piece);
        assert!(their.is_none_or(|their| own.surface == their.surface), "{own:?} and {their:?}");
        each(Some(own), their);
    }
    for their in theirs.iter().filter(|their| !ours.iter().any(|own| own.piece == their.piece)) {
        each(None, Some(their));
    }
}

/// Land in another place, as the world of the test ends some hundred meters from its middle.
fn near_the_middle(cell: &LandCell, land: Land) -> Ground {
    let position = cell.position.map(|place| place.rem_euclid(5) - 2);
    Ground { cell: LandCell { position, ..cell.clone() }, land }
}

/// How many cells there are for each that is asked: as many as usual, or fewer if `F4_MORE_LAND` is set. All of them do
/// not fit into memory, as nothing frees what the game makes. Each test needs a process of its own then.
fn one_of(usual: usize, then: usize) -> usize {
    if env::var_os("F4_MORE_LAND").is_some() { then } else { usual }
}

/// Calls `ask` for a sample of the land, and for all with finer ground.
fn each_ground(every: usize, mut ask: impl FnMut(&Both, &Game, &mut Random)) {
    let mut random = Random::new(every as u32);
    let grounds = grounds();
    let mut game = game();
    game.havok();
    original::set_layers(&game, &layers());
    let finer = grounds.iter().filter(|ground| !ground.land.collision.is_empty());
    let sample = grounds.iter().filter(|ground| ground.cell.hidden_quarters >> 4 == 0).step_by(every);
    let mut count = [0; 2];
    for Ground { cell, land } in finer.chain(sample) {
        let ground = &near_the_middle(cell, land.clone());
        let collision = original(&mut game, ground);
        count[usize::from(ground.land.collision.is_empty())] += 1;
        ask(&Both::new(&game, ground, collision), &game, &mut random);
    }
    println!("{} cells with finer ground and {} others were asked", count[0], count[1]);
    assert!(count[0] > 30 && count[1] > 30);
}

#[test]
#[ignore = "needs the game's executable and plugins"]
fn rays_meet_the_same_ground() {
    let mut found = Found::default();
    each_ground(one_of(499, 97), |both, _, random| {
        for _ in 0..200 {
            let target = both.any_place(random);
            let way = any_vector(random).normalize() * random.between(0.5, 60.0);
            let (from, to) = (target - way, target + way);
            let theirs = both.their_answers(&both.theirs.ray(from, to));
            let mut ours = Vec::new();
            both.ours.ray_all(&Ray { from: from * METER, to: to * METER, sought: Sought::default() }, &mut ours);
            let ours = both.our_answers(&ours, (to - from).length() * METER);
            each_piece(&ours, &theirs, |own, their| match (own, their) {
                (Some(own), Some(their)) => {
                    found.both += 1;
                    found.turned += u32::from(!own.normal.abs_diff_eq(their.normal, 2e-3));
                    let off = (own.point - their.point).dot(their.normal).abs();
                    found.farthest = found.farthest.max(off - both.precision);
                }
                (own, their) => {
                    found.one[usize::from(own.is_none())] += 1;
                    if let Some(their) = their {
                        found.missed_by = found.missed_by.max(both.beyond(their.piece, from, to));
                    }
                }
            });
        }
    });
    // As a part of what the game lets count. Both calculate it with rounding.
    found.check(1e-4, 1.02);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn moving_shapes_meet_the_same_ground() {
    /// How deep a shape is in the way when it stops, in both.
    const DEPTH: f32 = 1e-3;
    /// What is as far away as this is looked for no further.
    const FAR: f32 = 0.05;
    /// Without optimization, this takes as long as all other questions about ground together.
    const WAYS: usize = if cfg!(debug_assertions) { 10 } else { 30 };
    let visitors = visitors();
    let mut found = [Found::default(); 2];
    each_ground(one_of(499, 97), |both, game, random| {
        for _ in 0..WAYS {
            let target = both.any_place(random);
            let way = any_vector(random).normalize() * random.between(0.5, 20.0);
            let (from, to) = (target - way, target + way);
            let visitor = visitors.any(game, random);
            let place = Transform { rotation: any_rotation(random), translation: from, scale: 1.0 };
            let theirs = both.their_answers(&both.theirs.sweep(visitor.theirs, &place, to));
            let sweep = Sweep { shape: &visitor.ours, from: pose(&place), to: to * METER, sought: Sought::default() };
            let mut ours = Vec::new();
            both.ours.sweep_all(&sweep, &mut ours);
            let ours = both.our_answers(&ours, (to - from).length() * METER);
            // How far the visitor is from a triangle after a part of its way.
            let gap = |piece: &Answer, part: f32| {
                let place = Transform { translation: from.lerp(to, part), ..place };
                let near = both.near(&visitor.ours, &place, FAR);
                near.iter().find(|near| near.piece == piece.piece).map_or(FAR, |near| near.distance)
            };
            let found = &mut found[usize::from(visitor.is_capsule())];
            each_piece(&ours, &theirs, |own, their| match (own, their) {
                // It is in the way from the start, maybe deep.
                (Some(own), Some(their)) if own.distance == 0.0 && their.distance == 0.0 => found.both += 1,
                (Some(_), Some(their)) => {
                    found.both += 1;
                    let off = (gap(their, their.distance) + DEPTH).abs();
                    found.farthest = found.farthest.max(off - both.precision);
                }
                (own, their) => {
                    found.one[usize::from(own.is_none())] += 1;
                    if let Some(their) = their {
                        let off = (gap(their, their.distance) + DEPTH).abs();
                        found.missed_by = found.missed_by.max(off - both.precision);
                    }
                }
            });
        }
    });
    let [solids, capsules] = found;
    solids.check(3e-3, 3e-3);
    capsules.check(1e-2, 1e-2);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_ground_is_near() {
    let [mut boxes, mut larger] = [0; 2];
    let visitors = visitors();
    let mut found = [Found::default(); 2];
    each_ground(one_of(499, 97), |both, game, random| {
        for _ in 0..40 {
            let distance = random.between(0.0, 2.0);
            let visitor = visitors.any(game, random);
            let place = Transform { rotation: any_rotation(random), translation: both.any_place(random), scale: 1.0 };
            let theirs = both.their_answers(&both.theirs.closest(visitor.theirs, &place, distance));
            let ours = both.near(&visitor.ours, &place, distance);
            let found = &mut found[usize::from(visitor.is_capsule())];
            each_piece(&ours, &theirs, |own, their| match (own, their) {
                (Some(own), Some(their)) => {
                    found.both += 1;
                    // Close to the surface, and for a way out of something, the smallest difference turns it.
                    let is_same = own.distance < 0.1 || own.normal.abs_diff_eq(their.normal, 0.05);
                    found.turned += u32::from(!is_same);
                    found.farthest = found.farthest.max((own.distance - their.distance).abs() - both.precision);
                }
                (Some(one), None) | (None, Some(one)) => {
                    found.one[usize::from(own.is_none())] += 1;
                    found.missed_by = found.missed_by.max((distance - one.distance).abs() - both.precision);
                }
                (None, None) => {}
            });
            // Which quarters have a box that touches one. Those of the game are a bit larger.
            let half_size = any_vector(random).abs() * 30.0;
            let [low, high] = [place.translation - half_size, place.translation + half_size];
            let mut ours = Vec::new();
            both.ours.bodies_in(Bounds { min: low * METER, max: high * METER }, Sought::default(), &mut ours);
            let all = both.all_bodies();
            let theirs = both.theirs.bodies_in(low, high);
            assert!(ours.iter().all(|own| theirs.iter().any(|&their| all[their] == *own)), "{ours:?}, {theirs:?}");
            boxes += ours.len();
            larger += theirs.len() - ours.len();
        }
    });
    println!("{boxes} quarters are in boxes, and {larger} only for the game");
    assert!(boxes > 5000 && larger * 50 < boxes);
    let [solids, capsules] = found;
    solids.check(2e-3, 2e-3);
    capsules.check(1e-2, 1e-2);
}

/// Solid shapes of some meshes.
fn visitors() -> Visitors {
    let mut random = Random::new(1);
    let mut visitors = Visitors::default();
    let game = game();
    game.havok();
    each_collision(499, 0, |_, data| {
        visitors.add(&collision::system(data).unwrap(), Collision::load(&game, data), &mut random);
    });
    for _ in 0..20 {
        visitors.add_capsule(&game, &mut random);
    }
    visitors
}

/// Checks where the quarters of a cell are, and their numbers. Returns how many one falls through.
fn compare_quarters(game: &mut Game, ground: &Ground) -> usize {
    let theirs = original(game, ground);
    let system = collision::ground(&ground.cell, &ground.land, HEIGHT, surface).unwrap();
    // The game keeps a place for quarters without a shape.
    let bodies: Vec<_> = theirs.places().into_iter().zip(theirs.shapes()).zip(theirs.filters()).collect();
    let there: Vec<_> = bodies.iter().filter(|((_, shape), _)| !shape.0.is_null()).collect();
    let holes = bodies.len() - there.len();
    assert_eq!(system.bodies.len(), there.len(), "{:?}", ground.cell);
    for (ours, ((place, shape), filter)) in system.bodies.iter().zip(there) {
        let Shape::Heights(heights) = &*ours.shape else { panic!("no ground") };
        let squares = shape.squares();
        assert_eq!([heights.width, heights.heights.len() as u32], [squares.columns + 1, squares.points()]);
        // Theirs begins at the north-western corner.
        let north_west = ours.pose.position + Vec3::Y * heights.spacing.y * squares.rows as f32;
        assert!(north_west.abs_diff_eq(*place * METER, 0.05), "{north_west} {place}");
        assert_eq!(original::bits(ours.filter), *filter);
    }
    // Only the friction that slows what slides has a place in ours. The one that holds is a setting of the game.
    let [_, slows, bounce] = theirs.material();
    let materials = system.bodies.iter().flat_map(|body| &body.materials);
    materials.for_each(|own| assert!((own.friction - slows).abs() < 1e-3 && (own.bounce - bounce).abs() < 2e-3));
    holes
}

/// Where the quarters of every cell of the plugin are, which of them one falls through, and their numbers.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn quarters_are_where_the_game_has_them() {
    let grounds = grounds();
    let mut game = game();
    game.havok();
    // All that is special, and a sample of the rest.
    let is_special = |ground: &Ground| ground.cell.hidden_quarters != 0 || !ground.land.collision.is_empty();
    let (special, usual): (Vec<_>, Vec<_>) = grounds.iter().partition(|ground| is_special(ground));
    let sample = special.into_iter().chain(usual.into_iter().step_by(one_of(97, 7)));
    let holes: usize = sample.map(|ground| compare_quarters(&mut game, ground)).sum();
    println!("one falls through {holes} quarters");
    assert!(holes > 0);
}

/// Every way to hide quarters. No plugin of the game hides one that one does not fall through.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn hidden_quarters_carry_as_in_the_game() {
    let grounds = grounds();
    let mut game = game();
    game.havok();
    for is_finer in [false, true] {
        let Ground { cell, land } = grounds.iter().find(|ground| ground.land.collision.is_empty() != is_finer).unwrap();
        // Without any quarter, the game makes nothing that one could compare.
        let holes = (0..u8::MAX).map(|hidden_quarters| {
            let cell = LandCell { hidden_quarters, ..cell.clone() };
            compare_quarters(&mut game, &Ground { cell, land: land.clone() })
        });
        // Of each quarter's two bits, both are set in one of four cases. Finer ground does not look at them.
        // The one number that is left out has all four holes.
        assert_eq!(holes.sum::<usize>(), if is_finer { 0 } else { 256 - 4 });
    }
}

/// Made-up amounts, as layers that are equally strong, or as strong as all else, are rare in the plugin.
#[test]
#[ignore = "needs the game's executable and plugins"]
fn equally_strong_ground_is_the_same() {
    const AMOUNTS: [u8; 6] = [0, 1, 85, 127, 128, 255];
    let mut random = Random::new(5);
    let layers_of = |ground: &Ground| ground.land.quarters.iter().flat_map(|quarter| &quarter.layers).flatten().count();
    let grounds = grounds().iter().filter(|ground| {
        ground.cell.hidden_quarters == 0 && ground.land.collision.is_empty() && layers_of(ground) > 12
    });
    let grounds: Vec<_> = grounds.take(20).collect();
    assert_eq!(grounds.len(), 20);
    let mut game = game();
    game.havok();
    original::set_layers(&game, &layers());
    let mut count = 0;
    for Ground { cell, land } in grounds {
        let mut land = land.clone();
        for layer in land.quarters.iter_mut().flat_map(|quarter| &mut quarter.layers).flatten() {
            layer.amounts.fill_with(|| AMOUNTS[random.below(AMOUNTS.len() as u32) as usize]);
        }
        let ground = &near_the_middle(cell, land);
        let collision = original(&mut game, ground);
        let both = Both::new(&game, ground, collision);
        for _ in 0..500 {
            let place = both.any_place(&mut random);
            let (from, to) = (place + Vec3::Z * 2.0, place - Vec3::Z * 2.0);
            let theirs = both.their_answers(&both.theirs.ray(from, to));
            let mut ours = Vec::new();
            both.ours.ray_all(&Ray { from: from * METER, to: to * METER, sought: Sought::default() }, &mut ours);
            let ours = both.our_answers(&ours, (to - from).length() * METER);
            each_piece(&ours, &theirs, |own, their| count += u32::from(own.is_some() && their.is_some()));
        }
    }
    assert!(count > 9000, "{count}");
}
