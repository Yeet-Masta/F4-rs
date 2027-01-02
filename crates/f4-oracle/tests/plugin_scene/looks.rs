//! Materials, textures, lamps and matrices for shaders against the game.

use std::{ffi::c_void, sync::Mutex};

use f4_core::{
    maths::{Sphere, Transform},
    name::Name,
    random::Random,
};
use f4_formats::{
    material::{Blend, Common, Effect, EffectParts, Falloff, Surface, SurfaceParts, Texture as File, Tiling},
    nif::{
        Link,
        material::{Shader as ShaderBlock, WaterShader, extra::WaterParts},
        object::Object,
    },
    shader::{Shader, extra::Stage},
    texture::{Format, Texture, extra::Filling},
};
use f4_oracle::{
    game::{Game, game, text},
    shading::{Memory, nothing},
};
use f4_render::{
    camera::extra::{from_thing, to_thing, to_thing_with_bones},
    light::extra::is_last_nearer,
};
use glam::{Mat4, Vec2, Vec3};

use super::meshes::random_place;

fn flag(random: &mut Random) -> bool {
    random.below(2) == 0
}

fn color(random: &mut Random) -> Vec3 {
    Vec3::new(random.unit(), random.unit(), random.unit())
}

fn path(random: &mut Random) -> File {
    File(["", r"Clothes\Hat_d.dds", "Shared\\Caf\u{e9}.dds", "only_here.dds"][random.below(4) as usize].into())
}

fn random_common(random: &mut Random) -> Common {
    let blend = Blend { source: random.below(11), destination: random.below(11) };
    Common {
        tiling: Tiling { u: flag(random), v: flag(random) },
        uv_offset: Vec2::new(random.unit(), random.unit()),
        uv_scale: Vec2::new(random.unit(), random.unit()),
        alpha: random.unit(),
        blend: flag(random).then_some(blend),
        alpha_threshold: random.below(256) as u8,
        alpha_test: flag(random),
        depth_write: flag(random),
        depth_test: flag(random),
        screen_reflections: flag(random),
        wet_screen_reflections: flag(random),
        decal: flag(random),
        two_sided: flag(random),
        decal_no_fade: flag(random),
        // It always is one without `depth_write`, when it is an effect.
        non_occluder: true,
        refraction: random.below(4) == 0,
        refraction_falloff: flag(random),
        refraction_power: random.unit(),
        environment: flag(random),
        environment_scale: random.unit(),
        palette_color: flag(random),
    }
}

fn random_effect(random: &mut Random) -> Effect {
    let parts = EffectParts {
        base_texture: path(random),
        palette_texture: path(random),
        environment_texture: path(random),
        normal_texture: path(random),
        environment_mask_texture: path(random),
        blood: flag(random),
        lighting: flag(random),
        falloff: flag(random),
        color_falloff: flag(random),
        palette_alpha: flag(random),
        soft: flag(random),
        color: color(random),
        color_scale: random.unit(),
        falloff_range: Falloff {
            start: random.unit(),
            stop: random.unit(),
            start_alpha: random.unit(),
            stop_alpha: random.unit(),
        },
        lighting_influence: random.unit(),
        environment_min_level: random.below(256) as u8,
        soft_depth: random.unit(),
    };
    Effect { common: random_common(random), parts }
}

fn random_surface(random: &mut Random) -> Surface {
    const ROOTS: [&str; 3] = [r"template\defaultTemplate_wet.bgsm", "", r"Template\Metal.bgsm"];
    let parts = SurfaceParts {
        diffuse_texture: path(random),
        normal_texture: path(random),
        smooth_specular_texture: path(random),
        palette_texture: path(random),
        environment_texture: path(random),
        glow_texture: path(random),
        inner_layer_texture: path(random),
        wrinkles_texture: path(random),
        displacement_texture: path(random),
        editor_alpha_threshold: flag(random),
        rim_lighting: flag(random),
        rim_power: random.unit(),
        back_light_power: random.unit(),
        subsurface_lighting: flag(random),
        subsurface_rolloff: random.unit(),
        specular: flag(random),
        specular_color: color(random),
        specular_scale: random.unit(),
        smoothness: random.unit(),
        fresnel_power: random.unit(),
        wet_specular_scale: random.unit(),
        wet_specular_power: random.unit(),
        wet_specular_min: random.unit(),
        wet_environment_scale: random.unit(),
        wet_fresnel_power: random.unit(),
        wet_metalness: random.unit(),
        root_material: Name::new(ROOTS[random.below(3) as usize]),
        anisotropic: flag(random),
        emissive_color: flag(random).then(|| color(random)),
        emissive_scale: random.unit(),
        model_space_normals: flag(random),
        external_emittance: flag(random),
        back_lighting: flag(random),
        receive_shadows: flag(random),
        hide_secret: flag(random),
        cast_shadows: flag(random),
        dissolve_fade: flag(random),
        assume_shadow_mask: flag(random),
        glow_map: flag(random),
        environment_window: flag(random),
        environment_eye: flag(random),
        hair: flag(random),
        hair_color: color(random),
        tree: flag(random),
        face: flag(random),
        skin_tint: flag(random),
        tessellate: flag(random),
        displacement_bias: random.unit(),
        displacement_scale: random.unit(),
        tessellation_roundness: random.unit(),
        tessellation_factor: random.unit(),
        tessellation_distance: random.unit(),
        palette_scale: random.unit(),
        skew_specular_alpha: flag(random),
    };
    Surface { common: random_common(random), parts }
}

/// What the game has attached to [`target`], its flags and its threshold.
static ATTACHED: Mutex<Option<(u16, u8)>> = Mutex::new(None);

/// Stands for `AttachProperty` of a shape.
unsafe extern "win64" fn attach(_: usize, alpha: *const Memory) {
    // SAFETY: the game gives it a `NiAlphaProperty`.
    *ATTACHED.lock().unwrap() = Some(unsafe { ((*alpha).get(0x28), (*alpha).get(0x2a)) });
}

/// Lets the game read a binary material and write it again. Also gives how it sees through it.
fn through_the_game(game: &Game, file: &[u8], kind: u32) -> (Vec<u8>, Option<(u16, u8)>) {
    const SIZE: usize = 0x2000;
    let mut buffers = [vec![0_u8; SIZE], vec![0_u8; SIZE]];
    buffers[0][..file.len()].copy_from_slice(file);
    let [reader, writer] = buffers.each_mut().map(|buffer| {
        let mut streamer = Memory::new();
        let start = buffer.as_mut_ptr();
        streamer.set(0, start);
        streamer.set(8, SIZE as u32);
        streamer.set(0x10, start);
        streamer
    });
    let mut material = Memory::new();
    let mut functions = [attach as *const c_void; 64];
    functions[0] = nothing as *const c_void;
    let target = [functions.as_ptr()];
    // SAFETY: the signatures of the constructor of `BSShaderData`, `LoadBinary`, `SaveBinary` and `AddAlphaProperty`. Any
    // function of the shape that the last one calls attaches the property.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_427b_d630)(&raw mut *material);
        type Pass = unsafe extern "win64" fn(*mut Memory, *const Memory, u32);
        game.function::<Pass>(0x1_427b_f030)(&raw mut *material, &raw const *reader, kind);
        game.function::<Pass>(0x1_427c_0720)(&raw mut *material, &raw const *writer, kind);
        ATTACHED.lock().unwrap().take();
        game.function::<unsafe extern "win64" fn(*const Memory, usize)>(0x1_427b_dcc0)(
            &raw const *material,
            target.as_ptr() as usize,
        );
    }
    let written = writer.get::<usize>(0x10) - buffers[1].as_ptr() as usize;
    (buffers[1][..written].to_vec(), *ATTACHED.lock().unwrap())
}

#[test]
#[ignore = "needs the game's executable"]
fn materials_are_written_as_by_the_game() {
    const SURFACE: u32 = 8;
    const EFFECT: u32 = 0;
    let game = game();
    let mut random = Random::new(3);
    let mut clear = 0;
    for step in 0..500 {
        let (surface, effect) = (random_surface(&mut random), random_effect(&mut random));
        for (file, kind, ours) in
            [(surface.write(), SURFACE, surface.alpha_property()), (effect.write(), EFFECT, effect.alpha_property())]
        {
            let (theirs, alpha) = through_the_game(&game, &file, kind);
            assert_eq!(file, theirs, "{step}, kind {kind}");
            let ours = ours.map(|alpha| (alpha.flags, alpha.threshold));
            clear += u32::from(ours.is_some());
            assert_eq!(ours, alpha, "{step}, kind {kind}");
        }
        let mut surface = surface;
        if surface.parts.root_material.is_empty() {
            surface.parts.root_material = Name::new(r"template\defaultTemplate_wet.bgsm");
        }
        assert_eq!(Surface::read(&surface.write()).unwrap(), surface);
        assert_eq!(Effect::read(&effect.write()).unwrap(), effect);
    }
    assert!(clear > 100);
}

#[test]
#[ignore = "needs the game's executable"]
fn water_shows_what_the_game_shows() {
    let game = game();
    let mut random = Random::new(4);
    for _ in 0..200 {
        let [reflections, refractions, depth, corner_textures, corner_depth] = [(); 5].map(|()| flag(&mut random));
        let object = Object { name: Name::new(""), extra_data: Vec::new(), controller: Link(None) };
        let shader = ShaderBlock { object, flags: 0, uv_offset: Vec2::ZERO, uv_scale: Vec2::ONE };
        let mut water = WaterShader { shader, water_flags: random.number() };
        let (mut material, mut property) = (Memory::new(), Memory::new());
        property.set(0x70, water.water_flags);
        for (place, shown) in [
            (0x188, reflections),
            (0x18a, refractions),
            (0x18b, depth),
            (0x18c, corner_textures),
            (0x18d, corner_depth),
        ] {
            material.set(place, shown);
        }
        // SAFETY: the signature of `SetupWaterShaderFlags`, which uses nothing else.
        unsafe {
            let set_up: unsafe extern "win64" fn(*const Memory, *mut Memory) = game.function(0x1_427b_e450);
            set_up(&raw const *material, &raw mut *property);
        }
        water.show(WaterParts { reflections, refractions, depth, corner_textures, corner_depth });
        assert_eq!(water.water_flags, property.get::<u32>(0x70));
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn lamps_and_matrices_are_those_of_the_game() {
    const STATE: usize = 0xb20;
    const CAMERA: usize = 0x2220;
    let game = game();
    let mut random = Random::new(6);
    for _ in 0..500 {
        let thing = Sphere { center: random_place(&mut random).translation, radius: random.unit() * 500.0 };
        let mut lamps: Vec<_> = (0..random.below(4)).map(|_| lamp(&mut random)).collect();
        match random.below(4) {
            // Two that are as near as each other, and one that is far inside.
            0 if lamps.len() > 1 => lamps[0] = lamps[1].clone(),
            1 => lamps.iter_mut().for_each(|lamp| {
                lamp.position = thing.center;
                lamp.radius = 0.1 + random.unit();
            }),
            _ => {}
        }
        let lights = lamps.iter().map(|lamp| {
            let (mut light, mut of_scene) = (Memory::new(), Memory::new());
            light.set(0xa0, lamp.position);
            light.set(0x138, lamp.radius);
            of_scene.set(0xb8, light.address());
            (of_scene, light)
        });
        let lights: Vec<_> = lights.collect();
        let addresses: Vec<_> = lights.iter().map(|(light, _)| light.address()).collect();
        let mut list = Memory::new();
        list.set(0, addresses.len() as u32);
        list.set(0x10, addresses.as_ptr());
        list.set(0x20, addresses.len() as u32);
        let bound = [thing.center.x, thing.center.y, thing.center.z, thing.radius];
        // SAFETY: the signatures of `BSLight::GetLuminanceToBound`, `AreLightsSorted` and `GetNumberofLights`, which use
        // these fields.
        unsafe {
            let distance: unsafe extern "win64" fn(*const Memory, &[f32; 4]) -> f32 = game.function(0x1_4285_c300);
            for (lamp, (light, _)) in lamps.iter().zip(&lights) {
                let (ours, theirs) = (lamp.relative_distance(thing), distance(&raw const **light, &bound));
                assert!((ours - theirs).abs() <= 1e-5 * theirs.abs().max(1.0), "{ours} and not {theirs}");
            }
            let sorted: unsafe extern "win64" fn(*const Memory, &[f32; 4]) -> bool = game.function(0x1_428b_97b0);
            assert_eq!(is_last_nearer(lamps.iter(), thing), sorted(&raw const *list, &bound));
            let count: unsafe extern "win64" fn(*const Memory) -> u32 = game.function(0x1_428b_9b90);
            assert_eq!(lamps.len() as u32, count(&raw const *list));
        }

        let (place, camera) = (random_place(&mut random), random_place(&mut random).translation);
        let (mut state, mut stored) = (Memory::new(), Memory::new());
        state.set(CAMERA, camera.extend(1.0));
        stored.set_transform(0, &place);
        let scale = place.scale;
        let mut theirs = [[0.0_f32; 16]; 3];
        // SAFETY: the signatures of `GetD3DFromNi` and `GetInverseWorldMatrix`. They find the camera in the state for
        // shaders of this thread, which is taken away again.
        unsafe {
            game.thread_local::<*const Memory>(STATE).write(&raw const *state);
            type From = unsafe extern "win64" fn(&mut [f32; 16], *const Memory, *const Vec3, f32);
            game.function::<From>(0x1_4282_05d0)(&mut theirs[0], &raw const *stored, &place.translation, scale);
            type To = unsafe extern "win64" fn(*const Memory, bool, &mut [f32; 16]);
            let inverse = game.function::<To>(0x1_41c9_4bc0);
            inverse(&raw const *stored, false, &mut theirs[1]);
            inverse(&raw const *stored, true, &mut theirs[2]);
            game.thread_local::<*const Memory>(STATE).write(std::ptr::null());
        }
        let ours = [from_thing(&place, camera), to_thing(&place), to_thing_with_bones(camera)];
        for (ours, theirs) in ours.iter().zip(theirs) {
            let theirs = Mat4::from_cols_array(&theirs);
            assert!(ours.abs_diff_eq(theirs, 2e-2), "{ours:?} and not {theirs:?} for {place:?}");
        }
    }
}

fn lamp(random: &mut Random) -> f4_render::light::Lamp {
    use f4_render::light::{Lamp, LampFeatures, LampShape};
    let Transform { translation: position, rotation, .. } = random_place(random);
    Lamp {
        position,
        rotation,
        scale: 1.0,
        radius: 1.0 + random.unit() * 900.0,
        color: Vec3::ONE,
        strength: 1.0,
        fade: 1.0,
        falloff: [0.0; 3],
        shape: LampShape::Ball,
        features: LampFeatures::empty(),
        shines_on_water: false,
        mask: None,
        shadow: None,
    }
}

/// What the game would give to the graphics card: width, height and pixels.
static PIXELS: Mutex<(u32, u32, Vec<u8>)> = Mutex::new((0, 0, Vec::new()));

/// Stands for `Renderer::CreateTextureFromBuffer`.
unsafe extern "win64" fn keep_pixels(_: usize, width: u32, height: u32, pixels: *const u8) -> usize {
    // SAFETY: the game gives it four bytes for each pixel.
    let pixels = unsafe { std::slice::from_raw_parts(pixels, (width * height * 4) as usize) };
    *PIXELS.lock().unwrap() = (width, height, pixels.to_vec());
    0
}

/// Stands for `NiTexture::CreateEmpty`.
extern "win64" fn empty_texture() -> usize {
    let mut texture = Memory::new();
    let functions: &'static _ = Box::leak(Box::new([nothing as *const c_void; 64]));
    texture.set(0, functions.as_ptr());
    texture.set(8, 100_u32);
    Box::leak(texture).address()
}

/// Red and blue the other way round.
fn swapped(pixels: &[u8]) -> Vec<u8> {
    pixels.as_chunks().0.iter().flat_map(|&[a, b, c, d]| [c, b, a, d]).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn textures_are_filled_as_by_the_game() {
    let mut game = game();
    let mut random = Random::new(7);
    let check = |game: &Game| {
        for _ in 0..60 {
            let [width, height] = [(); 2].map(|()| 1 + random.below(20));
            let grays: Vec<u32> = (0..width * height).map(|_| random.number()).collect();
            let color = random.number().to_le_bytes();
            let [red, green, blue, alpha] = color.map(u32::from);
            for (mode, ours) in [
                (0, Texture::filled(width, height, Filling::Color(color))),
                (1, Texture::filled(width, height, Filling::Noise(&mut random))),
                (2, Texture::filled(width, height, Filling::Grays(&grays))),
            ] {
                type Create =
                    unsafe extern "win64" fn(&mut usize, *const i8, u32, u32, u32, u32, u32, u32, u32, *const u32);
                let mut texture = 0;
                // SAFETY: the signature of `CreateDefaultTexture`.
                unsafe {
                    game.function::<Create>(0x1_41d2_3310)(
                        &mut texture,
                        c"new".as_ptr(),
                        width,
                        height,
                        mode,
                        red,
                        green,
                        blue,
                        alpha,
                        grays.as_ptr(),
                    );
                }
                let theirs = PIXELS.lock().unwrap();
                assert_eq!((ours.width, ours.height), (theirs.0, theirs.1));
                let is_gray = |pixels: &[u8]| pixels.as_chunks::<4>().0.iter().all(|pixel| *pixel == [pixel[0]; 4]);
                match mode {
                    // Each has dice of its own.
                    1 => assert!(is_gray(&ours.data) && is_gray(&theirs.2) && ours.data.len() == theirs.2.len()),
                    _ => assert_eq!(swapped(&ours.data), theirs.2, "mode {mode}"),
                }
            }
        }
    };
    // SAFETY: the signatures of both as far as they are used.
    unsafe {
        game.replace(0x1_41ba_5220, empty_texture as *const c_void);
        game.with_replaced(0x1_41d0_ee30, keep_pixels as *const c_void, check);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn levels_of_textures_are_those_of_the_game() {
    let game = game();
    let mut random = Random::new(8);
    for _ in 0..60 {
        let size = 1_u32 << random.below(6);
        let levels = random.below(7).min(size.ilog2());
        let grays: Vec<u32> = (0..size * size).map(|_| random.number()).collect();
        let mut texture = Texture::filled(size, size, Filling::Grays(&grays));
        // Parts of a pixel do not mix.
        texture.data.iter_mut().for_each(|part| *part = random.number() as u8);
        let mut theirs = texture.data.clone();
        theirs.resize(theirs.len() * 2 + 16, 0);
        // SAFETY: the signature of `GenerateMipmapLevels`, with room for all levels.
        unsafe {
            let make: unsafe extern "win64" fn(*mut u8, u32, u32) = game.function(0x1_4068_9440);
            make(theirs.as_mut_ptr(), size, levels);
        }
        texture.add_levels(levels);
        assert_eq!(texture.levels, levels + 1);
        assert_eq!(texture.data, theirs[..texture.data.len()]);
    }
}

const FORMATS: [(Format, u8); 7] = [
    (Format::R8, 61),
    (Format::Bc1, 71),
    (Format::Bc2, 74),
    (Format::Bc3, 77),
    (Format::Bc5, 83),
    (Format::Bgra8, 87),
    (Format::Bc7, 98),
];

/// Sides of the texture on the graphics card that [`about`] speaks of.
static ABOUT: Mutex<[u32; 4]> = Mutex::new([0; 4]);

/// Stands for `ID3D11Texture2D::GetDesc`.
unsafe extern "win64" fn about(_: usize, result: *mut [u32; 4]) {
    // SAFETY: width, height, levels and sides come first.
    unsafe { result.write(*ABOUT.lock().unwrap()) };
}

/// Stands for `ID3D11View::GetResource`, which gives the object itself here.
unsafe extern "win64" fn itself(view: usize, result: *mut usize) {
    // SAFETY: there is a place for an address.
    unsafe { result.write(view) };
}

#[test]
#[ignore = "needs the game's executable"]
fn sizes_of_textures_are_those_of_the_game() {
    let game = game();
    let mut random = Random::new(9);
    let mut functions = [nothing as *const c_void; 64];
    functions[7] = itself as *const c_void;
    functions[10] = about as *const c_void;
    let on_card = [functions.as_ptr()];
    for _ in 0..300 {
        let (format, number) = FORMATS[random.below(7) as usize];
        let [width, height] = [(); 2].map(|()| 1 << random.below(10));
        let (levels, sides) = (1 + random.below(10), [1, 6][random.below(2) as usize]);
        let level = |level: u32| format.size((width >> level).max(1), (height >> level).max(1));
        let size: usize = (0..levels).map(level).sum();
        let texture = Texture { width, height, levels, sides, format, data: vec![0; size * sides as usize] };
        *ABOUT.lock().unwrap() = [width, height, levels, sides];
        let mut theirs = Memory::new();
        theirs.set(0, on_card.as_ptr());
        theirs.set(8, on_card.as_ptr());
        theirs.set(0x28, [height as u16, width as u16]);
        theirs.set(0x2c, [levels as u8, number]);
        let mut found = [0_u32; 4];
        // SAFETY: the signatures of `GetTextureDimensions` and `GetTextureDataSize`, and of its other name. What they ask
        // of the graphics card are the functions above.
        unsafe {
            let [width, height, levels, sides] = &mut found;
            type Ask = unsafe extern "win64" fn(usize, *const Memory, &mut u32, &mut u32, &mut u32, &mut u32);
            game.function::<Ask>(0x1_41d0_f5a0)(0, &raw const *theirs, width, height, levels, sides);
            for address in [0x1_41d0_f680, 0x1_41d0_f7e0] {
                let ask: unsafe extern "win64" fn(usize, *const Memory) -> u32 = game.function(address);
                assert_eq!(texture.size_from(0) as u32, ask(0, &raw const *theirs), "{format:?}, {found:?}");
            }
        }
        assert_eq!([texture.width, texture.height, texture.levels, texture.sides], found);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn textures_are_put_over_others_as_by_the_game() {
    /// `DirectX::Image`.
    #[repr(C)]
    struct Image {
        width: usize,
        height: usize,
        format: u32,
        row: usize,
        slice: usize,
        pixels: *mut u8,
    }
    let game = game();
    let mut random = Random::new(10);
    let mut pasted = 0;
    for _ in 0..300 {
        let mut new = |size: u32| {
            let [width, height] = [(); 2].map(|()| 1 + random.below(size));
            Texture::filled(width, height, Filling::Noise(&mut random))
        };
        let (mut whole, part) = (new(16), new(8));
        let mut theirs = whole.data.clone();
        let image = |texture: &Texture, pixels: *mut u8| {
            let (width, height) = (texture.width as usize, texture.height as usize);
            Image { width, height, format: 87, row: width * 4, slice: width * height * 4, pixels }
        };
        let mut pixels = part.data.clone();
        let images = [image(&part, pixels.as_mut_ptr()), image(&whole, theirs.as_mut_ptr())];
        let [x, y] = [(); 2].map(|()| random.below(12));
        let area = [0, 0, part.width as usize, part.height as usize];
        // SAFETY: the signature of `DirectX::CopyRectangle`, which `CopyTexturesOffline` uses for each texture.
        let result = unsafe {
            type Copy = unsafe extern "win64" fn(&Image, &[usize; 4], &Image, u32, usize, usize) -> i32;
            game.function::<Copy>(0x1_41d4_6da0)(&images[0], &area, &images[1], 0x10_0000, x as usize, y as usize)
        };
        let has_fit = whole.paste(&part, x, y);
        assert_eq!(has_fit, result == 0);
        assert_eq!(whole.data, theirs);
        pasted += u32::from(has_fit);
    }
    assert!(pasted > 20);
}

type NamedFile = (String, Vec<u8>);

/// The files that the game writes, by their names, and what it reads from the one with a cache.
static FILES: Mutex<(Vec<NamedFile>, usize)> = Mutex::new((Vec::new(), 0));
const CACHE: usize = 1;
const SOURCE: usize = 2;

unsafe extern "win64" fn create_file(name: *const u8, access: u32) -> usize {
    const WRITE: u32 = 0x4000_0000;
    // SAFETY: the game gives it a name.
    let name = unsafe { text(name) };
    let mut files = FILES.lock().unwrap();
    if access == WRITE {
        files.0.push((name, Vec::new()));
        return CACHE;
    }
    if name.contains("ShaderCache") { CACHE } else { SOURCE }
}

unsafe extern "win64" fn write_file(_: usize, bytes: *const u8, count: u32, _: *mut u32) -> i32 {
    // SAFETY: the game gives it that many bytes.
    let bytes = unsafe { std::slice::from_raw_parts(bytes, count as usize) };
    FILES.lock().unwrap().0.last_mut().unwrap().1.extend(bytes);
    1
}

unsafe extern "win64" fn read_file(_: usize, to: *mut u8, count: u32, done: *mut u32) -> i32 {
    let mut files = FILES.lock().unwrap();
    let (files, place) = &mut *files;
    let file = &files.last().unwrap().1;
    let count = (count as usize).min(file.len() - *place);
    // SAFETY: the game has room for what it asks for.
    unsafe {
        to.copy_from(file[*place..].as_ptr(), count);
        done.write(count as u32);
    }
    *place += count;
    1
}

unsafe extern "win64" fn about_file(file: usize, about: *mut usize) -> i32 {
    // SAFETY: there is room for more than this.
    unsafe { about.write(file) };
    1
}

/// Whether the source is newer, which is 1.
static IS_NEWER: Mutex<bool> = Mutex::new(false);

extern "win64" fn compare_times() -> i32 {
    i32::from(*IS_NEWER.lock().unwrap())
}

extern "win64" fn room_for_shader() -> usize {
    Box::leak(Memory::new()).address()
}

extern "win64" fn one() -> i32 {
    1
}

#[test]
#[ignore = "needs the game's executable"]
fn shaders_are_kept_in_files_as_by_the_game() {
    const IS_ON: usize = 0x1_4384_f890;
    const DEVICE: usize = 0x1_4609_bf88;
    /// What the game imports for files, and what stands for it here.
    const IMPORTS: [(usize, *const c_void); 7] = [
        (0x1_42c1_73b8, create_file as *const c_void),
        (0x1_42c1_7470, write_file as *const c_void),
        (0x1_42c1_73d8, read_file as *const c_void),
        (0x1_42c1_7508, one as *const c_void),
        (0x1_42c1_7300, about_file as *const c_void),
        (0x1_42c1_7580, compare_times as *const c_void),
        (0x1_42c1_7580, compare_times as *const c_void),
    ];
    const STAGES: [(Stage, usize, usize); 4] = [
        (Stage::Vertex, 0x1_41d1_9910, 0x1_41d1_9af0),
        (Stage::Hull, 0x1_41d1_9f60, 0x1_41d1_a050),
        (Stage::Domain, 0x1_41d1_a4c0, 0x1_41d1_a5b0),
        (Stage::Compute, 0x1_41d1_aa10, 0x1_41d1_ab10),
    ];
    let mut game = game();
    let mut random = Random::new(11);
    let functions = [nothing as *const c_void; 128];
    let device = [functions.as_ptr()];
    // SAFETY: the places of what the game imports, of the setting `bShaderCache` and of the device. All are put back at the
    // end, but for the room for shaders, which the game takes from a list that it makes when it starts.
    let before = unsafe {
        game.replace(0x1_41d1_68a0, room_for_shader as *const c_void);
        let before = IMPORTS.map(|(place, function)| (place, (place as *mut *const c_void).replace(function)));
        game.global::<bool>(IS_ON).write(true);
        game.global::<*const *const *const c_void>(DEVICE).write(device.as_ptr());
        before
    };
    let game = &*game;
    type Write = unsafe extern "win64" fn(*const i8, u32, *const Memory, usize);
    type Read = unsafe extern "win64" fn(*const i8, *const i8, u32) -> *const Memory;
    let read = |address: usize| {
        FILES.lock().unwrap().1 = 0;
        // SAFETY: the signature of `CreateVertexShaderFromCache` and the others.
        unsafe { game.function::<Read>(address)(c"Lighting.hlsl".as_ptr(), c"Lighting".as_ptr(), 0x1a2b) }
    };
    for _ in 0..20 {
        let code: Vec<u8> = (0..random.below(300)).map(|_| random.number() as u8).collect();
        let constants = [(); 32].map(|()| [0xff, random.number() as u8][random.below(2) as usize]);
        let buffers = [random.below(256) as u8, random.below(256) as u8, random.below(256) as u8, 0];
        let shader =
            Shader { number: 0x1a2b, input: u64::from(random.number()) << 20, constants, buffers, code: &code };
        for (stage, write, load) in STAGES {
            let mut theirs = Memory::new();
            theirs.set(0, shader.number);
            theirs.set(0x10, code.len() as u32);
            for (number, size) in buffers.iter().take(3).enumerate() {
                theirs.set(0x20 + number * 0x18, u32::from(*size));
            }
            theirs.set(0x60, shader.input);
            theirs.set(0x68, constants);
            code.iter().enumerate().for_each(|(place, byte)| theirs.set(0x88 + place, *byte));
            // SAFETY: the signature of `CreateShaderCache`, and a shader with its program behind it.
            unsafe { game.function::<Write>(write)(c"Lighting".as_ptr(), 0x1a2b, &raw const *theirs, 0) };
            let (name, file) = FILES.lock().unwrap().0.last().cloned().unwrap();
            assert_eq!(stage.file("Lighting", 0x1a2b), name);
            assert_eq!(shader.write(stage), file);
            assert_eq!(Shader::read_file(&file, stage), Some(shader));
            *IS_NEWER.lock().unwrap() = false;
            // SAFETY: what the game has read has the size of a shader at least.
            let found = unsafe { &*read(load) };
            assert_eq!((found.get::<u32>(0), found.get::<[u8; 32]>(0x68)), (shader.number, constants), "{stage:?}");
            // It reads nothing from a file that is cut off, nor from one that is older than its source.
            FILES.lock().unwrap().0.last_mut().unwrap().1.pop();
            assert!(read(load).is_null());
            *IS_NEWER.lock().unwrap() = true;
            assert!(read(load).is_null());

            // SAFETY: the signature of `IsShaderConstantUsed`.
            unsafe {
                let ask: unsafe extern "win64" fn(usize, *const Memory, u32) -> bool = game.function(0x1_428c_9000);
                (0..32).for_each(|constant| {
                    assert_eq!(shader.uses(constant), ask(0, &raw const *theirs, constant as u32));
                });
            }
        }
        pixels(game, Shader { input: 0, ..shader }, &read);
    }
    // SAFETY: as above.
    unsafe {
        before.iter().rev().for_each(|&(place, function)| (place as *mut *const c_void).write(function));
        game.global::<bool>(IS_ON).write(false);
        game.global::<usize>(DEVICE).write(0);
    }
}

/// The program that [`pixels`] is about.
static CODE: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Stand for the functions of an `ID3D10Blob`.
extern "win64" fn code_start() -> usize {
    CODE.lock().unwrap().as_ptr() as usize
}

extern "win64" fn code_size() -> usize {
    CODE.lock().unwrap().len()
}

/// Shaders for pixels have another form.
fn pixels(game: &Game, shader: Shader, read: &impl Fn(usize) -> *const Memory) {
    *CODE.lock().unwrap() = shader.code.to_vec();
    let functions = [nothing as *const c_void, nothing as _, nothing as _, code_start as _, code_size as _];
    let blob = [functions.as_ptr()];
    let mut theirs = Memory::new();
    theirs.set(0, shader.number);
    for (number, size) in shader.buffers.iter().take(3).enumerate() {
        theirs.set(0x18 + number * 0x18, u32::from(*size));
    }
    theirs.set(0x58, shader.constants);
    type Write = unsafe extern "win64" fn(*const i8, u32, *const Memory, *const *const *const c_void);
    // SAFETY: the signature of `CreateShaderCache` for pixels.
    unsafe {
        game.function::<Write>(0x1_41d1_afc0)(c"Lighting".as_ptr(), 0x1a2b, &raw const *theirs, blob.as_ptr());
    }
    let (name, file) = FILES.lock().unwrap().0.last().cloned().unwrap();
    assert_eq!(Stage::Pixel.file("Lighting", 0x1a2b), name);
    assert_eq!(shader.write(Stage::Pixel), file);
    *IS_NEWER.lock().unwrap() = false;
    let found = read(0x1_41d1_b160).cast::<u8>();
    // SAFETY: a shader for pixels has its number at the start and its constants here.
    unsafe {
        assert_eq!(found.cast::<u32>().read(), shader.number);
        assert_eq!(found.add(0x58).cast::<[u8; 32]>().read(), shader.constants);
    }
}
