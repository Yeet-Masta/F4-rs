//! What the shaders for flesh and torn skin are told, compared with the game.

use std::{ffi::c_void, ptr, sync::Mutex};

use f4_core::{
    maths::{Frustum, Transform},
    random::Random,
};
use f4_formats::{
    material::Surface,
    shader::{Shader, read_shaders},
};
use f4_oracle::{
    data::check_archived,
    game::{Game, game},
    shading::{Level, Memory, NOTHING, SIZE, constants, is_close, nothing},
};
use f4_render::{
    Features, View,
    geometry_pass::Technique,
    limb_cut::{Axes, Blade, End, Section, Wound, cuff_corners, cuff_pixels, flesh_pixels},
    mesh::Pose,
    surface::Look,
};
use glam::{Mat3, Quat, Vec3};

/// The constants that the game has for all ends, by their numbers.
mod number {
    /// A place in the plane, and then how wide the picture of the flesh is, or how finely it is divided.
    pub const PLACE: usize = 9;
    /// The direction of the plane, and how far the flesh stands out.
    pub const DIRECTION: usize = 11;
    pub const BINORMAL: usize = 12;
    pub const TANGENT: usize = 13;
    pub const CENTER: usize = 14;
}

/// Somewhere that a thing can be.
fn any_place(random: &mut Random, distance: f32) -> Transform {
    let turn = [(); 4].map(|()| random.between(-1.0, 1.0));
    Transform {
        rotation: Mat3::from_quat(Quat::from_array(turn).normalize()),
        translation: Vec3::from([(); 3].map(|()| random.between(-distance, distance))),
        scale: random.between(0.5, 2.0),
    }
}

/// What the game knows about the end of a limb: the bone in the world, where the shape is in the skeleton at rest, and
/// the end with its cut.
struct Known<'a> {
    bone: Transform,
    origin: Transform,
    wound: &'a Wound,
    end: End,
    tessellation: f32,
    view: &'a View,
}

/// A buffer for constants as the game's `ConstantGroup` has it.
#[repr(C)]
struct Group {
    buffer: usize,
    numbers: *mut f32,
}

static GROUPS: Mutex<[usize; 2]> = Mutex::new([0; 2]);

/// Stand for `BSGraphics::Renderer::GetShaderConstantGroup` of the shaders that divide triangles.
extern "win64" fn hull_group() -> usize {
    GROUPS.lock().unwrap()[0]
}

extern "win64" fn domain_group() -> usize {
    GROUPS.lock().unwrap()[1]
}

/// The extra data of the shape, which has the cut.
static CUT: Mutex<usize> = Mutex::new(0);

/// Stands for `NiObjectNET::GetExtraData`.
extern "win64" fn cut_data() -> usize {
    *CUT.lock().unwrap()
}

/// What `BSDFPrePassShader::SetupGeometry` writes for the shaders of each stage: corners, pixels, and the two that
/// divide triangles. The latter two are as if a shader used all numbers, each with four places.
fn original(game: &mut Game, shader: &Shader<'_>, technique: Technique, known: &Known<'_>) -> [Vec<f32>; 4] {
    const SHAPE: usize = 0x1_42e1_6ae8;
    const SCENE: usize = 0x1_4672_1b70;
    const HULL_SHADER: usize = 0x1_4673_2e18;
    const DOMAIN_SHADER: usize = 0x1_4673_2e20;
    const LIGHTING_PROPERTY: usize = 0x1_4308_59f8;
    /// Where the state of the renderer has the place of the camera, and its directions.
    const CAMERA: usize = 0x2220;
    const VIEW: usize = 0x2290;

    let Known { bone, origin, wound, end, tessellation, view } = known;
    let mut node = Memory::new();
    node.set_transform(0x70, bone);
    let mut skin = Memory::new();
    skin.set_transform(0x60, origin);
    // A `BSDismember::Blade`.
    let mut blade = Memory::new();
    blade.set_transform(0, &(wound.fitted * origin.inverse()));
    blade.set_transform(0x40, origin);
    blade.set(0x80, wound.blade.place.to_array());
    blade.set(0x8c, origin.point(wound.section.center).to_array());
    blade.set(0x98, wound.blade.to_body.to_array());
    blade.set(0xa4, wound.blade.bone.y_axis.to_array());
    blade.set(0xb0, wound.blade.bone.z_axis.to_array());
    blade.set(0xc0, node.address());
    blade.set(0xc8, [wound.section.width, wound.depth, *tessellation]);
    blade.set(0xd4, *end == End::Limb);
    let mut extra = Memory::new();
    extra.set(0x18, blade.address());
    extra.set(0x28, 1_u32);

    let functions = [nothing as *const c_void; 8];
    let mut material = Memory::new();
    material.set(0, functions.as_ptr());
    let emissive = Vec3::ZERO;
    let mut property = Memory::new();
    property.set(0, LIGHTING_PROPERTY);
    property.set(0x58, material.address());
    property.set(0xb8, &raw const emissive);
    property.set(0xc8, 1.0_f32);
    let mut geometry = Memory::new();
    geometry.set(0, SHAPE);
    geometry.set(0x138, property.address());
    geometry.set(0x140, skin.address());
    geometry.set(0x158, 8_u8);
    let mut pass = Memory::new();
    pass.set(0x10, property.address());
    pass.set(0x18, geometry.address());
    pass.set(0x48, technique.bits());
    let scene = Memory::new();
    let mut state = Memory::new();
    state.set(CAMERA, view.position.extend(0.0));
    // The game multiplies rows with it, and so has our columns as its rows.
    state.set(VIEW, view.view.to_cols_array());

    let mut numbers = [(); 2].map(|()| vec![NOTHING; SIZE]);
    let groups = numbers.each_mut().map(|numbers| Group { buffer: 0, numbers: numbers.as_mut_ptr() });
    let mut dividing = Memory::new();
    dividing.set(0x68, std::array::from_fn::<u8, 32, _>(|number| number as u8 * 4));
    *GROUPS.lock().unwrap() = groups.each_ref().map(|group| ptr::from_ref(group) as usize);
    *CUT.lock().unwrap() = extra.address();
    // SAFETY: the signatures of those that they stand for, as none of ours reads its arguments. The types of the
    // globals. `BSDFPrePassShader::SetupGeometry`, and the objects have all that it reads.
    let [corners, pixels] = unsafe {
        game.replace(0x1_4286_83e0, hull_group as *const c_void);
        game.replace(0x1_4286_8320, domain_group as *const c_void);
        game.global::<*const Memory>(SCENE).write(&raw const *scene);
        for address in [HULL_SHADER, DOMAIN_SHADER] {
            game.global::<*const Memory>(address).write(&raw const *dividing);
        }
        let constants = game.with_replaced(0x1_41b9_7a10, cut_data as *const c_void, |game| {
            constants(game, (0x1_4286_3c20, Level::Geometry), shader, technique.bits(), &pass, state)
        });
        for address in [SCENE, HULL_SHADER, DOMAIN_SHADER] {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        constants
    };
    let [hull, domain] = numbers;
    [corners, pixels, hull, domain]
}

/// Whether numbers that we have in the world are those that the game has for its camera.
fn is_near(ours: Vec3, theirs: &[f32]) -> bool {
    ours.abs_diff_eq(Vec3::from_slice(&theirs[..3]), 2e-3)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn ends_are_told_the_same() {
    const COLORS: usize = 8;
    let package = Mutex::new(Vec::new());
    check_archived(".fxp", |_, contents| {
        *package.lock().unwrap() = contents;
        Ok(())
    });
    let package = package.into_inner().unwrap();
    let groups = read_shaders(&package).unwrap();
    let group = &groups[COLORS];
    let find = |shaders: &[Shader<'_>], number| shaders.iter().position(|shader| shader.number == number);
    let look = Look::new(Features::SKINNED, &Surface::read(b"{}").unwrap());
    let base = Technique::TEXTURE | Technique::SKINNED | Technique::NORMALS | Technique::TANGENTS | Technique::EYE;
    let flesh = base | Technique::DISMEMBERMENT | Technique::DISPLACED;
    let cuff = base | Technique::MEAT_CUFF | Technique::BLEND;
    let of_flesh = &group.pixel[find(&group.pixel, flesh.pixel_shader()).unwrap()];
    let of_cuff = &group.pixel[find(&group.pixel, cuff.pixel_shader()).unwrap()];
    let corners_of_cuff = &group.vertex[find(&group.vertex, cuff.vertex_shader()).unwrap()];

    let mut random = Random::new(3);
    let mut game = game();
    for count in 0..2000 {
        let [bone, origin, fitted] = [1000.0, 50.0, 50.0].map(|distance| any_place(&mut random, distance));
        let mut small = |size: f32| Vec3::from([(); 3].map(|()| random.between(-size, size)));
        let rest = origin * fitted.inverse();
        let blade =
            Blade { place: rest.point(Vec3::X * 7.0), to_body: rest.rotation * Vec3::NEG_X, bone: rest.rotation };
        let blade = blade.in_shape(&origin);
        let center = blade.place + small(5.0);
        let wound = Wound { bone: 0, fitted, blade, section: Section { center, width: 9.0 }, depth: 3.0 };
        let camera = Transform { scale: 1.0, ..any_place(&mut random, 1000.0) };
        let view = View::new(
            &camera,
            &Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 1.0, far: 1000.0, orthographic: false },
        );
        let end = if count % 2 == 0 { End::Body } else { End::Limb };
        let known = Known { bone, origin, wound: &wound, end, tessellation: 16.0, view: &view };
        let shape = bone * fitted;
        let axes = Axes::new(&wound, Pose { place: &shape, bones: &[shape] });

        let [_, pixels, hull, domain] = original(&mut game, of_flesh, flesh, &known);
        let constant = |numbers: &[f32], number: usize| numbers[number * 4..number * 4 + 4].to_vec();
        let from_camera = |place: Vec3| place - view.position;
        // Shaders get the direction into the end.
        let [into, ..] = [-axes.outward(end)];
        assert!(is_near(from_camera(shape.point(blade.place)), &constant(&domain, number::PLACE)), "{count}");
        assert_eq!(constant(&domain, number::PLACE)[3], wound.section.width);
        assert_eq!(constant(&hull, number::PLACE)[3], known.tessellation);
        for numbers in [&hull, &domain] {
            assert!(is_near(from_camera(axes.center), &constant(numbers, number::CENTER)), "{count}: {axes:?}");
            assert!(is_near(into, &constant(numbers, number::DIRECTION)), "{count}: {axes:?}");
            assert_eq!(constant(numbers, number::DIRECTION)[3], wound.depth);
        }
        assert!(is_near(axes.binormal, &constant(&domain, number::BINORMAL)), "{count}: {axes:?}");
        assert!(is_near(axes.tangent, &constant(&domain, number::TANGENT)), "{count}: {axes:?}");
        let ours = flesh_pixels(of_flesh, flesh, &look, (&axes, end), &view);
        compare(of_flesh, &ours, &pixels, &[13]);

        let [_, pixels, ..] = original(&mut game, of_cuff, cuff, &known);
        let ours = cuff_pixels(of_cuff, cuff, &look, &axes);
        compare(of_cuff, &ours, &pixels, &[14, 15]);
        let [corners, ..] = original(&mut game, corners_of_cuff, cuff, &known);
        let ours = cuff_corners(corners_of_cuff, end, [&shape; 2]);
        // Only which end it is. The direction before it is for shaders that are not there.
        let place = usize::from(corners_of_cuff.constants[10]) + 3;
        assert_eq!(ours[place], corners[place]);
    }
}

/// Compares some constants of a shader by their numbers.
fn compare(shader: &Shader<'_>, ours: &[f32], theirs: &[f32], numbers: &[usize]) {
    for &number in numbers {
        let start = usize::from(shader.constants[number]);
        let count = if number == 13 { 16 } else { 3 };
        for place in start..start + count {
            assert!(is_close(ours[place], theirs[place]), "{number} at {place}: {} and {}", ours[place], theirs[place]);
        }
    }
}
