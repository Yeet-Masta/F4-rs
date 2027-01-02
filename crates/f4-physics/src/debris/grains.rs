//! The balls that a piece of debris is made of.

use glam::{DVec2, DVec3, Mat3, Quat, Vec3};

use crate::shape::Bounds;

/// A form of debris, filled with balls of the same size. Everything that touches it touches these.
///
/// All pieces of the same form share it.
#[derive(Clone, Debug, PartialEq)]
pub struct Grains {
    /// The middles of the balls, seen from the center of them all.
    pub(super) points: Vec<Vec3>,
    /// Where that center is in the model.
    center: Vec3,
    /// How far the middle of any ball is from the center at the most.
    pub(super) reach: f32,
    /// How hard it is to turn, if it weighs 1.
    pub(super) inertia: Mat3,
    /// One divided by that.
    pub(super) inverse_inertia: Mat3,
}

impl Grains {
    /// More than any form of debris needs. What is larger gets balls that are farther apart.
    const MOST: usize = 512;

    /// A form with balls at these places of the model, or nothing if there are none.
    ///
    /// `radius` is that of the balls. Without it, nothing could say how hard it is to turn a single one.
    pub fn new(points: &[Vec3], radius: f32) -> Option<Self> {
        if points.is_empty() || !points.iter().all(|point| point.is_finite()) {
            return None;
        }
        let count = points.len() as f32;
        let center = points.iter().sum::<Vec3>() / count;
        let points: Vec<_> = points.iter().map(|&point| point - center).collect();
        let of_ball = 0.4 * radius * radius;
        let around = |point: &Vec3| {
            let apart = Mat3::from_cols(*point * point.x, *point * point.y, *point * point.z);
            Mat3::from_diagonal(Vec3::splat(point.length_squared() + of_ball)) - apart
        };
        let inertia = points.iter().map(around).fold(Mat3::ZERO, |sum, one| sum + one) * count.recip();
        let reach = points.iter().map(|point| point.length()).fold(0.0, f32::max);
        Some(Self { points, center, reach, inertia, inverse_inertia: inertia.inverse() })
    }

    /// Fills a model with balls that are about `spacing` apart, or nothing if it has no triangles.
    ///
    /// Models are often open or as thin as glass. So each column of balls that meets the model has at least one.
    pub fn fill(points: &[Vec3], triangles: &[[u32; 3]], spacing: f32, radius: f32) -> Option<Self> {
        let corner = |index: u32| points.get(index as usize).filter(|point| point.is_finite()).map(|it| it.as_dvec3());
        let triangles: Vec<[DVec3; 3]> =
            triangles.iter().filter_map(|&[a, b, c]| Some([corner(a)?, corner(b)?, corner(c)?])).collect();
        let bounds = Bounds::around(triangles.iter().flatten().map(|point| point.as_vec3()));
        if bounds.is_empty() {
            return None;
        }
        let mut spacing = spacing.max(1e-3);
        while cells(bounds, spacing).iter().product::<f32>() > Self::MOST as f32 {
            spacing *= 1.1;
        }
        let mut places = Vec::new();
        let [width, depth, height] = cells(bounds, spacing);
        let size = (bounds.max - bounds.min).as_dvec3();
        let min = bounds.min.as_dvec3();
        let middle = |cell: f32, count: f32| (f64::from(cell) + 0.5) / f64::from(count);
        for x in 0..width as u16 {
            for y in 0..depth as u16 {
                let column =
                    min.truncate() + DVec2::new(middle(x.into(), width), middle(y.into(), depth)) * size.truncate();
                let crossings = crossings(&triangles, column);
                let (Some(&lowest), Some(&highest)) = (crossings.first(), crossings.last()) else { continue };
                let heights = (0..height as u16).map(|z| min.z + middle(z.into(), height) * size.z);
                let before = places.len();
                // An odd number of walls above means that it is inside.
                places.extend(
                    heights
                        .filter(|z| crossings.iter().filter(|&crossing| crossing > z).count() % 2 == 1)
                        .map(|z| column.extend(z).as_vec3()),
                );
                if places.len() == before {
                    places.push(column.extend(f64::midpoint(lowest, highest)).as_vec3());
                }
            }
        }
        if places.is_empty() {
            places.push(bounds.center());
        }
        Self::new(&places, radius)
    }

    /// How the spin of a piece changes with its angular momentum, if it weighs 1 and is turned like this.
    pub(super) fn turn_by(&self, rotation: Quat, momentum: Vec3) -> Vec3 {
        rotation * (self.inverse_inertia * (rotation.inverse() * momentum))
    }

    /// How many balls it has.
    pub fn count(&self) -> usize {
        self.points.len()
    }

    /// Where the center of the balls is in the model.
    pub fn center(&self) -> Vec3 {
        self.center
    }
}

/// How many balls fit along each axis of a box, at least one.
fn cells(bounds: Bounds, spacing: f32) -> [f32; 3] {
    ((bounds.max - bounds.min) / spacing).round().clamp(Vec3::ONE, Vec3::splat(4096.0)).to_array()
}

/// The heights at which a line that goes straight up meets triangles, the lowest first.
fn crossings(triangles: &[[DVec3; 3]], column: DVec2) -> Vec<f64> {
    let mut heights: Vec<_> = triangles
        .iter()
        .filter_map(|&[a, b, c]| {
            // Where the line passes the edges, in parts of the area. An edge belongs to only one of its two triangles.
            let side = |from: DVec3, to: DVec3| {
                let (from, to, is_turned) =
                    if (from.x, from.y) <= (to.x, to.y) { (from, to, false) } else { (to, from, true) };
                let area = (to.truncate() - from.truncate()).perp_dot(column - from.truncate());
                (if is_turned { -area } else { area }, (area >= 0.0) != is_turned)
            };
            let sides = [side(b, c), side(c, a), side(a, b)];
            let is_met = sides[0].1 == sides[1].1 && sides[1].1 == sides[2].1;
            let area: f64 = sides.iter().map(|side| side.0).sum();
            (is_met && area != 0.0).then(|| (a.z * sides[0].0 + b.z * sides[1].0 + c.z * sides[2].0) / area)
        })
        .collect();
    heights.sort_by(f64::total_cmp);
    heights
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::Grains;

    /// The corners and triangles of a block around the origin.
    fn block(half: Vec3) -> (Vec<Vec3>, Vec<[u32; 3]>) {
        let corner = |index: u32| {
            let sign = |axis: u32| if index >> axis & 1 == 0 { -1.0 } else { 1.0 };
            half * Vec3::new(sign(0), sign(1), sign(2))
        };
        let sides = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
        let triangles = sides.iter().flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]]).collect();
        ((0..8).map(corner).collect(), triangles)
    }

    #[test]
    fn a_block_is_full_of_balls() {
        let (points, triangles) = block(Vec3::new(4.0, 2.0, 1.0));
        let grains = Grains::fill(&points, &triangles, 1.0, 0.5).unwrap();
        assert_eq!(grains.count(), 8 * 4 * 2);
        assert!(grains.center().length() < 1e-5);
        // The one in the corner.
        assert!((grains.reach - Vec3::new(3.5, 1.5, 0.5).length()).abs() < 1e-5);
        // That of a solid block is (4 + 1) / 3 around x. Balls have the same, as each stands for its cube.
        assert!((grains.inertia.x_axis.x - (5.0 / 3.0 + 0.1 - 1.0 / 6.0)).abs() < 1e-4, "{}", grains.inertia);
    }

    #[test]
    fn what_is_thin_or_open_has_one_layer() {
        let (points, triangles) = block(Vec3::new(4.0, 4.0, 0.01));
        assert_eq!(Grains::fill(&points, &triangles, 2.0, 1.0).unwrap().count(), 16);
        // Only the lid.
        let lid = &triangles[2..4];
        assert_eq!(Grains::fill(&points, lid, 2.0, 1.0).unwrap().count(), 16);
        // A wall that no column meets.
        assert_eq!(Grains::fill(&points, &triangles[8..10], 2.0, 1.0).unwrap().count(), 1);
    }

    #[test]
    fn bad_models_do_no_harm() {
        let (points, triangles) = block(Vec3::splat(1e6));
        assert!(Grains::fill(&points, &triangles, 0.0, 1.0).unwrap().count() <= Grains::MOST);
        assert_eq!(Grains::fill(&points, &[[0, 1, 99]], 1.0, 1.0), None);
        assert_eq!(Grains::fill(&[Vec3::NAN; 3], &[[0, 1, 2]], 1.0, 1.0), None);
        assert_eq!(Grains::new(&[], 1.0), None);
    }
}
