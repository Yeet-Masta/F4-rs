//! What a camera sees, and how shaders know it.

pub mod extra;

use f4_core::maths::{Frustum, Plane, Side, Sphere, Transform};
use glam::{Mat4, Vec3, Vec4};

/// What a camera does to the places of things.
///
/// The game keeps numbers small by computing relative to the camera. So `view` only turns, and `position` must be
/// subtracted from places first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// From directions in the world to those of the picture: right, up and into it.
    pub view: Mat4,
    /// From there to the places in the picture, with depth from 0 to 1.
    pub projection: Mat4,
    /// Where the camera is.
    pub position: Vec3,
    /// How far away the nearest and the farthest things that it sees are.
    pub depths: [f32; 2],
}

impl View {
    /// What a camera sees that looks along its x axis, with y up and z to the right.
    pub fn new(camera: &Transform, frustum: &Frustum) -> Self {
        let (forward, up, right) = (camera.rotation.x_axis, camera.rotation.y_axis, camera.rotation.z_axis);
        let view = Mat4::from_cols(right.extend(0.0), up.extend(0.0), forward.extend(0.0), Vec4::W).transpose();
        Self {
            view,
            projection: projection(frustum),
            position: camera.translation,
            depths: [frustum.near, frustum.far],
        }
    }

    /// Both steps at once.
    pub fn combined(&self) -> Mat4 {
        self.projection * self.view
    }

    /// The planes around what the camera sees, with their fronts inside.
    pub(crate) fn planes(&self) -> [Plane; 6] {
        let combined = self.combined();
        let [x, y, depth, size] = [0, 1, 2, 3].map(|row| combined.row(row));
        [size + x, size - x, size + y, size - y, depth, size - depth].map(|plane| {
            let normal = plane.truncate();
            let scale = normal.length_recip();
            Plane::at(normal * scale, self.position - normal * scale * (plane.w * scale))
        })
    }

    /// The same planes, with the last one so far away from the camera.
    pub(crate) fn planes_until(&self, end: f32) -> [Plane; 6] {
        let forward = self.view.row(2).truncate();
        let [left, right, lower, upper, near, _] = self.planes();
        [left, right, lower, upper, near, Plane::at(-forward, self.position + forward * end)]
    }
}

/// Whether nothing of a box is completely behind one of the planes around what a camera sees.
pub(crate) fn sees_box(planes: &[Plane; 6], middle: Vec3, half_size: Vec3) -> bool {
    planes.iter().all(|plane| plane.distance_to(middle) + plane.normal.abs().dot(half_size) >= 0.0)
}

/// Whether nothing of a sphere is behind one of the planes around what a camera sees.
pub(crate) fn sees(planes: &[Plane; 6], sphere: Sphere) -> bool {
    planes.iter().all(|plane| sphere.side_of(plane) != Side::Back)
}

fn projection(frustum: &Frustum) -> Mat4 {
    let &Frustum { left, right, top, bottom, near, far, orthographic } = frustum;
    let (width, height) = (right - left, top - bottom);
    let depth = 1.0 / (far - near);
    let scale = [2.0 / width, 2.0 / height];
    let shift = [-(right + left) / width, -(top + bottom) / height];
    let [x, y] = [Vec4::new(scale[0], 0.0, 0.0, 0.0), Vec4::new(0.0, scale[1], 0.0, 0.0)];
    if orthographic {
        let z = Vec4::new(0.0, 0.0, depth, 0.0);
        Mat4::from_cols(x, y, z, Vec4::new(shift[0], shift[1], -(near * depth), 1.0))
    } else {
        let z = Vec4::new(shift[0], shift[1], far * depth, 1.0);
        Mat4::from_cols(x, y, z, Vec4::new(0.0, 0.0, -(near * far * depth), 0.0))
    }
}

#[cfg(test)]
mod tests {
    use glam::{Mat3, Vec3};

    use super::*;

    const PLACE: Vec3 = Vec3::new(-85_800.0, 82_200.0, 7_500.0);

    /// Whether a camera at a place in the world sees a sphere. It looks to the east, and sees 100 to each side and 50 up
    /// and down at a distance of 100.
    fn is_seen([ahead, left, up]: [f32; 3], radius: f32) -> bool {
        let rotation = Mat3::from_cols(Vec3::X, Vec3::Z, Vec3::NEG_Y);
        let frustum =
            Frustum { left: -1.0, right: 1.0, top: 0.5, bottom: -0.5, near: 5.0, far: 500.0, orthographic: false };
        let view = View::new(&Transform { rotation, translation: PLACE, scale: 1.0 }, &frustum);
        sees(&view.planes(), Sphere { center: PLACE + Vec3::new(ahead, left, up), radius })
    }

    #[test]
    fn cameras_see_what_reaches_into_their_view() {
        assert!(is_seen([100.0, 0.0, 0.0], 0.1));
        // A plane at the side is less far away than the edge of the view at the same distance.
        for [left, up, away] in [[1.0, 0.0, 50.0], [-1.0, 0.0, 50.0], [0.0, 1.0, 100.0], [0.0, -1.0, 100.0]] {
            let place = [100.0, left * 150.0, up * 150.0];
            let distance = away / if up == 0.0 { 2.0_f32 } else { 1.25 }.sqrt();
            assert!(is_seen(place, distance + 0.1), "{place:?}");
            assert!(!is_seen(place, distance - 0.1), "{place:?}");
        }
        for (ahead, away) in [(-20.0, 25.0), (520.0, 20.0)] {
            assert!(is_seen([ahead, 0.0, 0.0], away + 0.1), "{ahead}");
            assert!(!is_seen([ahead, 0.0, 0.0], away - 0.1), "{ahead}");
        }
        assert!(is_seen([-900.0, 0.0, 0.0], f32::INFINITY));
    }
}
