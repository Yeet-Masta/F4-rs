//! Puts the meshes of a cell on the graphics card and draws them.

use std::{
    collections::{BTreeMap, HashMap},
    pin::pin,
    rc::Rc,
    task::{Poll, Waker},
};

use anyhow::{Context, Result, anyhow};
use f4_core::maths::Transform;
use f4_formats::{
    material::Surface,
    nif::{
        Block, Nif,
        shape::{TriShape, VertexPart},
    },
    shader::read_shaders,
};
use f4_platform::files::{Files, in_folder};
use f4_render::{
    Features, Frame, FrameBuffer, View,
    frame::{Fog, HairShine},
    geometry_pass::{self, GeometryPass, Mesh, Pose, Shape, Slot, Targets, Technique},
    light::{LightPass, LightTargets, Lights},
    surface::Look,
    texture::upload,
};
use f4_scene::{mesh, model::Appearance};
use glam::Mat4;
use wgpu::*;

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
    files: &'a Files,
    device: Device,
    queue: Queue,
    models: HashMap<String, Option<Model>>,
    materials: HashMap<String, Option<Rc<Surface>>>,
    textures: HashMap<(String, bool), Option<TextureView>>,
    substitutes: HashMap<Slot, TextureView>,
    things: Vec<Thing>,
    problems: BTreeMap<String, usize>,
}

/// A mesh file on the graphics card.
#[derive(Clone)]
struct Model {
    file: Rc<Nif>,
    parts: Rc<[Part]>,
}

struct Part {
    mesh: Rc<Mesh>,
    place: Transform,
    bones: Vec<Transform>,
    look: PartLook,
}

/// What a mesh says about the look of its triangles.
#[derive(Clone)]
struct PartLook {
    features: Features,
    /// In the folder `Materials`, which is not in the name.
    material: String,
    has_bones: bool,
    has_face_data: bool,
    layout: f4_formats::nif::shape::VertexLayout,
}

struct Thing {
    mesh: Rc<Mesh>,
    place: Transform,
    bones: Vec<Transform>,
    technique: Technique,
    look: Look,
    textures: [(Slot, TextureView); 5],
    surface: Rc<Surface>,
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
        Ok(Self {
            files,
            device,
            queue,
            models: HashMap::new(),
            materials: HashMap::new(),
            textures: HashMap::new(),
            substitutes: HashMap::new(),
            things: Vec::new(),
            problems: BTreeMap::new(),
        })
    }

    /// What could not be drawn as it should be, and how often.
    pub fn problems(&self) -> impl Iterator<Item = (&str, usize)> {
        self.problems.iter().map(|(problem, &count)| (&problem[..], count))
    }

    /// A mesh file, if it can be read.
    pub fn mesh(&mut self, path: &str) -> Option<Rc<Nif>> {
        self.model(path).map(|model| model.file)
    }

    /// Adds what a thing looks like.
    pub fn add(&mut self, look: &Appearance<'_>, place: &Transform) {
        let Some(Model { parts, .. }) = self.model(look.path) else { return };
        for part in &*parts {
            self.add_part(part, look, place);
        }
    }

    fn add_part(&mut self, part: &Part, look: &Appearance<'_>, place: &Transform) {
        let PartLook { features, ref material, has_bones, has_face_data, layout } = part.look;
        let swapped = look.material(material).and_then(|new| self.material(&new));
        let Some(surface) = swapped.or_else(|| self.material(material)) else { return };
        if surface.common.blend.is_some() {
            return self.note("material that shines through, which is not drawn yet".to_owned());
        }
        let parts = &surface.parts;
        let color = look.color(material);
        let mut look = Look::new(features, &surface);
        look.palette_scale = color.unwrap_or(look.palette_scale);
        look.features.set(Features::SKINNED, has_bones);
        look.features = look.features.fit_to(layout, has_bones, parts.specular_color * parts.specular_scale);
        let shape = Shape { has_alpha_test: surface.common.alpha_test, has_face_data, ..Shape::default() };
        let textures = [
            (Slot::Diffuse, &parts.diffuse_texture),
            (Slot::Normal, &parts.normal_texture),
            (Slot::SmoothSpecular, &parts.smooth_specular_texture),
            (Slot::Glow, &parts.glow_texture),
            (Slot::Palette, &parts.palette_texture),
        ];
        let textures = textures.map(|(slot, file)| (slot, self.texture(slot, &file.0)));
        self.things.push(Thing {
            mesh: part.mesh.clone(),
            place: *place * part.place,
            bones: part.bones.iter().map(|&bone| *place * bone).collect(),
            technique: Technique::new(look.features, &shape),
            look,
            textures,
            surface,
        });
    }

    fn note(&mut self, problem: String) {
        *self.problems.entry(problem).or_default() += 1;
    }

    /// Takes what could be read and notes what could not.
    fn noted<T>(&mut self, path: &str, result: Result<T>) -> Option<T> {
        result.map_err(|error| self.note(format!("{path}: {error}"))).ok()
    }

    fn model(&mut self, path: &str) -> Option<Model> {
        let path = in_folder(path, r"Meshes\").to_ascii_lowercase();
        if let Some(known) = self.models.get(&path) {
            return known.clone();
        }
        let file = self.files.read(&path).and_then(|data| Nif::read(&data));
        let file = self.noted(&path, file.map_err(Into::into));
        let model = file.map(|file| {
            let mut parts = Vec::new();
            for mesh::Part { shape, place, bones } in mesh::parts(&file) {
                match part_look(&file, shape) {
                    Ok(look) => parts.push(Part { mesh: Rc::new(Mesh::new(&self.device, shape)), place, bones, look }),
                    Err(error) => self.note(error.to_string()),
                }
            }
            Model { file: Rc::new(file), parts: parts.into() }
        });
        self.models.insert(path, model.clone());
        model
    }

    fn material(&mut self, name: &str) -> Option<Rc<Surface>> {
        let path = in_folder(name, MATERIALS).to_ascii_lowercase();
        if let Some(known) = self.materials.get(&path) {
            return known.clone();
        }
        let surface = self.files.read(&path).and_then(|data| Surface::read(&data));
        let surface = self.noted(&path, surface.map_err(Into::into)).map(Rc::new);
        self.materials.insert(path, surface.clone());
        surface
    }

    fn texture(&mut self, slot: Slot, name: &str) -> TextureView {
        let found = if name.is_empty() { None } else { self.texture_file(name, slot.has_colors()) };
        let substitute = || upload(&self.device, &self.queue, &slot.substitute(), slot.has_colors());
        found.unwrap_or_else(|| self.substitutes.entry(slot).or_insert_with(substitute).clone())
    }

    fn texture_file(&mut self, name: &str, has_colors: bool) -> Option<TextureView> {
        let key = (in_folder(name, r"Textures\").to_ascii_lowercase(), has_colors);
        if let Some(known) = self.textures.get(&key) {
            return known.clone();
        }
        let texture = self.files.read_texture(&key.0);
        let texture = self.noted(&key.0, texture.map_err(Into::into));
        let texture = texture.map(|texture| upload(&self.device, &self.queue, &texture, has_colors));
        self.textures.insert(key, texture.clone());
        texture
    }

    /// Draws everything.
    pub fn draw(&mut self, view: &View, lights: &Lights) -> Result<Picture> {
        let package = self.files.read(r"ShadersFX\Shaders011.fxp").context("cannot read the shaders")?;
        let groups = read_shaders(&package)?;
        let device = self.device.clone();
        let frame = FrameBuffer::new(&device);
        frame.set(&self.queue, &still_frame(view));
        let mut pass = GeometryPass::new(&device, &groups, &frame)?;
        let light_pass = LightPass::new(&device, &groups, &frame)?;

        let things = std::mem::take(&mut self.things);
        let mut objects = Vec::new();
        for Thing { mesh, place, bones, technique, look, textures, surface } in &things {
            let textures = textures.each_ref().map(|(slot, texture)| (*slot, texture));
            let material = geometry_pass::Material {
                technique: *technique,
                look,
                textures: &textures,
                tiling: surface.common.tiling,
                two_sided: surface.common.two_sided,
            };
            match pass.prepare(mesh, &material, [Pose { place, bones }; 2]) {
                Ok(object) => objects.push(object),
                Err(error) => self.note(error.to_string()),
            }
        }

        let [width, height] = Picture::SIZE;
        let targets = Targets::new(&device, width, height);
        let lit = LightTargets::new(&device, width, height);
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        pass.draw(&mut commands, &targets, &objects);
        light_pass.draw(&mut commands, &targets, &lit, view, lights)?;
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

const MATERIALS: &str = r"Materials\";

fn part_look(file: &Nif, shape: &TriShape) -> Result<PartLook> {
    let geometry = &shape.geometry;
    let Some(Block::BSLightingShaderProperty(property)) = file.get(geometry.shader) else {
        return Err(anyhow!("part without the usual surface, which is not drawn yet"));
    };
    let shader = &property.surface.shader;
    let path = in_folder(&shader.object.name, MATERIALS);
    Ok(PartLook {
        features: Features::from_bits_retain(shader.flags),
        material: path[MATERIALS.len()..].to_owned(),
        has_bones: geometry.skin.0.is_some(),
        has_face_data: geometry.layout.offset(VertexPart::Eye).is_some(),
        layout: geometry.layout,
    })
}

/// The frame of a camera that does not move, in dry weather without fog.
fn still_frame(view: &View) -> Frame {
    Frame {
        view: *view,
        steady_projection: view.projection,
        previous_view: *view,
        first_person_inverse: Mat4::IDENTITY,
        hair: HairShine::default(),
        wetness: 0.0,
        rain: 0.0,
        fog: Fog::default(),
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
