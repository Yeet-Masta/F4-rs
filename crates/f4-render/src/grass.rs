//! Grass: many plants that are drawn at once, and how wind and people move them.

use std::{f32::consts::TAU, ops::Range};

use f4_core::maths::Transform;
use f4_formats::shader::Shader;
use glam::{Vec2, Vec3};
use half::f16;
use wgpu::{Buffer, BufferUsages, Device};

use crate::{
    Features, View,
    camera::sees_box,
    geometry_pass::Technique,
    resources::{Constants, buffer, group},
    surface,
};

/// How many numbers shaders want for each plant.
pub const NUMBERS: usize = 16;

/// Plants of one sort that are near each other, on the graphics card.
pub struct Patch {
    pub(crate) plants: Buffer,
    pub(crate) count: u32,
    /// The middle of the box around them, in the world.
    middle: Vec3,
    /// How far the box goes from its middle to each side.
    half_size: Vec3,
}

impl Patch {
    /// Puts plants on the graphics card. `middle` and `half_size` are those of a box around them in the world.
    pub fn new(device: &Device, plants: &[[f16; NUMBERS]], middle: Vec3, half_size: Vec3) -> Self {
        let bytes: Vec<u8> = plants.as_flattened().iter().flat_map(|number| number.to_le_bytes()).collect();
        Self { plants: buffer(device, &bytes, BufferUsages::VERTEX), count: plants.len() as u32, middle, half_size }
    }

    /// How many plants it has.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// Whether a camera could see some of it, see [`is_seen`].
    pub fn is_seen(&self, view: &View, end: f32) -> bool {
        is_seen(view, end, self.middle, self.half_size)
    }
}

/// Whether a camera could see something of the plants in a box. Farther ahead than `end`, all of them have faded.
pub fn is_seen(view: &View, end: f32, middle: Vec3, half_size: Vec3) -> bool {
    sees_box(&view.planes_until(end), middle, half_size)
}

/// How strong the wind is, and where it blows to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wind {
    /// The angle from east, counterclockwise.
    pub angle: f32,
    /// Its speed in gusts at their least and at their strongest.
    pub speeds: [f32; 2],
    /// How fast gusts follow each other.
    pub frequency: f32,
}

/// Somebody who pushes grass aside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walker {
    /// Where they are.
    pub place: Vec2,
    /// How far they push it.
    pub strength: f32,
    /// How large they are.
    pub size: f32,
}

impl Walker {
    /// Nobody.
    pub const NOBODY: Self = Self { place: Vec2::ZERO, strength: 1.0, size: -1.0 };
}

/// What moves grass in a frame, and how far away one sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Breeze {
    /// The wind.
    pub wind: Wind,
    /// For how many seconds it has blown, in the last frame and in this one.
    pub seconds: [f32; 2],
    /// The distances at which grass begins to fade and at which it is gone.
    pub fade: Range<f32>,
    /// Those who are in it.
    pub walkers: [Walker; 4],
}

/// The constants of a shader for the corners of grass.
///
/// `origin` is where places of plants count from, and `wave_period` is that of the sort.
pub fn vertex_geometry(
    shader: &Shader<'_>,
    (technique, features): (Technique, Features),
    origin: Vec2,
    wave_period: f32,
    breeze: &Breeze,
    camera: Vec3,
) -> Vec<f32> {
    const TREE: usize = 7;
    const STRETCH: usize = 15;
    const WIND: usize = 16;
    const GUSTS: usize = 17;
    const FADE: usize = 18;
    const WALKERS: usize = 24;
    /// Turns a speed of the weather into that of plants.
    const SPEED: f32 = 300.0;

    let place = Transform { translation: origin.extend(0.0), ..Transform::IDENTITY };
    let mut constants = Constants::new(shader, group::GEOMETRY);
    constants.values = surface::vertex_geometry(shader, &place, &place);
    let Breeze { wind, seconds, fade, walkers } = breeze;
    if technique.contains(Technique::WIND) {
        // Trees have a size, how far they move, and how fast. Grass has none of these.
        constants.set(TREE, &[f32::MAX, 0.0, 0.0, 1.0]);
    }
    if technique.contains(Technique::VERTEX_COLORS) {
        let [before, now] = seconds.map(|seconds| waved(seconds) * wave_period);
        constants.set(WIND, &[wind.angle, 0.0, before, now]);
        let [least, most] = wind.speeds.map(|speed| speed * SPEED);
        constants.set(GUSTS, &[least, most, wind.frequency]);
        constants.set(FADE, &[0.0, 0.0, fade.start, fade.end - fade.start]);
    }
    let stretch = if features.contains(Features::GRASS_UNIFORM_SCALE) { [1.0; 4] } else { [0.0, 0.0, 1.0, 1.0] };
    constants.set(STRETCH, &stretch);
    let walkers = walkers.map(|Walker { place, strength, size }| {
        let place = place - camera.truncate();
        [place.x, place.y, strength, size]
    });
    constants.set(WALKERS, walkers.as_flattened());
    constants.values
}

/// How far waves have gone after some seconds. Ten minutes are a full turn, for a sort that waves once in that time.
pub(crate) fn waved(seconds: f32) -> f32 {
    const PART_OF_TURN: f32 = 1.0 / 600.0;
    seconds * PART_OF_TURN * TAU
}
