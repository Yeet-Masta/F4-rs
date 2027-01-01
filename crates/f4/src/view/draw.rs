//! Puts the meshes of a cell on the graphics card and draws them.

use std::{
    array,
    mem::replace,
    pin::pin,
    rc::Rc,
    task::{Poll, Waker},
};

use anyhow::{Context, Result};
use f4_core::maths::Transform;
use f4_formats::{
    material::{Common, Effect, Surface, Tiling},
    nif::{Nif, material::Wetness, shape::VertexPart},
    shader::read_shaders,
};
use f4_forms::{
    Forms,
    material::{TextureSet, Textures},
    water::Water,
};
use f4_platform::files::Files;
use f4_render::{
    Features, Frame, FrameBuffer, Layer, View, draw_layers,
    effect_pass::{self, EffectPass, Prepared},
    finish_pass::{Finish, FinishPass},
    forward_pass::{self, ForwardPass},
    frame::Fog,
    geometry_pass::{self, GeometryPass, Shape, Targets, Technique},
    light::{LightPass, LightTargets, Lights},
    mesh::{Mesh, Pose},
    sky_pass::{SkyPass, glare_size},
    surface::Look,
    water_pass::WaterPass,
};
use f4_scene::{land::Ground, model::Appearance, sky::Sky, water::Outside};
use glam::Vec3;
use wgpu::*;

use super::{
    library::{Library, Model, Part},
    sky::{Glare, SkyThings},
    waters::WaterThing,
};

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
    camera: View,
    library: Library<'a>,
    device: Device,
    queue: Queue,
    solid: Vec<Thing<Rc<Surface>, SurfaceLook>>,
    clear: Vec<Thing<Rc<Surface>, ClearLook>>,
    effects: Vec<Thing<Rc<Effect>, EffectLook>>,
    lands: Vec<Land>,
    sky: Option<SkyThings>,
    waters: Vec<WaterThing>,
}

/// The land of a quarter of a cell.
struct Land {
    mesh: Mesh,
    place: Transform,
    look: Look,
    technique: Technique,
    textures: Vec<(geometry_pass::Slot, TextureView)>,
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

/// How a sort of ground looks.
#[derive(Clone)]
struct GroundLook {
    /// The files for colors, for where it faces, and for how it shines.
    textures: [String; 3],
    wetness: Wetness,
}

impl GroundLook {
    const NO_CHANGE: Wetness = Wetness {
        specular_scale: -1.0,
        specular_power: -1.0,
        specular_min: -1.0,
        environment_scale: -1.0,
        fresnel_power: -1.0,
        metalness: -1.0,
    };

    /// What is there if nothing says how the ground looks.
    fn usual() -> Self {
        let textures = ["d", "n", "s"].map(|part| format!(r"Landscape\Ground\CommonwealthDefault01_{part}.dds"));
        Self { textures, wetness: Self::NO_CHANGE }
    }
}

impl<M, L> Thing<M, L> {
    fn new(part: &Part, place: &Transform, camera: &View, material: M, look: L) -> Self {
        Self {
            mesh: part.mesh.clone(),
            place: part.place.in_world(place, camera),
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
    pub fn new(files: &'a Files, camera: View) -> Result<Self> {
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
        Ok(Self {
            camera,
            library,
            device,
            queue,
            solid: Vec::new(),
            clear: Vec::new(),
            effects: Vec::new(),
            lands: Vec::new(),
            sky: None,
            waters: Vec::new(),
        })
    }

    /// What could not be drawn as it should be, and how often.
    pub fn problems(&self) -> impl Iterator<Item = (&str, usize)> {
        self.library.problems()
    }

    /// A mesh file, if it can be read.
    pub fn mesh(&mut self, path: &str) -> Option<Rc<Nif>> {
        self.library.model(path).map(|model| model.file)
    }

    /// The picture in front of a lamp.
    pub fn mask(&mut self, name: &str) -> Option<TextureView> {
        self.library.mask(name)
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
                &self.camera,
                surface.clone(),
                ClearLook { look, textures, environment },
            ));
        }
        let look = SurfaceLook { technique, look, textures };
        self.solid.push(Thing::new(part, place, &self.camera, surface.clone(), look));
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
        self.effects.push(Thing::new(part, place, &self.camera, effect.clone(), EffectLook { look, textures }));
    }

    /// Adds the land of a quarter of a cell.
    pub fn add_land(&mut self, forms: &Forms, ground: &Ground, place: &Transform) {
        use geometry_pass::Slot;
        let usual = GroundLook::usual();
        let looks: [GroundLook; Ground::GROUNDS] = array::from_fn(|number| {
            let set = ground.textures.get(number).copied().flatten().and_then(|set| forms.get(set));
            set.map_or_else(|| usual.clone(), |set| self.ground_look(&set.data))
        });
        let mut look = Look::land(looks.each_ref().map(|look| look.wetness));
        look.features = look.features.fit_to(Ground::LAYOUT, false, Vec3::ONE);
        let textures = looks.iter().zip(0..).flat_map(|(look, number)| {
            let slots = [Slot::GroundDiffuse(number), Slot::GroundNormal(number), Slot::GroundSmoothSpecular(number)];
            slots.into_iter().zip(&look.textures)
        });
        let textures = textures.map(|(slot, name)| (slot, self.library.surface_texture(slot, name))).collect();
        let triangles = Ground::triangles();
        let mesh = Mesh::from_corners(&self.device, &ground.corners, &triangles, Ground::LAYOUT, ground.bound);
        let technique = Technique::new(look.features, &Shape::default());
        self.lands.push(Land { mesh, place: *place, look, technique, textures });
    }

    /// Adds the water of a mesh file, if it has any. It is in a room if there is nothing outside of it.
    pub fn add_water(&mut self, path: &str, place: &Transform, water: Option<&Water>, outside: Option<&Outside<'_>>) {
        self.waters.extend(WaterThing::all(&mut self.library, path, (place, &self.camera), water, outside));
    }

    /// Adds the sky. `strength` is a factor for how bright it is.
    pub fn add_sky(&mut self, sky: &Sky<'_>, strength: f32) {
        self.sky = Some(SkyThings::new(&mut self.library, &self.device, sky, strength, &self.camera));
    }

    /// How a sort of ground looks. A material file replaces the textures of the record.
    fn ground_look(&mut self, set: &TextureSet) -> GroundLook {
        if let Some(surface) = set.material.as_deref().and_then(|name| self.library.surface(name)) {
            let parts = &surface.parts;
            let files = [&parts.diffuse_texture, &parts.normal_texture, &parts.smooth_specular_texture];
            let wetness = Look::new(Features::empty(), &surface).wetness;
            return GroundLook { textures: files.map(|file| file.0.to_string()), wetness };
        }
        let Textures { color, normal, shine, .. } = &set.textures;
        let textures = [color, normal, shine].map(|name| name.clone().unwrap_or_default());
        GroundLook { textures, wetness: GroundLook::NO_CHANGE }
    }

    /// Draws everything. `colors` is the file with another color for each color, if there is one.
    pub fn draw(&mut self, lights: &Lights, fog: Fog, finish: &Finish, colors: Option<&str>) -> Result<Picture> {
        let package = self.library.files.read(r"ShadersFX\Shaders011.fxp").context("cannot read the shaders")?;
        let groups = read_shaders(&package)?;
        let (device, view) = (self.device.clone(), &self.camera);
        let frame = FrameBuffer::new(&device);
        frame.set(&self.queue, &Frame::still(view, fog));
        let mut geometry_pass = GeometryPass::new(&device, &self.queue, &groups, &frame)?;
        let mut light_pass = LightPass::new(&device, &groups, &frame)?;
        let mut effect_pass = EffectPass::new(&device, &groups, &frame)?;
        let mut forward_pass = ForwardPass::new(&device, &groups, &frame)?;
        let finish_pass = FinishPass::new(&device, &groups, &frame)?;
        let colors = self.library.color_table(colors);
        let [width, height] = Picture::SIZE;
        let targets = Targets::new(&device, width, height);
        let lit = LightTargets::new(&device, width, height);
        let mut water_pass = WaterPass::new(&device, &groups, &frame, &lit.image)?;

        let (mut objects, mut casters) = (Vec::new(), Vec::new());
        for thing in &self.solid {
            let SurfaceLook { technique, look, textures } = &thing.look;
            let Common { tiling, two_sided, .. } = thing.material.common;
            let textures = &textures.each_ref().map(|(slot, texture)| (*slot, texture));
            let material = geometry_pass::Material { technique: *technique, look, textures, tiling, two_sided };
            match geometry_pass.prepare(&thing.mesh, &material, [thing.pose(); 2]) {
                Ok(object) => objects.push(object),
                Err(error) => self.library.note(error.to_string()),
            }
            let has_holes = thing.material.common.alpha_test;
            match light_pass.shadows.prepare(&thing.mesh, &material, has_holes, thing.pose()) {
                Ok(caster) => casters.extend(caster),
                Err(error) => self.library.note(error.to_string()),
            }
        }
        for Land { mesh, place, look, technique, textures } in &self.lands {
            let textures = &textures.iter().map(|(slot, texture)| (*slot, texture)).collect::<Vec<_>>();
            let tiling = Tiling { u: true, v: true };
            let material = geometry_pass::Material { technique: *technique, look, textures, tiling, two_sided: false };
            match geometry_pass.prepare(mesh, &material, [place.into(); 2]) {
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
                Ok(Prepared::OnSurface(object)) => objects.push(object),
                Ok(Prepared::Over(layer)) => layers.push(layer),
                Err(error) => self.library.note(error.to_string()),
            }
        }
        let mut waters = Vec::new();
        for water in &self.waters {
            match water.prepare(&mut water_pass, (view, lights), &targets) {
                Ok(water) => waters.push(water),
                Err(error) => self.library.note(error.to_string()),
            }
        }

        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        geometry_pass.draw(&mut commands, &targets, &objects);
        light_pass.draw(&mut commands, &targets, &lit, view, lights, &casters)?;
        let (clear, solid): (Vec<_>, Vec<_>) = layers.into_iter().partition(Layer::is_see_through);
        water_pass.draw_below(&mut commands, &lit.image, &targets, &waters);
        draw_layers(&mut commands, &lit.image, &targets.depth, &solid);
        if let Some(sky) = &self.sky {
            let mut pass = SkyPass::new(&device, &self.queue, &groups, &frame)?;
            let mut layers = sky.prepare(&mut pass, view)?;
            if let Some(Glare { sun, glare }) = &sky.glare {
                let image = pass.draw_visible_sun(&mut commands, &sun.mesh, &sun.place, view, &targets.depth)?;
                let done = replace(&mut commands, device.create_command_encoder(&CommandEncoderDescriptor::default()));
                let seen = self.read_back(done, &image)?.pixels.iter().filter(|&&pixel| pixel == [0; 3]).count();
                let size = glare_size(seen);
                if size > 0.0 {
                    layers.push(glare.prepare(&mut pass, size, view)?);
                }
            }
            draw_layers(&mut commands, &lit.image, &targets.depth, &layers);
        }
        water_pass.draw_surface(&mut commands, &lit.image, &targets.depth, &waters);
        draw_layers(&mut commands, &lit.image, &targets.depth, &clear);
        let shown = finish_pass.draw(&mut commands, &lit.image, finish, &colors)?;
        self.read_back(commands, &shown)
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
        let pixels = rows.flat_map(|row| row.as_chunks().0.iter().map(|&[red, green, blue, _]| [red, green, blue]));
        Ok(Picture { pixels: pixels.collect() })
    }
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
