//! Lights that shine nearby.

use std::collections::{HashMap, hash_map::Entry};

use bitflags::bitflags;
use f4_core::maths::{Frustum, Transform};
use f4_formats::shader::{Shader, ShaderGroup};
use glam::{Mat3, Mat4, Vec3, Vec4};
use wgpu::*;

use super::{LIGHT_FORMAT, LIGHTS, find, light_slot, reach::SHADOW_DISTANCE, set_image};
use crate::{
    View,
    frame::linear,
    resources::{Constants, Resources, group},
    screen_pass::{Area, Marker, ScreenPass},
    shader::Result,
    shadow_pass::{self, Shadow},
};

/// A light that shines from one point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    /// Where it is in the world.
    pub position: Vec3,
    /// How it is turned. If it does not shine in all directions, it does along its x axis.
    pub rotation: Mat3,
    /// A factor for the size of its box or its cone.
    pub scale: f32,
    /// How far its light goes.
    pub radius: f32,
    /// Its color, as screens show it.
    pub color: Vec3,
    /// How strong it is.
    pub strength: f32,
    /// How visible it is from the distance of the camera, from 0 to 1.
    pub fade: f32,
    /// How its light gets weaker: at a distance, from 0 to 1 at the radius, what is gone is the first number, and the second
    /// times the distance to the power of the third.
    pub falloff: [f32; 3],
    /// Where its light goes.
    pub shape: LampShape,
    /// What else it does.
    pub features: LampFeatures,
    /// Whether water reflects it.
    pub shines_on_water: bool,
    /// The number of the picture in front of it, among those of all lights.
    pub mask: Option<usize>,
    /// What there is to know about its shadows, if it has any.
    pub shadow: Option<Shadow>,
}

impl Default for Lamp {
    /// A white lamp without any light.
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            rotation: Mat3::IDENTITY,
            scale: 1.0,
            radius: 0.0,
            color: Vec3::ONE,
            strength: 0.0,
            fade: 1.0,
            falloff: [0.0, 1.0, 1.0],
            shape: LampShape::Ball,
            features: LampFeatures::empty(),
            shines_on_water: true,
            mask: None,
            shadow: None,
        }
    }
}

/// Where the light of a lamp goes. Nothing outside of this gets any.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LampShape {
    /// In all directions, as far as its radius.
    #[default]
    Ball,
    /// In half of all directions, as far as its radius.
    HalfBall,
    /// As with a ball, but only inside a box that somebody has placed.
    Box {
        /// Its middle.
        middle: Vec3,
        /// How large it is from there.
        half_size: Vec3,
        /// How it is turned.
        rotation: Mat3,
    },
    /// In a cone with a flat end.
    Cone {
        /// The angle between its sides.
        angle: f32,
        /// How fast light gets weaker away from the middle.
        power: f32,
    },
}

bitflags! {
    /// What a lamp does besides lighting what faces it, as in the numbers of the game's shaders.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct LampFeatures: u32 {
        /// Things reflect it.
        const SHINE = 0x200;
        /// Only the distance counts, not where things face.
        const ONLY_DISTANCE = 0x800;
        /// How rough things are does not count.
        const IGNORE_ROUGHNESS = 0x4000;
        /// It gives things no bright edges.
        const NO_RIM = 0x8000;
    }
}

/// The game's cones have flat sides, which are outside of the round one with this factor.
pub(crate) const CONE_WIDTH: f32 = 1.22077 * std::f32::consts::SQRT_2;

/// The angles between the axis and the side of a cone that the game allows.
fn half_angle(angle: f32) -> f32 {
    (angle * 0.5).clamp(1_f32.to_radians(), 160_f32.to_radians())
}

impl Lamp {
    /// The number of the shader for it.
    fn shader(&self) -> u32 {
        const CONE: u32 = 0x400;
        const NO_CONE: u32 = 4;
        const MASK: u32 = 0x1000;
        /// The best of the four ways to smooth the edges of shadows, which is what the game has without other settings.
        const SMOOTH: u32 = 0x20_0000;
        const SHADOW_IN_CONE: u32 = SMOOTH | 0x20;
        const SHADOW_IN_HALF: u32 = SMOOTH | 0x10;
        const SHADOW_AROUND: u32 = SMOOTH | 8;
        let shape = match (self.shadow, self.shape) {
            (None, LampShape::Cone { .. }) => CONE,
            (None, _) => NO_CONE,
            (Some(_), LampShape::Cone { .. }) => SHADOW_IN_CONE,
            (Some(_), LampShape::HalfBall) => SHADOW_IN_HALF,
            (Some(_), LampShape::Ball | LampShape::Box { .. }) => SHADOW_AROUND,
        };
        shape | self.features.bits() | if self.mask.is_some() { MASK } else { 0 }
    }

    /// From a cube with sides from -1 to 1 to where the lamp lights things, seen from a place in the world.
    ///
    /// The original has rounder shapes instead. This lets through where shaders give no light anyway, except beside a cone
    /// with more than half of all directions.
    pub fn reach(&self, from: Vec3) -> Mat4 {
        /// From the cube to its half with a positive x.
        const HALF: Mat4 =
            Mat4::from_cols(Vec4::new(0.5, 0.0, 0.0, 0.0), Vec4::Y, Vec4::Z, Vec4::new(0.5, 0.0, 0.0, 1.0));
        let at = |place, rotation| Mat4::from_translation(place - from) * Mat4::from_mat3(rotation);
        let lamp = at(self.position, self.rotation);
        let scale = Mat4::from_scale(Vec3::splat(self.scale));
        let ball = Mat4::from_scale(Vec3::splat(self.radius));
        match self.shape {
            LampShape::Ball => at(self.position, Mat3::IDENTITY) * ball,
            LampShape::HalfBall => lamp * ball * HALF,
            LampShape::Box { middle, half_size, rotation } => {
                at(middle, rotation) * scale * Mat4::from_scale(half_size)
            }
            LampShape::Cone { angle, .. } => {
                let width = half_angle(angle).tan().abs() * CONE_WIDTH;
                // At the lamp, it is as wide as one unit away from it. The fourth number makes it wider with x.
                let end = 1.0 / self.radius;
                let widen =
                    Mat4::from_cols(Vec4::new(1.0, 0.0, 0.0, end - 1.0), Vec4::Y * width, Vec4::Z * width, Vec4::W);
                lamp * scale * widen * HALF
            }
        }
    }

    /// What the lamp would see, if it were a camera.
    pub(crate) fn frustum(&self) -> Frustum {
        match self.shape {
            LampShape::Cone { angle, .. } => {
                let side = half_angle(angle).tan();
                let (left, bottom, far) = (-side, -side, self.radius);
                let near = self.shadow.map_or(1.0, |shadow| shadow.near);
                Frustum { left, right: side, top: side, bottom, near, far, orthographic: false }
            }
            _ => Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 0.0, far: 1.0, orthographic: true },
        }
    }

    /// From places that a camera sees to those in the picture in front of the lamp, or in the image for its shadows.
    fn mask_place(&self, view: &View) -> Mat4 {
        let mut frustum = self.frustum();
        if self.shadow.is_some() && !frustum.orthographic {
            // Its shadows are in the lower left corner of a larger image.
            let larger = shadow_pass::SIZE as f32 / self.shadow_image_size(view.position, shadow_pass::SIZE) as f32;
            frustum.right = frustum.left + (frustum.right - frustum.left) * larger;
            frustum.top = frustum.bottom + (frustum.top - frustum.bottom) * larger;
        }
        // Pictures begin at the top.
        let frustum = Frustum { top: frustum.bottom, bottom: frustum.top, ..frustum };
        let place = Transform { rotation: self.rotation, ..Transform::IDENTITY };
        let from_lamp = Mat4::from_translation(view.position - self.position);
        View::new(&place, &frustum).combined() * from_lamp * view.view.transpose()
    }
}

/// The constants of a shader for a lamp. The image has this many pixels.
pub fn lamp(shader: &Shader, size: [u32; 2], view: &View, lamp: &Lamp) -> Vec<f32> {
    const PLACE: usize = 1;
    const COLOR: usize = 2;
    const FALLOFF: usize = 3;
    const DIRECTION: usize = 5;
    const MASK: usize = 9;
    const BIAS: usize = 10;
    const REACH: usize = 12;
    const POWER: usize = 13;
    const BIAS_STEP: f32 = 0.000_25;
    const ENDLESS: f32 = 1e8;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    set_image(&mut constants, size);
    let place = view.view.transform_vector3(lamp.position - view.position);
    constants.set(PLACE, &place.extend(lamp.radius).to_array());
    constants.set(COLOR, &(linear(lamp.color) * lamp.fade * lamp.strength).extend(0.0).to_array());
    constants.set(FALLOFF, &lamp.falloff);
    if let LampShape::Cone { angle, power, .. } = lamp.shape {
        let direction = view.view.transform_vector3(lamp.rotation.x_axis);
        constants.set(DIRECTION, &direction.extend((angle * 0.5).cos()).to_array());
        constants.set(POWER, &[power]);
    }
    if lamp.mask.is_some() || lamp.shadow.is_some() {
        constants.set_matrix(MASK, lamp.mask_place(view));
    }
    if let Some(shadow) = lamp.shadow {
        let whole = shadow_pass::SIZE as f32;
        let part = lamp.shadow_image_size(view.position, shadow_pass::SIZE) as f32 / whole;
        // How much nearer than its shadow a thing can be, and how far apart the places are that are mixed.
        constants.set(BIAS, &[shadow.bias * BIAS_STEP, 0.0, part / whole, part / whole]);
        constants.set(REACH, &[if shadow.never_fades { ENDLESS } else { SHADOW_DISTANCE.powi(2) }]);
        // Where the used part of the image is: its middle and half its size for cones, and else what is left beside it.
        let part = match lamp.shape {
            LampShape::Cone { power, .. } => [power, part * 0.5, part * 0.5],
            _ => [0.0, 0.5 - part * 0.5, part],
        };
        constants.set(POWER, &part);
    }
    constants.values
}

/// Adds the light of lamps.
pub(super) struct LampPass<'a> {
    shaders: &'a [Shader<'a>],
    /// With the numbers of their shaders.
    passes: HashMap<u32, (&'a Shader<'a>, ScreenPass)>,
    marker: Marker,
    /// Reads a pixel as it is.
    point: Sampler,
    /// For pictures in front of lamps.
    smooth: Sampler,
    /// For shadows: how much of what is around a place is farther away than something.
    pub compare: Sampler,
}

impl<'a> LampPass<'a> {
    pub fn new(device: &Device, groups: &'a [ShaderGroup<'a>]) -> Self {
        let smooth = SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..SamplerDescriptor::default()
        };
        Self {
            shaders: groups.get(LIGHTS).map_or(&[], |group| &group.pixel),
            passes: HashMap::new(),
            marker: Marker::new(device, &[LIGHT_FORMAT; 2]),
            point: device.create_sampler(&SamplerDescriptor::default()),
            compare: device
                .create_sampler(&SamplerDescriptor { compare: Some(CompareFunction::Less), ..smooth.clone() }),
            smooth: device.create_sampler(&smooth),
        }
    }

    /// Draws one lamp. `drawn` is for shaders of all lights, without their constants.
    pub fn draw(
        &mut self,
        device: &Device,
        pass: &mut RenderPass<'_>,
        drawn: &Resources<'_>,
        (size, view): ([u32; 2], &View),
        (lamp, masks): (&Lamp, &[TextureView]),
    ) -> Result<()> {
        let (shader, lit) = match self.passes.entry(lamp.shader()) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(free) => {
                let shader = find(self.shaders, *free.key())?;
                let targets = &[LIGHT_FORMAT; 2];
                let lit = ScreenPass::new(device, shader, targets, Some(light_slot::DEPTH), Area::Marked)?;
                free.insert((shader, lit))
            }
        };
        let mask = lamp.mask.and_then(|number| masks.get(number)).map(|mask| (light_slot::MASK, mask));
        let textures: Vec<_> = drawn.textures.iter().copied().chain(mask).collect();
        let sampler = |slot| match slot {
            light_slot::MASK => &self.smooth,
            light_slot::SHADOW => &self.compare,
            _ => &self.point,
        };
        let constants = vec![(group::GEOMETRY, self::lamp(shader, size, view, lamp))];
        let resources = Resources { frame: drawn.frame, constants, textures: &textures, sampler: &sampler };
        let reach = view.combined() * lamp.reach(view.position);
        self.marker.draw((device, drawn.frame), pass, reach);
        lit.draw(device, pass, Some(reach), &resources)
    }
}
