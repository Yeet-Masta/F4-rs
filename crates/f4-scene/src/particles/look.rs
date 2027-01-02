//! How looks change with time.

use f4_formats::nif::{
    Block, Nif,
    animation::{Keys, ShaderController},
    material::EffectShader,
};
use f4_render::effect_pass::Look;
use glam::Vec3;

use super::{
    build::{colors, controllers_of, numbers},
    clock::{Clock, value},
};

/// What changes the look of particles or of another effect with time.
#[derive(Clone, Debug)]
pub struct LookChanges(Vec<(Clock, LookChange)>);

/// What changes one thing of a look.
#[derive(Clone, Debug)]
enum LookChange {
    Number(Number, Keys<f32>),
    Color(Keys<Vec3>),
}

/// A number of a look that can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Number {
    ColorScale,
    /// The angles at which how solid it is starts and stops to change, in degrees.
    FalloffStart,
    FalloffStop,
    /// How solid it is at these angles.
    StartAlpha,
    StopAlpha,
    Alpha,
    OffsetU,
    ScaleU,
    OffsetV,
    ScaleV,
}

impl Number {
    fn new(number: u32) -> Option<Self> {
        Some(match number {
            0 => Self::ColorScale,
            1 => Self::FalloffStart,
            2 => Self::FalloffStop,
            3 => Self::StartAlpha,
            4 => Self::StopAlpha,
            5 => Self::Alpha,
            6 => Self::OffsetU,
            7 => Self::ScaleU,
            8 => Self::OffsetV,
            9 => Self::ScaleV,
            _ => return None,
        })
    }

    fn set(self, look: &mut Look, value: f32) {
        match self {
            Self::ColorScale => look.color_scale = value,
            // Looks have the cosines.
            Self::FalloffStart => look.falloff.start = value.to_radians().cos(),
            Self::FalloffStop => look.falloff.stop = value.to_radians().cos(),
            Self::StartAlpha => look.falloff.start_alpha = value,
            Self::StopAlpha => look.falloff.stop_alpha = value,
            Self::Alpha => look.alpha = value.max(0.0),
            Self::OffsetU => look.uv_offset.x = value,
            Self::ScaleU => look.uv_scale.x = value,
            Self::OffsetV => look.uv_offset.y = value,
            Self::ScaleV => look.uv_scale.y = value,
        }
    }
}

impl LookChanges {
    /// What changes this look of a mesh by itself. Changes that wait for an animation are not there.
    pub fn new(mesh: &Nif, shader: &EffectShader) -> Self {
        let change = |block: &Block| {
            Some(match block {
                Block::BSEffectShaderPropertyFloatController(controller) => {
                    let ShaderController { controller, variable } = &**controller;
                    LookChange::Number(Number::new(*variable)?, numbers(mesh, controller.interpolator)?)
                }
                Block::BSEffectShaderPropertyColorController(controller) => {
                    // An effect has only one color.
                    let ShaderController { controller, variable: 0 } = &**controller else { return None };
                    LookChange::Color(colors(mesh, controller.interpolator)?)
                }
                _ => return None,
            })
        };
        let changes = controllers_of(mesh, shader.shader.object.controller);
        Self(changes.filter_map(|(clock, block)| Some((Clock::new(clock)?, change(block)?))).collect())
    }

    /// Whether the look stays the same.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Changes the look to that at `now`, in seconds.
    pub fn apply(&mut self, now: f32, look: &mut Look) {
        for (clock, change) in &mut self.0 {
            let time = clock.at(now);
            match change {
                LookChange::Number(number, values) => number.set(look, value(values, time)),
                LookChange::Color(values) => look.color = value(values, time).max(Vec3::ZERO),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;
    use f4_formats::{
        material::Effect,
        nif::{
            Link,
            animation::{Controller, InterpolatedController, ValueInterpolator},
            material::Shader,
            object::Object,
        },
    };
    use f4_render::Features;
    use glam::{Vec2, Vec4};

    use super::*;

    /// A mesh whose controllers give a look these numbers and this color, all for good.
    fn mesh(numbers: &[(u32, f32)], color: Vec3) -> (Nif, EffectShader) {
        const ACTIVE: u16 = 1 << 3;
        let link = |index: usize| Link(Some(index));
        // Each controller has its interpolator behind it.
        let controller = |index: usize, variable| ShaderController {
            controller: InterpolatedController {
                controller: Controller {
                    next: link(index + 2),
                    flags: ACTIVE,
                    frequency: 1.0,
                    phase: 0.0,
                    start: 0.0,
                    end: 1.0,
                    target: Link(None),
                },
                interpolator: link(index + 1),
            },
            variable,
        };
        let mut blocks = Vec::new();
        for &(variable, value) in numbers {
            let controller = controller(blocks.len(), variable);
            blocks.push(Block::BSEffectShaderPropertyFloatController(Box::new(controller)));
            blocks.push(Block::NiFloatInterpolator(Box::new(ValueInterpolator { value, keys: Link(None) })));
        }
        blocks.push(Block::BSEffectShaderPropertyColorController(Box::new(controller(blocks.len(), 0))));
        blocks.push(Block::NiPoint3Interpolator(Box::new(ValueInterpolator { value: color, keys: Link(None) })));
        let object = Object { name: Name::new(""), extra_data: Vec::new(), controller: link(0) };
        let shader = EffectShader {
            shader: Shader { object, flags: 0, uv_offset: Vec2::ZERO, uv_scale: Vec2::ONE },
            texture: Default::default(),
            texture_clamp: 0,
            lighting_influence: 0,
            environment_min_level: 0,
            unused: 0,
            falloff: Vec4::ZERO,
            color: Vec4::ONE,
            color_scale: 1.0,
            soft_falloff_depth: 0.0,
            palette_texture: Default::default(),
            environment_texture: Default::default(),
            normal_texture: Default::default(),
            environment_mask_texture: Default::default(),
            environment_scale: 0.0,
        };
        (Nif { blocks, roots: Vec::new() }, shader)
    }

    fn changed(numbers: &[(u32, f32)], color: Vec3) -> Look {
        let (mesh, shader) = mesh(numbers, color);
        let mut look = Look::new(Features::empty(), &Effect::read(b"{}").unwrap());
        LookChanges::new(&mesh, &shader).apply(0.5, &mut look);
        look
    }

    #[test]
    fn each_number_has_its_place() {
        let numbers = [0.5, 60.0, 90.0, 0.25, 0.75, 0.125, 2.0, 3.0, 4.0, 5.0];
        let look = changed(&(0..).zip(numbers).collect::<Vec<_>>(), Vec3::new(0.1, 0.2, 0.3));
        assert_eq!((look.color_scale, look.alpha, look.color), (0.5, 0.125, Vec3::new(0.1, 0.2, 0.3)));
        assert_eq!((look.uv_offset, look.uv_scale), (Vec2::new(2.0, 4.0), Vec2::new(3.0, 5.0)));
        // The cosines of 60 and 90 degrees.
        assert!((look.falloff.start - 0.5).abs() < 1e-6 && look.falloff.stop.abs() < 1e-6);
        assert_eq!([look.falloff.start_alpha, look.falloff.stop_alpha], [0.25, 0.75]);
    }

    #[test]
    fn nothing_gets_darker_than_black() {
        let look = changed(&[(5, -1.0)], Vec3::new(-0.5, 0.5, -2.0));
        assert_eq!((look.alpha, look.color), (0.0, Vec3::new(0.0, 0.5, 0.0)));
    }
}
