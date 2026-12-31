//! What all shaders know about a frame.

use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::View;

/// Everything about a frame that shaders need.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// The camera.
    pub view: View,
    /// The projection without the small shift that smooths edges from frame to frame.
    pub steady_projection: Mat4,
    /// The camera of the last frame, also without that shift.
    pub previous_view: View,
    /// Back from the picture to the view, for the hands and weapon in the first person.
    pub first_person_inverse: Mat4,
    /// How hair shines.
    pub hair: HairShine,
    /// How wet the world is, from 0 to 1.
    pub wetness: f32,
    /// How strongly it rains, from 0 to 1.
    pub rain: f32,
    /// The fog.
    pub fog: Fog,
}

/// How hair shines. It has a first and a second reflection.
#[derive(Clone, Copy, Debug, Default)]
pub struct HairShine {
    /// Strength: `fHairPrimSpecScale` and `fHairSecSpecScale`.
    pub scale: Vec2,
    /// Sharpness: `fHairPrimSpecPow` and `fHairSecSpecPow`.
    pub power: Vec2,
    /// Shift along the hair: `fHairPrimSpecShift` and `fHairSecSpecShift`.
    pub shift: Vec2,
}

/// Colors of the fog and where it begins. There is fog near the ground and high fog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fog {
    /// Distances at which it begins and at which it hides everything.
    pub range: Vec2,
    /// Color of near fog at the ground.
    pub near_low: Vec3,
    /// Color of near fog high up.
    pub near_high: Vec3,
    /// Color of distant fog at the ground.
    pub far_low: Vec3,
    /// Color of distant fog high up.
    pub far_high: Vec3,
    /// How fast it gets denser with the distance.
    pub power: f32,
    /// The most that it hides.
    pub limit: f32,
    /// How dense high fog is.
    pub high_density: f32,
    /// Height in the middle of where near fog turns from that at the ground into that high up, and how far that goes
    /// up and down.
    pub near_height: Vec2,
    /// The same for distant fog.
    pub far_height: Vec2,
}

impl Frame {
    /// The frame of a camera that does not move, in dry weather.
    pub fn still(view: &View, fog: Fog) -> Self {
        Self {
            view: *view,
            steady_projection: view.projection,
            previous_view: *view,
            first_person_inverse: Mat4::IDENTITY,
            hair: HairShine::default(),
            wetness: 0.0,
            rain: 0.0,
            fog,
        }
    }

    /// How many vectors the buffer has.
    pub const SIZE: usize = 47;

    /// The buffer that all shaders have in place 12.
    pub fn constants(&self) -> Vec<Vec4> {
        let Self { view, previous_view, hair, .. } = self;
        let steady = self.steady_projection * view.view;
        let mut constants = Vec::with_capacity(Self::SIZE);
        constants.extend(rows(view.view));
        constants.extend(rows(view.projection));
        constants.extend(rows(view.combined()));
        constants.extend(rows(view.view.inverse()));
        constants.extend(rows(view.combined().inverse()));
        constants.extend(rows(view.projection.inverse()));
        constants.extend(rows(self.first_person_inverse));
        constants.push(Vec4::new(hair.scale.x, hair.power.x, hair.scale.y, hair.power.y));
        constants.push(hair.shift.extend(0.0).extend(0.0));
        constants.push(Vec4::new(self.wetness, self.rain, 0.0, 0.0));
        constants.extend(rows(previous_view.combined()));
        constants.push(view.position.extend(0.0));
        constants.push(previous_view.position.extend(0.0));
        constants.extend(rows(steady));
        constants.extend(self.fog.constants());
        constants
    }
}

/// The game's shaders multiply with the rows of a matrix.
pub(crate) fn rows(matrix: Mat4) -> [Vec4; 4] {
    let columns = matrix.transpose();
    [columns.x_axis, columns.y_axis, columns.z_axis, columns.w_axis]
}

impl Default for Fog {
    /// No fog.
    fn default() -> Self {
        Self {
            range: Vec2::ZERO,
            near_low: Vec3::ZERO,
            near_high: Vec3::ZERO,
            far_low: Vec3::ZERO,
            far_high: Vec3::ZERO,
            // Shaders raise 0 to this, which must give 0.
            power: 1.0,
            limit: 0.0,
            high_density: 0.0,
            near_height: Vec2::ZERO,
            far_height: Vec2::ZERO,
        }
    }
}

impl Fog {
    fn constants(&self) -> [Vec4; 6] {
        let around = |height: Vec2| Vec2::new(height.x - height.y, height.x + height.y);
        let [range, near, far] = [self.range, around(self.near_height), around(self.far_height)].map(slope);
        [
            Vec4::new(range.x, near.x, range.y, near.y),
            linear(self.near_low).extend(self.power),
            linear(self.near_high).extend(self.limit),
            linear(self.far_low).extend(self.high_density),
            linear(self.far_high).extend(0.0),
            Vec4::new(near.x, far.x, near.y, far.y),
        ]
    }
}

/// How to scale a distance and what to subtract then, to get 0 at the start of a range and 1 at its end.
fn slope(range: Vec2) -> Vec2 {
    /// Without fog it begins further away than anything is.
    const NOWHERE: Vec2 = Vec2::new(1e8, 1e9);
    let range = if range == Vec2::ZERO { NOWHERE } else { range };
    let scale = 1.0 / (range.y - range.x);
    Vec2::new(scale, scale * range.x)
}

/// A color as shaders compute with it, from one as screens show it.
pub(crate) fn linear(color: Vec3) -> Vec3 {
    const GAMMA: f32 = 2.2;
    color.powf(GAMMA)
}
