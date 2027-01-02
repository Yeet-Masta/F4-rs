//! Particles in front of a wall and behind it, and the shaders of all that the game has and of other effects.

use std::{
    collections::{HashMap, hash_map::Entry},
    sync::Mutex,
};

use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    material::{Blend, Effect, Surface, Tiling},
    nif::{Block, Nif, shape::VertexPart},
    shader::read_shaders,
    texture::{Format, Texture},
};
use f4_oracle::data::{check_archived, path_of};
use f4_render::{
    Features, FrameBuffer, draw_layers,
    effect_pass::{
        DistanceFade, EffectPass, Look, Material, Orientation, Prepared, Slot, Sprite, Sprites, Squares, Technique,
    },
    geometry_pass::{GeometryPass, Targets},
    light::{Lamp, LightPass, LightTargets},
    mesh::{Mesh, Pose},
    surface,
    texture::upload,
};
use glam::{Mat3, Vec3, Vec4};
use wgpu::CommandEncoderDescriptor;

use super::{
    COLORS, NIGHT, SIZE, frame_of, from_small, from_srgb, lights_of, material_name, over, pixels, prepare, processor,
    shaders, square, texture_with_holes, view_from,
};

const STANDARD: Blend = Blend { source: 6, destination: 7 };
/// How solid the texture is.
const TEXTURE_ALPHA: u8 = 200;
/// Half of the width of all particles in the world.
const HALF: f32 = 6.0;
/// Where the system is in the world. It is turned around the way in which the camera looks.
const SCALE: f32 = 2.0;
const ANGLE: f32 = 0.4;

/// A particle at a distance from the camera. `right` and `up` are where it is in the picture, whose edges are at 50.
struct Placed {
    distance: f32,
    right: f32,
    up: f32,
    frame: u8,
    color: Vec4,
    angle: f32,
}

impl Placed {
    const fn new(distance: f32, right: f32, up: f32, frame: u8, color: Vec4) -> Self {
        Self { distance, right, up, frame, color, angle: 0.0 }
    }

    fn sprite(&self, camera: Vec3, system: &Transform) -> Sprite {
        let Self { distance, right, up, frame, color, angle } = *self;
        let place = camera + Vec3::new(distance, up * distance / 100.0, right * distance / 100.0);
        Sprite {
            position: system.inverse().point(place),
            velocity: Vec3::ZERO,
            color,
            size: HALF / system.scale,
            angle,
            frame,
            part_of_life: 0.5,
        }
    }

    /// The color that it has over another.
    fn over(&self, look: &Look, light: Vec3, behind: Vec3) -> Vec3 {
        let texel = Vec3::from(COLORS[usize::from(self.frame)].map(from_srgb));
        // The shader takes how solid a particle is for a color too.
        let own = self.color.powf(2.2);
        let color = (look.color * look.color_scale).powf(2.2) * texel * own.truncate() * light;
        let alpha = look.alpha * look.alpha * f32::from(TEXTURE_ALPHA) / 255.0 * own.w;
        behind.lerp(color, alpha)
    }
}

/// How particles look that show a quarter of the texture each.
fn look() -> Look {
    let frame = |x: f32, y: f32| Vec4::new(x, 0.5, y, 0.5);
    let sprites = Sprites {
        frames: vec![frame(0.0, 0.0), frame(0.5, 0.0), frame(0.0, 0.5), frame(0.5, 0.5)],
        // Twice as high as they are wide.
        aspect: 0.5,
        stretch: None,
        orientation: Orientation::Turned,
        fade: DistanceFade::default(),
    };
    let look = Look {
        color: Vec3::new(0.9, 0.8, 0.95),
        color_scale: 1.1,
        alpha: 0.9,
        blend: Some(STANDARD),
        has_texture: true,
        ..Look::new(Features::DEPTH_TEST, &Effect::read(b"{}").unwrap())
    };
    look.with_sprites(sprites)
}

/// Draws systems of particles in front of a wall that glows, and gives the picture. The camera looks along its x axis,
/// and the wall is at a distance of 100.
fn draw<const N: usize>(
    camera: &Transform,
    wall_color: Vec3,
    (system, systems): (&Transform, [(&Look, Vec<&Placed>); N]),
    lamp: Lamp,
) -> Vec<[u8; 4]> {
    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = GeometryPass::new(&device, &queue, &groups, &frame).unwrap();
    let mut light_pass = LightPass::new(&device, &groups, &frame).unwrap();
    let mut effect_pass = EffectPass::new(&device, &groups, &frame).unwrap();
    let view = view_from(camera);
    frame.set(&queue, &frame_of(view));

    let glowing = surface::Look {
        emissive: wall_color,
        ..surface::Look::new(Features::SPECULAR, &Surface::read(b"{}").unwrap())
    };
    let wall = Mesh::new(&device, &square(Vec3::ZERO, Vec3::Z * 60.0, Vec3::Y * 60.0, -Vec3::X));
    let wall_place = Transform { translation: camera.translation + Vec3::X * 100.0, ..Transform::IDENTITY };
    let wall = prepare(&device, &queue, &mut pass, &wall, &glowing, &wall_place);

    let lights = lights_of(NIGHT, vec![lamp]);

    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let images = LightTargets::new(&device, SIZE as u32, SIZE as u32);
    let quarters = COLORS.map(|[red, green, blue]| [red, green, blue, TEXTURE_ALPHA]);
    let color = texture_with_holes(&device, &queue, quarters, true);
    let squares = systems.map(|(look, placed)| {
        let sprites: Vec<_> = placed.iter().map(|placed| placed.sprite(camera.translation, system)).collect();
        // Any middle will do.
        let bound = Sphere { center: Vec3::new(20.0, 10.0, -5.0), radius: 100.0 };
        (look, look.sprites.as_ref().unwrap().squares((&device, &frame), &sprites, bound, system, &view))
    });
    let layers = squares.each_ref().map(|(look, Squares { mesh, place })| {
        let textures = &[(Slot::Base, &color)];
        let material = Material { look, textures, tiling: Tiling { u: true, v: true }, two_sided: false };
        over(effect_pass.prepare(mesh, &material, place.into(), (&view, &lights), &targets.depth))
    });
    let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
    pass.draw(&mut commands, &targets, &view, std::slice::from_ref(&wall));
    light_pass.draw(&mut commands, &targets, &images, &view, &lights, &[]).unwrap();
    draw_layers(&mut commands, &images.image, &targets.depth, &layers);
    let [image] = pixels(&device, &queue, commands, [&images.image]);
    image
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn particles_look_as_computed() {
    let camera = Transform { translation: Vec3::new(700.0, 800.0, 900.0), ..Transform::IDENTITY };
    let wall_color = Vec3::new(0.8, 0.5, 0.6);
    let system = Transform {
        rotation: Mat3::from_rotation_x(ANGLE),
        translation: camera.translation + Vec3::new(40.0, -7.0, 20.0),
        scale: SCALE,
    };

    let white = Vec4::ONE;
    let alone = Placed::new(80.0, -30.0, 20.0, 0, Vec4::new(1.0, 0.5, 0.25, 0.8));
    let near = Placed::new(60.0, 0.0, 20.0, 1, white.with_w(0.6));
    let far = Placed::new(90.0, 0.0, 20.0, 2, white);
    let hidden = Placed::new(105.0, 30.0, 20.0, 3, white);
    let turned = Placed { angle: 1.57, ..Placed::new(80.0, -30.0, -20.0, 3, white) };
    let lit = Placed::new(80.0, 30.0, -20.0, 1, white);
    let plain = look();
    let mut in_light = Look { lighting_influence: 255, ..look() };
    in_light.features |= Features::EFFECT_LIGHTING;
    let whole = Placed::new(80.0, 0.0, -25.0, 0, white);
    let mut without_frames = look();
    without_frames.sprites.as_mut().unwrap().frames = vec![Vec4::new(0.0, 1.0, 0.0, 1.0)];
    // The nearer one comes first, and must be drawn last.
    let systems = [
        (&plain, vec![&near, &alone, &far, &hidden, &turned]),
        (&in_light, vec![&lit]),
        (&without_frames, vec![&whole]),
    ];

    let lamp = Lamp {
        position: system.point(lit.sprite(camera.translation, &system).position) - Vec3::X * 5.0,
        radius: 10.0,
        color: Vec3::new(0.3, 0.9, 0.6),
        strength: 1.5,
        fade: 0.8,
        falloff: [1.0; 3],
        ..Lamp::default()
    };
    let from_lamp = lamp.color.powf(2.2) * lamp.strength * lamp.fade * (1.0_f32 - 0.25).powf(2.2);
    let image = draw(&camera, wall_color, (&system, systems), lamp);

    let wall = wall_color.powf(2.2);
    let at = |[right, up]: [f32; 2]| {
        let [x, y] = [right, -up].map(|part| ((part + 50.0) * SIZE as f32 / 100.0) as usize);
        from_small(image[y * SIZE + x])
    };
    let check = |what: &str, place: [f32; 2], expected: Vec3| {
        let ours = at(place);
        let is_close = (ours - expected).abs().cmple(expected / 32.0 + 0.005).all();
        assert!(is_close, "{what}: {ours} and {expected} at {place:?}");
    };
    let one = Vec3::ONE;
    let color = alone.over(&plain, one, wall);
    // At this distance, it reaches 7.5 to the sides, and 15 up and down. Near its edges, colors of other frames mix in.
    for [right, up] in [[0.0, 0.0], [3.0, 6.0], [-3.0, 6.0], [3.0, -6.0], [-3.0, -6.0]] {
        check("alone", [alone.right + right, alone.up + up], color);
    }
    for [right, up] in [[5.5, 13.0], [-5.5, 13.0], [5.5, -13.0], [-5.5, -13.0]] {
        let ours = at([alone.right + right, alone.up + up]);
        assert!(ours.distance(wall) > 0.05, "it does not reach {right}, {up}");
    }
    for [right, up] in [[10.0, 0.0], [-10.0, 0.0], [0.0, 17.5], [0.0, -17.5]] {
        check("beside", [alone.right + right, alone.up + up], wall);
    }
    let behind = far.over(&plain, one, wall);
    check("near and far", [near.right, near.up], near.over(&plain, one, behind));
    check("behind the wall", [hidden.right, hidden.up], wall);
    let color = turned.over(&plain, one, wall);
    for [right, up] in [[0.0, 0.0], [6.0, 3.0], [-6.0, -3.0]] {
        check("turned", [turned.right + right, turned.up + up], color);
    }
    assert!(at([turned.right + 13.0, turned.up]).distance(wall) > 0.05, "it is not turned");
    check("beside the turned one", [turned.right, turned.up + 10.0], wall);
    for (quarter, [right, up]) in (0..).zip([[-3.75, 7.5], [3.75, 7.5], [-3.75, -7.5], [3.75, -7.5]]) {
        let color = Placed { frame: quarter, ..whole }.over(&plain, one, wall);
        check("a quarter of the texture", [whole.right + right, whole.up + up], color);
    }
    check("lit", [lit.right, lit.up], lit.over(&in_light, from_lamp, wall));
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn all_particles_have_their_shaders() {
    let effects = Mutex::new(HashMap::new());
    check_archived(".bgem", |entry, contents| {
        let effect = Effect::read(&contents).map_err(|error| error.to_string())?;
        effects.lock().unwrap().insert(material_name(path_of(entry)), effect);
        Ok(())
    });
    let effects = effects.into_inner().unwrap();
    // One look for each technique and way to mix.
    let used = Mutex::new((HashMap::new(), 0));
    check_archived(".nif", |_, contents| {
        const CLASS: &[u8] = b"NiParticleSystem";
        if !contents.windows(CLASS.len()).any(|bytes| bytes == CLASS) {
            return Ok(());
        }
        let nif = Nif::read(&contents).map_err(|error| error.to_string())?;
        for block in &nif.blocks {
            let Block::NiParticleSystem(system) = block else { continue };
            // The sparks of three braziers refer to no shader, so there is nothing to draw.
            if system.geometry.shader.0.is_none() {
                continue;
            }
            let (Some(Block::BSEffectShaderProperty(shader)), Some(Block::NiPSysData(data))) =
                (nif.get(system.geometry.shader), nif.get(system.data))
            else {
                return Err("particles without a look".into());
            };
            let alpha = match nif.get(system.geometry.alpha) {
                Some(Block::NiAlphaProperty(alpha)) => Some(&**alpha),
                _ => None,
            };
            let features = Features::from_bits_retain(shader.shader.flags);
            let look = match effects.get(&material_name(&shader.shader.object.name)) {
                Some(effect) => Look::new(features, effect),
                None => Look::of_mesh(shader, alpha),
            };
            if look.features.intersects(Features::REFRACTION | Features::TEMPORARY_REFRACTION) {
                continue;
            }
            let look = look.with_sprites(Sprites::new(system, data));
            let blend = look.blend.map(|blend| (blend.source, blend.destination));
            let mut used = used.lock().unwrap();
            used.0.entry((Technique::new(&look).bits(), blend)).or_insert(look);
            used.1 += 1;
        }
        Ok(())
    });
    let (used, systems) = used.into_inner().unwrap();

    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let frame = FrameBuffer::new(&device);
    let mut pass = EffectPass::new(&device, &groups, &frame).unwrap();
    let view = view_from(&Transform::IDENTITY);
    let lights = lights_of(NIGHT, Vec::new());
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let pixel = Texture { width: 1, height: 1, levels: 1, sides: 1, format: Format::Bgra8, data: vec![255; 4] };
    let pixel = upload(&device, &queue, &pixel, false);
    let textures = &[Slot::Base, Slot::Normal, Slot::Palette, Slot::EnvironmentMask].map(|slot| (slot, &pixel));
    let sprite = Placed::new(50.0, 0.0, 0.0, 0, Vec4::ONE).sprite(Vec3::ZERO, &Transform::IDENTITY);
    let (mut reflecting, mut on_surfaces) = (0, 0);
    for look in used.values() {
        let sprites = look.sprites.as_ref().unwrap();
        let bound = Sphere { center: sprite.position, radius: HALF };
        let Squares { mesh, place } = sprites.squares((&device, &frame), &[sprite], bound, &Transform::IDENTITY, &view);
        let material = Material { look, textures, tiling: Tiling { u: true, v: true }, two_sided: false };
        let technique = Technique::new(look);
        match pass.prepare(&mesh, &material, (&place).into(), (&view, &lights), &targets.depth) {
            Ok(Prepared::OnSurface(_)) => on_surfaces += 1,
            Ok(Prepared::Over(_)) => reflecting += usize::from(technique.contains(Technique::REFLECTING_PARTICLES)),
            Err(error) => panic!("{technique:?}: {error}"),
        }
    }
    println!("{systems} systems with {} looks, {reflecting} reflecting, {on_surfaces} on surfaces", used.len());
    assert!(systems > 1000 && reflecting > 0, "only {systems} systems, {reflecting} reflecting");
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn effects_without_material_files_have_their_shaders() {
    // One shape for each technique, way to mix and layout.
    let used = Mutex::new((HashMap::new(), 0));
    check_archived(".nif", |_, contents| {
        // Another test looks at the meshes that cannot be read.
        let Ok(nif) = Nif::read(&contents) else { return Ok(()) };
        for shape in nif.blocks.iter().filter_map(Block::shape) {
            let Some(Block::BSEffectShaderProperty(shader)) = nif.get(shape.geometry.shader) else { continue };
            // Shapes that change have their positions elsewhere.
            let has_positions = shape.geometry.layout.offset(VertexPart::Position).is_some();
            if !shader.shader.object.name.is_empty() || !has_positions {
                continue;
            }
            let alpha = match nif.get(shape.geometry.alpha) {
                Some(Block::NiAlphaProperty(alpha)) => Some(&**alpha),
                _ => None,
            };
            let layout = shape.geometry.layout;
            let look = Look::of_mesh(shader, alpha).with_layout(layout, shape.geometry.skin.0.is_some());
            if look.features.intersects(Features::REFRACTION | Features::TEMPORARY_REFRACTION) {
                continue;
            }
            let blend = look.blend.map(|blend| (blend.source, blend.destination));
            let mut used = used.lock().unwrap();
            if let Entry::Vacant(entry) = used.0.entry((Technique::new(&look).bits(), blend, layout.bits)) {
                entry.insert((look, shape.clone()));
            }
            used.1 += 1;
        }
        Ok(())
    });
    let (used, shapes) = used.into_inner().unwrap();

    let (device, queue) = processor();
    let package = shaders();
    let groups = read_shaders(&package).unwrap();
    let mut pass = EffectPass::new(&device, &groups, &FrameBuffer::new(&device)).unwrap();
    let (view, lights) = (view_from(&Transform::IDENTITY), lights_of(NIGHT, Vec::new()));
    let targets = Targets::new(&device, SIZE as u32, SIZE as u32);
    let pixel = |sides| {
        let data = vec![255; 4 * sides as usize];
        upload(&device, &queue, &Texture { width: 1, height: 1, levels: 1, sides, format: Format::Bgra8, data }, false)
    };
    let (pixel, cube) = (pixel(1), pixel(6));
    let textures = [Slot::Base, Slot::Normal, Slot::Palette, Slot::EnvironmentMask].map(|slot| (slot, &pixel));
    let textures = &[&textures[..], &[(Slot::Environment, &cube)]].concat();
    let mut problems = HashMap::<_, usize>::new();
    for (look, shape) in used.values() {
        let mesh = Mesh::new(&device, shape);
        let material = Material { look, textures, tiling: Tiling { u: true, v: true }, two_sided: false };
        let bones = vec![Transform::IDENTITY; if look.features.contains(Features::SKINNED) { 100 } else { 0 }];
        let pose = Pose { place: &Transform::IDENTITY, bones: &bones };
        if let Err(error) = pass.prepare(&mesh, &material, pose, (&view, &lights), &targets.depth) {
            *problems.entry(error.to_string()).or_default() += 1;
        }
    }
    println!("{shapes} shapes with {} looks. Not drawn: {problems:?}", used.len());
    assert!(shapes > 5000, "only {shapes} shapes");
    // The game has no shader for one look, and another has soft edges on a surface, which cannot be drawn yet.
    assert!(problems.values().sum::<usize>() * 50 < used.len(), "{problems:?}");
}
