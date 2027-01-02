//! The camera before which a menu shows things.

use f4_core::{
    maths::{Frustum, Transform},
    settings,
};
use glam::{Mat3, Vec2, Vec3};

settings! {
    /// What the cameras of menus see.
    pub struct CameraSettings {
        /// How much fits into the picture, see [`View::width`].
        width: f32 = Ini("fDefaultFOV:Display", 80.0),
        /// How far away the nearest things are that one sees.
        near: f32 = Ini("fUICameraNearDistance:Interface", 15.0),
        /// How far away the farthest things are that one sees.
        far: f32 = Ini("fUICameraFarDistance:Interface", 15_000.0),
        /// As `near`, for stages with large things.
        long_near: f32 = Ini("fLongRangeUICameraNearDistance:Interface", 100.0),
        /// As `far`, for stages with large things.
        long_far: f32 = Ini("fLongRangeUICameraFarDistance:Interface", 25_000.0),
    }

    /// The size of the picture on the Pip-Boy and on terminals, in pixels.
    pub struct MonitorSize {
        /// Its width.
        width: u32 = Preferences("uPipboyTargetWidth:Display", 876),
        /// Its height.
        height: u32 = Preferences("uPipboyTargetHeight:Display", 700),
    }
}

/// How a camera in front of a menu looks at things. It does not move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// How much fits into the picture. From its lower edge to the upper one it is 0.3 times as many degrees.
    pub width: f32,
    /// How far away the nearest and the farthest things are that one sees.
    pub depths: [f32; 2],
}

impl View {
    /// Where the camera is: at the origin, looking along y with z up. As all cameras it looks along its own x axis, with
    /// y up and z to the right.
    pub const CAMERA: Transform =
        Transform { rotation: Mat3::from_cols(Vec3::Y, Vec3::Z, Vec3::X), translation: Vec3::ZERO, scale: 1.0 };

    /// The camera for things near it, or for large ones far away. `width` is that of the settings without one.
    pub fn new(width: Option<f32>, sees_far: bool, settings: &CameraSettings) -> Self {
        let depths = if sees_far { [settings.long_near, settings.long_far] } else { [settings.near, settings.far] };
        Self { width: width.filter(|&width| width > 0.0).unwrap_or(settings.width), depths }
    }

    /// What it sees, for a picture of this size.
    pub fn frustum(&self, size: [u32; 2]) -> Frustum {
        const DEGREES_TO_EDGE: f32 = 0.15;
        let top = (self.width.to_radians() * DEGREES_TO_EDGE).tan();
        let right = top * (size[0] as f32 / size[1] as f32);
        let [near, far] = self.depths;
        Frustum { left: -right, right, top, bottom: -top, near, far, orthographic: false }
    }

    /// What is behind a pixel of a picture at a distance from the camera. Pixels count from the upper left corner.
    pub fn behind_pixel(&self, pixel: Vec2, size: [u32; 2], distance: f32) -> Vec3 {
        let frustum = self.frustum(size);
        let size = Vec2::new(size[0] as f32, size[1] as f32);
        let part = pixel.trunc() / size;
        let side = frustum.left + part.x * (frustum.right - frustum.left);
        let up = frustum.bottom + (1.0 - part.y) * (frustum.top - frustum.bottom);
        Vec3::new(side, 1.0, up).normalize() * distance
    }

    /// Where in a picture one sees a point: 0 is its left or lower edge, and 1 the right or upper one. Nothing if the
    /// point is not before the camera.
    pub fn in_picture(&self, point: Vec3, size: [u32; 2]) -> Option<Vec2> {
        const NEAREST: f32 = 1e-5;
        if point.y <= NEAREST {
            return None;
        }
        let frustum = self.frustum(size);
        let edge = Vec2::new(frustum.right, frustum.top);
        Some(Vec2::new(point.x, point.z) / (point.y * edge) * 0.5 + 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_and_pixels_belong_together() {
        let view = View::new(None, false, &CameraSettings::default());
        let size = [1600, 900];
        // The middle of the picture is straight ahead.
        assert!(view.behind_pixel(Vec2::new(800.0, 450.0), size, 100.0).abs_diff_eq(Vec3::Y * 100.0, 1e-3));
        // The upper edge is 12 degrees above it.
        let top = view.behind_pixel(Vec2::new(800.0, 0.0), size, 1.0);
        assert!((top.z.asin().to_degrees() - 12.0).abs() < 1e-3);
        for pixel in [Vec2::new(0.0, 0.0), Vec2::new(123.0, 700.0), Vec2::new(1599.0, 899.0)] {
            let place = view.in_picture(view.behind_pixel(pixel, size, 250.0), size).unwrap();
            let back = Vec2::new(place.x * 1600.0, (1.0 - place.y) * 900.0);
            assert!(back.abs_diff_eq(pixel, 0.01), "{pixel} {back}");
        }
        assert_eq!(view.in_picture(Vec3::NEG_Y, size), None);
    }

    #[test]
    fn large_things_have_another_camera() {
        let settings = CameraSettings::default();
        assert_eq!(View::new(Some(53.0), true, &settings), View { width: 53.0, depths: [100.0, 25_000.0] });
        assert_eq!(View::new(Some(0.0), false, &settings), View { width: 80.0, depths: [15.0, 15_000.0] });
    }
}
