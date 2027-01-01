//! Where the images for shadows of the sun are, and what its shader knows about them.

use f4_core::maths::Frustum;
use f4_oracle::shading::NOTHING;
use f4_render::light::SunPart;

use super::*;

/// How the camera that takes the picture stands, and what it sees.
type Camera = (Transform, Frustum);

/// How many pixels wide the images are.
const IMAGE: u32 = 2048;
/// How near to the camera the first image ends, and how much both overlap.
const PARTS: [f32; 2] = [800.0, 100.0];

/// What `BSShadowDirectionalLight::UpdateCamerasI` computes, and what the pass for the sun then sets for pixels.
fn original(game: &Game, shader: &Shader, (place, sees): &Camera, sun: &Sun) -> ([SunPart; 2], Vec<f32>) {
    const IMAGE_SIZE: usize = 0x1438_509b0 + 6 * 0x18;
    const DISTANCE: usize = 0x1467_333dc;
    const OVERLAP: usize = 0x1467_333e4;
    const ACCUMULATOR: usize = 0x1467_21ab0;
    const CAMERA: usize = 0x1467_21fc8;
    const IMAGE_SPACE: usize = 0x1467_220e8;
    let [mut light, mut camera, mut accumulator, mut image_space, mut geometry, mut pass] =
        [(); 6].map(|()| Memory::new());
    light.set(0x12c, sun.color);
    light.set(0x144, sun.strength);
    light.set(0x170, sun.direction);
    light.set(0x70, sun.direction);
    camera.set_transform(0x70, place);
    camera.set(0x160, [sees.left, sees.right, sees.top, sees.bottom, sees.near, sees.far]);
    accumulator.set(0x10, camera.address());
    image_space.set(0x98, sun.image_strength);
    let functions = [nothing as *const c_void; 80];
    geometry.set(0, functions.as_ptr());
    // The game's own object, with cameras of its own. It stays, as nothing else would end it.
    let shadows = Box::leak(Memory::new());
    let lights = [shadows.address()];
    pass.set(0x18, geometry.address());
    pass.set(0x30, lights.as_ptr());
    pass.set(0x48, SHADER);
    pass.set(0x50, 1_u8);
    let view = View::new(place, sees);
    let mut state = Memory::new();
    let axes: [_; 4] = std::array::from_fn(|axis| view.view.col(axis));
    state.set(0x1b70 + 0x720, axes);
    state.set(0x1b70 + 0x7a0, axes);
    state.set(0x1b70 + 0x6b0, view.position);
    let objects = [(ACCUMULATOR, &accumulator), (CAMERA, &camera), (IMAGE_SPACE, &image_space)];

    // SAFETY: the types of the globals and of the functions. The constructor makes all of the object, and the others read
    // nothing else that is not set. The test holds the game's lock.
    unsafe {
        game.global::<[u32; 2]>(IMAGE_SIZE).write([IMAGE; 2]);
        game.global::<f32>(DISTANCE).write(3000.0);
        game.global::<f32>(OVERLAP).write(PARTS[1]);
        let construct: unsafe extern "win64" fn(*mut Memory, u32) = game.function(0x1428_ca1b0);
        construct(shadows, 2);
        shadows.set(0xb8, light.address());
        // Nothing of the way that the sun went before.
        let direction = sun.direction.extend(0.0);
        shadows.set(0x200, [direction, direction]);
        shadows.set(0x220, 1.0_f32);
        let update: unsafe extern "win64" fn(*mut Memory, *const Memory) -> bool = game.function(0x1428_cacc0);
        assert!(update(shadows, &raw const *camera), "there are no shadows");
        let maps = shadows.get::<usize>(0x198);
        let parts = [maps, maps + 0xf0].map(|map| project(game, shadows, map));
        for (address, object) in objects {
            game.global::<*const Memory>(address).write(&raw const **object);
        }
        let [_, lit] = constants(game, (0x1428c0780, Level::Geometry), shader, SHADER, &pass, state);
        for (address, _) in objects {
            game.global::<*const Memory>(address).write(ptr::null());
        }
        (parts, lit)
    }
}

/// The shader for the sun with shadows.
const SHADER: u32 = 0x122_0202;

/// Stands for `NiTAbstractPoolAllocator::Allocate`, whose pool does not exist. The items are never given back.
extern "win64" fn list_item() -> *mut [usize; 3] {
    Box::leak(Box::default())
}

/// Ends the work on an image as `BSShadowLight::RenderShadowMap` does. Returns what its camera shows.
///
/// # Safety
///
/// `map` has to be the data for an image, as `UpdateCamerasI` leaves it.
unsafe fn project(game: &Game, light: &Memory, map: usize) -> SunPart {
    // SAFETY: the offsets of the fields, and the types of the function.
    unsafe {
        let camera = ptr::with_exposed_provenance::<*const u8>(map + 0x40).read();
        let axes = camera.add(0x70).cast::<[[f32; 4]; 4]>().read();
        let sees = camera.add(0x160).cast::<[f32; 6]>().read();
        let [left, right, top, bottom] = ptr::with_exposed_provenance::<[u32; 4]>(map + 0xd0).read();
        let size = [right - left, top - bottom];
        let [width, height] = size.map(|size| IMAGE as f32 / size as f32);
        let mut frustum = Memory::new();
        let [left, right, top, bottom, near, far] = sees;
        frustum.set(0, [left, left + width * (right - left), bottom + height * (top - bottom), bottom, near, far]);
        frustum.set(0x18, true);
        let project: unsafe extern "win64" fn(*const Memory, usize, *const u8, *const Memory, bool) =
            game.function(0x1428_5c740);
        project(light, map, camera, &raw const *frustum, false);
        let [x_axis, y_axis, z_axis, translation] = axes.map(|[x, y, z, _]| Vec3 { x, y, z });
        SunPart {
            place: Transform { rotation: Mat3 { x_axis, y_axis, z_axis }, translation, scale: 1.0 },
            frustum: Frustum { left, right, top, bottom, near, far, orthographic: true },
            size,
        }
    }
}

prop_compose! {
    fn camera()(
        rotation in turn(),
        translation in vector(1e5),
        [right, top] in prop::array::uniform2(0.05_f32..1.5),
        near in 1.0_f32..20.0,
        far in 1_000.0_f32..50_000.0,
    ) -> Camera {
        let place = Transform { rotation, translation, scale: 1.0 };
        (place, Frustum { left: -right, right, top, bottom: -top, near, far, orthographic: false })
    }
}

/// A shader that uses all constants for shadows.
fn shader_with_shadows() -> Shader<'static> {
    let mut constants = [0xff; 32];
    for (constant, place) in
        [(0, 0), (1, 4), (2, 8), (6, 24), (8, 40), (9, 44), (10, 80), (11, 84), (12, 96), (15, 108)]
    {
        constants[constant] = place;
    }
    Shader { number: SHADER, input: 0, constants, buffers: [0, 0, (SIZE / 4) as u8, 0], code: &[] }
}

/// How much two images differ in where they and their edges are, in pixels.
fn distance(ours: &SunPart, theirs: &SunPart) -> f32 {
    let pixel = (theirs.frustum.right - theirs.frustum.left) / theirs.size[0] as f32;
    let edges = |part: &SunPart| {
        let Frustum { left, right, top, bottom, .. } = part.frustum;
        [left, right, top, bottom]
    };
    let edges = edges(ours).into_iter().zip(edges(theirs)).map(|(ours, theirs)| (ours - theirs).abs());
    edges.chain([(ours.place.translation - theirs.place.translation).abs().max_element()]).fold(0.0, f32::max) / pixel
}

/// By how many steps the sizes of two images differ. They are cut to whole units and then to whole pixels, so a step is
/// the larger of both.
fn growth(ours: &SunPart, theirs: &SunPart) -> f32 {
    let pixel = (theirs.frustum.right - theirs.frustum.left) / theirs.size[0] as f32;
    let [width, height] = [0, 1].map(|side| ours.size[side].abs_diff(theirs.size[side]));
    width.max(height) as f32 * pixel / pixel.max(1.0)
}

#[test]
#[ignore = "needs the game's executable"]
fn shadows_of_the_sun_are_the_same() {
    const CASES: u32 = 2_000;
    let shader = shader_with_shadows();
    // SAFETY: the function has no arguments and returns such an address.
    unsafe { game().replace(0x141b_b7450, list_item as *const c_void) };
    // How many images have large and small pixels, and how many of them are next to where they should be.
    let counts = std::cell::Cell::new([[0_u32; 2]; 2]);
    let config = ProptestConfig::with_cases(CASES);
    proptest!(config, |(camera in camera(), sun in light())| {
        let sun = Sun { has_shadows: true, ..sun };
        let (place, sees) = &camera;
        let view = View::new(place, sees);
        let (parts, lit) = original(&game(), &shader, &camera, &sun);
        let ours = sun.parts(&view);
        let mut is_same = true;
        for (ours, theirs) in ours.iter().zip(&parts) {
            prop_assert!(ours.place.rotation.abs_diff_eq(theirs.place.rotation, 1e-5), "{ours:?} {theirs:?}");
            let [far, their_far] = [ours, theirs].map(|part| part.frustum.far);
            prop_assert!((far - their_far).abs() < 0.05, "{ours:?} {theirs:?}");
            let distance = distance(ours, theirs);
            // All is moved to whole pixels. Next to an edge, the last digits decide about which one it is.
            prop_assert!(distance < 2.1, "{ours:?} {theirs:?}");
            // The same goes for sizes.
            let growth = growth(ours, theirs);
            prop_assert!(growth < 2.1, "{ours:?} {theirs:?}");
            let is_next = distance >= 0.1 || growth >= 0.01;
            is_same &= !is_next;
            let is_small = (theirs.frustum.right - theirs.frustum.left) < theirs.size[0] as f32 * 0.75;
            let mut all = counts.get();
            all[usize::from(is_small)][usize::from(is_next)] += 1;
            counts.set(all);
        }
        prop_assume!(is_same);
        let ambient = Ambient { sides: [[Vec3::ZERO; 2]; 3] };
        let ours = f4_render::light::sun(&shader, [1280, 720], &view, &sun, &ambient);
        // The constants for shadows. Another test compares the others.
        let all = ours.iter().zip(&lit).enumerate().skip(40).take(57);
        let set = all.filter(|(_, (_, theirs))| **theirs != NOTHING).collect::<Vec<_>>();
        prop_assert_eq!(set.len(), 2 + 2 * 12 + 2 + 2 * 4 + 1);
        for (place, (ours, theirs)) in set {
            prop_assert!((ours - theirs).abs() < 2e-3 + theirs.abs() * 1e-6, "{place}: {ours} {theirs}");
        }
    });
    for [same, next] in counts.get() {
        assert!(same > 100 && next < same / 10, "{:?}", counts.get());
    }
}
