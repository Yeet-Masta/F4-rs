//! Where the images for shadows of the sun are, and what they show.

use f4_core::maths::{Frustum, Sphere, Transform};
use glam::{Mat3, Mat4, Vec2, Vec3, Vec3Swizzles};

use super::Sun;
use crate::{View, shadow_pass::SIZE};

/// How far from the camera the sun throws shadows at most.
pub(super) const DISTANCE: f32 = 3000.0;
/// How far from the camera the first image ends.
pub(super) const FIRST_END: f32 = 800.0;
/// How much farther than its end each image reaches. There, it mixes with the next one.
pub(super) const OVERLAP: f32 = 100.0;

/// An image for shadows of the sun, which shows a part of what the camera sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunPart {
    /// Where its camera stands and looks.
    pub place: Transform,
    /// What its camera sees. Things between it and the sun have to be in the image too.
    pub frustum: Frustum,
    /// How many pixels of the image it uses, from its lower left corner.
    pub size: [u32; 2],
}

impl Sun {
    /// The images for its shadows: of what is near the camera, and of what is farther away.
    pub fn parts(&self, view: &View) -> [SunPart; 2] {
        let far = view.depths[1].min(DISTANCE);
        let near = view.depths[0];
        let [right, up] = axes(self.direction);
        let rotation = Mat3::from_cols(self.direction, up, right);
        // The first one begins at the camera, and both mix where the second one begins.
        [[near, FIRST_END + OVERLAP], [FIRST_END - OVERLAP, far + OVERLAP]]
            .map(|depths| SunPart::new(view, rotation, depths))
    }
}

/// What is right and up as seen along a direction.
fn axes(direction: Vec3) -> [Vec3; 2] {
    let right = direction.cross(Vec3::Y).normalize_or(Vec3::X);
    [right, right.cross(direction).normalize()]
}

impl SunPart {
    /// How far in front of what the camera sees the light begins, and so do things that throw shadows.
    const BEFORE: f32 = 15_000.0;
    /// How near its camera sees, and how much farther than it must.
    const MORE: f32 = 150.0;

    /// A part between two distances from the camera.
    fn new(view: &View, rotation: Mat3, depths: [f32; 2]) -> Self {
        let from_light = rotation.transpose();
        let corners = depths.map(|depth| corners(view, depth)).concat();
        let corners = corners.into_iter().map(|corner| from_light * corner);
        // Into the light, up and to the right.
        let least = corners.clone().fold(Vec3::INFINITY, Vec3::min);
        let most = corners.fold(Vec3::NEG_INFINITY, Vec3::max);

        // Whole pixels, so that edges of shadows do not move when the camera does.
        let pixels = Pixels::new((most - least).yz().max_element());
        let place = from_light * (view.position - rotation.x_axis * Self::BEFORE);
        let place = rotation * place.map(|part| pixels.round(part));
        let [bottom, left, top, right] = [least.y, least.z, most.y, most.z].map(|edge| pixels.round(edge));
        let size = Vec2::new(right - left, top - bottom).trunc() / pixels.size;
        Self {
            place: Transform { rotation, translation: place, scale: 1.0 },
            frustum: Frustum {
                left,
                right,
                top,
                bottom,
                near: Self::MORE,
                far: most.x + Self::BEFORE + Self::MORE,
                orthographic: true,
            },
            size: size.to_array().map(|size| size as u32),
        }
    }

    /// Whether something is in the image, or between it and the sun.
    pub(crate) fn sees(&self, bound: &Sphere) -> bool {
        let Transform { rotation, translation, .. } = self.place;
        let Frustum { left, right, top, bottom, far, .. } = self.frustum;
        let center = rotation.transpose() * (bound.center - translation);
        let radius = bound.radius;
        center.x - radius < far
            && (bottom - radius..top + radius).contains(&center.y)
            && (left - radius..right + radius).contains(&center.z)
    }

    /// What its camera sees.
    pub(crate) fn camera(&self) -> View {
        View::new(&self.place, &self.frustum)
    }

    /// From places that a camera sees to those in the image, whose edges are at 0 and 1.
    pub(super) fn lookup(&self, view: &View) -> Mat4 {
        // The image is larger than what its camera sees, and begins at the top.
        let Frustum { left, right, top, bottom, .. } = self.frustum;
        let [width, height] = self.size.map(|size| SIZE as f32 / size as f32);
        let frustum = Frustum {
            right: left + (right - left) * width,
            top: bottom,
            bottom: bottom + (top - bottom) * height,
            ..self.frustum
        };
        let place = Transform { translation: Vec3::ZERO, ..self.place };
        let from_part = Mat4::from_translation(view.position - self.place.translation);
        let halves = Vec3::new(0.5, 0.5, 1.0);
        let to_image = Mat4::from_translation(Vec3::new(0.5, 0.5, 0.0)) * Mat4::from_scale(halves);
        to_image * View::new(&place, &frustum).combined() * from_part * view.view.transpose()
    }
}

/// The corners of what a camera sees at a distance, from the camera.
fn corners(view: &View, depth: f32) -> [Vec3; 4] {
    let to_world = view.view.transpose();
    let [right, up] = [view.projection.x_axis.x, view.projection.y_axis.y].map(|scale| depth / scale);
    [[right, up], [-right, up], [right, -up], [-right, -up]]
        .map(|[right, up]| to_world.transform_vector3(Vec3::new(right, up, depth)))
}

/// How large a pixel is.
struct Pixels {
    size: f32,
    /// Some of them fit in one unit, and not the other way around.
    are_small: bool,
}

impl Pixels {
    /// For an image that is this wide.
    fn new(width: f32) -> Self {
        let size = width.floor() / SIZE as f32;
        let are_small = size <= 0.5;
        Self { size: if are_small { 1.0 / (1.0 / size).floor() } else { size.ceil() }, are_small }
    }

    /// The edge of a pixel next to a place. As in the original, it is the one above if pixels are small.
    fn round(&self, place: f32) -> f32 {
        let pixels = place / self.size;
        self.size * if self.are_small { pixels.ceil() } else { pixels.floor() }
    }
}
