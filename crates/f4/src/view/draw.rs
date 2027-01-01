//! Collects the meshes of a cell, with what they look like.

use std::{array, rc::Rc};

use f4_core::maths::Transform;
use f4_formats::{
    material::{Effect, Surface, Tiling},
    nif::{
        Block, Link, Nif,
        material::{Alpha, EffectShader, Wetness},
        shape::VertexPart,
    },
};
use f4_forms::{
    Forms,
    material::{TextureSet, Textures},
    water::Water,
};
use f4_platform::files::{Files, in_folder};
use f4_render::{
    Features, View,
    effect_pass::{self, Sprites},
    geometry_pass::{self, Shape, Technique},
    mesh::{Mesh, Pose},
    surface::{Look, Special},
};
use f4_scene::{land::Ground, mesh, model::Appearance, particles::System, sky::Sky};
use glam::{Vec3, Vec4};
use wgpu::{Device, TextureView};

use super::{
    card::Card,
    clouds::{self, Cloud, Clouds},
    library::{Library, MATERIALS, Model, Part},
    sky::SkyParts,
    waters::WaterThing,
};

/// What the textures of particles are for.
const PARTICLE_SLOTS: [effect_pass::Slot; 5] = {
    use effect_pass::Slot;
    [Slot::Base, Slot::Normal, Slot::Palette, Slot::Environment, Slot::EnvironmentMask]
};

/// What an effect has that bends what is behind it.
const BENDS: Features = Features::REFRACTION.union(Features::TEMPORARY_REFRACTION);
const BENDS_BACKGROUND: &str = "effect that bends what is behind it, which is not drawn yet";

/// Collects what there is to draw.
pub struct Painter<'a> {
    pub library: Library<'a>,
    device: Device,
    things: Things<'a>,
    clouds: Clouds,
}

/// What there is to draw.
#[derive(Default)]
pub struct Things<'a> {
    pub solid: Vec<Thing<Surface, SurfaceLook>>,
    pub clear: Vec<Thing<Surface, ClearLook>>,
    pub effects: Vec<Thing<Effect, EffectLook>>,
    pub lands: Vec<Land>,
    pub sky: Option<SkyParts>,
    pub waters: Vec<WaterThing<'a>>,
}

/// The land of a quarter of a cell.
pub struct Land {
    pub mesh: Mesh,
    pub place: Transform,
    pub look: Look,
    pub technique: Technique,
    pub textures: Vec<(geometry_pass::Slot, TextureView)>,
}

/// Triangles with their place and look.
pub struct Thing<M, L> {
    pub mesh: Rc<Mesh>,
    pub place: Placed,
    pub bones: Vec<Transform>,
    pub material: Rc<M>,
    pub look: L,
}

/// Where a part of a mesh is, which can turn to the camera.
pub struct Placed {
    /// The mesh in the world.
    pub mesh: Transform,
    /// The part in the mesh.
    pub part: mesh::Place,
}

impl Placed {
    /// Whether it turns to the camera.
    pub fn turns(&self) -> bool {
        self.part.turns()
    }

    /// Where it is if nothing turns to the camera.
    pub fn in_world(&self) -> Transform {
        self.mesh * self.part.in_mesh()
    }

    /// Where it is for a camera.
    pub fn seen_from(&self, camera: &View) -> Transform {
        self.part.in_world(&self.mesh, camera)
    }
}

/// How something looks, with its textures.
pub struct SurfaceLook {
    pub technique: Technique,
    pub look: Look,
    pub textures: [(geometry_pass::Slot, TextureView); 5],
}

/// How something looks, with its textures.
pub struct ClearLook {
    pub look: Look,
    pub textures: [(geometry_pass::Slot, TextureView); 5],
    pub environment: TextureView,
}

/// How something looks, with its textures.
pub struct EffectLook {
    pub look: effect_pass::Look,
    pub textures: [(effect_pass::Slot, TextureView); 5],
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

/// How particles look, the files for the [`PARTICLE_SLOTS`], and what is past the edges of their texture. Most have no
/// material file, and their mesh says it all.
fn look_of_particles<'a>(
    shader: &'a EffectShader,
    alpha: Option<&Alpha>,
    effect: Option<&'a Effect>,
) -> (effect_pass::Look, [&'a str; 5], Tiling) {
    let Some(effect) = effect else {
        let files = [
            &shader.texture,
            &shader.normal_texture,
            &shader.palette_texture,
            &shader.environment_texture,
            &shader.environment_mask_texture,
        ];
        let look = effect_pass::Look::of_mesh(shader, alpha);
        return (look, files.map(|file| &*file.0), clouds::tiling(shader.texture_clamp));
    };
    let parts = &effect.parts;
    let files = [
        &parts.base_texture,
        &parts.normal_texture,
        &parts.palette_texture,
        &parts.environment_texture,
        &parts.environment_mask_texture,
    ];
    let look = effect_pass::Look::new(Features::from_bits_retain(shader.shader.flags), effect);
    (look, files.map(|file| &*file.0), effect.common.tiling)
}

/// What somebody has on a surface instead of what its material file says.
#[derive(Default)]
pub struct Changes<'a> {
    /// The line in the texture with the colors of a palette.
    pub palette_line: Option<f32>,
    /// The tint of skin.
    pub skin_tint: Option<Vec4>,
    /// The files for its color, for where it faces, and for how it shines.
    pub textures: [Option<&'a str>; 3],
}

impl<M, L> Thing<M, L> {
    fn new(part: &Part, place: &Transform, material: Rc<M>, look: L) -> Self {
        Self {
            mesh: part.mesh.clone(),
            place: Placed { mesh: *place, part: part.place.clone() },
            bones: part.bones.iter().map(|&bone| *place * bone).collect(),
            material,
            look,
        }
    }

    /// The pose with the place where it is for a camera.
    pub fn pose<'a>(&'a self, place: &'a Transform) -> Pose<'a> {
        Pose { place, bones: &self.bones }
    }
}

impl<'a> Painter<'a> {
    /// Nothing yet.
    pub fn new(files: &'a Files, card: &Card) -> Self {
        let library = Library::new(files, card.device.clone(), card.queue.clone());
        Self { library, device: card.device.clone(), things: Things::default(), clouds: Clouds::new() }
    }

    /// What was collected.
    pub fn finish(self) -> (Library<'a>, Things<'a>, Clouds) {
        (self.library, self.things, self.clouds)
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
        let Some(Model { file, parts, systems, .. }) = self.library.model(look.path) else { return };
        for part in &*parts {
            if part.look.is_effect {
                let name = &part.look.material;
                let swapped = look.material(name).and_then(|new| self.library.effect(&new));
                let Some(effect) = swapped.or_else(|| self.library.effect(name)) else { continue };
                self.add_effect(part, effect, place);
            } else {
                let name = &part.look.material;
                let swapped = look.material(name).and_then(|new| self.library.surface(&new));
                let Some(surface) = swapped.or_else(|| self.library.surface(name)) else { continue };
                let changes = Changes { palette_line: look.color(name), ..Changes::default() };
                self.add_surface(part, surface, &changes, place);
            }
        }
        for &system in &*systems {
            self.add_particles(&file, system, look, place);
        }
    }

    /// Adds the particles of a system in a mesh, if it runs by itself.
    fn add_particles(&mut self, file: &Nif, link: Link, look: &Appearance<'_>, place: &Transform) {
        let (library, Some(system)) = (&mut self.library, System::new(file, link, place)) else { return };
        let Some(Block::NiParticleSystem(block)) = file.get(link) else { return };
        let (Some(Block::NiPSysData(data)), Some(Block::BSEffectShaderProperty(shader))) =
            (file.get(block.data), file.get(block.geometry.shader))
        else {
            return library.note("particles without a look".to_owned());
        };
        let name = in_folder(&shader.shader.object.name, MATERIALS)[MATERIALS.len()..].to_owned();
        let swapped = look.material(&name).and_then(|new| library.effect(&new));
        let effect = swapped.or_else(|| (!name.is_empty()).then(|| library.effect(&name)).flatten());
        let alpha = match file.get(block.geometry.alpha) {
            Some(Block::NiAlphaProperty(alpha)) => Some(&**alpha),
            _ => None,
        };
        let (look, files, tiling) = look_of_particles(shader, alpha, effect.as_deref());
        if look.features.intersects(BENDS) {
            return library.note(BENDS_BACKGROUND.to_owned());
        }
        let textures = array::from_fn(|index| {
            let (slot, file) = (PARTICLE_SLOTS[index], files[index]);
            (slot, library.effect_texture(slot, file))
        });
        self.clouds.add(Cloud {
            system,
            origin: place.translation,
            has_colors: data.parts.colors,
            look: look.with_sprites(Sprites::new(block, data)),
            textures,
            tiling,
        });
    }

    /// Adds a part with the look of a material file, but for what `changes` says.
    pub fn add_surface(&mut self, part: &Part, surface: Rc<Surface>, changes: &Changes<'_>, place: &Transform) {
        use geometry_pass::Slot;
        let (library, layout) = (&mut self.library, part.look.layout);
        let parts = &surface.parts;
        let mut look = Look::new(part.look.features, &surface);
        look.palette_scale = changes.palette_line.unwrap_or(look.palette_scale);
        if let (Special::Skin(tint), Some(own)) = (&mut look.special, changes.skin_tint) {
            *tint = own;
        }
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
        let [color, normal, shine] = changes.textures;
        let textures = [
            (Slot::Diffuse, color.unwrap_or(&parts.diffuse_texture.0)),
            (Slot::Normal, normal.unwrap_or(&parts.normal_texture.0)),
            (Slot::SmoothSpecular, shine.unwrap_or(&parts.smooth_specular_texture.0)),
            (Slot::Glow, &parts.glow_texture.0),
            (Slot::Palette, &parts.palette_texture.0),
        ]
        .map(|(slot, file)| (slot, library.surface_texture(slot, file)));
        if look.blend.is_some() && !technique.contains(Technique::BLEND) {
            let environment = &parts.environment_texture.0;
            let environment = library.effect_texture(effect_pass::Slot::Environment, environment);
            return self.things.clear.push(Thing::new(
                part,
                place,
                surface.clone(),
                ClearLook { look, textures, environment },
            ));
        }
        let look = SurfaceLook { technique, look, textures };
        self.things.solid.push(Thing::new(part, place, surface.clone(), look));
    }

    /// Adds a part with the look of a material file for effects.
    pub fn add_effect(&mut self, part: &Part, effect: Rc<Effect>, place: &Transform) {
        use effect_pass::Slot;
        let library = &mut self.library;
        let parts = &effect.parts;
        let mut look = effect_pass::Look::new(part.look.features, &effect);
        if look.features.intersects(BENDS) {
            return library.note(BENDS_BACKGROUND.to_owned());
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
        self.things.effects.push(Thing::new(part, place, effect.clone(), EffectLook { look, textures }));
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
        self.things.lands.push(Land { mesh, place: *place, look, technique, textures });
    }

    /// Adds the water of a mesh file, if it has any.
    pub fn add_water(&mut self, path: &str, place: &Transform, water: Option<&'a Water>) {
        self.things.waters.extend(WaterThing::all(&mut self.library, path, place, water));
    }

    /// Adds the sky.
    pub fn add_sky(&mut self, sky: &Sky<'_>) {
        self.things.sky = Some(SkyParts::new(&mut self.library, &self.device, sky));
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
}
