//! What one sees from a place.

use f4_core::maths::{Frustum, Transform};
use f4_gameplay::camera::Eye;
use f4_render::View;
use glam::Mat3;

/// What one sees from an eye in a picture of a size. `degrees` are from side to side in one that is as wide as usual. A
/// wider one shows more at the sides, and a narrower one less.
pub fn camera(eye: &Eye, degrees: f32, [width, height]: [u32; 2]) -> View {
    /// How high a picture usually is for its width.
    const USUAL: f32 = 9.0 / 16.0;
    /// What `fNearDistance` of the game is, if nobody changes it.
    const NEAR: f32 = 15.0;
    /// Everything of a world that there are blocks for.
    const FAR: f32 = 353_840.0;
    let Mat3 { x_axis: right, y_axis: forward, z_axis: up } = Mat3::from_quat(eye.turn);
    let rotation = Mat3::from_cols(forward, up, right);
    let top = (degrees.to_radians() * 0.5).tan() * USUAL;
    let side = top * width as f32 / height as f32;
    View::new(
        &Transform { rotation, translation: eye.position, scale: 1.0 },
        &Frustum { left: -side, right: side, top, bottom: -top, near: NEAR, far: FAR, orthographic: false },
    )
}

#[cfg(test)]
mod tests {
    use f4_core::maths::{AngleOrder, rotation};
    use glam::{Quat, Vec3};

    use super::*;

    #[test]
    fn cameras_look_where_they_should() {
        let seen = |heading: f32, pitch: f32, direction: Vec3| {
            let angles = Vec3::new(pitch.to_radians(), 0.0, heading.to_radians());
            let turn = Quat::from_mat3(&rotation::from_angles(AngleOrder::Zxy, angles));
            let eye = Eye { position: Vec3::new(100.0, 200.0, 300.0), turn };
            let point = camera(&eye, 80.0, [1280, 720]).combined() * (direction * 50.0).extend(1.0);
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

    #[test]
    fn wide_pictures_show_more_at_the_sides() {
        let edges = |degrees, size: [u32; 2]| {
            let sees = |way: Vec3| {
                let point = camera(&Eye::default(), degrees, size).combined() * way.extend(1.0);
                (point.x / point.w).abs().max((point.y / point.w).abs())
            };
            // The corner in the upper right of a picture that is twice as wide as high, and 90 degrees in one of 16 to 9.
            sees(Vec3::new(1.125, 1.0, 0.5625) * 50.0)
        };
        assert!((edges(90.0, [1000, 500]) - 1.0).abs() < 1e-5, "{}", edges(90.0, [1000, 500]));
        assert!((edges(90.0, [1600, 900]) - 1.125).abs() < 1e-5);
        assert!(edges(70.0, [1000, 500]) > 1.4);
    }
}
