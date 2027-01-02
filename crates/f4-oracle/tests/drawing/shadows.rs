//! Shadows, compared with lines from the lamp or the sun to each place.

use f4_core::maths::{Frustum, Transform};
use f4_formats::{
    material::{Blend, Surface, Tiling},
    shader::read_shaders,
};
use f4_render::{
    Features, FrameBuffer, View,
    geometry_pass::{GeometryPass, Material, Slot, Targets, Technique},
    light::{Lamp, LampShape, LightPass, LightTargets, Lights, Sun},
    mesh::{Mesh, Pose},
    shadow_pass::{Shadow, ShadowPass},
    surface::Look,
};
use glam::{Mat3, Quat, Vec3};
use wgpu::CommandEncoderDescriptor;

use super::{
    FRUSTUM, NIGHT, SIZE, frame_of, from_small, lamps::part, lights_of, pixels, prepare, processor, shaders, square,
    texture_with_holes, with_bones,
};

/// Half the size of one of the squares that throw shadows.
const HALF: f32 = 2.0;
/// Half of how many squares there are from side to side, and from top to bottom.
const COUNT: [f32; 2] = [3.0, 2.0];

/// What throws shadows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Solid,
    /// Two of four parts of each square are holes.
    WithHoles,
    /// Only bones say where it is.
    WithBones,
    FromBehind,
    FromBehindWithTwoSides,
    /// Nothing says that it throws shadows.
    Without,
    Decal,
    Clear,
}

/// How far a place on the plane of the squares is inside of what throws shadows, or outside if this is negative.
fn inside(kind: Kind, [x, y]: [f32; 2]) -> f32 {
    let whole = (COUNT[0] * HALF * 2.0 - x.abs()).min(COUNT[1] * HALF * 2.0 - y.abs());
    match kind {
        Kind::Solid | Kind::FromBehindWithTwoSides => whole,
        // Bones compute the corners of each square for themselves, so light may come through between two of them.
        Kind::WithBones => {
            let to_border = |at: f32| HALF - (at.rem_euclid(HALF * 2.0) - HALF).abs();
            if whole > 0.0 { whole.min(to_border(x)).min(to_border(y)) } else { whole }
        }
        Kind::FromBehind | Kind::Without | Kind::Decal | Kind::Clear => f32::MIN,
        Kind::WithHoles => {
            // The upper left and the lower right part of each square are solid.
            let [x, y] = [x, y].map(|at| at.rem_euclid(HALF * 2.0) - HALF);
            let border = x.abs().min(y.abs()).min(HALF - x.abs()).min(HALF - y.abs());
            whole.min(if x * y < 0.0 { border } else { -border })
        }
    }
}

/// A wall, squares before it that throw shadows, and a camera that looks at the wall.
struct Scene {
    /// Everything is this much larger.
    unit: f32,
    camera: Transform,
    /// One unit along each of the camera's axes.
    forward: Vec3,
    up: Vec3,
    right: Vec3,
    /// The middle of the wall.
    wall: Vec3,
    /// The middle of the squares.
    middle: Vec3,
}

impl Scene {
    fn new(unit: f32) -> Self {
        let camera = Transform {
            rotation: Mat3::from_quat(Quat::from_xyzw(0.7, 0.3, -0.2, 0.4).normalize()),
            translation: Vec3::new(500.0, -800.0, 300.0),
            scale: 1.0,
        };
        let Mat3 { x_axis, y_axis, z_axis } = camera.rotation;
        let [forward, up, right] = [x_axis, y_axis, z_axis].map(|axis| axis * unit);
        let wall = camera.translation + forward * 100.0;
        let middle = wall - forward * 12.0 + right * 2.0 + up * 3.0;
        Self { unit, camera, forward, up, right, wall, middle }
    }

    fn places_of_squares(&self) -> Vec<Transform> {
        let [columns, rows] = COUNT.map(|count| (0..count as i32 * 2).map(move |at| at as f32 - count + 0.5));
        columns
            .flat_map(|x| rows.clone().map(move |y| (self.right * x + self.up * y) * HALF * 2.0))
            .map(|from_middle| Transform { translation: self.middle + from_middle, ..Transform::IDENTITY })
            .collect()
    }

    /// Lamps that reach this many units far, with what throws their shadows.
    fn tests(&self, radius: f32) -> Vec<(Lamp, Kind)> {
        let &Self { unit, camera, forward, up, right, wall, .. } = self;
        let turned = |angle: f32, axis: Vec3| Mat3::from_axis_angle(axis.normalize(), angle) * camera.rotation;
        let shadow = Shadow { near: unit, bias: 1.0, never_fades: false };
        let around = Lamp {
            position: wall - forward * 24.0 + right * 5.0 - up * 3.0,
            rotation: turned(0.5, up + right * 0.5),
            radius: radius * unit,
            strength: 2.0,
            falloff: [0.0, 1.0, 2.0],
            shadow: Some(shadow),
            ..Lamp::default()
        };
        let backwards = Lamp { rotation: turned(2.8, up), ..around };
        let sideways = Lamp { rotation: turned(1.4, up), ..around };
        let cone = Lamp { shape: LampShape::Cone { angle: 100_f32.to_radians(), power: 1.0 }, ..around };
        let half_size = Vec3::new(30.0, 30.0, 25.0) * unit;
        let boxed = LampShape::Box { middle: wall, half_size, rotation: turned(0.3, forward) };
        let late = Some(Shadow { near: 14.0 * unit, ..shadow });
        let mut tests = vec![
            (Lamp { shadow: None, ..around }, Kind::Solid),
            (Lamp { shape: LampShape::HalfBall, ..around }, Kind::Solid),
            (Lamp { shape: boxed, ..around }, Kind::Solid),
            // Its shadows begin behind the squares.
            (Lamp { shadow: late, rotation: camera.rotation, ..cone }, Kind::Solid),
        ];
        tests.extend([around, backwards, sideways, cone].map(|lamp| (lamp, Kind::Solid)));
        let kinds = [
            Kind::WithHoles,
            Kind::WithBones,
            Kind::FromBehind,
            Kind::FromBehindWithTwoSides,
            Kind::Without,
            Kind::Decal,
            Kind::Clear,
        ];
        tests.extend(kinds.into_iter().flat_map(|kind| [(around, kind), (cone, kind)]));
        tests
    }

    fn view(&self) -> View {
        View::new(&self.camera, &Frustum { near: self.unit, far: 1000.0 * self.unit, ..FRUSTUM })
    }

    fn sun(&self) -> Sun {
        let &Self { forward, up, right, .. } = self;
        Sun {
            direction: (forward + right * 0.4 - up * 0.3).normalize(),
            color: Vec3::new(1.0, 0.5, 0.8),
            strength: 2.0,
            image_strength: 1.0,
            has_shadows: true,
            ..NIGHT
        }
    }

    /// The place on the wall that each pixel shows, and how far right and up it is.
    fn places(&self) -> impl Iterator<Item = (Vec3, [f32; 2])> {
        let &Self { up, right, wall, .. } = self;
        (0..SIZE * SIZE).map(move |number| {
            let [x, y] = [number % SIZE, number / SIZE]
                .map(|place| (place as f32 + 0.5 - SIZE as f32 / 2.0) * 100.0 / SIZE as f32);
            (wall + right * x - up * y, [x, -y])
        })
    }

    /// How far inside of what throws shadows a line from the wall goes through it.
    fn in_shadow(&self, kind: Kind, at: Vec3, line: Vec3) -> f32 {
        let &Self { unit, forward, up, right, middle, .. } = self;
        let crossing = at + line * (middle - at).dot(forward) / line.dot(forward) - middle;
        inside(kind, [right, up].map(|side| crossing.dot(side) / (unit * unit)))
    }

    /// Compares each pixel of the wall with the light that the sun should give it.
    fn check_sun(&self, light: &[[u8; 4]], sun: &Sun, kind: Kind) {
        /// How far from the camera shadows end.
        const END: f32 = 3000.0;
        let pixel = sun.parts(&self.view()).map(|part| (part.frustum.right - part.frustum.left) / part.size[0] as f32);
        // Edges of shadows are soft there.
        let softness = pixel[usize::from(self.unit > 8.0)] * 4.0 / self.unit;
        let full = sun.color.powf(2.2) * sun.strength * sun.direction.dot(self.forward / self.unit) / 3.0;
        let mut counts = [0; 2];
        for ((at, place), &pixel) in self.places().zip(light) {
            let in_shadow = self.in_shadow(kind, at, sun.direction);
            if in_shadow.abs() < softness {
                continue;
            }
            let end = (at.distance(self.camera.translation) / END).min(1.0).powi(16);
            let part = if in_shadow > 0.0 { end } else { 1.0 };
            let (ours, expected) = (from_small(pixel), full * part);
            assert!(
                (ours - expected).abs().max_element() < 0.01 + expected.max_element() / 32.0,
                "{ours} and {expected} at {place:?} of {} with {kind:?}",
                self.unit
            );
            counts[usize::from(in_shadow < 0.0)] += 1;
        }
        let throws = !matches!(kind, Kind::FromBehind | Kind::Without | Kind::Decal | Kind::Clear);
        assert_eq!(counts[0] > 10, throws, "{counts:?} with {kind:?}");
        assert!(counts[1] > 50, "{counts:?} with {kind:?}");
    }

    /// Compares each pixel of the wall with the light that a lamp should give it.
    fn check(&self, light: &[[u8; 4]], lamp: &Lamp, kind: Kind) {
        let &Self { unit, forward, .. } = self;
        let throws = lamp.shadow.is_some_and(|shadow| shadow.near < 10.0 * unit);
        let is_round = !matches!(lamp.shape, LampShape::Cone { .. });
        let mut counts = [0; 2];
        for ((at, place), &pixel) in self.places().zip(light) {
            let (part, in_shape) = part(lamp, at);
            let line = at - lamp.position;
            let in_shadow = if throws { self.in_shadow(kind, at, line) } else { f32::MIN };
            // Nothing throws shadows where the two halves meet.
            let is_seam = is_round && (lamp.rotation.x_axis.dot(line)).abs() < 1.5 * unit;
            if in_shape.abs() < 0.05 * unit || in_shadow.abs() < 0.2 || is_seam {
                continue;
            }
            let facing = (lamp.position - at).normalize().dot(-forward / unit);
            let is_lit = in_shape > 0.0 && in_shadow < 0.0;
            let expected = if is_lit { part * facing * lamp.strength / 3.0 } else { 0.0 };
            let ours = from_small(pixel);
            assert!(
                (ours - expected).abs().max_element() < 0.01 + expected / 32.0,
                "{ours} and {expected} at {place:?} with {kind:?} and {lamp:?}"
            );
            if part > 0.05 && in_shape > 0.0 {
                counts[usize::from(is_lit)] += 1;
            }
        }
        let has_shadow = throws && inside(kind, [HALF * 0.5, -HALF * 0.5]).max(inside(kind, [HALF * 0.5; 2])) > 0.0;
        assert_eq!(counts[0] > 50, has_shadow, "{counts:?} with {kind:?} and {lamp:?}");
        assert!(counts[1] > 50, "{counts:?} with {kind:?} and {lamp:?}");
    }
}

fn look(kind: Kind, plain: &Surface) -> Look {
    let mut look = Look { alpha_threshold: 128, ..Look::new(Features::empty(), plain) };
    look.features.set(Features::SKINNED, kind == Kind::WithBones);
    look.features.set(Features::CAST_SHADOWS, kind != Kind::Without);
    look.features.set(Features::DECAL, kind == Kind::Decal);
    look.blend = (kind == Kind::Clear).then_some(Blend { source: 6, destination: 7 });
    look
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn lamps_throw_shadows() {
    throw_shadows_of_lamps(&Scene::new(1.0), 70.0);
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn far_lamps_use_smaller_images() {
    let scene = Scene::new(20.0);
    let (lamp, _) = scene.tests(40.0)[0];
    assert!((500..1500).contains(&lamp.shadow_image_size(scene.camera.translation, 2048)));
    throw_shadows_of_lamps(&scene, 40.0);
}

fn throw_shadows_of_lamps(scene: &Scene, radius: f32) {
    let tests = scene.tests(radius);
    let lights = tests.iter().map(|&(lamp, kind)| {
        // The images for its shadows must not change those of the next one.
        let dark = Lamp { strength: 0.0, position: scene.middle - scene.forward, ..lamp };
        (lights_of(NIGHT, vec![dark, lamp]), kind)
    });
    let images = throw_shadows(scene, lights);
    for (light, (lamp, kind)) in images.iter().zip(tests) {
        scene.check(light, &lamp, kind);
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn the_sun_throws_shadows() {
    let kinds = [
        Kind::Solid,
        Kind::WithHoles,
        Kind::WithBones,
        Kind::FromBehind,
        Kind::FromBehindWithTwoSides,
        Kind::Without,
        Kind::Decal,
        Kind::Clear,
    ];
    throw_shadows_of_sun(&Scene::new(7.0), &kinds);
    // Where both images mix, in the second one, where shadows begin to end, and where there are none.
    for unit in [8.5, 20.0, 28.0, 35.0] {
        throw_shadows_of_sun(&Scene::new(unit), &[Kind::Solid]);
    }
    // Nearer to the sun than the camera for the image.
    let mut scene = Scene::new(20.0);
    scene.middle = scene.wall - scene.sun().direction * 18_000.0;
    throw_shadows_of_sun(&scene, &[Kind::Solid]);
}

fn throw_shadows_of_sun(scene: &Scene, kinds: &[Kind]) {
    let sun = scene.sun();
    // A lamp after it needs the same images.
    let dark = Lamp { strength: 0.0, ..scene.tests(70.0)[1].0 };
    let images = throw_shadows(scene, kinds.iter().map(|&kind| (lights_of(sun, vec![dark]), kind)));
    for (light, &kind) in images.iter().zip(kinds) {
        scene.check_sun(light, &sun, kind);
    }
}

/// Draws the scene with each of the lights and with things of this kind. Returns the light on the wall.
fn throw_shadows(scene: &Scene, tests: impl Iterator<Item = (Lights, Kind)>) -> Vec<Vec<[u8; 4]>> {
    let &Scene { forward, up, right, .. } = scene;
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut light_pass = LightPass::new(&device, &groups, &frame).unwrap();
    let view = scene.view();
    frame.set(&queue, &frame_of(view));
    let place = Transform { translation: scene.wall, ..Transform::IDENTITY };
    let front = -forward / scene.unit;
    let wall = Mesh::new(&device, &square(Vec3::ZERO, right * 60.0, up * 60.0, front));
    let plain = Surface::read(b"{}").unwrap();
    let wall = prepare(&device, &queue, &mut pass, &wall, &Look::new(Features::empty(), &plain), &place);

    // Squares between the lamps and the wall. Nobody sees them, as only their shadows are drawn.
    let tile = square(Vec3::ZERO, right * HALF, up * HALF, front);
    let from_behind = Mesh::new(&device, &square(Vec3::ZERO, -right * HALF, up * HALF, -front));
    let [tile, with_bones] = [tile.clone(), with_bones(tile, [0, 1])].map(|shape| Mesh::new(&device, &shape));
    let [solid, hole] = [[9, 9, 9, 255], [9, 9, 9, 0]];
    let color = texture_with_holes(&device, &queue, [solid, hole, hole, solid], true);
    let places = scene.places_of_squares();
    let casters = |kind: Kind, shadows: &mut ShadowPass<'_>| {
        let material = Material {
            technique: Technique::empty(),
            look: &look(kind, &plain),
            textures: &[(Slot::Diffuse, &color)],
            tiling: Tiling { u: false, v: false },
            two_sided: kind == Kind::FromBehindWithTwoSides,
        };
        let mesh = match kind {
            Kind::FromBehind | Kind::FromBehindWithTwoSides => &from_behind,
            Kind::WithBones => &with_bones,
            _ => &tile,
        };
        let casters = places.iter().filter_map(|place| {
            let pose = Pose { place, bones: if kind == Kind::WithBones { &[*place; 2] } else { &[] } };
            shadows.prepare(mesh, &material, kind == Kind::WithHoles, pose).unwrap()
        });
        casters.collect::<Vec<_>>()
    };

    let draw = |(lights, kind): (Lights, Kind)| {
        let casters = casters(kind, &mut light_pass.shadows);
        let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
        let lit = LightTargets::new(&device, SIZE as u32, SIZE as u32);
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        pass.draw(&mut commands, &targets, &view, std::slice::from_ref(&wall));
        light_pass.draw(&mut commands, &targets, &lit, &view, &lights, &casters).unwrap();
        let [light] = pixels(&device, &queue, commands, [&lit.light]);
        light
    };
    tests.map(draw).collect()
}
