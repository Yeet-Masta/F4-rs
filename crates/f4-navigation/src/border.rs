//! The rough shapes of meshes, which are known also while the meshes are not loaded.

use f4_forms::navigation::Border;
use glam::Vec3;

use crate::plane;

/// How far somebody can be above a mesh and still count as on it.
const ABOVE: f32 = 180.0;
/// How far somebody can be below a mesh and still count as on it.
const BELOW: f32 = 64.0;

/// The corners of its triangles in the world.
fn triangles(border: &Border) -> impl Iterator<Item = [Vec3; 3]> {
    /// Corners go from 0 to 250 along each side of the box.
    const STEP: f32 = 0.004;
    let [min, max] = border.corners.map(Vec3::from_array);
    let size = max - min;
    let step = Vec3::from_array(size.to_array().map(|size| if size >= 1.0 { size * STEP } else { STEP }));
    border.triangles.iter().filter_map(move |triangle| {
        let corner = |vertex: u8| {
            let vertex = border.vertices.get(usize::from(vertex))?.map(f32::from);
            Some(Vec3::from_array(vertex) * step + min)
        };
        let [a, b, c] = triangle.map(corner);
        Some([a?, b?, c?])
    })
}

fn is_over([from, to]: [f32; 2], height: f32) -> bool {
    (from..=to).contains(&height)
}

/// Whether a position is on the shape, or a little above or below.
pub(crate) fn contains(border: &Border, position: Vec3) -> bool {
    let [min, max] = border.corners;
    let is_in_box = (0..2).all(|axis| is_over([min[axis], max[axis]], position[axis]))
        && is_over([min[2] - BELOW, max[2] + ABOVE], position.z);
    let is_on =
        |triangle| plane::height_over(triangle, position).is_some_and(|height| is_over([-BELOW, ABOVE], height));
    is_in_box && (border.vertices.is_empty() || triangles(border).any(is_on))
}

/// The square of the distance from a position to the shape.
pub(crate) fn distance_squared(border: &Border, position: Vec3) -> f32 {
    let [min, max] = border.corners.map(Vec3::from_array);
    if border.vertices.is_empty() {
        let beside = |axis: usize| (position[axis] - max[axis]).max(0.0) + (position[axis] - min[axis]).min(0.0);
        return Vec3::new(beside(0), beside(1), beside(2)).length_squared();
    }
    let size = max.z - min.z;
    let mut least = f32::MAX;
    for triangle in triangles(border) {
        if let Some(height) = plane::height_over(triangle, position)
            && is_over([-size, size], height)
        {
            return height * height;
        }
        for edge in 0..3 {
            let nearest = plane::closest_on_segment(position, [triangle[edge], triangle[(edge + 1) % 3]]);
            least = least.min((position - nearest).length_squared());
        }
    }
    least
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box of 100 by 200 by 50, and the half of its floor that is closer to its first corner.
    fn border(has_shape: bool) -> Border {
        let corners = [[0.0, 0.0, 10.0], [100.0, 200.0, 60.0]];
        let (triangles, vertices) =
            if has_shape { (vec![[0, 1, 2]], vec![[0; 3], [250, 0, 0], [0, 250, 0]]) } else { Default::default() };
        Border { corners, triangles, vertices }
    }

    #[test]
    fn the_shape_counts_if_there_is_one() {
        let beside = Vec3::new(90.0, 190.0, 10.0);
        assert!(contains(&border(false), beside) && !contains(&border(true), beside));
        for (height, is_on) in [(-54.0, true), (-54.1, false), (190.0, true), (190.1, false)] {
            assert_eq!(contains(&border(true), Vec3::new(10.0, 10.0, height)), is_on, "{height}");
        }
        // Without a shape, it is the top of the box that counts.
        assert!(contains(&border(false), Vec3::new(10.0, 10.0, 240.0)));
    }

    #[test]
    fn distances_to_the_box_or_the_shape() {
        let distance = |has_shape, x, y, z| distance_squared(&border(has_shape), Vec3::new(x, y, z));
        assert_eq!(distance(false, 103.0, 204.0, 30.0), 25.0);
        assert_eq!(distance(false, -3.0, 100.0, 64.0), 25.0);
        assert_eq!(distance(false, 50.0, 50.0, 50.0), 0.0);
        assert_eq!(distance(true, 10.0, 10.0, 13.0), 9.0);
        assert_eq!(distance(true, -3.0, 100.0, 14.0), 25.0);
    }
}
