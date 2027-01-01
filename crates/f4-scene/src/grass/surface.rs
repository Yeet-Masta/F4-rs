//! What the land is like between its points.

use f4_core::maths::direction;
use f4_forms::{
    cell::Cell,
    land::{Land, Quarter},
};
use glam::{Vec2, Vec3};

use super::Site;

/// The distance between two points.
pub(super) const STEP: f32 = 128.0;

/// The land at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    /// How high it is.
    pub height: f32,
    /// Which way it faces.
    pub normal: Vec3,
    /// Its red, green and blue, where 1 is all.
    pub color: Vec3,
}

/// A half of a square between four points, by the corner that is not on the cut.
///
/// Every other square is cut from its south-west to its north-east corner, and the others the other way.
#[derive(Clone, Copy, Debug)]
enum Triangle {
    SouthEast,
    NorthWest,
    SouthWest,
    NorthEast,
}

/// The land at a place in the world, or nothing if that is outside of the cell.
pub(super) fn spot(site: &Site<'_>, place: Vec2) -> Option<Spot> {
    let corner = Vec2::from(site.cell.map(|place| place as f32)) * Cell::SIZE;
    if place.cmplt(corner).any() || place.cmpgt(corner + Cell::SIZE).any() {
        return None;
    }
    let quarter = squares(place - corner, Cell::SIZE / 2.0);
    let corner = quarter * (Cell::SIZE / 2.0) + corner;
    let quarter = (quarter.x + quarter.y * 2.0) as usize;
    let in_quarter = place - corner;
    let square = squares(in_quarter, STEP);
    let in_square = place - (square * STEP + corner);

    let [column, row] = square.to_array().map(|place| place as usize);
    let [south_west, south_east, north_west, north_east] =
        [[0, 0], [1, 0], [0, 1], [1, 1]].map(|[east, north]| (row + north) * Quarter::WIDTH + column + east);
    let Vec2 { x, y } = in_square;
    let (triangle, corners) = if (column + row).is_multiple_of(2) {
        if x > y {
            (Triangle::SouthEast, [south_east, south_west, north_east])
        } else {
            (Triangle::NorthWest, [north_west, south_west, north_east])
        }
    } else if x + y > STEP {
        (Triangle::NorthEast, [north_east, south_east, north_west])
    } else {
        (Triangle::SouthWest, [south_west, south_east, north_west])
    };

    let places = corners.map(|point| vertex(site, quarter, point));
    let nearest = nearest(place, in_quarter, corner, corners);
    // The one point where all quarters meet has the normal of the point and not of the triangle.
    let is_middle = nearest == [Quarter::POINTS - 1, Quarter::POINTS - Quarter::WIDTH, Quarter::WIDTH - 1, 0][quarter];
    let normal = if is_middle { normal(site.land, quarter, nearest) } else { triangle.normal(places) };
    Some(Spot {
        height: triangle.height(places.map(|place| place.z), in_square),
        normal,
        color: color(site.land, quarter, nearest),
    })
}

/// How many whole squares of a size are before a distance. Up to one unit behind a line still belongs to the square
/// before it.
fn squares(distance: Vec2, size: f32) -> Vec2 {
    let index = (distance / size).trunc();
    let whole = distance.trunc();
    let is_on_line = whole.cmpne(Vec2::ZERO) & (whole % size).cmpeq(Vec2::ZERO);
    Vec2::select(is_on_line, index - 1.0, index)
}

/// Where a point of a quarter is, from its south-west corner and with its height in the world.
fn vertex(site: &Site<'_>, quarter: usize, point: usize) -> Vec3 {
    let heights = site.land.heights.as_ref();
    let height = heights.map_or(site.height, |heights| heights.points[Land::point(quarter, point)]);
    flat(point).extend(height)
}

/// Where a point of a quarter is on the map, from its south-west corner.
fn flat(point: usize) -> Vec2 {
    Vec2::new((point % Quarter::WIDTH) as f32, (point / Quarter::WIDTH) as f32) * STEP
}

/// Which corner of a triangle is nearest to a place.
fn nearest(place: Vec2, in_quarter: Vec2, corner: Vec2, corners: [usize; 3]) -> usize {
    // Less than one unit from a point, the original works out which one it is from the place. In the south and west of the
    // world, that is not the nearest one but the one before it, unless the place is exactly there.
    if (place.trunc() % STEP).cmpeq(Vec2::ZERO).all() {
        let [column, row] = (in_quarter.trunc() / STEP).to_array().map(|place| place as usize);
        return row * Quarter::WIDTH + column;
    }
    let distance = |point: usize| (corner + flat(point)).distance_squared(place);
    let [first, others @ ..] = corners;
    others.into_iter().fold(first, |best, point| if distance(point) < distance(best) { point } else { best })
}

/// Which way a point of a quarter faces.
fn normal(land: &Land, quarter: usize, point: usize) -> Vec3 {
    const UP: [i8; 3] = [0, 0, 127];
    let normal = land.normals.as_ref().map_or(UP, |normals| normals[Land::point(quarter, point)]);
    direction(Vec3::from(normal.map(f32::from)) * (1.0 / 127.0))
}

/// The color of a point of a quarter.
fn color(land: &Land, quarter: usize, point: usize) -> Vec3 {
    let color = land.colors.as_ref().map_or([255; 3], |colors| colors[Land::point(quarter, point)]);
    Vec3::from(color.map(f32::from)) * (1.0 / 255.0)
}

impl Triangle {
    /// The height at a place in the square. The first corner is the one that is not on the cut, and the others are from
    /// south to north.
    fn height(&self, [aside, south, north]: [f32; 3], place: Vec2) -> f32 {
        let slope = |from: f32, to: f32| (to - from) * (1.0 / STEP);
        match self {
            Self::SouthEast => south + slope(south, aside) * place.x + slope(aside, north) * place.y,
            Self::NorthWest => south + slope(south, aside) * place.y + slope(aside, north) * place.x,
            Self::SouthWest => aside + slope(aside, south) * place.x + slope(aside, north) * place.y,
            Self::NorthEast => {
                aside - ((STEP - place.x) * slope(north, aside) + (STEP - place.y) * slope(south, aside))
            }
        }
    }

    /// Which way it faces, which is always up.
    fn normal(&self, [aside, south, north]: [Vec3; 3]) -> Vec3 {
        let [south, north] = [aside - south, aside - north];
        direction(match self {
            Self::SouthWest | Self::NorthWest => south.cross(north),
            Self::SouthEast | Self::NorthEast => north.cross(south),
        })
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::land::Heights;

    use super::*;

    /// Land that rises by 2 to the east and by 1 to the north.
    fn slope() -> Land {
        let point = |point: usize| {
            let [row, column] = [point / Land::WIDTH, point % Land::WIDTH].map(|place| place as f32);
            (2.0 * column + row) * STEP
        };
        let mut land = Land::default();
        land.heights = Some(Heights { points: (0..Land::POINTS).map(point).collect(), base: 0.0 });
        land.colors = Some((0..Land::POINTS).map(|point| [0, 51, (point / Land::WIDTH) as u8]).collect());
        land
    }

    fn site(land: &Land) -> Site<'_> {
        Site { cell: [-1, 2], land, height: 0.0, water: f32::MIN, hidden_quarters: 0 }
    }

    #[test]
    fn a_slope_is_even() {
        let land = slope();
        let corner = Vec2::new(-4096.0, 8192.0);
        // Both halves of both kinds of squares, in different quarters, and the far corner.
        for place in [[30.0, 10.0], [10.0, 30.0], [138.0, 10.0], [250.0, 120.0], [2100.0, 3000.0], [4096.0, 4096.0]] {
            let spot = spot(&site(&land), corner + Vec2::from(place)).expect("inside of the cell");
            assert_eq!(spot.height, 2.0 * place[0] + place[1], "{place:?}");
            assert!(spot.normal.abs_diff_eq(Vec3::new(-2.0, -1.0, 1.0) / 6.0_f32.sqrt(), 1e-6), "{place:?}: {spot:?}");
        }
    }

    #[test]
    fn colors_are_those_of_the_nearest_point() {
        let land = slope();
        let row = |north: f32| spot(&site(&land), Vec2::new(-4000.0, 8192.0 + north)).map(|spot| spot.color * 255.0);
        for (north, expected) in [(0.0, 0.0), (60.0, 0.0), (70.0, 1.0), (2100.0, 16.0), (4096.0, 32.0)] {
            assert!(row(north).is_some_and(|color| color.abs_diff_eq(Vec3::new(0.0, 51.0, expected), 1e-4)), "{north}");
        }
    }

    #[test]
    fn there_is_nothing_outside_of_the_cell() {
        let land = Land::default();
        for place in [[-4097.0, 8200.0], [1.0, 8200.0], [-10.0, 8191.0], [-10.0, 12289.0]] {
            assert_eq!(spot(&site(&land), Vec2::from(place)), None);
        }
    }
}
