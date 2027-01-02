//! What one sees from a place.

use f4_core::maths::{Frustum, Transform};
use f4_game::Viewpoint;
use f4_render::View;
use glam::Mat3;

/// What one sees in a picture of a size. It shows 80 degrees from side to side if it is not wider than usual.
pub fn camera(viewpoint: &Viewpoint, [width, height]: [u32; 2]) -> View {
    /// Half the width of the picture at a distance of 1.
    const HALF: f32 = 0.839_1;
    /// What `fNearDistance` of the game is, if nobody changes it.
    const NEAR: f32 = 15.0;
    /// Everything of a world that there are blocks for.
    const FAR: f32 = 353_840.0;
    let [forward, right] = viewpoint.ways();
    let rotation = Mat3::from_cols(forward, right.cross(forward), right);
    let top = HALF * height as f32 / width as f32;
    View::new(
        &Transform { rotation, translation: viewpoint.place, scale: 1.0 },
        &Frustum { left: -HALF, right: HALF, top, bottom: -top, near: NEAR, far: FAR, orthographic: false },
    )
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;

    #[test]
    fn cameras_look_where_they_should() {
        let seen = |heading: f32, pitch: f32, direction: Vec3| {
            let place = Vec3::new(100.0, 200.0, 300.0);
            let viewpoint = Viewpoint { place, heading: heading.to_radians(), pitch: pitch.to_radians() };
            let point = camera(&viewpoint, [1280, 720]).combined() * (direction * 50.0).extend(1.0);
            assert!(point.w > 0.0, "it is behind the camera");
            [point.x / point.w, point.y / point.w].map(|value| (value * 1000.0).round() / 1000.0 + 0.0)
        };
        assert_eq!(seen(0.0, 0.0, Vec3::Y), [0.0; 2]);
        assert_eq!(seen(90.0, 0.0, Vec3::X), [0.0; 2]);
        assert_eq!(seen(0.0, 90.0, -Vec3::Z), [0.0; 2]);
        // What is east is on the right when one looks north, and what is above is above.
        let [x, y] = seen(0.0, 0.0, Vec3::new(0.2, 1.0, 0.1));
        assert!(x > 0.0 && y > 0.0, "{x} {y}");
    }
}
