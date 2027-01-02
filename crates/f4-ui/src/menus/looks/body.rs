//! How thin, muscular and large somebody is, as a point in a triangle.
//!
//! The corners of the triangle stand for somebody who is only one of the three. It is as wide as the movie draws it, so a
//! point has both numbers from 0 to 1, with the muscular corner at the top.

use glam::Vec2;

/// Where the three are in the weights of [`Looks`](f4_forms::person::Looks::weight).
type Weights = [f32; 3];

/// The height of a triangle with sides of the length 1.
fn height() -> f32 {
    3.0 / (3.0_f32.sqrt() * 2.0)
}

/// The weights for a point. Beside the triangle, some are less than 0 or more than 1.
fn weights_at(point: Vec2) -> Weights {
    let [top, left, right] = [Vec2::new(0.5, 0.0), Vec2::new(0.0, height()), Vec2::new(1.0, height())];
    let (to_left, to_top, to_point) = (left - right, top - right, point - right);
    let (left_left, left_top, top_top) = (to_left.dot(to_left), to_left.dot(to_top), to_top.dot(to_top));
    let (left_point, top_point) = (to_left.dot(to_point), to_top.dot(to_point));
    let scale = 1.0 / (left_left * top_top - left_top * left_top);
    let thin = (top_top * left_point - left_top * top_point) * scale;
    let muscular = (left_left * top_point - left_top * left_point) * scale;
    [thin, muscular, 1.0 - thin - muscular]
}

/// The weights for the place that the player chose, which are those at the edge if the place is outside.
pub fn chosen_weights(point: Vec2) -> Weights {
    let weights = weights_at(point).map(|weight| if weight > 1.0 { 1.0 } else { weight.max(0.0) });
    let sum = weights[0] + weights[1] + weights[2];
    if sum > 1.0 { weights.map(|weight| weight * (1.0 / sum)) } else { weights }
}

/// The point for somebody's weights.
pub fn point_of([thin, muscular, large]: Weights) -> Vec2 {
    let height = height();
    Vec2::new(0.0 * thin + 0.5 * muscular + large, height * thin + 0.0 * muscular + height * large)
}

/// The variable of the behavior graph for how somebody stands who is built like this, from 0 to 1.
pub fn posture(point: Vec2) -> f32 {
    let posture = if point.x > 0.5 { point.x * 1.5 - point.y * 0.25 - 0.25 } else { point.x - point.y * 0.25 };
    if posture > 1.0 { 1.0 } else { posture.max(0.0) }
}

#[cfg(test)]
mod tests {
    use super::{chosen_weights, point_of, posture};
    use glam::Vec2;

    #[test]
    fn corners_are_only_one_thing() {
        for (place, corner) in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].into_iter().enumerate() {
            let back = chosen_weights(point_of(corner));
            assert!((back[place] - 1.0).abs() < 1e-5, "{back:?}");
            assert!(back.iter().sum::<f32>() < 1.0 + 1e-5);
        }
        assert_eq!(point_of([0.0, 1.0, 0.0]), Vec2::new(0.5, 0.0));
    }

    #[test]
    fn beside_the_triangle_is_at_its_edge() {
        // Far below, somebody is as thin as large, and not muscular.
        let [thin, muscular, large] = chosen_weights(Vec2::new(0.5, 4.0));
        assert_eq!(muscular, 0.0);
        assert!((thin - 0.5).abs() < 1e-5 && (large - 0.5).abs() < 1e-5);
    }

    #[test]
    fn somebody_large_stands_otherwise() {
        assert_eq!(posture(Vec2::new(0.0, 0.8)), 0.0);
        assert_eq!(posture(Vec2::new(0.5, 0.0)), 0.5);
        assert_eq!(posture(Vec2::new(1.0, 0.0)), 1.0);
        assert_eq!(posture(Vec2::new(0.75, 0.5)), 0.75);
    }
}
