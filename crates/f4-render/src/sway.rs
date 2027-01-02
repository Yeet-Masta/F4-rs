//! How wind moves leaves and cables: the constants of shaders for that.
//!
//! The colors of corners say how far each of them moves. All else is the same for a whole mesh: a [`Sway`].

use f4_core::maths::Transform;
use f4_formats::shader::Shader;

use crate::{
    grass::{Wind, waved},
    resources::{Constants, group},
    surface,
};

/// How wind moves a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sway {
    /// The wind.
    pub wind: Wind,
    /// For how many seconds it has blown, in the last frame of this mesh and in this one.
    pub seconds: [f32; 2],
    /// The leaves, if it has any that move by themselves.
    pub leaves: Option<Leaves>,
    /// How fast it swings if it is a cable.
    pub cable_rate: Option<f32>,
    /// The radius of the sphere around it.
    pub radius: f32,
}

/// How leaves move now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaves {
    /// How far.
    pub reach: f32,
    /// How fast.
    pub rate: f32,
}

/// The constants of a shader for the corners of a surface that wind moves, where it is and was in the last frame.
pub fn vertex_geometry(shader: &Shader<'_>, now: &Transform, before: &Transform, sway: &Sway) -> Vec<f32> {
    const TREE: usize = 7;
    const WIND: usize = 16;
    const GUSTS: usize = 17;
    /// Turns a speed of the weather into that of plants.
    const SPEED: f32 = 300.0;

    let Sway { wind, seconds: [before_seconds, seconds], leaves, cable_rate, radius } = *sway;
    let mut constants = Constants::new(shader, group::GEOMETRY);
    constants.values = surface::vertex_geometry(shader, now, before);
    // What has no leaves does not know when it was drawn before.
    let last = leaves.map_or(0.0, |_| waved(before_seconds));
    constants.set(WIND, &[wind.angle, cable_rate.unwrap_or(0.0), last, waved(seconds)]);
    let size = if radius > 0.0 { radius * 2.0 } else { f32::MAX };
    let Leaves { reach, rate } = leaves.unwrap_or(Leaves { reach: 0.0, rate: 1.0 });
    constants.set(TREE, &[size, 0.0, reach, rate]);
    let [least, most] = wind.speeds.map(|speed| speed * SPEED);
    constants.set(GUSTS, &[least, most, wind.frequency]);
    constants.values
}

/// The numbers for the same in shaders that let light fall on surfaces right away, such as those of glass. `speed` is that
/// of the wind in trees, which is 3 if nobody changes it.
pub fn forward_numbers(seconds: f32, speed: f32, leaves: Option<Leaves>) -> [f32; 4] {
    let Leaves { reach, rate } = leaves.unwrap_or(Leaves { reach: 1.0, rate: 1.0 });
    [seconds, speed, reach, rate]
}
