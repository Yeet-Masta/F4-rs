use f4_core::maths::{Frustum, Transform};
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
