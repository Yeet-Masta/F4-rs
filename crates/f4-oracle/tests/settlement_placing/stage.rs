//! The game's side: a cell with real meshes, whose references and physics are the game's own.

use std::{
    collections::HashMap,
    ffi::{CStr, c_void},
    sync::{Mutex, MutexGuard, Once, OnceLock, PoisonError},
};

use f4_core::maths::{AngleOrder, Transform, rotation::from_angles};
use f4_formats::plugin::Tag;
use f4_forms::FormId;
use f4_gameplay::settlement::placing::{Kind, View};
use f4_oracle::game::Game;
use glam::{Mat3, Vec3, Vec4};

use crate::{
    havok::{Number, bits},
    original::{self, Object, call, read, room, write},
    scenes,
    world::{Description, MISSING},
};

/// Where a reference has its cell, its angles, its place, and what belongs to its model.
pub const CELL: usize = 0xb8;
pub const ANGLES: usize = 0xc0;
pub const PLACE: usize = 0xd0;
const LOADED: usize = 0xf0;

/// Places of actor values in the game's table.
pub mod value {
    pub const STACKABLE: usize = 0x3b0;
    pub const SNAP_REACH: usize = 0x3b8;
    pub const STANDS_ON_ALL: usize = 0x3c0;
    pub const HANGS: usize = 0x390;
    pub const IGNORES_GROUND: usize = 0x3e8;
    pub const NEEDS_NO_SUPPORT: usize = 0x3f0;
    pub const SHARES_POWER: usize = 0x3f8;
}

/// Forms that the game knows by name.
pub mod known {
    pub const SNAP_WIDTH: usize = 0x1_458d_fb60;
    /// The lowest and the highest along each axis.
    pub const SNAP_BOUNDS: [[usize; 2]; 3] =
        [[0x1_458d_fb98, 0x1_458d_fbd0], [0x1_458d_fc08, 0x1_458d_fc40], [0x1_458d_fc78, 0x1_458d_fcb0]];
    pub const MUST_SNAP: usize = 0x1_458d_fd90;
    pub const MUST_SNAP_KEYWORD: usize = 0x1_458d_fd20;
    pub const STACKS_WHEN_SNAPPED: usize = 0x1_458d_fd58;
    pub const DIRT: usize = 0x1_458e_0118;
    pub const SOFT: usize = 0x1_458e_0150;
    pub const CLEAR: usize = 0x1_458e_0020;
}

/// What the stand-ins know.
#[derive(Default)]
pub struct Scene {
    /// The references, by the roots of their models.
    references: HashMap<Object, Object>,
    bounds: HashMap<Object, [Vec3; 2]>,
    /// From where the player looks, and where to.
    view: Option<(Vec3, Vec3)>,
    world: Object,
    cell: Object,
    /// How high the water is.
    pub water: Option<f32>,
    /// What the game wants to be done after a picture, such as sounds.
    pub sounds: Vec<&'static str>,
}

pub fn scene() -> MutexGuard<'static, Scene> {
    static SCENE: OnceLock<Mutex<Scene>> = OnceLock::new();
    SCENE.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// What is a little behind the player is not seen. Both sides ask this.
pub fn is_seen(eye: Vec3, direction: Vec3, place: Vec3) -> bool {
    const BEHIND: f32 = 32.0;
    (place - eye).dot(direction) > -BEHIND
}

extern "win64" fn reference_of(object: Object) -> Object {
    const PARENT: usize = 0x28;
    let scene = scene();
    let there = |object: Object| (object != 0).then_some(object);
    std::iter::successors(there(object), |&object| there(read(object, PARENT)))
        .find_map(|object| scene.references.get(&object).copied())
        .unwrap_or(0)
}

extern "win64" fn world_of_cell(_: Object) -> Object {
    scene().world
}

extern "win64" fn is_in_view(place: &[f32; 3], _: Object, _: f32) -> bool {
    let (eye, direction) = scene().view.expect("the player looks somewhere");
    is_seen(eye, direction, Vec3::from_array(*place))
}

extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn yes() -> bool {
    true
}

extern "win64" fn cell_there() -> Object {
    scene().cell
}

extern "win64" fn root_of(thing: Object) -> Object {
    read(read(thing, LOADED), ROOT)
}

/// Where the data of a loaded reference has its model.
const ROOT: usize = 8;

extern "win64" fn lowest(thing: Object, corner: Object) -> Object {
    write(corner, 0, scene().bounds[&thing][0].to_array());
    corner
}

extern "win64" fn highest(thing: Object, corner: Object) -> Object {
    write(corner, 0, scene().bounds[&thing][1].to_array());
    corner
}

extern "win64" fn size_of_model(thing: Object) -> f32 {
    let scene = scene();
    let [low, high] = scene.bounds[&thing];
    low.distance(high)
}

/// Whether a surface is in one of the game's lists. Numbers of surfaces decide here, and not the lists.
extern "win64" fn is_surface(surface: u32, list: Object) -> bool {
    let soil = crate::world::soil(surface);
    match list {
        list if list == read::<Object>(known::DIRT, 0) => soil.is_dirt,
        list if list == read::<Object>(known::SOFT, 0) => soil.is_soft,
        _ => false,
    }
}

extern "win64" fn set_place(thing: Object, place: &[f32; 3]) {
    write(thing, PLACE, *place);
}

extern "win64" fn set_angle<const AXIS: usize>(thing: Object, angle: f32) {
    write(thing, ANGLES + AXIS * 4, angle);
}

extern "win64" fn water_of_thing(_: Object) -> f32 {
    scene().water.unwrap_or(f32::MIN)
}

/// The type of a base form.
const FORM_TYPE: usize = 0x1a;

/// The game with a cell, and what is in it.
pub struct Stage<'a> {
    pub game: &'a Game,
    pub physics: scenes::Stage<'a>,
    /// The address of the `bhkWorld`.
    pub world: Object,
    pub cell: Object,
    pub player: Object,
    /// The place of the player's view for functions that want it.
    pub view: Object,
}

/// A thing in the game.
pub struct Placed<'a> {
    pub reference: Object,
    pub mesh: scenes::Thing<'a>,
}

/// Prepares the game for the stage. It stays like this for all tests of this program.
pub fn prepare() -> MutexGuard<'static, Game> {
    let mut game = original::alone();
    let stand_ins: [(usize, *const c_void); 30] = [
        (0x1_4040_8580, reference_of as _),
        (0x1_403b_49a0, world_of_cell as _),
        (0x1_401c_f680, is_in_view as _),
        (0x1_40d3_c6b0, nothing as _),
        (0x1_4040_8390, size_of_model as _),
        (0x1_4021_4030, is_surface as _),
        (0x1_4040_c060, set_place as _),
        (0x1_4040_be70, set_angle::<0> as _),
        (0x1_4040_bf00, set_angle::<1> as _),
        (0x1_4040_bf90, set_angle::<2> as _),
        // Whether the player is inside, shadows, sounds, colors, beds, and who wants to know.
        (0x1_4021_7400, nothing as _),
        (0x1_4040_1640, nothing as _),
        (0x1_412b_e320, nothing as _),
        (0x1_401f_c580, nothing as _),
        (0x1_401f_c6f0, nothing as _),
        (0x1_4021_1870, nothing as _),
        (0x1_4024_6fc0, nothing as _),
        (0x1_40d5_b500, nothing as _),
        (0x1_401e_82a0, nothing as _),
        (0x1_4020_e390, nothing as _),
        (0x1_4020_fc00, nothing as _),
        (0x1_4021_9d00, nothing as _),
        (0x1_4022_a340, nothing as _),
        (0x1_4021_5210, nothing as _),
        // The place is always inside, and there is no water.
        (0x1_401f_4960, yes as _),
        (0x1_401f_47c0, yes as _),
        (0x1_400f_8c40, cell_there as _),
        (0x1_4041_0b80, water_of_thing as _),
        (0x1_403b_4d90, nothing as _),
        (0x1_4020_1b10, nothing as _),
    ];
    for (address, function) in stand_ins {
        // SAFETY: the stand-ins have the signatures of the originals, or those that do nothing look at no argument.
        unsafe { game.replace(address, function) };
    }
    static READY: OnceLock<()> = OnceLock::new();
    READY.get_or_init(|| {
        let value = || game.create_form(Tag(*b"AVIF")).unwrap().address;
        let values = known::SNAP_BOUNDS.into_iter().flatten();
        for place in values.chain([known::SNAP_WIDTH, known::MUST_SNAP, known::STACKS_WHEN_SNAPPED]) {
            write(place, 0, value());
        }
        for place in [known::DIRT, known::SOFT] {
            write(place, 0, game.create_form(Tag(*b"FLST")).unwrap().address);
        }
        for place in [known::MUST_SNAP_KEYWORD, known::CLEAR] {
            write(place, 0, game.create_form(Tag(*b"KYWD")).unwrap().address);
        }
        for (place, name) in POINTS {
            call!(game, 0x1_41b4_1d40, fn(Object, *const i8) -> Object, place, name.as_ptr());
        }
    });
    game
}

/// Where the game has the names of points that say how things stand.
const POINTS: [(usize, &CStr); 4] = [
    (0x1_458d_5450, c"P-WS-Origin"),
    (0x1_458d_5458, c"P-WS-Rotation"),
    (0x1_458d_5460, c"P-WS-SinkMax"),
    (0x1_458d_5468, c"P-WS-AutoPlace"),
];

impl<'a> Stage<'a> {
    pub fn new(game: &'a Game) -> Self {
        const IS_INTERIOR: u16 = 1;
        const FLAGS: usize = 0x40;
        /// Where the game has the player.
        const THE_PLAYER: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
        /// Where the `hknpWorld` of a stage knows its `bhkWorld`.
        const OWNER: usize = 0x6d0;
        let physics = scenes::Stage::new(game);
        let world: Object = physics.physics.memory.get(OWNER);
        let cell = room(0x200);
        write(cell, FLAGS, IS_INTERIOR);
        let player = room(0x2000);
        for place in THE_PLAYER {
            write(place, 0, player);
        }
        *scene() = Scene { world, cell, ..Scene::default() };
        Self { game, physics, world, cell, player, view: room(0x40) }
    }

    /// Puts something into the cell. What is `held` only gets bodies that nobody finds.
    pub fn add(&mut self, id: u32, what: &Description, place: Vec3, angles: Vec3, is_held: bool) -> Placed<'a> {
        let base = self.game.create_form(Tag(*b"STAT")).unwrap().address;
        write(base, FORM_TYPE, type_of(what.kind));
        let reference = original::make_thing(self.game, FormId(id), base);
        let mesh = load(self.game, &what.file);
        write(reference, CELL, self.cell);
        write(reference, ANGLES, angles.to_array());
        write(reference, PLACE, place.to_array());
        let loaded = room(0x100);
        write(loaded, ROOT, mesh.root.address());
        write(reference, LOADED, loaded);
        let functions: [(usize, *const c_void); 3] =
            [(0x460 / 8, root_of as _), (0x498 / 8, lowest as _), (0x4a0 / 8, highest as _)];
        original::change_functions(reference, 0, &functions);
        {
            let mut scene = scene();
            scene.references.insert(mesh.root.address(), reference);
            scene.bounds.insert(reference, [what.bounds.min, what.bounds.max]);
        }
        let placed = Placed { reference, mesh };
        placed.follow();
        if is_held {
            self.create_bodies(&placed);
            self.sync(&placed);
        } else {
            self.physics.add(placed.mesh.root);
            self.sync(&placed);
            // Otherwise questions would look for some bodies where they were before.
            let bodies: Vec<_> = self.bodies(&placed).into_iter().map(|(body, _)| body).collect();
            self.physics.physics.refresh(&bodies);
        }
        self.give_values(reference, what);
        placed
    }

    /// `bhkNPCollisionObject::CreateInstance`: makes the bodies, but does not let others find them.
    fn create_bodies(&self, placed: &Placed) {
        const COLLISION: usize = 0x100;
        for (index, _) in placed.mesh.ties() {
            let object = read(placed.mesh.objects[index].address(), COLLISION);
            call!(self.game, 0x1_41d7_f3a0, fn(Object, Object), object, self.world);
        }
    }

    /// Puts the bodies to where the model is.
    pub fn sync(&self, placed: &Placed) {
        self.physics.put(placed.mesh.root);
    }

    fn give_values(&self, reference: Object, what: &Description) {
        let traits = &what.traits;
        let number = |is_set: bool| f32::from(u8::from(is_set));
        let is_stackable = matches!(what.kind, Kind::Solid { is_stackable: true });
        let by_table = [
            (value::STACKABLE, number(is_stackable)),
            (value::SNAP_REACH, traits.snap_reach),
            (value::STANDS_ON_ALL, number(traits.stands_on_all)),
            (value::HANGS, number(traits.hangs)),
            (value::IGNORES_GROUND, number(traits.ignores_ground)),
            (value::NEEDS_NO_SUPPORT, number(traits.needs_no_support)),
            (value::SHARES_POWER, number(traits.shares_power)),
        ];
        let by_table = by_table.map(|(place, number)| (original::actor_value(self.game, place), number));
        let bounds =
            (0..3).flat_map(|axis| [0, 1].map(|end| (known::SNAP_BOUNDS[axis][end], traits.snap_bounds[end][axis])));
        let others = [
            (known::SNAP_WIDTH, traits.snap_width),
            (known::MUST_SNAP, number(traits.must_snap)),
            (known::STACKS_WHEN_SNAPPED, number(traits.stacks_when_snapped)),
        ];
        let by_name = bounds.chain(others).map(|(place, number)| (original::known_form(place), number));
        let mut world = original::world();
        for (form, base) in by_table.into_iter().chain(by_name) {
            world.values.insert((reference, form), original::Value { base, ..original::Value::default() });
        }
        world.keywords.insert((reference, original::known_form(original::known::ITEM)));
    }

    /// Lets the player look at something.
    pub fn look(&self, view: &View) {
        const DIRECTION: usize = 0xc;
        const HEADING: usize = 0x18;
        const CELL: usize = 0x20;
        /// How high the eyes of the player are above their feet.
        const EYES: usize = 0xb90;
        write(self.view, 0, view.place.to_array());
        write(self.view, DIRECTION, view.direction.to_array());
        write(self.view, HEADING, view.heading);
        write(self.view, CELL, self.cell);
        write(self.player, PLACE, view.player.to_array());
        write(self.player, EYES, view.eyes - view.player.z);
        scene().view = Some((view.place, view.direction));
    }

    /// The reference that the game says a body belongs to.
    pub fn bodies(&mut self, placed: &Placed) -> Vec<(Number, scenes::State)> {
        let bodies: Vec<_> = placed.mesh.ties().into_iter().filter_map(|(_, tie)| tie.body()).collect();
        bodies.into_iter().map(|body| (body, self.physics.state(body))).collect()
    }

    /// Makes something a part of a joined mesh: it belongs to nothing, and has the group of those.
    pub fn join(&mut self, placed: &Placed) {
        const JOINED: u16 = 7;
        for (body, _) in self.bodies(placed) {
            let filter = f4_scene::collision::filter(self.physics.physics.body(body).filter);
            self.physics.physics.set_filter(body, bits(f4_physics::Filter { group: JOINED, ..filter }));
        }
        scene().references.remove(&placed.mesh.root.address());
    }
}

/// Lets the game load a mesh with its points and bodies.
fn load<'a>(game: &'a Game, file: &[u8]) -> scenes::Thing<'a> {
    static READY: Once = Once::new();
    READY.call_once(|| {
        // The first mesh lets the game know the classes that bodies have.
        scenes::Thing::load(game, file);
        // `NiStream::RegisterLoader`, with the function that makes lists of points.
        let class = c"BSConnectPoint::Parents";
        call!(game, 0x1_41bb_a390, fn(*const i8, usize), class.as_ptr(), 0x1_41d6_77a0);
    });
    let is_wanted = |class: &str| {
        let others = ["BSXFlags", "bhkNPCollisionObject", "bhkPhysicsSystem", "BSConnectPoint::Parents"];
        matches!(class, "NiNode" | "BSFadeNode") || others.contains(&class)
    };
    let root = game.load_scene(file.to_vec(), is_wanted);
    scenes::Thing { game, root, objects: root.all() }
}

/// The type of form that stands for a kind of thing.
fn type_of(kind: Kind) -> u8 {
    match kind {
        Kind::Land => 0x4b,
        Kind::Solid { .. } => 0x24,
        Kind::Tree => 0x28,
        Kind::Plant => 0x29,
        Kind::Door { .. } => 0x20,
        Kind::Wire | Kind::Person | Kind::Player | Kind::Water | Kind::Other => MISSING,
    }
}

impl Placed<'_> {
    /// Where the reference is.
    pub fn place(&self) -> Vec3 {
        Vec3::from_array(read(self.reference, PLACE))
    }

    pub fn angles(&self) -> Vec3 {
        Vec3::from_array(read(self.reference, ANGLES))
    }

    pub fn transform(&self) -> Transform {
        Transform { rotation: from_angles(AngleOrder::Zxy, self.angles()), translation: self.place(), scale: 1.0 }
    }

    /// Lets the model go to where the reference is.
    pub fn follow(&self) {
        self.mesh.root.place(&self.transform());
        self.mesh.root.update(None);
    }
}

/// Writes a `NiTransform`.
pub fn write_transform(to: Object, place: &Transform) {
    let Mat3 { x_axis, y_axis, z_axis } = place.rotation;
    write(to, 0, [x_axis, y_axis, z_axis].map(|axis| axis.extend(0.0).to_array()));
    write(to, 0x30, place.translation.extend(place.scale).to_array());
}

pub fn read_vector(from: Object, offset: usize) -> Vec3 {
    Vec4::from_array(read(from, offset)).truncate()
}
