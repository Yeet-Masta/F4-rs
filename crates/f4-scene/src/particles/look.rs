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
