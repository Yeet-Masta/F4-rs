//! Puts the meshes of a cell on the graphics card and draws them.

use std::{
    pin::pin,
    rc::Rc,
    task::{Poll, Waker},
};

use anyhow::{Context, Result};
use f4_core::maths::Transform;
use f4_formats::{
    material::{Common, Effect, Surface},
    nif::{Nif, shape::VertexPart},
    shader::read_shaders,
};
use f4_platform::files::Files;
use f4_render::{
    Features, Frame, FrameBuffer, View, draw_layers,
    effect_pass::{self, EffectPass},
    forward_pass::{self, ForwardPass},
    frame::{Fog, HairShine},
    geometry_pass::{self, GeometryPass, Shape, Targets, Technique},
    light::{LightPass, LightTargets, Lights},
    mesh::{Mesh, Pose},
    surface::Look,
};
use f4_scene::model::Appearance;
use glam::Mat4;
use wgpu::*;

use super::library::{Library, Model, Part};

/// A finished picture.
pub struct Picture {
    /// Its pixels from the top left in rows, with red, green and blue as screens show them.
    pub pixels: Vec<[u8; 3]>,
}

impl Picture {
    /// Its width and height.
    pub const SIZE: [u32; 2] = [1280, 720];
}

/// Collects what there is to draw.
pub struct Painter<'a> {
    library: Library<'a>,
    device: Device,
    queue: Queue,
    solid: Vec<Thing<Rc<Surface>, SurfaceLook>>,
    clear: Vec<Thing<Rc<Surface>, ClearLook>>,
    effects: Vec<Thing<Rc<Effect>, EffectLook>>,
}

/// Triangles with their place and look.
struct Thing<M, L> {
    mesh: Rc<Mesh>,
    place: Transform,
    bones: Vec<Transform>,
    material: M,
    look: L,
}

struct SurfaceLook {
    technique: Technique,
    look: Look,
    textures: [(geometry_pass::Slot, TextureView); 5],
}

struct ClearLook {
    look: Look,
    textures: [(geometry_pass::Slot, TextureView); 5],
    environment: TextureView,
}

struct EffectLook {
    look: effect_pass::Look,
    textures: [(effect_pass::Slot, TextureView); 5],
}

impl<M, L> Thing<M, L> {
    fn new(part: &Part, place: &Transform, material: M, look: L) -> Self {
        Self {
            mesh: part.mesh.clone(),
            place: *place * part.place,
            bones: part.bones.iter().map(|&bone| *place * bone).collect(),
            material,
            look,
        }
    }

    fn pose(&self) -> Pose<'_> {
        Pose { place: &self.place, bones: &self.bones }
    }
}

impl<'a> Painter<'a> {
    /// Uses the first graphics card, or the processor if there is none.
    pub fn new(files: &'a Files) -> Result<Self> {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let adapters = wait(instance.enumerate_adapters(Backends::VULKAN));
        let is_card = |adapter: &&Adapter| adapter.get_info().device_type != DeviceType::Cpu;
        let adapter =
            adapters.iter().find(is_card).or(adapters.first()).context("there is no graphics card with Vulkan")?;
        let (device, queue) = wait(adapter.request_device(&DeviceDescriptor {
            required_features: f4_render::NEEDED,
            required_limits: adapter.limits(),
            ..DeviceDescriptor::default()
        }))?;
        let library = Library::new(files, device.clone(), queue.clone());
        Ok(Self { library, device, queue, solid: Vec::new(), clear: Vec::new(), effects: Vec::new() })
    }

    /// What could not be drawn as it should be, and how often.
    pub fn problems(&self) -> impl Iterator<Item = (&str, usize)> {
        self.library.problems()
    }

    /// A mesh file, if it can be read.
    pub fn mesh(&mut self, path: &str) -> Option<Rc<Nif>> {
        self.library.model(path).map(|model| model.file)
    }

    /// Adds what a thing looks like.
    pub fn add(&mut self, look: &Appearance<'_>, place: &Transform) {
        let Some(Model { parts, .. }) = self.library.model(look.path) else { return };
        for part in &*parts {
            if part.look.is_effect {
                self.add_effect(part, look, place);
            } else {
                self.add_surface(part, look, place);
            }
        }
    }

    fn add_surface(&mut self, part: &Part, look: &Appearance<'_>, place: &Transform) {
        use geometry_pass::Slot;
        let (library, name, layout) = (&mut self.library, &part.look.material, part.look.layout);
        let swapped = look.material(name).and_then(|new| library.surface(&new));
        let Some(surface) = swapped.or_else(|| library.surface(name)) else { return };
        let parts = &surface.parts;
        let color = look.color(name);
        let mut look = Look::new(part.look.features, &surface);
        look.palette_scale = color.unwrap_or(look.palette_scale);
        look.features.set(Features::SKINNED, part.look.has_bones);
        look.features = look.features.fit_to(layout, part.look.has_bones, parts.specular_color * parts.specular_scale);
        let shape = Shape {
            blend: look.blend,
            is_see_through: look.alpha < 1.0,
            has_alpha_test: surface.common.alpha_test,
            has_face_data: part.look.has_face_data,
            ..Shape::default()
        };
        let technique = Technique::new(look.features, &shape);
        if technique.contains(Technique::MASK) {
            return library.note("material that fades into dots, which is not drawn yet".to_owned());
        }
        let textures = [
            (Slot::Diffuse, &parts.diffuse_texture),
            (Slot::Normal, &parts.normal_texture),
            (Slot::SmoothSpecular, &parts.smooth_specular_texture),
            (Slot::Glow, &parts.glow_texture),
            (Slot::Palette, &parts.palette_texture),
        ]
        .map(|(slot, file)| (slot, library.surface_texture(slot, &file.0)));
        if look.blend.is_some() && !technique.contains(Technique::BLEND) {
            let environment = &parts.environment_texture.0;
            let environment = library.effect_texture(effect_pass::Slot::Environment, environment);
            return self.clear.push(Thing::new(
                part,
                place,
                surface.clone(),
                ClearLook { look, textures, environment },
            ));
        }
        let look = SurfaceLook { technique, look, textures };
        self.solid.push(Thing::new(part, place, surface.clone(), look));
    }

    fn add_effect(&mut self, part: &Part, look: &Appearance<'_>, place: &Transform) {
        use effect_pass::Slot;
        let (library, name) = (&mut self.library, &part.look.material);
        let swapped = look.material(name).and_then(|new| library.effect(&new));
        let Some(effect) = swapped.or_else(|| library.effect(name)) else { return };
        let parts = &effect.parts;
        let mut look = effect_pass::Look::new(part.look.features, &effect);
        if look.features.intersects(Features::REFRACTION | Features::TEMPORARY_REFRACTION) {
            return library.note("effect that bends what is behind it, which is not drawn yet".to_owned());
        }
        look.features.set(Features::SKINNED, part.look.has_bones);
        // The game takes colors that are the first part of a vertex for missing.
        let has_colors = part.look.layout.offset(VertexPart::Color).is_some_and(|offset| offset != 0);
        look.features.set(Features::VERTEX_COLORS, has_colors);
        let textures = [
            (Slot::Base, &parts.base_texture),
            (Slot::Normal, &parts.normal_texture),
            (Slot::Palette, &parts.palette_texture),
            (Slot::Environment, &parts.environment_texture),
            (Slot::EnvironmentMask, &parts.environment_mask_texture),
        ]
        .map(|(slot, file)| (slot, library.effect_texture(slot, &file.0)));
        self.effects.push(Thing::new(part, place, effect.clone(), EffectLook { look, textures }));
    }

    /// Draws everything.
    pub fn draw(&mut self, view: &View, lights: &Lights, fog: Fog) -> Result<Picture> {
        let package = self.library.files.read(r"ShadersFX\Shaders011.fxp").context("cannot read the shaders")?;
        let groups = read_shaders(&package)?;
        let device = self.device.clone();
        let frame = FrameBuffer::new(&device);
        frame.set(&self.queue, &still_frame(view, fog));
        let mut geometry_pass = GeometryPass::new(&device, &groups, &frame)?;
        let light_pass = LightPass::new(&device, &groups, &frame)?;
        let mut effect_pass = EffectPass::new(&device, &groups, &frame)?;
        let mut forward_pass = ForwardPass::new(&device, &groups, &frame)?;
        let [width, height] = Picture::SIZE;
        let targets = Targets::new(&device, width, height);
        let lit = LightTargets::new(&device, width, height);

        let mut objects = Vec::new();
        for thing in &self.solid {
            let SurfaceLook { technique, look, textures } = &thing.look;
            let Common { tiling, two_sided, .. } = thing.material.common;
            let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
            let material = geometry_pass::Material { technique: *technique, look, textures, tiling, two_sided };
            match geometry_pass.prepare(&thing.mesh, &material, [thing.pose(); 2]) {
                Ok(object) => objects.push(object),
                Err(error) => self.library.note(error.to_string()),
            }
        }
        let mut layers = Vec::new();
        for thing in &self.clear {
            let ClearLook { look, textures, environment } = &thing.look;
            let Common { tiling, two_sided, .. } = thing.material.common;
            let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
            let material = forward_pass::Material { look, textures, environment, tiling, two_sided };
            match forward_pass.prepare(&thing.mesh, &material, thing.pose(), (view, lights)) {
                Ok(layer) => layers.push(layer),
                Err(error) => self.library.note(error.to_string()),
            }
        }
        for thing in &self.effects {
            let EffectLook { look, textures } = &thing.look;
            let Common { tiling, two_sided, .. } = thing.material.common;
            let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
            let material = effect_pass::Material { look, textures, tiling, two_sided };
            match effect_pass.prepare(&thing.mesh, &material, thing.pose(), (view, lights), &targets.depth) {
                Ok(layer) => layers.push(layer),
                Err(error) => self.library.note(error.to_string()),
            }
        }

        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        geometry_pass.draw(&mut commands, &targets, &objects);
        light_pass.draw(&mut commands, &targets, &lit, view, lights)?;
        draw_layers(&mut commands, &lit.image, &targets.depth, &layers);
        self.read_back(commands, &lit.image)
    }

    fn read_back(&self, mut commands: CommandEncoder, image: &Texture) -> Result<Picture> {
        const PIXEL: u32 = 4;
        let row = (image.width() * PIXEL).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&BufferDescriptor {
            label: None,
            size: u64::from(row * image.height()),
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
        let to = TexelCopyBufferInfo { buffer: &buffer, layout };
        commands.copy_texture_to_buffer(image.as_image_copy(), to, image.size());
        self.queue.submit([commands.finish()]);
        buffer.slice(..).map_async(MapMode::Read, |_| {});
        self.device.poll(PollType::wait_indefinitely())?;
        let data = buffer.slice(..).get_mapped_range()?;
        let rows = data.chunks_exact(row as usize).map(|pixels| &pixels[..(image.width() * PIXEL) as usize]);
        let pixels = rows.flat_map(|row| row.as_chunks().0.iter().copied().map(on_screen));
        Ok(Picture { pixels: pixels.collect() })
    }
}

/// The frame of a camera that does not move, in dry weather.
fn still_frame(view: &View, fog: Fog) -> Frame {
    Frame {
        view: *view,
        steady_projection: view.projection,
        previous_view: *view,
        first_person_inverse: Mat4::IDENTITY,
        hair: HairShine::default(),
        wetness: 0.0,
        rain: 0.0,
        fog,
    }
}

/// The color that a screen shows for a pixel with the format `Rg11b10Ufloat`. What is too bright becomes white.
fn on_screen(pixel: [u8; 4]) -> [u8; 3] {
    /// The bits of a number of the format, of which these are behind the binary point.
    fn number(bits: u32, precision: u32) -> f32 {
        const LEAST: i32 = -14;
        let exponent = (bits >> precision & 0x1f) as i32;
        let fraction = (bits & ((1 << precision) - 1)) as f32 / (1 << precision) as f32;
        if exponent == 0 { fraction * 2_f32.powi(LEAST) } else { (1.0 + fraction) * 2_f32.powi(exponent - 1 + LEAST) }
    }
    let bits = u32::from_le_bytes(pixel);
    [(bits & 0x7ff, 6), (bits >> 11 & 0x7ff, 6), (bits >> 22, 5)].map(|(bits, precision)| {
        let light = number(bits, precision).clamp(0.0, 1.0);
        let shown = if light <= 0.003_130_8 { light * 12.92 } else { light.powf(1.0 / 2.4).mul_add(1.055, -0.055) };
        (shown * 255.0).round() as u8
    })
}

fn wait<T>(work: impl Future<Output = T>) -> T {
    let mut work = pin!(work);
    loop {
        if let Poll::Ready(result) = work.as_mut().poll(&mut std::task::Context::from_waker(Waker::noop())) {
            return result;
        }
        std::thread::yield_now();
    }
}
