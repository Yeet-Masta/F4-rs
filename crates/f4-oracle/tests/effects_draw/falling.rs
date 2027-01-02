//! Rain and snow: their drops and flakes, how they move, and what the game tells its shaders.

use std::{ffi::c_void, ptr, sync::Mutex};

use f4_core::{
    maths::{Frustum, Transform},
    random::Random,
};
use f4_formats::shader::Shader;
use f4_forms::effect::Precipitation;
use f4_oracle::{
    game::{Game, game},
    shading::{Level, MAP, Memory, NOTHING, SIZE, constants, map, nothing},
};
use f4_render::{
    Features, View,
    effect_pass::{Look, Technique},
    falling_pass::{self, COPIES, Cards, Falling, Kind, Shelter},
};
use f4_scene::effects::draw::fall::{DriftSettings, Fall, drift};
use glam::{Mat3, Quat, Vec3};

/// Where `BSEffectShaderProperty` has its `BSParticleShaderCubeEmitter`, and where that has what is used here.
const EMITTER: usize = 0x70;
const SHELTER: usize = 0xed0;
const AHEAD: usize = 0xf10;
const MOVED: usize = 0xf28;
const TURN: usize = 0xf58;
const DENSITY: usize = 0xf60;
const SHIFTS: usize = 0xf68;

/// What the game has made of its cards: the corners as it packs them, how these are laid out, and the triangles.
#[derive(Clone, Default)]
struct Made {
    corners: Vec<u8>,
    layout: u64,
    triangles: Vec<[u16; 3]>,
}

static MADE: Mutex<Option<Made>> = Mutex::new(None);

type Numbers = *const f32;

/// Stands for `BSGraphics::Utility::CreateTriShape`. It lets the game pack the corners, and keeps them.
unsafe extern "win64" fn create_shape(
    triangle_count: u32,
    triangles: *const [u16; 3],
    corner_count: u32,
    places: Numbers,
    textures: Numbers,
    offsets: Numbers,
) -> *const Memory {
    /// Nine kinds of numbers that these corners do not have.
    type Pack = unsafe extern "win64" fn(
        u32,
        Numbers,
        Numbers,
        Numbers,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        usize,
        *mut u8,
        *mut u32,
        usize,
        u32,
        usize,
        usize,
    ) -> u64;
    const PACK: usize = 0x1_41d2_3c10;
    let mut size = 0;
    // SAFETY: the signature of `PackVertexData`, which only asks for the size without a buffer. The caller gives as many
    // corners and triangles as it says.
    unsafe {
        let pack: Pack = std::mem::transmute(PACK);
        let mut pack = |buffer| {
            pack(corner_count, places, textures, offsets, 0, 0, 0, 0, 0, 0, 0, 0, 0, buffer, &raw mut size, 0, 0, 0, 0)
        };
        pack(std::ptr::null_mut());
        let mut corners = vec![0_u8; 1 << 18];
        let layout = pack(corners.as_mut_ptr());
        corners.truncate(size as usize);
        let triangles = std::slice::from_raw_parts(triangles, triangle_count as usize).to_vec();
        *MADE.lock().unwrap() = Some(Made { corners, layout, triangles });
    }
    Box::leak(Memory::new())
}

/// Stands for functions that find nothing: a material is not loaded, and a shader takes no shape.
extern "win64" fn nothing_found() -> usize {
    1
}

/// Something that falls in the game: its shape, which has all else.
struct Original(&'static Memory);

impl Original {
    fn new(game: &mut Game, kind: &Precipitation, [speed, angle]: [f32; 2]) -> (Self, Made) {
        const CREATE: usize = 0x1_4038_ed20;
        const CREATE_SHAPE: usize = 0x1_41d2_6960;
        const DEMAND: usize = 0x1_41c9_d170;
        /// `BSEffectShaderProperty::SetupGeometry`
        const TAKE_SHAPE: usize = 0x1_427c_ab60;
        let [[width, height], [near, far]] = [kind.size, kind.middle];
        let numbers = [kind.fall_speed, kind.turn_speed, width, height, near, far, kind.start_turn].map(f32::to_bits);
        let others =
            [kind.pictures[0], kind.pictures[1], u32::from(kind.is_snow), kind.box_size, kind.density.to_bits()];
        let values: Vec<[u32; 2]> = numbers.into_iter().chain(others).map(|value| [value, 0]).collect();
        let mut form = Memory::new();
        form.set(0x20, values.as_ptr());
        let mut shape = std::ptr::null::<Memory>();
        // SAFETY: the signatures are the same as far as they are used. The form has all that is read.
        unsafe {
            game.replace(CREATE_SHAPE, create_shape as *const c_void);
            game.replace(DEMAND, nothing_found as *const c_void);
            game.replace(TAKE_SHAPE, nothing_found as *const c_void);
            type Create = unsafe extern "win64" fn(*const Memory, f32, f32, *mut *const Memory);
            game.function::<Create>(CREATE)(&raw const *form, speed, angle, &raw mut shape);
            (Self(&*shape), MADE.lock().unwrap().take().unwrap())
        }
    }

    fn emitter(&self) -> &Memory {
        // SAFETY: the game has set both.
        unsafe { &*(*self.0.get::<*const Memory>(0x138)).get::<*const Memory>(EMITTER) }
    }

    /// `UpdateShaderGeometry`
    fn go_on(&self, game: &Game, view: &View, [seconds, box_size, density]: [f32; 3], [speed, angle]: [f32; 2]) {
        const UPDATE: usize = 0x1_4038_f8c0;
        let camera = original_camera(view);
        // SAFETY: the signature of the function, whose objects have all that it reads.
        unsafe {
            type Update = unsafe extern "win64" fn(*const Memory, *const Memory, f32, f32, f32, f32, f32);
            game.function::<Update>(UPDATE)(self.0, &raw const *camera, seconds, box_size, density, speed, angle);
        }
    }
}

/// A `NiCamera` as far as its place goes.
fn original_camera(view: &View) -> Box<Memory> {
    let [right, up, forward] = [0, 1, 2].map(|row| view.view.row(row).truncate());
    let place = Transform { rotation: Mat3::from_cols(forward, up, right), translation: view.position, scale: 1.0 };
    let mut camera = Memory::new();
    // Nobody lets go of it for the last time.
    camera.set(0x8, 1000_u32);
    camera.set_transform(0x70, &place);
    camera
}

fn random_view(random: &mut Random) -> View {
    let mut number = |range: f32| random.signed_unit() * range;
    let rotation = Quat::from_xyzw(number(1.0), number(1.0), number(1.0), 1.0).normalize();
    let translation = Vec3::new(number(5e4), number(5e4), number(5e3));
    let frustum =
        Frustum { left: -0.8, right: 0.8, top: 0.45, bottom: -0.45, near: 15.0, far: 3e5, orthographic: false };
    View::new(&Transform { rotation: Mat3::from_quat(rotation), translation, scale: 1.0 }, &frustum)
}

fn random_kind(random: &mut Random) -> Precipitation {
    let near = random.between(0.0, 10.0);
    Precipitation {
        fall_speed: random.between(0.0, 4000.0),
        turn_speed: random.between(-720.0, 720.0),
        size: [random.between(0.1, 5.0), random.between(0.1, 60.0)],
        middle: [near, near + random.between(0.0, 20.0)],
        start_turn: random.between(0.0, 360.0),
        pictures: [1 + random.below(5), 1 + random.below(5)],
        is_snow: random.below(2) == 1,
        box_size: 256 + random.below(4096),
        density: random.between(0.1, 9.0),
        material: None,
    }
}

fn is_near(ours: Vec3, theirs: [f32; 3], tolerance: f32) -> bool {
    ours.abs_diff_eq(theirs.into(), tolerance)
}

/// The same with whole boxes left out, as something at the edge can be on either side.
fn is_near_in_box(ours: Vec3, theirs: [f32; 3], box_size: f32, tolerance: f32) -> bool {
    let away = (ours - Vec3::from(theirs)) / box_size;
    ((away - away.round()) * box_size).abs().max_element() <= tolerance
}

#[test]
#[ignore = "needs the game's executable"]
fn drops_and_flakes_are_the_same() {
    let mut choices = Random::new(3);
    let mut game = game();
    for seed in 1..=60 {
        let kind = random_kind(&mut choices);
        let wind = [choices.unit(), choices.angle()];
        let mut random = game.random(seed);
        let (original, made) = Original::new(&mut game, &kind, wind);
        let fall = Fall::new(&kind, Vec3::ZERO, &mut random);
        let Cards { corners, triangles, shifts } = &fall.cards;
        assert_eq!((made.layout, &made.triangles), (Cards::LAYOUT.bits, triangles));
        assert_eq!(made.corners.len(), corners.len());
        let numbers = |bytes: &[u8]| {
            let numbers = bytes.as_chunks().0.iter().map(|&bytes| half::f16::from_le_bytes(bytes).to_f32());
            numbers.collect::<Vec<_>>()
        };
        // Turned ones can differ in the last digit, as the game rounds these products in another order.
        for (place, (ours, theirs)) in numbers(corners).into_iter().zip(numbers(&made.corners)).enumerate() {
            let tolerance = theirs.abs().max(1.0) / 1024.0;
            assert!((ours - theirs).abs() <= tolerance, "seed {seed}, {place}: {ours} and {theirs}");
        }
        assert_eq!(shifts.map(|shift| shift.to_array()), original.emitter().get::<[[f32; 3]; COPIES]>(SHIFTS));
        // Both have used up as many random numbers.
        // SAFETY: the signature of `BSRandom::Float0To1`.
        let next = unsafe { game.function::<unsafe extern "win64" fn() -> f32>(0x1_41b1_2ec0)() };
        assert_eq!(random.unit(), next);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn rain_and_snow_move_as_in_the_game() {
    let mut random = Random::new(5);
    let mut game = game();
    let settings = game.settings::<DriftSettings>(0);
    for round in 0..40 {
        let kind = random_kind(&mut random);
        let mut wind = [settings.by_wind * random.unit(), random.angle()];
        let blows = |[speed, angle]: [f32; 2]| drift(speed / settings.by_wind, angle, &settings);
        let (original, _) = Original::new(&mut game, &kind, wind);
        let mut fall = Fall::new(&kind, blows(wind), &mut Random::new(1));
        for step in 0..50 {
            let view = random_view(&mut random);
            let density = random.between(0.0, 45.0);
            let seconds = random.between(0.0, 0.3);
            // Without a sky, the wind stays as it is.
            let has_sky = random.below(4) != 0;
            if has_sky {
                wind = [settings.by_wind * random.unit(), random.angle()];
            }
            let told = if has_sky { wind } else { [-1.0; 2] };
            fall.go_on(seconds, has_sky.then(|| blows(wind)));
            original.go_on(&game, &view, [seconds, kind.box_size as f32, density], told);
            let Falling { kind: seen, moved, ahead, box_size, density } = fall.seen_from(&view, density);
            let emitter = original.emitter();
            let at = format!("round {round}, step {step}");
            assert!(is_near(ahead, emitter.get(AHEAD), 0.01), "{at}");
            // Camera and box are far apart, and both sides add up what is left over.
            assert!(
                is_near_in_box(moved, emitter.get(MOVED), box_size, 0.1),
                "{at}: {moved} {:?}",
                emitter.get::<[f32; 3]>(MOVED)
            );
            match seen {
                Kind::Rain { streak } => assert!(is_near(streak, emitter.get(0xf34), 0.001), "{at}"),
                Kind::Snow { turn } => assert!((turn - emitter.get::<f32>(TURN)).abs() < 1e-3, "{at}"),
            }
            assert_eq!(density.min(COPIES as f32), emitter.get::<f32>(DENSITY));
        }
    }
}

/// A shader that uses these constants, each with so many numbers.
fn shader(used: &[(usize, u8)], buffer: usize) -> Shader<'static> {
    let mut constants = [0xff; 32];
    let mut place = 0;
    for &(constant, count) in used {
        constants[constant] = place;
        place += count;
    }
    let mut buffers = [0; 4];
    buffers[buffer] = (SIZE / 4) as u8;
    Shader { number: 0, input: 0, constants, buffers, code: &[] }
}

/// The game's functions for a shape, which all say that it is nothing else.
static FUNCTIONS: [extern "win64" fn() -> usize; 80] = [nothing; 80];

#[test]
#[ignore = "needs the game's executable"]
fn shaders_learn_what_falls() {
    const SET_UP_GEOMETRY: usize = 0x1428_86600;
    const LIGHT_OFFSET: usize = 0x1467_21d00;
    let used = [(0, 16), (13, 4), (14, 4), (15, 4), (16, 4), (21, 16)];
    let shader = shader(&used, Level::Geometry as usize);
    let mut random = Random::new(8);
    let mut game = game();
    for _ in 0..40 {
        let kind = random_kind(&mut random);
        let (original, _) = Original::new(&mut game, &kind, [0.0; 2]);
        let mut fall = Fall::new(&kind, Vec3::ZERO, &mut Random::new(1));
        let view = random_view(&mut random);
        let density = random.between(0.1, COPIES as f32);
        fall.go_on(0.2, None);
        original.go_on(&game, &view, [0.2, kind.box_size as f32, density], [-1.0; 2]);
        let falling = fall.seen_from(&view, density);
        let shelter = fall.shelter(&view);
        let technique = technique_of(falling.kind);
        let copy = random.below(COPIES as u32) as usize;

        // The weather is where the camera is.
        let mut geometry = Memory::new();
        geometry.set(0, FUNCTIONS.as_ptr());
        geometry.set_transform(0x70, &Transform { translation: view.position, ..Transform::IDENTITY });
        let mut emitter = Memory::new();
        for place in (0..0x1150).step_by(4) {
            emitter.set(place, original.emitter().get::<u32>(place));
        }
        // The game keeps this one turned around.
        emitter.set(SHELTER, shelter.from_camera(&view).transpose());
        let [mut property, mut pass, mut state] = [(); 3].map(|()| Memory::new());
        property.set(0x28, 1.0_f32);
        property.set(0x70, emitter.address());
        pass.set(0x10, property.address());
        pass.set(0x18, geometry.address());
        pass.set(0x48, technique.bits());
        pass.set(0x4d, copy as u8);
        state.set(0x1b70 + 0x6b0, view.position);
        state.set(0x1b70 + 0x7a0, view.combined());
        // SAFETY: the type of the global, and the function reads nothing that is not set.
        let [theirs, _] = unsafe {
            game.global::<Vec3>(LIGHT_OFFSET).write(Vec3::ZERO);
            constants(&game, (SET_UP_GEOMETRY, Level::Geometry), &shader, technique.bits(), &pass, state)
        };
        let shift = fall.cards.shifts[copy];
        // Shifts of the game come from its own random numbers.
        let own_shift: [f32; 3] = original.emitter().get(SHIFTS + copy * 12);
        let moved = falling.moved + Vec3::from(own_shift) - shift;
        let ours =
            falling_pass::vertex_geometry(&shader, &Falling { moved, ..falling }, (copy, shift), &view, &shelter);
        let count = used.iter().map(|&(_, count)| usize::from(count)).sum::<usize>();
        let mut compared = 0;
        for (place, (ours, theirs)) in ours.iter().zip(theirs).enumerate().take(count) {
            if theirs == NOTHING {
                // The game does not say where snow finds shelter, as `snow_finds_shelter_too` checks.
                assert!(*ours == 0.0 || kind.is_snow && place >= 32, "{place}");
                continue;
            }
            // Rain has no turn, and its shader does not read that one.
            if place == 19 && !kind.is_snow {
                continue;
            }
            let tolerance = theirs.abs().max(1.0) * 1e-3 + 0.05 * f32::from(u8::from((16..19).contains(&place)));
            let away = if (16..19).contains(&place) { (ours - theirs) % kind.box_size as f32 } else { ours - theirs };
            let away = away.abs().min((kind.box_size as f32 - away.abs()).abs());
            assert!(away <= tolerance || (ours - theirs).abs() <= tolerance, "{place}: {ours} and {theirs}");
            compared += 1;
        }
        // All but the fourth number of constants with three, and what snow has not.
        assert_eq!(compared, if kind.is_snow { 25 } else { 43 });
    }
}

fn technique_of(kind: Kind) -> Technique {
    let look = Look::new(Features::empty(), &f4_formats::material::Effect::read(b"{}").unwrap());
    falling_pass::technique(&look, kind)
}

#[test]
#[ignore = "needs the game's executable"]
fn effects_that_fall_have_the_same_technique() {
    const TECHNIQUE: usize = 0x1_427c_b800;
    const DEFAULT_TEXTURE: usize = 0x1_467d_0000;
    let game = game();
    for (kind, ours) in [(4_u16, Kind::Rain { streak: Vec3::ZERO }), (3, Kind::Snow { turn: 0.0 })] {
        for features in [Features::empty(), Features::EFFECT_LIGHTING, Features::FALLOFF | Features::SOFT] {
            let [mut property, mut emitter, mut material] = [(); 3].map(|()| Memory::new());
            emitter.set(0x18, kind);
            property.set(0x30, features.bits());
            property.set(0x58, material.address());
            property.set(EMITTER, emitter.address());
            material.set(0x58, DEFAULT_TEXTURE);
            let look = Look {
                features,
                has_texture: true,
                ..Look::new(Features::empty(), &f4_formats::material::Effect::read(b"{}").unwrap())
            };
            // SAFETY: the signature of `DetermineTechniqueID`, which also takes no shape and no mixing. Textures have no
            // names here.
            let theirs = unsafe {
                type Determine = unsafe extern "win64" fn(*const Memory, usize, usize) -> u32;
                game.function::<Determine>(TECHNIQUE)(&raw const *property, 0, 0)
            };
            assert_eq!(falling_pass::technique(&look, ours).bits(), theirs, "{features:?}");
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn shelters_are_seen_from_the_same_place() {
    const COMPUTE: usize = 0x1_4064_a050;
    const NEW_CAMERA: usize = 0x1_41ba_c3f0;
    const DIRECTION: usize = 0x1_459d_b948;
    const BOX_SIZE: usize = 0x1_459d_b924;
    const WORLD: usize = 0x1_45aa_4358;
    let game = game();
    let mut random = Random::new(4);
    for round in 0..500 {
        let view = random_view(&mut random);
        let mut number = || random.signed_unit();
        // Some rain does not fall at all.
        let direction = if round % 10 == 0 { Vec3::ZERO } else { Vec3::new(number(), number(), number()).normalize() };
        let box_size = 1000.0 + 900.0 * number();
        let camera = original_camera(&view);
        let mut world = Memory::new();
        world.set(0x140, camera.address());
        let mut theirs = Box::new(Memory([0; 0x1000]));
        // SAFETY: the types of the globals and the signatures of both functions. `ComputeProjection` lets go of a pointer to
        // its camera, which keeps one more here.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(NEW_CAMERA)(&raw mut *theirs);
            theirs.set(0x8, 1000_u32);
            game.global::<Vec3>(DIRECTION).write(direction);
            game.global::<f32>(BOX_SIZE).write(box_size);
            game.global::<usize>(WORLD).write(world.address());
            let pointer = [&raw const *theirs];
            let compute = game.function::<unsafe extern "win64" fn(usize, *const *const Memory)>(COMPUTE);
            // The game goes up by the direction of the picture before, which is the same one in the second.
            (0..2).for_each(|_| compute(0, pointer.as_ptr()));
            game.global::<usize>(WORLD).write(0);
        }
        let Shelter { view: ours } = Shelter::new(direction, box_size, &view);
        let axis = |place: usize| theirs.get::<[f32; 3]>(0x70 + 0x10 * place);
        for (row, place) in [(2, 0), (1, 1), (0, 2)] {
            assert!(is_near(ours.view.row(row).truncate(), axis(place), 1e-4), "{round}: {row}");
        }
        // One of them can be a step farther where both are at the edge of one.
        let step = box_size / 128.0;
        let away = ours.view * (ours.position - Vec3::from(theirs.get::<[f32; 3]>(0xa0))).extend(0.0) / step;
        assert!((away - away.round()).abs().max_element() < 0.1 && away.abs().max_element() < 1.1, "{round}: {away}");
        // Left, right, top, bottom, near and far of `NiFrustum`.
        let half = box_size * 0.5;
        assert_eq!(theirs.get::<[f32; 6]>(0x160), [-half, half, half, -half, 1.0, box_size * 4.0]);
        let corner = ours.projection * Vec3::new(half, half, box_size * 4.0).extend(1.0);
        assert!(corner.truncate().abs_diff_eq(Vec3::ONE, 1e-5), "{corner}");
    }
}

/// Stands for `BSShader::BeginTechnique`, which takes the shaders for a number. They are there.
unsafe extern "win64" fn begin() -> bool {
    true
}

/// The size of the picture, as `BSEffectShader::SetupTechnique` tells it to the shader for corners.
fn original_picture_size(game: &mut Game, technique: u32, size: [u32; 2]) -> Vec<f32> {
    const SET_UP_TECHNIQUE: usize = 0x1428_855a0;
    const BEGIN_TECHNIQUE: usize = 0x1428_91db0;
    const SIZE_OF_PICTURE: usize = 0x1438_4fd50;
    const VERTEX_SHADER: usize = 0x1467_32e10;
    const PIXEL_SHADER: usize = 0x1467_32e28;
    const CONTEXT: usize = 0xb18;
    const STATE: usize = 0xb20;
    let layout = shader(&[(12, 4)], 0);
    let [mut state, this, mut vertex_shader, mut pixel_shader] = [(); 4].map(|()| Memory::new());
    vertex_shader.set(0x18, SIZE as u32 / 4);
    vertex_shader.set(0x68, layout.constants);
    pixel_shader.set(0x10, SIZE as u32 / 4);
    pixel_shader.set(0x58, [0xff_u8; 32]);
    let mut buffers = [(); 2].map(|()| vec![NOTHING; SIZE]);
    state.set(0x10f0 + SIZE / 4 * 8, buffers[0].as_mut_ptr());
    state.set(0x15e0 + SIZE / 4 * 8, buffers[1].as_mut_ptr());
    let mut functions = [nothing as *const c_void; 128];
    functions[MAP] = map as *const c_void;
    let device = [functions.as_ptr()];
    // SAFETY: the signature of the function and the types of the globals, and what stands for the other one has its
    // signature. The objects have all that it reads.
    unsafe {
        game.with_replaced(BEGIN_TECHNIQUE, begin as *const c_void, |game| {
            game.thread_local::<*const *const *const c_void>(CONTEXT).write(device.as_ptr());
            game.thread_local::<*const Memory>(STATE).write(&raw const *state);
            game.global::<*const Memory>(VERTEX_SHADER).write(&raw const *vertex_shader);
            game.global::<*const Memory>(PIXEL_SHADER).write(&raw const *pixel_shader);
            let before = game.global::<[u32; 2]>(SIZE_OF_PICTURE).replace(size);
            let set_up: unsafe extern "win64" fn(*const Memory, u32) -> bool = game.function(SET_UP_TECHNIQUE);
            assert!(set_up(&raw const *this, technique));
            game.global::<[u32; 2]>(SIZE_OF_PICTURE).write(before);
            for address in [VERTEX_SHADER, PIXEL_SHADER] {
                game.global::<*const Memory>(address).write(ptr::null());
            }
            game.thread_local::<*const c_void>(CONTEXT).write(ptr::null());
            game.thread_local::<*const c_void>(STATE).write(ptr::null());
        });
    }
    std::mem::take(&mut buffers[0])
}

#[test]
#[ignore = "needs the game's executable"]
fn shaders_learn_the_sizes_of_pictures() {
    const SET_UP_MATERIAL: usize = 0x1428_85b20;
    let mut game = game();
    let technique = technique_of(Kind::Rain { streak: Vec3::NEG_Z }).bits();
    for size in [[1920, 1080], [1024, 768], [333, 777]] {
        let theirs = original_picture_size(&mut game, technique, size);
        let ours = falling_pass::vertex_technique(&shader(&[(12, 4)], 0), size);
        assert_eq!(ours[..2], theirs[..2]);
        assert!(ours[2..].iter().all(|&ours| ours == 0.0) && theirs[2..].iter().all(|&theirs| theirs == NOTHING));
    }
    // The material has only one more than those of other effects.
    let layout = shader(&[(26, 4)], Level::Material as usize);
    // SAFETY: it reads no more of a material and of the state than numbers and textures that are not there.
    let [_, theirs] = unsafe {
        constants(&game, (SET_UP_MATERIAL, Level::Material), &layout, technique, &Memory::new(), Memory::new())
    };
    let ours = falling_pass::pixel_material(&layout, vec![0.0; SIZE]);
    assert_eq!((ours[0], &ours[1..4]), (theirs[0], &[0.0; 3][..]));
    assert!(theirs[0] > 0.0);
}
