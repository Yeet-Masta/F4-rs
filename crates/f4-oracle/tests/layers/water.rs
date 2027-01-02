//! Water.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_formats::{
    nif::shape::VertexLayout,
    plugin::{self, Record},
    shader::Shader,
};
use f4_forms::{
    Form, FormType,
    load_order::{Plugin, Slot},
    record::Origin,
    sky::Climate,
    water::Water,
    weather::{SkyColor, Weather},
};
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
    shading::{Level, MAP, Memory, SIZE, constants, is_close, map, nothing},
};
use f4_render::{
    View,
    light::Lights,
    light::reach::MOST_ON_WATER,
    water_pass::{self, Part, Technique, WaterFlags},
};
use f4_scene::{
    sky::Sky,
    water::{Outside, look},
};
use glam::{Vec3, Vec4};
use proptest::prelude::*;

use crate::scene::{functions, original_lights, original_state, scene};

const VERSION: u16 = 131;

/// Numbers and colors for the look in a record of water, which all have a meaning there.
fn record() -> impl Strategy<Value = Vec<u8>> {
    const DEPTH: usize = 0;
    const COLORS: [usize; 6] = [1, 2, 9, 24, 48, 49];
    const DIRECTIONS: [usize; 3] = [32, 33, 34];
    const SPEEDS: [usize; 3] = [35, 36, 37];
    const ENDS: [usize; 3] = [44, 45, 46];
    const NUMBERS: usize = 50;
    let number = |place| match place {
        place if COLORS.contains(&place) => any::<[u8; 4]>().boxed(),
        place if DIRECTIONS.contains(&place) => (-720.0_f32..720.0).prop_map(f32::to_le_bytes).boxed(),
        place if SPEEDS.contains(&place) => (-2.0_f32..2.0).prop_map(f32::to_le_bytes).boxed(),
        place if place == DEPTH || ENDS.contains(&place) => {
            (-2.0_f32..14.0).prop_map(|power| power.exp2().to_le_bytes()).boxed()
        }
        _ => (0.0_f32..100.0).prop_map(f32::to_le_bytes).boxed(),
    };
    let numbers: Vec<_> = (0..NUMBERS).map(number).collect();
    (numbers, any::<u8>()).prop_map(|(numbers, opacity)| {
        let look = [numbers.as_flattened(), &[1]].concat();
        let field = |tag: &[u8; 4], data: &[u8]| [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat();
        [field(b"ANAM", &[opacity]), field(b"DNAM", &look)].concat()
    })
}

/// What this program reads from a record.
fn read(data: &[u8]) -> Water {
    let plugin = Plugin {
        name: String::new(),
        header: plugin::Header::default(),
        slot: Slot::Normal(0),
        masters: vec![Slot::Normal(0)],
    };
    let origin = Origin { plugin: &plugin, texts: None };
    Form::<Water>::read(&Record::new(Water::TAG, 0x800, VERSION, data), origin, None).unwrap().0.data
}

/// The material that the game makes for its water, whose waves have moved for some seconds.
fn original_material(game: &Game, water: &GameForm, seconds: f32) -> Box<Memory> {
    const CONSTRUCT: usize = 0x142889dc0;
    const UPDATE_MATERIAL: usize = 0x14048aad0;
    const UPDATE_WAVES: usize = 0x1407dc720;
    const SECONDS: usize = 0x1467_21b9c;
    /// Where the waves are, in the form.
    const OFFSETS: [usize; 3] = [0x34, 0x44, 0x54];
    const TEXTURES_CHANGED: usize = 0x200;
    let [mut material, mut waves] = [(); 2].map(|()| Memory::new());
    waves.set(0x18, water.address);
    waves.set(0x28, material.address());
    // SAFETY: the signatures of the three functions, the places in the form, and the type of the global. The material is
    // smaller than the block, and the game's lock is held.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(CONSTRUCT)(&raw mut *material);
        game.function::<unsafe extern "win64" fn(usize, *mut Memory)>(UPDATE_MATERIAL)(
            water.address,
            &raw mut *material,
        );
        for offset in OFFSETS {
            ((water.address + offset) as *mut [f32; 2]).write_unaligned([0.0; 2]);
        }
        ((water.address + TEXTURES_CHANGED) as *mut u8).write(0);
        game.global::<f32>(SECONDS).write(seconds);
        game.function::<unsafe extern "win64" fn(*const Memory)>(UPDATE_WAVES)(&raw const *waves);
        game.global::<f32>(SECONDS).write(0.0);
    }
    material
}

/// A shader that uses all constants, each of them in the place for its number.
fn shader(places: &[(usize, u8)]) -> Shader<'static> {
    let mut constants = [0xff; 32];
    for &(constant, place) in places {
        constants[constant] = place;
    }
    let size = (SIZE / 4) as u8;
    Shader { number: 0, input: 0, constants, buffers: [size, size, size, 0], code: &[] }
}

fn part() -> impl Strategy<Value = Part> {
    prop_oneof![
        Just(Part::Mark),
        Just(Part::Tint),
        Just(Part::Surface),
        Just(Part::Distant),
        (1..=MOST_ON_WATER).prop_map(Part::Shine)
    ]
}

fn check(ours: [Vec<f32>; 2], theirs: &[Vec<f32>; 2], tolerance: f32) -> Result<(), TestCaseError> {
    for (stage, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
        for (place, (&ours, &theirs)) in ours.iter().zip(theirs).enumerate() {
            let is_same = is_close(ours, theirs) || (ours - theirs).abs() <= tolerance;
            prop_assert!(is_same, "{stage} {place}: {ours} and {theirs}");
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn materials_match(
        data in record(),
        usual in record(),
        colors in prop::array::uniform4(any::<[u8; 4]>()),
        strength in 0.0_f32..5.0,
        seconds in 0.0_f32..1.0,
        is_in_room in any::<bool>(),
        part in part(),
    ) {
        const SET_UP_MATERIAL: usize = 0x14288c850;
        const FACTOR: usize = 0x1467_23070;
        const FAR: usize = 0x1467_32d30;
        const SKY: [usize; 3] = [0x1467_32d00, 0x1467_32d10, 0x1467_32d20];
        let mut weather = Weather::default();
        for (which, color) in
            [SkyColor::WaterFactor, SkyColor::Horizon, SkyColor::SkyLower, SkyColor::SkyUpper].into_iter().zip(colors)
        {
            weather.colors[which as usize] = [color; 8];
        }
        let climate = Climate::default();
        let usual = read(&usual);
        let sky = Sky { weather: &weather, climate: &climate, hour: 12.0 };
        let outside = (!is_in_room).then_some(Outside { sky, strength, usual: &usual });
        let ours = look(&read(&data), outside.as_ref(), seconds);

        let used = match part {
            Part::Surface | Part::Distant | Part::Shine(_) => &(0..32).collect::<Vec<_>>()[..],
            Part::Tint => &[1, 2, 18, 19, 20, 21],
            Part::Mark => &[],
        };
        let places: Vec<_> = used.iter().map(|&constant| (constant, constant as u8 * 4)).collect();
        let shader = shader(&places);
        let technique = if is_in_room { Technique::ROOM } else { Technique::empty() };
        let game = game();
        let form = game.load_form(Water::TAG, VERSION, &data);
        let material = original_material(&game, &form, seconds);
        // The game multiplies the color of distant water with the factor only now.
        let factor = if is_in_room { Vec3::ONE } else { sky.color(SkyColor::WaterFactor) };
        // SAFETY: the types of the globals, and the function reads nothing that is not set. The game's lock is held.
        let theirs = unsafe {
            game.global::<Vec4>(FACTOR).write_unaligned(factor.extend(1.0));
            game.global::<Vec4>(FAR).write_unaligned((ours.far.truncate() / factor.max(Vec3::splat(1e-9))).extend(ours.far.w));
            for (address, color) in SKY.into_iter().zip(ours.reflected) {
                game.global::<Vec4>(address).write_unaligned(color);
            }
            constants(&game, (SET_UP_MATERIAL, Level::Material), &shader, technique.number(part), &material, Memory::new())
        };
        check(water_pass::material([&shader; 2], &ours), &theirs, 1e-6)?;
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn places_and_lamps_match((place, view, mut lights) in scene(), flags in any::<u32>(), dark in any::<u8>()) {
        const SET_UP_GEOMETRY: usize = 0x14288d100;
        const ACCUMULATOR: usize = 0x1467_21ab0;
        const ON_WATER: usize = 0x176;
        lights.lamps.truncate(MOST_ON_WATER);
        for (number, lamp) in lights.lamps.iter_mut().enumerate() {
            lamp.shines_on_water = dark >> number & 1 == 0;
        }
        let shader = shader(&[(0, 0), (1, 16), (3, 28), (10, 32), (11, 36), (15, 40), (16, 44), (17, 68)]);
        let flags = WaterFlags::from_bits_retain(flags);
        let technique = Technique::empty().number(Part::Shine(lights.lamps.len()));

        let [mut property, mut geometry, mut pass, mut accumulator, material] = [(); 5].map(|()| Memory::new());
        property.set(0x58, material.address());
        property.set(0x70, flags.bits());
        let normal = place.rotation.z_axis;
        property.set(0x78, normal.extend(normal.dot(place.translation)));
        geometry.set(0, functions());
        geometry.set_transform(0x70, &place);
        accumulator.set(0x570, view.position);
        let mut originals = original_lights(&lights);
        for (original, lamp) in originals[1..].iter_mut().zip(&lights.lamps) {
            original[0].set(ON_WATER, lamp.shines_on_water);
        }
        let addresses: Vec<_> = originals.iter().map(|[in_scene, _]| in_scene.address()).collect();
        pass.set(0x10, property.address());
        pass.set(0x18, geometry.address());
        pass.set(0x30, addresses.as_ptr());
        pass.set(0x50, addresses.len() as u8);
        let game = game();
        // SAFETY: the type of the global, and the function reads nothing that is not set. The game's lock is held.
        let mut theirs = unsafe {
            game.global::<*const Memory>(ACCUMULATOR).write(&raw const *accumulator);
            let theirs = constants(&game, (SET_UP_GEOMETRY, Level::Geometry), &shader, technique, &pass, with_camera(&view));
            game.global::<*const Memory>(ACCUMULATOR).write(ptr::null());
            theirs
        };
        let own = flags.contains(WaterFlags::OWN_COORDINATES);
        let mut ours = water_pass::geometry([&shader; 2], own, &place, &view, &lights.lamps);
        for number in (0..lights.lamps.len()).filter(|number| dark >> number & 1 != 0) {
            // The original does not say what is there. Our lamp has no light.
            let light = 68 + number * 4;
            prop_assert_eq!(&ours[1][light..light + 3], &[0.0; 3]);
            for numbers in [&mut ours[1], &mut theirs[1]] {
                numbers[light..light + 4].fill(0.0);
                numbers[light - 24..light - 20].fill(0.0);
            }
        }
        // The game also has a matrix for a picture there, which none of these shaders use for pixels.
        theirs[1][..16].fill(0.0);
        // The numbers of places far from the middle of the world are less precise.
        check(ours, &theirs, 2e-3)?;
    }
}

/// What the game's state has of a camera, with all matrices that water reads.
fn with_camera(view: &View) -> Box<Memory> {
    let mut state = original_state(view);
    state.set(0x1b70 + 0x720, view.view);
    state.set(0x1b70 + 0x760, view.projection);
    state
}

/// The numbers of the passes that the game has asked for.
static PASSES: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// How many lamps shine on the water.
static LAMPS: Mutex<u32> = Mutex::new(0);

/// Stands for `RenderPassArray::Add`, which gets the number of the shader last.
unsafe extern "win64" fn add_pass(
    list: *mut c_void,
    _shader: *const c_void,
    _property: *const c_void,
    _geometry: *const c_void,
    technique: u32,
) -> *mut c_void {
    PASSES.lock().unwrap_or_else(PoisonError::into_inner).push(technique);
    // The game writes a byte into the pass, for which the property has room.
    list
}

/// Stands for `CreateActiveLightList` and for the number of lights. The sun is one of them.
unsafe extern "win64" fn count_lights() -> u32 {
    *LAMPS.lock().unwrap_or_else(PoisonError::into_inner) + 1
}

/// Stands for `BSShader::BeginTechnique`, which takes the shaders for a number. They are there.
unsafe extern "win64" fn begin() -> bool {
    true
}

#[test]
#[ignore = "needs the game's executable"]
fn shaders_match() {
    const GET_RENDER_PASSES: usize = 0x142831b10;
    const IS_IN_ROOM: usize = 0x1467_21bc4;
    const HAS_SCREEN_REFLECTIONS: usize = 0x1467_21bd1;
    /// That of the water of the land, and the same without places in textures.
    const LAYOUTS: [u64; 2] = [0x1_b000_0043_0205, 0x1_9000_0043_0005];
    let mut game = game();
    // SAFETY: what stands for the functions has their signatures, as far as it reads what it gets.
    unsafe {
        game.replace(0x1427bbb70, add_pass as *const c_void);
        game.replace(0x1427bc4c0, nothing as *const c_void);
        game.replace(0x1428b9ba0, count_lights as *const c_void);
        game.replace(0x1428b9cf0, count_lights as *const c_void);
        game.replace(0x14287d480, nothing as *const c_void);
        game.global::<bool>(HAS_SCREEN_REFLECTIONS).write(false);
    }
    let kinds = [2_u32, 4, 8, 0x40, 0x80, 0x100, 0x200];
    for chosen in 0..1_u32 << kinds.len() {
        let bits = kinds.iter().enumerate().filter(|(number, _)| chosen >> number & 1 != 0).map(|(_, bit)| bit).sum();
        for (layout, is_in_room, lamps) in LAYOUTS.into_iter().flat_map(|layout| {
            [false, true].into_iter().flat_map(move |is_in_room| (0..=6).map(move |lamps| (layout, is_in_room, lamps)))
        }) {
            let [mut property, mut geometry, mut accumulator, scene, material] = [(); 5].map(|()| Memory::new());
            let description = [layout];
            property.set(0x2c, i32::MAX);
            property.set(0x48, property.address());
            property.set(0x58, material.address());
            property.set(0x70, bits);
            geometry.set(0, functions());
            geometry.set(0x148, description.as_ptr());
            accumulator.set(0x558, scene.address());
            PASSES.lock().unwrap().clear();
            *LAMPS.lock().unwrap() = lamps;
            // SAFETY: the signature of `GetRenderPasses` and the type of the global, and the objects have all that it reads.
            unsafe {
                game.global::<bool>(IS_IN_ROOM).write(is_in_room);
                let get_passes: unsafe extern "win64" fn(
                    *mut Memory,
                    *const Memory,
                    u32,
                    *const Memory,
                ) -> *const c_void = game.function(GET_RENDER_PASSES);
                get_passes(&raw mut *property, &raw const *geometry, 0, &raw const *accumulator);
                game.global::<bool>(IS_IN_ROOM).write(false);
            }
            let passes = PASSES.lock().unwrap().clone();
            let ours = Technique::new(WaterFlags::from_bits_retain(bits), VertexLayout { bits: layout }, is_in_room);
            if bits & WaterFlags::DISTANT.bits() != 0 {
                assert_eq!(passes[0], ours.number(Part::Distant), "{bits:#x}");
                assert!(passes.len() <= 2, "{bits:#x}: {passes:x?}");
                continue;
            }
            // In between is what hides the light of beams in the air, which are not drawn.
            let [surface, tint, 0x800, mark, shine @ ..] = &passes[..] else { panic!("{bits:#x}: {passes:x?}") };
            let parts = [(surface, Part::Surface), (tint, Part::Tint), (mark, Part::Mark)];
            let shine = shine.iter().map(|number| (number, Part::Shine(lamps as usize)));
            for (number, part) in parts.into_iter().chain(shine) {
                assert_eq!(*number, ours.number(part), "{bits:#x}: {part:?}");
            }
            assert_eq!(passes.len(), 5);
        }
    }
}

const PICTURE: [u32; 2] = [1280, 720];

unsafe extern "win64" fn width() -> u32 {
    PICTURE[0]
}

unsafe extern "win64" fn height() -> u32 {
    PICTURE[1]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn techniques_match((_, view, mut lights) in scene(), glare in 0.0_f32..1.0, part in part()) {
        const BOTH_SIDES: u32 = 0;
        const ONLY_TEST: u32 = 1;
        const OFF: u32 = 0;
        const STANDARD: u32 = 1;
        const ADDITIVE: u32 = 2;
        const NO_ALPHA: u32 = 1;
        lights.sun.glare = glare;
        lights.sun.fog_power = 8.0;
        let technique = Technique::REFLECTIONS | Technique::REFRACTIONS | Technique::TEXTURE_COORDINATES;
        let (theirs, states) = original_technique(technique.number(part), &view, &lights);
        if part != Part::Mark {
            // Its shader wants nothing.
            let ours = water_pass::technique(&shader(&PLACES), &lights.sun, &view, PICTURE);
            check([ours[..12].to_vec(), Vec::new()], &[theirs, Vec::new()], 1e-6)?;
        }
        let (blend, write) = match part {
            // What is written is set before, for all marks.
            Part::Mark => (OFF, 99),
            Part::Tint => (STANDARD, NO_ALPHA),
            Part::Surface | Part::Distant => (OFF, 99),
            Part::Shine(_) => (ADDITIVE, 99),
        };
        prop_assert_eq!(states, [BOTH_SIDES, blend, ONLY_TEST, write]);
    }
}

/// Where the constants for a technique are.
const PLACES: [(usize, u8); 3] = [(23, 0), (13, 4), (14, 8)];

/// What `BSWaterShader::SetupTechnique` writes for pixels, and the states that it sets.
fn original_technique(technique: u32, view: &View, lights: &Lights) -> (Vec<f32>, [u32; 4]) {
    const SET_UP_TECHNIQUE: usize = 0x14288c020;
    const PIXEL_SHADER: usize = 0x1467_32e28;
    const SCENE: usize = 0x1467_21b70;
    const GLARE: usize = 0x1467_22d2c;
    const CONTEXT: usize = 0xb18;
    const STATE: usize = 0xb20;
    const STATES: [usize; 4] = [0xbc, 0xc8, 0xa8, 0xd0];
    let mut state = with_camera(view);
    for place in STATES {
        state.set(0x1b70 + place, 99_u32);
    }
    let [this, mut pixel_shader, mut in_scene] = [(); 3].map(|()| Memory::new());
    pixel_shader.set(0x10, SIZE as u32 / 4);
    pixel_shader.set(0x58, shader(&PLACES).constants);
    let [[sun, _light], ..] = &original_lights(lights)[..] else { unreachable!("there is always a sun") };
    in_scene.set(0x1f8, sun.address());
    let mut numbers = vec![0.0_f32; SIZE];
    state.set(0x15e0 + SIZE / 4 * 8, numbers.as_mut_ptr());
    let mut device_functions = [nothing as *const c_void; 128];
    device_functions[MAP] = map as *const c_void;
    let device = [device_functions.as_ptr()];
    let mut game = game();
    // SAFETY: the signature of the function and the types of the globals, and what stands for other functions has their
    // signatures. The objects have all that it reads.
    unsafe {
        game.replace(0x142891db0, begin as *const c_void);
        game.replace(0x141d31570, width as *const c_void);
        game.replace(0x141d315e0, height as *const c_void);
        game.thread_local::<*const *const *const c_void>(CONTEXT).write(device.as_ptr());
        game.thread_local::<*const Memory>(STATE).write(&raw const *state);
        game.global::<*const Memory>(PIXEL_SHADER).write(&raw const *pixel_shader);
        game.global::<*const Memory>(SCENE).write(&raw const *in_scene);
        game.global::<f32>(GLARE).write(lights.sun.glare);
        let set_up: unsafe extern "win64" fn(*const Memory, u32) -> bool = game.function(SET_UP_TECHNIQUE);
        set_up(&raw const *this, technique);
        for address in [PIXEL_SHADER, SCENE] {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        game.thread_local::<*const c_void>(CONTEXT).write(ptr::null());
        game.thread_local::<*const c_void>(STATE).write(ptr::null());
    }
    numbers.truncate(12);
    (numbers, STATES.map(|place| state.get(0x1b70 + place)))
}
