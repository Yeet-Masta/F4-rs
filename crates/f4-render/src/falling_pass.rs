//! Rain and snow around the camera.
//!
//! There is one box of a thousand [`Cards`] for each kind. It is drawn up to [`COPIES`] times, each time shifted in another
//! way, and goes along with the camera, while what leaves it on one side comes in on the other. Nothing falls where
//! something [shelters](Shelter) from it.

use std::collections::HashMap;

use f4_core::maths::{Frustum, Transform};
use f4_formats::{
    nif::shape::VertexLayout,
    shader::{Shader, ShaderGroup},
};
use glam::{Mat3, Mat4, Vec3};
use wgpu::*;

use crate::{
    FrameBuffer, View,
    blend::BlendMode,
    depths::{DEPTH_FORMAT, NEARER_OR_SAME},
    effect_pass::{self, Look, Material, Slot, Technique},
    layer::Layer,
    light::{LIGHT_FORMAT, Lights},
    mesh::{Drawing, Mesh, Pipeline, PipelineState},
    resources::{Constants, Resources, group},
    shader::{Error, Program, Result, translate_for_picture},
    shadow_pass::{self, Caster, ShadowPass},
};

mod cards;

pub use cards::{COPIES, Cards, Shape};

/// Where the shader for pixels has the image of what shelters.
const SHELTER_SLOT: u32 = 8;

/// What falls at a moment, as a camera sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Falling {
    /// Rain or snow.
    pub kind: Kind,
    /// How far all of it has moved since it began, less where the camera is. Only what is left over after whole boxes counts.
    pub moved: Vec3,
    /// From the camera to the middle of the box, as most of it is in front.
    pub ahead: Vec3,
    /// How long each side of the box is.
    pub box_size: f32,
    /// How dense it is, as a number of copies. What is left over after whole ones counts as one more.
    pub density: f32,
}

/// What is different between rain and snow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Drops, which are long.
    Rain {
        /// How long a drop is on the picture, and where it points: how far it falls in a fifteenth of a second.
        streak: Vec3,
    },
    /// Flakes.
    Snow {
        /// How far they have turned, in radians.
        turn: f32,
    },
}

impl Falling {
    /// How many copies of the box there are.
    pub fn copies(&self) -> usize {
        if self.density > 0.0 { (self.density.ceil() as usize).min(COPIES) } else { 0 }
    }
}

/// What shelters from rain and snow: an image of how far they fall until they hit something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shelter {
    /// Looks along the way they fall, from above everything that they can hit.
    pub view: View,
}

impl Shelter {
    /// How many pixels the image has in each direction.
    const SIZE: u32 = 512;

    /// For what falls in this direction, in a box of this size around a camera.
    pub fn new(direction: Vec3, box_size: f32, camera: &View) -> Self {
        /// What moves less far than this does not fall.
        const LEAST: f32 = 0.001;
        /// The camera above goes in steps of this many to a box, so that edges do not flicker.
        const STEPS: f32 = 128.0;
        let down = if direction.abs().element_sum() < LEAST { Vec3::NEG_Z } else { direction };
        let right = -Vec3::Y.cross(down).normalize_or_zero();
        let up = -right.cross(down).normalize_or_zero();
        let forward = camera.view.row(2).truncate();
        let above = camera.position + forward * box_size * 0.5 - down * box_size * 2.0;
        let step = box_size / STEPS;
        let onto_step = |axis: Vec3| axis * ((axis.dot(above) / step).floor() * step);
        let place = Transform {
            rotation: Mat3::from_cols(down, up, right),
            translation: onto_step(down) + onto_step(up) + onto_step(right),
            scale: 1.0,
        };
        let half = box_size * 0.5;
        let frustum = Frustum {
            left: -half,
            right: half,
            top: half,
            bottom: -half,
            near: 1.0,
            far: box_size * 4.0,
            orthographic: true,
        };
        Self { view: View::new(&place, &frustum) }
    }

    /// From places relative to a camera to those in the image.
    pub fn from_camera(&self, camera: &View) -> Mat4 {
        self.view.combined() * Mat4::from_translation(camera.position - self.view.position)
    }
}

/// The number of the shaders for something that falls.
pub fn technique(look: &Look, kind: Kind) -> Technique {
    const RAIN: u32 = 1 << 24;
    const SNOW: u32 = 1 << 25;
    let bit = match kind {
        Kind::Rain { .. } => RAIN,
        Kind::Snow { .. } => SNOW,
    };
    // Cards have no normals.
    (Technique::new(look) - Technique::NORMALS) | Technique::from_bits_retain(bit)
}

/// The constants of the shader for corners that depend on the technique alone, for a picture of this size.
pub fn vertex_technique(shader: &Shader, [width, height]: [u32; 2]) -> Vec<f32> {
    const PICTURE: usize = 12;
    let mut constants = Constants::new(shader, group::TECHNIQUE);
    constants.set(PICTURE, &[1.0, width as f32 / height as f32]);
    constants.values
}

/// The constants of the shader for pixels that depend on the material. `of_effects` are those that all effects have.
pub fn pixel_material(shader: &Shader, of_effects: Vec<f32>) -> Vec<f32> {
    const SIZE_OF_SHELTER: usize = 26;
    let mut constants = Constants::new(shader, group::MATERIAL);
    constants.values = of_effects;
    constants.set(SIZE_OF_SHELTER, &[Shelter::SIZE as f32]);
    constants.values
}

/// The constants of the shader for corners that depend on what falls, for the copy with this number, which is shifted so
/// far.
pub fn vertex_geometry(
    shader: &Shader,
    falling: &Falling,
    (copy, shift): (usize, Vec3),
    view: &View,
    shelter: &Shelter,
) -> Vec<f32> {
    const PLACE_IN_PICTURE: usize = 0;
    const PLACE: usize = 13;
    const AHEAD: usize = 14;
    const BOX_SIZE: usize = 15;
    const STREAK: usize = 16;
    const SHELTER: usize = 21;
    let &Falling { kind, moved, ahead, box_size, density } = falling;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    // All is relative to the camera already.
    constants.set_matrix(PLACE_IN_PICTURE, view.combined());
    let turn = match kind {
        Kind::Rain { streak } => {
            constants.set(STREAK, &streak.to_array());
            0.0
        }
        Kind::Snow { turn } => turn,
    };
    constants.set_matrix(SHELTER, shelter.from_camera(view));
    constants.set(PLACE, &(moved - ahead + shift).extend(turn).to_array());
    constants.set(AHEAD, &ahead.extend((density - copy as f32).clamp(0.0, 1.0)).to_array());
    constants.set(BOX_SIZE, &[box_size]);
    constants.values
}

/// Prepares what falls.
pub struct FallingPass<'a> {
    device: Device,
    /// The game's shaders, by their numbers.
    shaders: [HashMap<u32, &'a Shader<'a>>; 2],
    pipelines: HashMap<(Technique, u64), Pipeline>,
    frame: FrameBuffer,
    repeated: Sampler,
    /// For the colors of a palette.
    clamped: Sampler,
    /// The image of what shelters.
    shelter: Texture,
}

impl<'a> FallingPass<'a> {
    /// Takes all groups of the game's shaders.
    ///
    /// # Errors
    ///
    /// If the shaders for effects are missing.
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>], frame: &FrameBuffer) -> Result<Self> {
        const EFFECTS: usize = 4;
        let group = groups.get(EFFECTS).ok_or_else(|| Error::Unsupported("a package without effects".into()))?;
        let numbered = |shaders: &'a [Shader<'a>]| shaders.iter().map(|shader| (shader.number, shader)).collect();
        let sampler = |mode| {
            device.create_sampler(&SamplerDescriptor {
                address_mode_u: mode,
                address_mode_v: mode,
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                mipmap_filter: MipmapFilterMode::Linear,
                ..SamplerDescriptor::default()
            })
        };
        let shelter = device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width: Shelter::SIZE, height: Shelter::SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: shadow_pass::FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Ok(Self {
            device: device.clone(),
            shaders: [numbered(&group.vertex), numbered(&group.pixel)],
            pipelines: HashMap::new(),
            frame: frame.clone(),
            repeated: sampler(AddressMode::Repeat),
            clamped: sampler(AddressMode::ClampToEdge),
            shelter,
        })
    }

    /// Draws what rain or snow hits first, in place of the last image. That is needed before each picture with them: without
    /// any image, all is under a shelter. With no casters, it falls everywhere.
    pub fn draw_shelter(
        &self,
        commands: &mut CommandEncoder,
        shadows: &ShadowPass<'_>,
        shelter: &Shelter,
        casters: &[&Caster],
    ) {
        let image = self.frame.view(&self.shelter);
        shadows.draw_into(&self.device, commands, (&image, Shelter::SIZE), &shelter.view, casters);
    }

    /// Prepares all copies of something that falls, to be drawn over the finished picture. `cards` are those of its
    /// kind with how far each copy is shifted, and `size` is that of the picture.
    ///
    /// # Errors
    ///
    /// If the game has no shader for it, or one that needs something that is not there.
    pub fn prepare<'mesh>(
        &mut self,
        (cards, shifts): (&'mesh Mesh, &[Vec3; COPIES]),
        material: &Material<'_>,
        falling: &Falling,
        shelter: &Shelter,
        (view, lights): (&View, &Lights),
        size: [u32; 2],
    ) -> Result<Vec<Layer<'mesh>>> {
        let look = material.look;
        let technique = technique(look, falling.kind);
        let shaders @ [vertex, pixel] = self.shaders(technique)?;
        let Pipeline { pipeline, layouts, translations } = self.pipeline(cards.layout, technique)?;
        let sampler = |slot| if slot == Slot::Palette as u32 { &self.clamped } else { &self.repeated };
        let image = self.frame.view(&self.shelter);
        let textures = material.textures.iter().map(|&(slot, texture)| (slot as u32, texture));
        let textures: Vec<_> = textures.chain([(SHELTER_SLOT, &image)]).collect();
        let [corner_material, constants] = effect_pass::material(shaders, technique, look, view);
        let here = Transform { translation: view.position, ..Transform::IDENTITY };
        let of_pixels = vec![
            (group::TECHNIQUE, effect_pass::technique(pixel, view)),
            (group::MATERIAL, pixel_material(pixel, constants)),
            (group::GEOMETRY, effect_pass::pixel_geometry(pixel, technique, look, &here, view, lights)),
        ];
        let bind = |stage: usize, constants| {
            let resources = Resources { frame: &self.frame, constants, textures: &textures, sampler: &sampler };
            resources.bind(&self.device, &layouts[stage], &translations[stage])
        };
        let of_pixels = bind(1, of_pixels)?;
        let copies = shifts.iter().copied().enumerate().take(falling.copies());
        let layers = copies.map(|copy| {
            let of_corners = vec![
                (group::TECHNIQUE, vertex_technique(vertex, size)),
                (group::MATERIAL, corner_material.clone()),
                (group::GEOMETRY, vertex_geometry(vertex, falling, copy, view, shelter)),
            ];
            let groups = vec![bind(0, of_corners)?, of_pixels.clone()];
            // It is all around the camera, so it comes after everything else that one can see through.
            Ok(Layer { drawing: Drawing { pipeline: pipeline.clone(), groups }, mesh: cards, distance: Some(0.0) })
        });
        layers.collect()
    }

    fn shaders(&self, technique: Technique) -> Result<[&'a Shader<'a>; 2]> {
        let [vertex, pixel] = technique.shaders();
        let find = |stage: usize, number| {
            let shader = self.shaders[stage].get(&number).copied();
            shader.ok_or_else(|| Error::Unsupported(format!("something that falls with {:#x}", technique.bits())))
        };
        Ok([find(0, vertex)?, find(1, pixel)?])
    }

    fn pipeline(&mut self, layout: VertexLayout, technique: Technique) -> Result<Pipeline> {
        let key = (technique, layout.bits);
        if let Some(pipeline) = self.pipelines.get(&key) {
            return Ok(pipeline.clone());
        }
        let [vertex, pixel] = self.shaders(technique)?;
        let [vertex, pixel] = [Program::read(vertex.code)?, Program::read(pixel.code)?];
        // The image of what shelters has the game's depths, so the shader reads it as it is.
        let translations =
            vec![translate_for_picture(&vertex, pixel.flat_inputs(), None)?, translate_for_picture(&pixel, 0, None)?];
        let state = PipelineState {
            layout,
            two_sided: true,
            targets: &[ColorTargetState {
                format: LIGHT_FORMAT,
                // The game adds all that falls, whatever its material says.
                blend: BlendMode::Additive.state(),
                write_mask: ColorWrites::ALL,
            }],
            depth: DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(NEARER_OR_SAME),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            },
            depth_slot: Some(SHELTER_SLOT),
        };
        let pipeline = Pipeline::new(&self.device, &vertex, translations, state)?;
        self.pipelines.insert(key, pipeline.clone());
        Ok(pipeline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_of_copies_count_as_one_more() {
        let falling = |density| Falling {
            kind: Kind::Snow { turn: 0.0 },
            moved: Vec3::ZERO,
            ahead: Vec3::ZERO,
            box_size: 1000.0,
            density,
        };
        let copies = [-1.0, 0.0, 0.2, 1.0, 3.01, 40.0, 1e9, f32::NAN].map(|density| falling(density).copies());
        assert_eq!(copies, [0, 0, 1, 1, 4, 40, 40, 0]);
    }

    #[test]
    fn shelters_are_seen_from_above() {
        let camera = Transform { translation: Vec3::new(5003.0, -2997.0, 203.0), ..Transform::IDENTITY };
        let frustum =
            Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 5.0, far: 1e5, orthographic: false };
        let camera = View::new(&camera, &frustum);
        let shelter = Shelter::new(Vec3::NEG_Z, 1280.0, &camera);
        let in_image = |place: Vec3| {
            let place = shelter.from_camera(&camera) * (place - camera.position).extend(1.0);
            place.truncate() / place.w
        };
        // The middle of the box is half of its size ahead of the camera, and two boxes below the one above. All of it
        // is four boxes deep. Steps of 10 units move this by up to 1/64 of the image.
        let middle = in_image(Vec3::new(5643.0, -2997.0, 200.0));
        assert!(middle.truncate().abs().max_element() <= 1.0 / 64.0 + 1e-4, "{middle}");
        assert!((middle.z - 0.5).abs() < 0.003, "{middle}");
        let [high, low] = [in_image(Vec3::new(5643.0, -2997.0, 900.0)), in_image(Vec3::new(5643.0, -2997.0, -900.0))];
        assert!(high.z < middle.z && middle.z < low.z);
        // A little step of the camera moves nothing.
        let moved = View { position: camera.position + Vec3::new(0.0, 0.5, 0.5), ..camera };
        assert_eq!(Shelter::new(Vec3::NEG_Z, 1280.0, &moved), shelter);
    }
}
