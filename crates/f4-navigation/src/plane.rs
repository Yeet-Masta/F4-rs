//! Lines and triangles as seen from above. Heights only count where that is said.

use glam::{Vec2, Vec3, Vec3Swizzles};

/// Whether a position lies over or under a triangle, and how far over it. Below it, that is negative.
pub(crate) fn height_over([a, b, c]: [Vec3; 3], position: Vec3) -> Option<f32> {
    let [first, second, third] = weights([a, b, c], position, 0.0)?;
    let is_inside = first >= 0.0 && second >= 0.0 && third >= 0.0;
    is_inside.then_some(position.z - (first * a.z + second * b.z + third * c.z))
}

/// How high a triangle is at a position, which can also lie beside it. Those that stand upright have no such height.
pub(crate) fn height_at([a, b, c]: [Vec3; 3], position: Vec3) -> Option<f32> {
    const LEAST_AREA: f32 = 0.01;
    let [first, second, third] = weights([a, b, c], position, LEAST_AREA)?;
    Some(first * a.z + second * b.z + third * c.z)
}

/// How much each corner counts for a position. Together they are 1.
fn weights([a, b, c]: [Vec3; 3], position: Vec3, least_area: f32) -> Option<[f32; 3]> {
    let area = (b - a).xy().perp_dot((c - a).xy());
    if area.abs() <= least_area || area.is_nan() {
        return None;
    }
    let inverse = 1.0 / area;
    let [a, b, c] = [a, b, c].map(|corner| (corner - position).xy());
    Some([b.perp_dot(c) * inverse, c.perp_dot(a) * inverse, a.perp_dot(b) * inverse])
}

/// Where two segments cross. The height is that of the first one.
pub(crate) fn crossing([start, end]: [Vec3; 2], [other_start, other_end]: [Vec3; 2]) -> Option<Vec3> {
    const LEAST_ANGLE: f32 = 0.001;
    let (along, other) = (end - start, other_end - other_start);
    let cross = along.xy().perp_dot(other.xy());
    if cross.abs() <= LEAST_ANGLE || cross.is_nan() {
        return None;
    }
    let inverse = 1.0 / cross;
    let offset = (other_start - start).xy();
    let part = offset.perp_dot(other.xy()) * inverse;
    let other_part = offset.perp_dot(along.xy()) * inverse;
    let are_both_on = (0.0..=1.0).contains(&part) && (0.0..=1.0).contains(&other_part);
    are_both_on.then(|| along * part + start)
}

/// Where two segments cross, on the first one. The second one may not end exactly on the first, or the first begin on it.
///
/// It gives slightly other points than [`crossing`], and never ones that are beside the first segment.
pub(crate) fn crossing_on_first([start, end]: [Vec3; 2], [other_start, other_end]: [Vec3; 2]) -> Option<Vec3> {
    let side = |from: Vec3, to: Vec3, origin: Vec3| (from - origin).xy().perp_dot((to - origin).xy());
    let [at_end, at_start] = [other_end, other_start].map(|origin| side(start, end, origin));
    let [first, last] = [start, end].map(|origin| side(other_start, other_end, origin));
    let do_cross = at_end * at_start <= 0.0 && first * last <= 0.0 && at_end != 0.0 && last != 0.0;
    do_cross.then(|| (end - start) * (first / (first - last)) + start)
}

/// How far along a segment, from 0 to 1, an endless line crosses it. Gives nothing if they are parallel.
///
/// The result can be out of this range. Then the line passes beside the segment.
pub(crate) fn part_at_line([start, end]: [Vec3; 2], [line_start, line_end]: [Vec3; 2]) -> Option<f32> {
    let line = line_end - line_start;
    let segment = end - start;
    let cross = line.x * segment.y - line.y * segment.x;
    let origin = start - line_start;
    (cross != 0.0).then_some((origin.x * line.y - origin.y * line.x) / cross)
}

/// How far a point is from a segment.
pub(crate) fn distance_from_segment(point: Vec3, [start, end]: [Vec3; 2]) -> f32 {
    let (point, start) = (point.xy(), start.xy());
    let segment = end.xy() - start;
    let mut length = segment.length();
    let direction = if length > 1e-6 {
        segment * (1.0 / length)
    } else {
        length = 0.0;
        Vec2::ZERO
    };
    let projection = direction.dot(point - start);
    let along = if projection <= length { projection.max(0.0) } else { length };
    (direction * along + start - point).length()
}

/// The point of a segment that is closest to another point. Here, heights count.
pub(crate) fn closest_on_segment(point: Vec3, [start, end]: [Vec3; 2]) -> Vec3 {
    let segment = end - start;
    let projection = (point - start).dot(segment);
    let length_squared = segment.length_squared();
    if projection <= 0.0 || projection.is_nan() {
        start
    } else if projection >= length_squared {
        end
    } else {
        segment * (projection / length_squared) + start
    }
}

/// The height of a plane at a position, unless it is nearly upright.
pub(crate) fn plane_height(position: Vec3, origin: Vec3, normal: Vec3) -> Option<f32> {
    let offset = position - origin;
    (normal.z.abs() > 0.001).then_some(origin.z - (offset.x * normal.x + offset.y * normal.y) / normal.z)
}

/// The level direction at a right angle to another one, to its left. It is zero for one that points up or down.
pub(crate) fn left_of(direction: Vec3) -> Vec3 {
    f4_core::maths::direction(Vec3::new(-direction.y, direction.x, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRIANGLE: [Vec3; 3] = [Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0), Vec3::new(0.0, 4.0, 8.0)];

    #[test]
    fn heights_of_a_slope() {
        assert_eq!(height_over(TRIANGLE, Vec3::new(1.0, 1.0, 5.0)), Some(3.0));
        assert_eq!(height_over(TRIANGLE, Vec3::new(1.0, 1.0, 0.0)), Some(-2.0));
        // On an edge is inside, and beside it is not.
        assert_eq!(height_over(TRIANGLE, Vec3::new(2.0, 2.0, 4.0)), Some(0.0));
        assert_eq!(height_over(TRIANGLE, Vec3::new(3.0, 2.0, 4.0)), None);
        assert_eq!(height_at(TRIANGLE, Vec3::new(3.0, 2.0, 0.0)), Some(4.0));
        let upright = [Vec3::ZERO, Vec3::X, Vec3::new(2.0, 0.0, 5.0)];
        assert_eq!((height_over(upright, Vec3::X), height_at(upright, Vec3::X)), (None, None));
    }

    #[test]
    fn crossings_have_the_height_of_the_first_segment() {
        let first = [Vec3::ZERO, Vec3::new(2.0, 0.0, 4.0)];
        let second = [Vec3::new(1.0, -1.0, 9.0), Vec3::new(1.0, 1.0, 9.0)];
        assert_eq!(crossing(first, second), Some(Vec3::new(1.0, 0.0, 2.0)));
        assert_eq!(crossing(first, second.map(|end| end + 1.5 * Vec3::X)), None);
        assert_eq!(crossing(first, first), None);
        assert_eq!(part_at_line(first, second), Some(0.5));
        assert_eq!(part_at_line(first, second.map(|end| end + 2.0 * Vec3::X)), Some(1.5));
        assert_eq!(part_at_line(first, first), None);
    }

    #[test]
    fn distances_end_at_the_ends() {
        let segment = [Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0)];
        assert_eq!(distance_from_segment(Vec3::new(2.0, 3.0, 50.0), segment), 3.0);
        assert_eq!(distance_from_segment(Vec3::new(7.0, 4.0, 0.0), segment), 5.0);
        assert_eq!(distance_from_segment(Vec3::new(3.0, 4.0, 0.0), [Vec3::ZERO; 2]), 5.0);
        assert_eq!(closest_on_segment(Vec3::new(3.0, 4.0, 0.0), segment), Vec3::new(3.0, 0.0, 0.0));
        assert_eq!(closest_on_segment(Vec3::new(-3.0, 4.0, 0.0), segment), Vec3::ZERO);
        assert_eq!(closest_on_segment(Vec3::new(9.0, 4.0, 0.0), segment), segment[1]);
    }
}
