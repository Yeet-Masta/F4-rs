//! How shapes look. A material file (`.bgsm`, `.bgem`) with the shader's name replaces most of it.

pub mod extra;

use f4_core::name::Name;
use glam::{Vec2, Vec3, Vec4};

use super::{
    Link,
    block::{Input, Read, Text, parts},
    object::Object,
};
use crate::Result;

parts! {
    /// Whether one can look through a shape.
    pub struct Alpha {
        /// Its name and what hangs on it.
        pub object: Object,
        /// How to mix with what is behind, and how to test against the threshold.
        pub flags: u16,
        /// Pixels with less alpha than this are left out.
        pub threshold: u8,
    }

    /// The files of a shape's textures.
    pub struct TextureSet {
        /// Color, normals, glow and so on. The place in the list decides the use.
        pub textures: Vec<Text>,
    }

    /// What all shaders have.
    pub struct Shader {
        /// Its name, which can be that of a material file, and what hangs on it.
        pub object: Object,
        /// Which features are on.
        pub flags: u64,
        /// Moves the texture.
        pub uv_offset: Vec2,
        /// Stretches the texture.
        pub uv_scale: Vec2,
    }

    /// The look of most things: lit surfaces.
    pub struct LightingSurface {
        /// What all shaders have.
        pub shader: Shader,
        /// A [`TextureSet`].
        pub textures: Link,
        /// Color of its own light.
        pub emissive_color: Vec3,
        /// Strength of its own light.
        pub emissive_scale: f32,
        /// Material that the game takes for wet surfaces.
        pub root_material: Name,
        /// What to do past the edges of the texture.
        pub texture_clamp: u32,
        /// How solid it is.
        pub alpha: f32,
        /// How much it bends what is behind it.
        pub refraction: f32,
        /// How smooth it is.
        pub smoothness: f32,
        /// Color of reflections.
        pub specular_color: Vec3,
        /// Strength of reflections.
        pub specular_scale: f32,
        /// How far light gets through the surface.
        pub subsurface_rolloff: f32,
        /// Falloff of the light around the edges. `f32::MAX` if there is light from behind instead.
        pub rim_power: f32,
    }

    /// The look of a wet surface, in place of the dry one. -1 means no change.
    #[derive(Copy, PartialEq)]
    pub struct Wetness {
        /// Strength of reflections.
        pub specular_scale: f32,
        /// How sharp reflections are.
        pub specular_power: f32,
        /// The least strength of reflections.
        pub specular_min: f32,
        /// Strength of the reflected environment.
        pub environment_scale: f32,
        /// Falloff of reflections towards the edges.
        pub fresnel_power: f32,
        /// How metallic it is.
        pub metalness: f32,
    }

    /// The look of effects, such as smoke and rays of light.
    pub struct EffectShader {
        /// What all shaders have.
        pub shader: Shader,
        /// File of the color texture.
        pub texture: Text,
        /// What to do past the edges of the texture.
        pub texture_clamp: u8,
        /// How much light falls on it.
        pub lighting_influence: u8,
        /// The sharpest version of the environment to reflect.
        pub environment_min_level: u8,
        /// Unused.
        pub unused: u8,
        /// How it fades with the angle: angles at the start and end, and alpha there.
        pub falloff: Vec4,
        /// Factor for the color.
        pub color: Vec4,
        /// Another factor for the color.
        pub color_scale: f32,
        /// How deep behind it things must be for it to be fully visible.
        pub soft_falloff_depth: f32,
        /// File with colors for shades of gray.
        pub palette_texture: Text,
        /// File of the environment to reflect.
        pub environment_texture: Text,
        /// File of the normals.
        pub normal_texture: Text,
        /// File that says where it reflects.
        pub environment_mask_texture: Text,
        /// Strength of the reflected environment.
        pub environment_scale: f32,
    }

    /// The look of the sky.
    pub struct SkyShader {
        /// What all shaders have.
        pub shader: Shader,
        /// File of the texture.
        pub texture: Text,
        /// What it is: clouds, stars and so on.
        pub kind: u32,
    }

    /// The look of water.
    pub struct WaterShader {
        /// What all shaders have.
        pub shader: Shader,
        /// Which features are on.
        pub water_flags: u32,
    }
}

/// The look of most things.
#[derive(Clone, Debug)]
pub struct LightingShader {
    /// What does not depend on the feature.
    pub surface: LightingSurface,
    /// Strength of light from behind, if [`LightingSurface::rim_power`] has no value.
    pub back_light_power: Option<f32>,
    /// Which line of the palette to use.
    pub palette_scale: f32,
    /// Falloff of reflections towards the edges.
    pub fresnel_power: f32,
    /// The look when it is wet.
    pub wetness: Wetness,
    /// What makes it special.
    pub feature: Feature,
}

/// What makes a surface special.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Feature {
    /// Nothing but its number: glow, faces, landscapes and so on.
    Plain(u32),
    /// Reflects a fixed environment.
    Environment {
        /// Strength of the reflection.
        scale: f32,
        /// Whether it reflects what is on the screen.
        screen_space: bool,
        /// The same when it is wet.
        wet_screen_space: bool,
    },
    /// Skin with a tint.
    Skin(Vec4),
    /// Hair with a color.
    Hair(Vec3),
    /// Looks deep.
    Parallax {
        /// How many steps to take at most.
        max_passes: f32,
        /// How deep it looks.
        scale: f32,
    },
    /// Has a layer above another.
    Layers {
        /// Distance between the layers.
        thickness: f32,
        /// How much the upper layer bends the view of the lower one.
        refraction: f32,
        /// Stretches the texture of the lower layer.
        inner_scale: Vec2,
        /// Strength of the reflected environment.
        environment_scale: f32,
    },
    /// Glitters like snow.
    Snow(Vec4),
    /// An eye.
    Eye {
        /// Strength of the reflected environment.
        environment_scale: f32,
        /// Middle of the left eye.
        left: Vec3,
        /// Middle of the right eye.
        right: Vec3,
    },
}

impl Read for LightingShader {
    fn read(input: &mut Input) -> Result<Self> {
        let feature: u32 = input.read()?;
        let surface: LightingSurface = input.read()?;
        #[expect(clippy::float_cmp, reason = "the game marks a missing value with exactly this one")]
        let back_light = surface.rim_power == f32::MAX;
        let back_light_power = back_light.then(|| input.read()).transpose()?;
        let palette_scale = input.read()?;
        let fresnel_power = input.read()?;
        let wetness = input.read()?;
        let feature = match feature {
            1 => Feature::Environment {
                scale: input.read()?,
                screen_space: input.read()?,
                wet_screen_space: input.read()?,
            },
            5 => Feature::Skin(input.read()?),
            6 => Feature::Hair(input.read()?),
            7 => Feature::Parallax { max_passes: input.read()?, scale: input.read()? },
            11 => Feature::Layers {
                thickness: input.read()?,
                refraction: input.read()?,
                inner_scale: input.read()?,
                environment_scale: input.read()?,
            },
            14 => Feature::Snow(input.read()?),
            16 => Feature::Eye { environment_scale: input.read()?, left: input.read()?, right: input.read()? },
            number => Feature::Plain(number),
        };
        Ok(Self { surface, back_light_power, palette_scale, fresnel_power, wetness, feature })
    }

    fn each_link(&mut self, see: &mut dyn FnMut(&mut Link)) {
        self.surface.each_link(see);
    }
}
