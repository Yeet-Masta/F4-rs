//! Pictures of what menus show, drawn with the game's shaders on the processor, with `llvmpipe`.
//!
//! If `F4_PICTURES` names a folder, the pictures are also written there, for somebody to look at.

use std::{
    f32::consts::FRAC_PI_2,
    fs,
    path::PathBuf,
    pin::pin,
    sync::LazyLock,
    task::{Context, Poll, Waker},
};

use f4_core::maths::{Sphere, Transform};
use f4_formats::{
    material::{Common, Effect, Surface, Tiling},
    nif::{
        Block, Nif,
        shape::{TriShape, VertexLayout, VertexPart},
    },
    shader::read_shaders,
};
use f4_oracle::data;
use f4_platform::files::{Files, Settings, in_folder};
use f4_render::{
    Features, View as Seen,
    effect_pass::{self, EffectPass, Prepared},
    finish_pass::screens::{Glow, PartColors},
    geometry_pass::{Material, Shape, Slot, Technique},
    light::{Lamp, Lights},
    mesh::{Mesh, Pose},
    shadow_pass::ShadowPass,
    skin,
    surface::Look,
    texture::upload,
    thing_pass::{Thing, ThingPass},
};
use f4_scene::{
    menus::{extent, lights},
    mesh::{fitted_bones, parts},
    moving::at_rest,
};
use f4_ui::models::{
    Showcase, Stage,
    lock::{LOCK, LockSettings, pick_model},
    showcase::{Item, Need, ShowcaseSettings, Spot},
    stage::{Cone, Light, LightShape},
    usual::{self, BenchLook},
    view::{CameraSettings, View},
};
use glam::{Mat3, Vec2, Vec3};
use half::f16;
use wgpu::{
    Backends, BufferDescriptor, BufferUsages, CommandEncoderDescriptor, Device, DeviceDescriptor, DeviceType, Instance,
    InstanceDescriptor, MapMode, PollType, Queue, TexelCopyBufferInfo, TexelCopyBufferLayout, TextureView,
};

use super::items::exhibits;

/// How large the pictures are. A line has a multiple of 256 bytes, as copies need it.
const SIZE: [u32; 2] = [640, 360];

static FILES: LazyLock<Files> = LazyLock::new(|| {
    let mut files = Files::new(data::folder());
    files.add_all(&Settings::default(), &[], &[]).unwrap();
    files
});

/// Waits for something that `wgpu` has ready at once.
fn wait<T>(future: impl Future<Output = T>) -> T {
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return value;
        }
    }
}

fn processor() -> (Device, Queue) {
    let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
    let adapters = wait(instance.enumerate_adapters(Backends::VULKAN));
    let adapter = adapters.iter().find(|adapter| adapter.get_info().device_type == DeviceType::Cpu);
    let adapter = adapter.expect("no llvmpipe");
    let descriptor = DeviceDescriptor {
        required_features: f4_render::NEEDED,
        required_limits: adapter.limits(),
        ..DeviceDescriptor::default()
    };
    wait(adapter.request_device(&descriptor)).unwrap()
}

/// A model and where it is.
struct Model {
    file: Nif,
    place: Transform,
}

impl Model {
    fn new(path: &str, place: Transform) -> Self {
        let data = FILES.read(&in_folder(&path.replace('/', "\\"), r"Meshes\")).unwrap();
        Self { file: at_rest(Nif::read(&data).unwrap()), place }
    }

    /// Where its corners are that are drawn.
    fn corners(&self) -> impl Iterator<Item = Vec3> {
        parts(&self.file).into_iter().flat_map(|part| {
            let layout = part.shape.geometry.layout;
            let is_drawn = surface(&self.file, part.shape).is_some()
                || matches!(self.file.get(part.shape.geometry.shader), Some(Block::BSEffectShaderProperty(_)));
            let corners = if !is_drawn {
                Vec::new()
            } else if part.bones.is_empty() {
                let start = layout.offset(VertexPart::Position).unwrap();
                let place = part.place.in_mesh();
                let corners = part.shape.vertices.chunks_exact(layout.size());
                corners.map(|corner| place.point(position(&corner[start..], layout))).collect()
            } else {
                skin::corners(layout, &part.shape.vertices, &part.bones).unwrap()
            };
            corners.into_iter().map(|corner| self.place.point(corner)).collect::<Vec<_>>()
        })
    }

    /// The sphere around it where it stands.
    fn bounds(&self) -> Sphere {
        extent(&self.file).transformed(&self.place)
    }
}

fn position(corner: &[u8], layout: VertexLayout) -> Vec3 {
    let number = |axis: usize| {
        if layout.has_full_precision() {
            f32::from_le_bytes(*corner[axis * 4..].first_chunk().unwrap())
        } else {
            f16::from_le_bytes(*corner[axis * 2..].first_chunk().unwrap()).to_f32()
        }
    };
    Vec3::from([0, 1, 2].map(number))
}

/// How a shape of a model looks, if its look is in a file. A few parts of the game's own models name none.
fn surface(file: &Nif, shape: &TriShape) -> Option<(Surface, Features)> {
    let Some(Block::BSLightingShaderProperty(shader)) = file.get(shape.geometry.shader) else { return None };
    let shader = &shader.surface.shader;
    let data = FILES.read(&in_folder(&shader.object.name, r"Materials\")).ok()?;
    Some((Surface::read(&data).unwrap(), Features::from_bits_retain(shader.flags)))
}

/// A part of a model on the graphics card.
struct Part {
    mesh: Mesh,
    place: Transform,
    bones: Vec<Transform>,
    surface: Surface,
    look: Look,
    technique: Technique,
    textures: [(Slot, TextureView); 5],
}

/// A part that one sees through, such as the glass of a bottle.
struct Clear {
    mesh: Mesh,
    place: Transform,
    look: effect_pass::Look,
    textures: [(effect_pass::Slot, TextureView); 5],
    tiling: Tiling,
}

/// The parts of models that one sees through, which do not change here.
fn clear(device: &Device, queue: &Queue, models: &[&Model]) -> Vec<Clear> {
    use effect_pass::Slot;
    let parts = models.iter().flat_map(|model| parts(&model.file).into_iter().map(|part| (*model, part)));
    let clear = parts.filter_map(|(Model { file, place }, part)| {
        let geometry = &part.shape.geometry;
        let Some(Block::BSEffectShaderProperty(shader)) = file.get(geometry.shader) else { return None };
        let data = FILES.read(&in_folder(&shader.shader.object.name, r"Materials\")).ok()?;
        let effect = Effect::read(&data).unwrap();
        let look = effect_pass::Look::new(Features::from_bits_retain(shader.shader.flags), &effect);
        let names = &effect.parts;
        let textures = [
            (Slot::Base, &names.base_texture),
            (Slot::Normal, &names.normal_texture),
            (Slot::Palette, &names.palette_texture),
            (Slot::Environment, &names.environment_texture),
            (Slot::EnvironmentMask, &names.environment_mask_texture),
        ];
        Some(Clear {
            mesh: Mesh::new(device, part.shape),
            place: *place * part.place.in_mesh(),
            look: look.with_layout(geometry.layout, false),
            textures: textures.map(|(slot, name)| {
                let found = FILES.read_texture(&in_folder(&name.0, r"Textures\"));
                let found = found.unwrap_or_else(|_| slot.substitute(!name.0.is_empty()));
                (slot, upload(device, queue, &found, slot.has_colors()))
            }),
            tiling: effect.common.tiling,
        })
    });
    clear.collect()
}

/// The solid parts of models.
fn solid(device: &Device, queue: &Queue, models: &[&Model]) -> Vec<Part> {
    let mut all = Vec::new();
    for Model { file, place } in models {
        for part in parts(file) {
            let geometry = &part.shape.geometry;
            let Some((surface, features)) = surface(file, part.shape) else { continue };
            let fitted = fitted_bones(file, part.shape);
            let mut look = Look::new(features, &surface);
            let shine = surface.parts.specular_color * surface.parts.specular_scale;
            look.features.set(Features::SKINNED, fitted.is_some());
            look.features = look.features.fit_to(geometry.layout, fitted.is_some(), shine);
            let shape = Shape {
                blend: look.blend,
                is_see_through: look.alpha < 1.0,
                has_alpha_test: surface.common.alpha_test,
                ..Shape::default()
            };
            let technique = Technique::new(look.features, &shape);
            let names = &surface.parts;
            let textures = [
                (Slot::Diffuse, &names.diffuse_texture),
                (Slot::Normal, &names.normal_texture),
                (Slot::SmoothSpecular, &names.smooth_specular_texture),
                (Slot::Glow, &names.glow_texture),
                (Slot::Palette, &names.palette_texture),
            ];
            let textures = textures.map(|(slot, name)| {
                // Not everybody has all archives with textures.
                let found = FILES.read_texture(&in_folder(&name.0, r"Textures\")).unwrap_or_else(|_| slot.substitute());
                (slot, upload(device, queue, &found, slot.has_colors()))
            });
            let mesh = Mesh::new(device, part.shape);
            all.push(Part {
                mesh: match fitted {
                    Some(fitted) => mesh.with_bones(fitted),
                    None => mesh,
                },
                place: *place * part.place.in_mesh(),
                bones: part.bones.iter().map(|&bone| *place * bone).collect(),
                surface,
                look,
                technique,
                textures,
            });
        }
    }
    all
}

/// What is solid in a picture, as colors and how much each pixel hides.
struct Picture(Vec<[u8; 4]>);

impl Picture {
    /// Draws models as a stage has them.
    fn of<const N: usize>(models: [&Model; N], view: &View, light: &Lights, glow: Option<Glow>) -> Self {
        let (device, queue) = processor();
        let package = FILES.read(r"ShadersFX\Shaders011.fxp").unwrap();
        let groups = read_shaders(&package).unwrap();
        let mut pass = ThingPass::new((&device, &queue), &groups, SIZE).unwrap();
        let mut shadows = ShadowPass::new(&device, &groups).unwrap();
        let mut effects = EffectPass::new(&device, &groups, pass.frame()).unwrap();
        let seen = Seen::new(&View::CAMERA, &view.frustum(SIZE));
        let solid = solid(&device, &queue, &models);
        let clear = clear(&device, &queue, &models);
        assert!(!solid.is_empty());
        let (mut objects, mut layers, mut casters) = (Vec::new(), Vec::new(), Vec::new());
        for part in &clear {
            let textures = &part.textures.each_ref().map(|(slot, texture)| (*slot, texture));
            let two_sided = part.look.features.contains(Features::TWO_SIDED);
            let material = effect_pass::Material { look: &part.look, textures, tiling: part.tiling, two_sided };
            let place = (&part.place).into();
            match effects.prepare(&part.mesh, &material, place, (&seen, light), pass.depth()).unwrap() {
                Prepared::OnSurface(object) => objects.push(object),
                Prepared::Over(layer) => layers.push(layer),
            }
        }
        for part in &solid {
            let pose = Pose { place: &part.place, bones: &part.bones };
            let Common { tiling, two_sided, alpha_test, .. } = part.surface.common;
            let textures = &part.textures.each_ref().map(|(slot, texture)| (*slot, texture));
            let material = Material { technique: part.technique, look: &part.look, textures, tiling, two_sided };
            objects.push(pass.geometry.prepare(&part.mesh, &material, [pose; 2]).unwrap());
            casters.extend(shadows.prepare(&part.mesh, &material, alpha_test, pose).unwrap());
        }
        let glow = glow.map(|glow| (glow, PartColors::default(), false));
        let thing = Thing { objects: &objects, layers: &layers, casters: &casters, lights: light, glow };
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        let image = pass.draw((&queue, &mut commands), &seen, &thing).unwrap();

        let [width, height] = SIZE;
        let buffer = device.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(width * height * 4),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None };
        let copy = TexelCopyBufferInfo { buffer: &buffer, layout };
        commands.copy_texture_to_buffer(image.as_image_copy(), copy, image.size());
        queue.submit([commands.finish()]);
        buffer.slice(..).map_async(MapMode::Read, |result| result.unwrap());
        device.poll(PollType::wait_indefinitely()).unwrap();
        Self(buffer.slice(..).get_mapped_range().unwrap().as_chunks().0.to_vec())
    }

    /// Writes it over gray squares, if somebody wants to look at it.
    fn save(&self, name: &str) {
        let Some(folder) = std::env::var_os("F4_PICTURES").map(PathBuf::from) else { return };
        let [width, height] = SIZE;
        let pixels = self.0.iter().zip(0_u32..).flat_map(|(&[red, green, blue, cover], number)| {
            let is_dark = (number % width / 16 + number / width / 16).is_multiple_of(2);
            let behind = if is_dark { 60.0 } else { 80.0 } * (1.0 - f32::from(cover) / 255.0);
            [red, green, blue].map(|color| (f32::from(color) + behind) as u8)
        });
        let contents = [format!("P6 {width} {height} 255\n").into_bytes(), pixels.collect()].concat();
        fs::write(folder.join(format!("{name}.ppm")), contents).unwrap();
    }

    /// The pixels where something is, with their places from the upper left corner.
    fn covered(&self) -> impl Iterator<Item = (Vec2, [u8; 4])> {
        self.0.iter().zip(0_u32..).filter(|([.., cover], _)| *cover > 0).map(|(&pixel, number)| {
            (Vec2::new((number % SIZE[0]) as f32 + 0.5, (number / SIZE[0]) as f32 + 0.5), pixel)
        })
    }

    /// How bright it is where something is.
    fn brightness(&self) -> f32 {
        let (mut sum, mut count) = (0.0, 0);
        for (_, [red, green, blue, _]) in self.covered() {
            sum += f32::from(red) + f32::from(green) + f32::from(blue);
            count += 3;
        }
        sum / count as f32
    }

    /// How green it is at most one pixel from the upper and lower edges of what is drawn, and how green elsewhere.
    fn green(&self) -> [f32; 2] {
        let width = SIZE[0] as usize;
        let mut sums = [(0.0, 0.0); 2];
        for (number, &[_, green, ..]) in self.0.iter().enumerate().filter(|(_, pixel)| pixel[3] > 0) {
            let is_clear = |at: usize| self.0.get(at).is_none_or(|pixel| pixel[3] == 0);
            let is_inside = !is_clear(number.wrapping_sub(width)) && !is_clear(number + width);
            let (sum, count) = &mut sums[usize::from(is_inside)];
            *sum += f32::from(green);
            *count += 1.0;
        }
        sums.map(|(sum, count)| sum / count)
    }

    /// Whether what is drawn is where the corners of a model are, and nowhere else.
    #[track_caller]
    fn check(&self, view: &View, model: &Model) {
        let size = Vec2::new(SIZE[0] as f32, SIZE[1] as f32);
        let corners = model.corners().map(|corner| {
            let place = view.in_picture(corner, SIZE).unwrap();
            Vec2::new(place.x, 1.0 - place.y) * size
        });
        let (low, high) = edges(corners);
        let (first, last) = edges(self.covered().map(|(pixel, _)| pixel));
        // A pixel counts if its middle is covered.
        assert!(first.cmpge(low - 1.0).all() && last.cmple(high + 1.0).all(), "{first} {last} for {low} {high}");
        assert!((last - first).cmpgt((high - low) * 0.9 - 2.0).all(), "{first} {last} for {low} {high}");
        assert!(self.covered().count() > 1000);
        assert_eq!(self.0[0], [0; 4], "the background is clear");
    }
}

/// The smallest and the largest coordinates.
fn edges(points: impl Iterator<Item = Vec2>) -> (Vec2, Vec2) {
    points.fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(low, high), point| (low.min(point), high.max(point)))
}

/// The lights of a stage for the renderer.
fn lamps(all: &[Light], target: Sphere) -> Vec<Lamp> {
    let lamp = |light: &Light| {
        let Light { place, color, radius, brightness, shape } = *light;
        match shape {
            LightShape::Ball => lights::lamp(place, color, radius, brightness),
            LightShape::Cone { width, has_shadows } => {
                let Cone { rotation, radius, near } = light.cone(Some(target));
                let shadow = has_shadows.then_some([near, Cone::SHADOW_OFFSET]);
                lights::cone(lights::lamp(place, color, radius, brightness), rotation, width, shadow)
            }
        }
    };
    all.iter().map(lamp).collect()
}

fn camera() -> CameraSettings {
    CameraSettings::default()
}

/// An item in the middle of a menu, as its form wants to be shown.
fn shown(part_of_path: &str, spot: Spot, stage: &Stage) -> Model {
    let all = exhibits();
    let found = all.iter().find(|(_, exhibit)| exhibit.path.to_ascii_lowercase().contains(part_of_path));
    let (_, exhibit) = found.unwrap_or_else(|| panic!("nothing with {part_of_path} can be carried"));
    let mut model = Model::new(&exhibit.path, Transform::IDENTITY);
    let mut showcase = Showcase::new(ShowcaseSettings::default(), stage.view, SIZE);
    showcase.settings.is_on = true;
    showcase.is_centered = true;
    showcase.spot = spot;
    assert_ne!(showcase.ask(0), Need::Nothing);
    let bounds = extent(&model.file);
    let item =
        Item { bounds, own_place: Transform::IDENTITY, preview: exhibit.preview.cloned(), can_turn: exhibit.can_turn };
    showcase.show(&0, item);
    model.place = showcase.transform().unwrap();
    model
}

/// A thing in a container, which shines as a whole, and things at a workbench.
#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn items_are_drawn_where_they_are_shown() {
    let places = usual::Places::default();
    let light = usual::item_lights(&usual::ItemLights::default());
    let stage = usual::container(&usual::Glass::default(), &camera());
    let item = shown("baseballbat", usual::container_spot(&places), &stage);
    let light_here = lights::lights(lamps(&light, item.bounds()), None);
    let plain = Picture::of([&item], &stage.view, &light_here, None);
    plain.save("container without its glow");
    plain.check(&stage.view, &item);
    assert!(plain.brightness() > 10.0, "{}", plain.brightness());

    let item = shown("baseballbat", usual::container_spot(&places), &stage);
    let glowing = Picture::of([&item], &stage.view, &light_here, Some(Glow { is_all: true, ..Glow::default() }));
    glowing.save("container");
    // What faces to the side shines more, as one sees its edge.
    let [at_edge, inside] = glowing.green();
    assert!(at_edge > inside * 1.3, "{at_edge} {inside}");
    let is_greener = glowing.covered().filter(|(_, [red, green, ..])| green > red).count();
    assert!(is_greener > plain.covered().count() / 2, "{is_greener}");

    let stage = usual::workbench(BenchLook::Plain, &camera());
    for (name, path) in [("armor", "raider01go"), ("food", "nukacolabottle"), ("box", "lunchbox")] {
        let item = shown(path, usual::workbench_spot(false, &places), &stage);
        let light_here = lights::lights(lamps(&light, item.bounds()), None);
        let picture = Picture::of([&item], &stage.view, &light_here, None);
        picture.save(&format!("workbench with {name}"));
        picture.check(&stage.view, &item);
        // One sees what is behind the glass of a bottle, and nothing through the others.
        let is_clear = picture.covered().any(|(_, [.., cover])| cover < 255);
        assert_eq!(is_clear, name == "food", "{name}");
    }
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn the_lock_is_drawn_with_its_pick() {
    let settings = LockSettings::default();
    let stage = usual::lock(&usual::LockLight::default(), &camera());
    let at = |translation| Transform { translation, ..Transform::IDENTITY };
    let lock = Model::new(LOCK, at(settings.lock(SIZE)));
    let pick = Model::new(pick_model(false), settings.pick(0.0, 0.0, SIZE));
    let light = lights::lights(lamps(&stage.front_lights, lock.bounds()), None);
    let picture = Picture::of([&lock, &pick], &stage.view, &light, None);
    picture.save("lock");
    assert!(picture.covered().count() > 1000);
    assert!(picture.brightness() > 5.0, "{}", picture.brightness());
    // Above the lock there is only the pick, and nothing at its sides.
    assert_eq!(picture.0[0], [0; 4]);
}

#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn books_are_drawn_before_their_light() {
    let stage = usual::book(&usual::BookLight::default(), &camera());
    // `fBookDistance`.
    const AWAY: f32 = 110.0;
    let middle = Vec2::new(SIZE[0] as f32, SIZE[1] as f32) / 2.0;
    // The page lies on its back in its file.
    let rotation = Mat3::from_rotation_x(FRAC_PI_2);
    let place = Transform { rotation, translation: stage.view.behind_pixel(middle, SIZE, AWAY), scale: 1.0 };
    let book = Model::new(r"Interface\Newspaper\Note.nif", place);
    let light = lights::lights(lamps(&stage.front_lights, book.bounds()), None);
    let picture = Picture::of([&book], &stage.view, &light, None);
    picture.save("book");
    picture.check(&stage.view, &book);
}

/// Cones with shadows light what turns while the game loads, and the sun what one can build.
#[test]
#[ignore = "needs the game's files, and llvmpipe"]
fn large_things_are_lit_from_their_side() {
    let light = usual::loading_lights(&usual::LoadingLights::default());
    let stage = usual::backdrop(false, &camera());
    let bench = |away: f32, size: f32| {
        let mut bench =
            Model::new(r"Furniture\Workstations\WorkbenchWeapons\WorkbenchWeaponsA.nif", Transform::IDENTITY);
        let bounds = extent(&bench.file);
        let scale = size / bounds.radius;
        let rotation = Mat3::from_rotation_z(0.6);
        bench.place = Transform { rotation, scale, translation: Vec3::Y * away - rotation * bounds.center * scale };
        bench
    };
    let model = bench(400.0, 60.0);
    let cones = lights::lights(lamps(&light, model.bounds()), None);
    let with_cones = Picture::of([&model], &stage.view, &cones, None);
    with_cones.save("loading");
    with_cones.check(&stage.view, &model);
    assert!(with_cones.brightness() > 5.0, "{}", with_cones.brightness());

    let stage = usual::workshop(SIZE, &usual::WorkshopLook::default(), &camera());
    let model = bench(400.0, 30.0);
    let sun = stage.sun.unwrap();
    let sunny = lights::lights(Vec::new(), Some((sun.rotation.x_axis, sun.color, sun.brightness)));
    let picture = Picture::of([&model], &stage.view, &sunny, None);
    picture.save("workshop");
    picture.check(&stage.view, &model);
    assert!(picture.brightness() > 5.0, "{}", picture.brightness());
    let dark = Picture::of([&model], &stage.view, &lights::lights(Vec::new(), None), None);
    assert!(dark.brightness() < picture.brightness() / 2.0, "{}", dark.brightness());
}
