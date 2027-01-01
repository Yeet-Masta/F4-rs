//! What is in the sky.

use std::{ffi::c_void, ptr};

use f4_core::maths::Transform;
use f4_formats::shader::Shader;
use f4_oracle::{
    game::{Game, game},
    shading::{Level, Memory, SIZE, constants, is_close, nothing},
};
use f4_render::{
    View,
    sky_pass::{self, Kind, Look},
};
use glam::{Vec2, Vec4};
use proptest::prelude::*;

use crate::scene::{functions, original_state, place, view};

/// The numbers that the game's properties have for things in the sky.
fn number(kind: Kind) -> u32 {
    match kind {
        Kind::Dome => 2,
        Kind::Stars => 5,
        Kind::Sun => 0,
        Kind::Clouds => 3,
        Kind::Glare => 1,
    }
}

const KINDS: [Kind; 5] = [Kind::Dome, Kind::Stars, Kind::Sun, Kind::Clouds, Kind::Glare];

/// The property that the game makes for something in the sky.
fn original_property(game: &Game, look: &Look) -> Box<Memory> {
    let mut property = Memory::new();
    // SAFETY: the signature of the constructor of `BSSkyShaderProperty`, which is smaller than the block.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x14287c260)(&raw mut *property);
    }
    property.set(0x70, look.colors[0]);
    property.set(0xa8, number(look.kind));
    property
}

/// What `BSSkyShader::SetupGeometry` writes for corners and for pixels, and how it mixes at the end.
fn original(game: &Game, shader: &Shader, look: &Look, place: &Transform, view: &View) -> [Vec<f32>; 2] {
    const ACCUMULATOR: usize = 0x1467_21ab0;
    const IMAGE_SPACE: usize = 0x1467_220e8;
    const DOME_COLORS: usize = 0x1467_329d8;
    const OFFSETS: usize = 0x1467_32a10;
    const SET_UP_GEOMETRY: usize = 0x14287b130;
    let [mut geometry, mut pass, mut image_space, mut accumulator, image] = [(); 5].map(|()| Memory::new());
    let mut texture = Memory::new();
    texture.set(0x38, image.address());
    let mut property = original_property(game, look);
    property.set(0x80, texture.address());
    geometry.set(0, functions());
    geometry.set_transform(0x70, place);
    accumulator.set(0x570, view.position);
    image_space.set(0x9c, look.image_strength);
    pass.set(0x10, property.address());
    pass.set(0x18, geometry.address());
    // SAFETY: the types of the globals, and the function reads nothing that is not set. The test holds the game's lock.
    unsafe {
        game.global::<[Vec4; 3]>(DOME_COLORS).write_unaligned(look.colors);
        game.global::<Vec2>(OFFSETS).write(look.offset);
        game.global::<*const Memory>(ACCUMULATOR).write(&raw const *accumulator);
        game.global::<*const Memory>(IMAGE_SPACE).write(&raw const *image_space);
        let constants =
            constants(game, (SET_UP_GEOMETRY, Level::Geometry), shader, look.kind as u32, &pass, original_state(view));
        for address in [ACCUMULATOR, IMAGE_SPACE] {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        // The property lets go of it, which is not the game's.
        property.set(0x80, 0_usize);
        constants
    }
}

prop_compose! {
    fn look()(
        kind in prop::sample::select(&KINDS[..]),
        colors in prop::array::uniform3(prop::array::uniform4(0.0_f32..1.0)),
        offset in prop::array::uniform2(-5.0_f32..5.0),
        image_strength in 0.0_f32..5.0,
    ) -> Look {
        let [first, second, third] = colors.map(Vec4::from);
        // Only the sky itself has three.
        let colors = if kind == Kind::Dome { [first, second, third] } else { [first, Vec4::ZERO, Vec4::ZERO] };
        // And only clouds move.
        let offset = if kind == Kind::Clouds { offset.into() } else { Vec2::ZERO };
        Look { kind, colors, offset, image_strength }
    }
}

/// A shader that uses all constants, or none for where textures move.
fn shader() -> impl Strategy<Value = Shader<'static>> {
    any::<bool>().prop_map(|moves| {
        const SIZES: [u8; 6] = [16, 12, 12, 4, 4, 12];
        const OFFSET: usize = 4;
        let mut constants = [0xff; 32];
        let mut place = 0;
        for (number, size) in SIZES.into_iter().enumerate() {
            if moves || number != OFFSET {
                constants[number] = place;
                place += size;
            }
        }
        Shader { number: 0, input: 0, constants, buffers: [0, (SIZE / 4) as u8, (SIZE / 4) as u8, 0], code: &[] }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn constants_match(look in look(), shader in shader(), place in place(), view in view()) {
        /// Where the whole picture was before this frame, which has no part in what one sees.
        const BEFORE: usize = 5;
        /// How much the second and third color hide, which shaders do not read.
        const UNREAD: [usize; 2] = [7, 11];
        const COLORS: usize = 2;
        let seen = Transform { translation: view.position + place.translation, ..place };
        let theirs = original(&game(), &shader, &look, &seen, &view);
        let ours = sky_pass::constants([&shader; 2], &look, &place, &view);
        let end = usize::from(shader.constants[BEFORE]);
        let colors = usize::from(shader.constants[COLORS]);
        for (stage, (ours, theirs)) in ours.into_iter().zip(theirs).enumerate() {
            for (place, (ours, theirs)) in ours.into_iter().zip(theirs).enumerate().take(end) {
                if stage == 0 && UNREAD.iter().any(|unread| colors + unread == place) {
                    continue;
                }
                // The numbers of places far from the middle of the world are less precise.
                prop_assert!(is_close(ours, theirs) || (ours - theirs).abs() < 2e-3, "{stage} {place}: {ours} {theirs}");
            }
        }
    }
}

/// Stands for `RenderPassArray::Add`, which gets the number of the shader last.
unsafe extern "win64" fn add_pass(
    list: *const *mut Memory,
    _shader: *const c_void,
    _property: *const c_void,
    _geometry: *const c_void,
    technique: u32,
) -> *mut Memory {
    // SAFETY: the game calls this with the list in the property, which has our pass.
    unsafe {
        (**list).set(0x48, technique);
        *list
    }
}

/// Stands for `BSShader::BeginTechnique`, which takes the shaders for a number. They are there.
unsafe extern "win64" fn begin() -> bool {
    true
}

#[test]
#[ignore = "needs the game's executable"]
fn shaders_and_their_states_match() {
    const STATE: usize = 0xb20;
    const DEPTH: usize = 0x1b70 + 0xa8;
    const BLEND: usize = 0x1b70 + 0xc8;
    const OPAQUE: u32 = 0;
    const STANDARD: u32 = 1;
    const ADDITIVE: u32 = 2;
    /// Nothing that was drawn before hides it, or what is nearer does.
    const ALWAYS: u32 = 0;
    const BEHIND: u32 = 1;
    for kind in KINDS {
        let mut game = game();
        let look = Look { kind, colors: [Vec4::ONE; 3], offset: Vec2::ZERO, image_strength: 1.0 };
        let mut property = original_property(&game, &look);
        let [mut pass, mut geometry, mut state, this] = [(); 4].map(|()| Memory::new());
        property.set(0x2c, i32::MAX);
        property.set(0x38, pass.address());
        geometry.set(0, functions());
        // No mode has this number.
        state.set(BLEND, 99);
        // SAFETY: the signatures of `GetRenderPasses` and `SetupTechnique`, and the objects have all that they read.
        let technique: u32 = unsafe {
            game.replace(0x1427bba60, nothing as *const c_void);
            game.replace(0x1427bbb70, add_pass as *const c_void);
            game.replace(0x142891db0, begin as *const c_void);
            let get_passes: unsafe extern "win64" fn(*mut Memory, *const Memory, u32, *const Memory) -> *const c_void =
                game.function(0x14287c400);
            get_passes(&raw mut *property, &raw const *geometry, 0, ptr::null());
            let technique = pass.get(0x48);
            game.thread_local::<*const Memory>(STATE).write(&raw const *state);
            let set_up: unsafe extern "win64" fn(*const Memory, u32) -> bool = game.function(0x14287add0);
            set_up(&raw const *this, technique);
            game.thread_local::<*const Memory>(STATE).write(ptr::null());
            technique
        };
        assert_eq!(technique, kind as u32);
        pass.set(0x48, 0);
        let expected = match kind {
            Kind::Dome => (BEHIND, OPAQUE),
            Kind::Stars => (BEHIND, ADDITIVE),
            // The sun gets another later.
            Kind::Sun | Kind::Clouds => (BEHIND, STANDARD),
            Kind::Glare => (ALWAYS, ADDITIVE),
        };
        assert_eq!((state.get::<u32>(DEPTH), state.get::<u32>(BLEND)), expected, "{kind:?}");
    }
}
