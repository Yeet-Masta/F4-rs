//! Parts of meshes that turn towards the camera, such as the glow around a lamp.

use f4_core::maths::{Sphere, Transform};
use f4_render::View;
use glam::{Mat3, Vec3};

/// How something turns. It then looks along its z axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    /// Against where the camera looks. Its y axis only moves as far as it must.
    Direction,
    /// To the camera, around its own y axis.
    AroundY,
    /// Against where the camera looks, with the camera's upper side.
    WithCamera,
    /// To the place of the camera. Its y axis only moves as far as it must.
    Place,
    /// To the place of the camera, with about the camera's upper side.
    PlaceWithCamera,
    /// With its y axis to the camera, and its z axis up in the world. The original also mirrors it from side to side.
    Upright,
}

impl Facing {
    /// Reads the number that a mesh has for it.
    pub fn new(mode: u16) -> Option<Self> {
        const MODE: u16 = 7;
        Some(match mode & MODE {
            0 => Self::Direction,
            1 => Self::AroundY,
            2 => Self::WithCamera,
            3 => Self::Place,
            4 => Self::PlaceWithCamera,
            5 => Self::Upright,
            _ => return None,
        })
    }

    /// The rotation that something at a place gets.
    pub fn turn(self, place: &Transform, camera: &View) -> Mat3 {
        let own = place.rotation;
        let to_camera = camera.position - place.translation;
        let [right, up, forward] = [0, 1, 2].map(|axis| camera.view.row(axis).truncate());
        let camera = Mat3::from_cols(right, up, -forward);
        match self {
            Self::Direction => near_y(own, camera),
            Self::WithCamera => camera,
            Self::Place => towards(to_camera, camera).map_or(own, |camera| near_y(own, camera)),
            Self::PlaceWithCamera => towards(to_camera, camera).unwrap_or(own),
            Self::AroundY => {
                let to_camera = own.transpose() * to_camera;
                around(Vec3::new(to_camera.x, 0.0, to_camera.z), place.scale)
                    .map_or(own, |z| own * Mat3::from_cols(Vec3::Y.cross(z), Vec3::Y, z))
            }
            Self::Upright => around(to_camera.with_z(0.0), place.scale)
                .map_or(Mat3::IDENTITY, |y| Mat3::from_cols(Vec3::Z.cross(y), y, Vec3::Z)),
        }
    }
}

/// The sphere that covers something at a place however it turns. `bound` is the one around it as it is turned now.
pub fn bound_of_all_turns(place: Vec3, bound: Sphere) -> Sphere {
    Sphere { center: place, radius: bound.radius + bound.center.distance(place) }
}

/// The direction to the camera in one plane, if there is one.
fn around(to_camera: Vec3, scale: f32) -> Option<Vec3> {
    const NEAREST: f32 = 1e-12;
    let to_camera = to_camera / scale;
    (to_camera.length() >= NEAREST).then(|| to_camera / to_camera.length())
}

/// Turns the axes of a camera on the shortest way, so that the last one goes in a direction. There is none if the
/// camera is too near.
fn towards(direction: Vec3, camera: Mat3) -> Option<Mat3> {
    const NEAREST_SQUARED: f32 = 0.001;
    const SAME: f32 = 0.999_999;
    if direction.length_squared() < NEAREST_SQUARED {
        return None;
    }
    let direction = direction.normalize();
    let cosine = direction.dot(camera.z_axis);
    if cosine >= SAME {
        return Some(camera);
    }
    let axis = camera.z_axis.cross(direction).normalize_or_zero();
    let turn = Mat3::from_axis_angle(axis, cosine.clamp(-1.0, 1.0).acos());
    Some(Mat3::from_cols(turn * camera.x_axis, turn * camera.y_axis, direction))
}

/// The axes of a camera, turned around the last one. The second one is then as near to the old y axis as it can be.
fn near_y(own: Mat3, camera: Mat3) -> Mat3 {
    const SHORTEST: f32 = 1e-6;
    let Mat3 { x_axis: right, y_axis: up, z_axis: back } = camera;
    let (along_right, along_up) = (right.dot(own.y_axis), up.dot(own.y_axis));
    let length = along_right.hypot(along_up);
    if length <= SHORTEST {
        return Mat3::from_cols(-right, -up, back);
    }
    let (cosine, sine) = (along_up / length, along_right / length);
    Mat3::from_cols(right * cosine - up * sine, up * cosine + right * sine, back)
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Frustum;

    use super::*;

    #[test]
    fn some_directions_say_nothing() {
        let frustum =
            Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 1.0, far: 9.0, orthographic: false };
        let rotation = Mat3::from_cols(Vec3::Y, Vec3::X, -Vec3::Z);
        let place = Transform { rotation, translation: Vec3::ONE, scale: 2.0 };
        // It looks along the y axis of what turns, and is at the same place.
        let camera =
            Transform { rotation: Mat3::from_cols(Vec3::X, Vec3::Z, -Vec3::Y), translation: Vec3::ONE, scale: 1.0 };
        let turned = |facing: Facing| facing.turn(&place, &View::new(&camera, &frustum));
        assert_eq!(turned(Facing::Direction), Mat3::from_cols(Vec3::Y, -Vec3::Z, -Vec3::X));
        for facing in [Facing::AroundY, Facing::Place, Facing::PlaceWithCamera] {
            assert_eq!(turned(facing), rotation, "{facing:?}");
        }
        assert_eq!(turned(Facing::Upright), Mat3::IDENTITY);
    }
}
