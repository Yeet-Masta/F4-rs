//! Which triangles of a block have to go because the real things are there.

use f4_formats::nif::shape::SegmentedTriShape;

use super::Square;

/// The triangles of a shape in a block that are still to be seen. `is_there` says whether the real things of a cell
/// stand in their place.
///
/// Only the smallest blocks have a group for each cell. Larger ones are never where cells are loaded.
pub fn left_triangles(shape: &SegmentedTriShape, square: Square, is_there: impl Fn([i32; 2]) -> bool) -> Vec<[u16; 3]> {
    const SMALLEST: u16 = 4;
    const CORNERS: usize = 3;
    let triangles = &shape.shape.triangles;
    if square.size != SMALLEST {
        return triangles.clone();
    }
    let mut left = triangles.clone();
    let mut is_kept = vec![true; triangles.len()];
    for (group, cell) in shape.segments.segments.iter().zip(square.cells()) {
        if is_there(cell) {
            let first = group.start as usize / CORNERS;
            let group = first..first.saturating_add(group.triangles as usize).min(is_kept.len());
            is_kept.get_mut(group).unwrap_or_default().fill(false);
        }
    }
    let mut is_kept = is_kept.into_iter();
    left.retain(|_| is_kept.next().unwrap_or(true));
    left
}

#[cfg(test)]
mod tests {
    use f4_core::{
        maths::{Sphere, Transform},
        name::Name,
    };
    use f4_formats::nif::{
        Link,
        object::{Object, Placed},
        shape::{Geometry, Segment, Segments, TriShape, VertexLayout},
    };

    use super::*;

    /// A shape with groups of one, two, none and again two triangles. The last one is in no group.
    fn shape() -> SegmentedTriShape {
        let object = Object { name: Name::new("obj"), extra_data: Vec::new(), controller: Link(None) };
        let placed = Placed { object, flags: 0, transform: Transform::IDENTITY, collision: Link(None) };
        let geometry = Geometry {
            placed,
            bound: Sphere::default(),
            skin: Link(None),
            shader: Link(None),
            alpha: Link(None),
            layout: VertexLayout { bits: 0 },
        };
        let triangles = (0..6).map(|number| [number; 3]).collect();
        let group = |first: u32, triangles| Segment { start: first * 3, triangles, parent: u32::MAX, parts: 0 };
        let segments = vec![group(0, 1), group(1, 2), group(3, 0), group(3, 2)];
        SegmentedTriShape {
            shape: TriShape { geometry, vertex_count: 0, vertices: Vec::new(), triangles },
            segments: Segments { triangles: 5, segments, tops: Vec::new(), uses: Vec::new(), file: Box::default() },
        }
    }

    fn left(size: u16, there: &[[i32; 2]]) -> Vec<u16> {
        let square = Square { west: -8, south: 4, size };
        let left = left_triangles(&shape(), square, |cell| there.contains(&cell));
        left.into_iter().map(|[corner, ..]| corner).collect()
    }

    #[test]
    fn real_cells_take_the_place_of_their_group() {
        assert_eq!(left(4, &[]), [0, 1, 2, 3, 4, 5]);
        // Groups go from south to north first.
        assert_eq!(left(4, &[[-8, 5]]), [0, 3, 4, 5]);
        assert_eq!(left(4, &[[-8, 4], [-8, 6], [-8, 7]]), [1, 2, 5]);
        assert_eq!(left(4, &[[-7, 4], [0, 0]]), [0, 1, 2, 3, 4, 5]);
        // A larger block has one group for all of it.
        assert_eq!(left(8, &[[-8, 4]]), [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn groups_outside_of_the_shape_do_not_matter() {
        let mut shape = shape();
        shape.segments.segments[0].start = 90;
        shape.segments.segments[1].triangles = u32::MAX;
        let left = left_triangles(&shape, Square { west: 0, south: 0, size: 4 }, |_| true);
        assert_eq!(left, [[0; 3]]);
    }
}
