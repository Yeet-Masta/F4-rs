//! The ground outside: what is drawn of it, and what it is [like](surface) at a place.

pub mod extra;
pub mod surface;

use std::array;

use f4_core::maths::{Sphere, Transform};
use f4_formats::nif::shape::VertexLayout;
use f4_forms::{
    cell::Cell,
    form::Link,
    land::{Land, Quarter},
    landscape::GroundTexture,
    material::TextureSet,
};
use glam::{Vec2, Vec3};
use half::f16;

/// A quarter of the land of a cell.
#[derive(Clone, Debug)]
pub struct Ground {
    /// Its corners for the graphics card, around the [`place`] of the land.
    pub corners: Vec<u8>,
    /// The sphere around them.
    pub bound: Sphere,
    /// What it is made of. The first one is below the others. `None` is the default ground.
    ///
    /// Shaders only show the first [`GROUNDS`](Self::GROUNDS) of them.
    pub textures: Vec<Option<Link<TextureSet>>>,
}

impl Ground {
    /// How many sorts of ground a quarter shows.
    pub const GROUNDS: usize = 4;
    /// What a corner consists of: its place with a part of the tangent, its place in the texture, its normal and its
    /// other tangent with the rest of the tangent, its color, and how much of each sort of ground it shows.
    pub const LAYOUT: VertexLayout = VertexLayout { bits: 0xb_b006_0543_0208 };

    /// The three corners of each triangle, which are the same for all land.
    pub fn triangles() -> Vec<[u16; 3]> {
        const SQUARES: u16 = Quarter::WIDTH as u16 - 1;
        const ROW: u16 = Quarter::WIDTH as u16;
        let square = |place: u16| {
            let (row, column) = (place / SQUARES, place % SQUARES);
            let near = row * ROW + column;
            let far = near + ROW;
            if (row ^ column) & 1 != 0 {
                [[far, near, near + 1], [near + 1, far + 1, far]]
            } else {
                [[far + 1, far, near], [near, near + 1, far + 1]]
            }
        };
        (0..SQUARES * SQUARES).flat_map(square).collect()
    }
}

/// Where the land of a cell is. The heights in its triangles count from there.
pub fn place(cell: [i32; 2], land: &Land) -> Transform {
    let [x, y] = cell.map(|place| place as f32 * Cell::SIZE + Cell::SIZE / 2.0);
    let height = land.heights.as_ref().map_or(0.0, |heights| heights.base);
    Transform { translation: Vec3::new(x, y, height), ..Transform::IDENTITY }
}

/// The height of its lowest point. `height` is how high it is if it does not say so itself.
pub fn lowest(land: &Land, height: f32) -> f32 {
    land.heights.as_ref().map_or(height, |heights| heights.points.iter().copied().fold(f32::INFINITY, f32::min))
}

/// The quarters of a land. `height` is how high it is if it does not say so itself, and `textures` gives the look of a
/// sort of ground.
pub fn grounds(
    land: &Land,
    height: f32,
    textures: impl Fn(Link<GroundTexture>) -> Option<Link<TextureSet>>,
) -> [Ground; 4] {
    [0, 1, 2, 3].map(|quarter| {
        let (textures, amounts) = mix(&land.quarters[quarter], |ground| textures(ground?));
        let (corners, bound) = corners(land, quarter, height, &amounts);
        Ground { corners, bound, textures }
    })
}

/// How much of a sort of ground each point has.
type Amounts = [u8; Quarter::POINTS];

/// What a quarter is made of, and how much of that each point has. Each sort of ground is there once.
fn mix(
    quarter: &Quarter,
    textures: impl Fn(Option<Link<GroundTexture>>) -> Option<Link<TextureSet>>,
) -> (Vec<Option<Link<TextureSet>>>, Vec<Amounts>) {
    let base = textures(quarter.texture);
    let layers = quarter.layers.iter().flatten();
    let (mut grounds, mut amounts): (Vec<_>, Vec<Amounts>) =
        layers.map(|layer| (textures(layer.texture), *layer.amounts)).unzip();
    let mut layer = 0;
    while layer < grounds.len() {
        while let Some(other) = grounds[layer + 1..].iter().position(|other| *other == grounds[layer]) {
            let other = layer + 1 + other;
            grounds.remove(other);
            let more = amounts.remove(other);
            for (amount, more) in amounts[layer].iter_mut().zip(more) {
                *amount = amount.wrapping_add(more);
            }
        }
        if grounds[layer] == base {
            grounds.remove(layer);
            amounts.remove(layer);
        } else {
            layer += 1;
        }
    }
    let rest =
        array::from_fn(|point| amounts.iter().fold(255, |rest: u8, amounts| rest.saturating_sub(amounts[point])));
    grounds.insert(0, base);
    amounts.insert(0, rest);
    (grounds, amounts)
}

/// The corners of a quarter, and the sphere around them.
fn corners(land: &Land, quarter: usize, height: f32, amounts: &[Amounts]) -> (Vec<u8>, Sphere) {
    /// The distance between two points.
    const STEP: f32 = 128.0;
    const UP: [i8; 3] = [0, 0, 127];
    const WHITE: [u8; 3] = [255; 3];
    /// How many sorts of ground a corner has room for.
    const ROOM: usize = 6;

    let [row, column] = [quarter / 2, quarter % 2].map(|place| place as f32 * Cell::SIZE / 2.0 - Cell::SIZE / 2.0);
    let of_land = |point| Land::point(quarter, point);
    let place = |point| {
        let [x, y] = square(point);
        let height = land.heights.as_ref().map_or(height, |heights| heights.points[of_land(point)] - heights.base);
        Vec3::new(x * STEP + column, y * STEP + row, height)
    };
    let places: [Vec3; Quarter::POINTS] = array::from_fn(place);
    let normals: [[i8; 3]; Quarter::POINTS] =
        array::from_fn(|point| land.normals.as_ref().map_or(UP, |normals| normals[of_land(point)]));
    let tangents = tangents(&places);

    let mut corners = Vec::with_capacity(Quarter::POINTS * Ground::LAYOUT.size());
    for point in 0..Quarter::POINTS {
        let normal = Vec3::from(normals[point].map(|part| f32::from(part) * (1.0 / 127.0)));
        // The original gives only the first one a length of 1, but once for each point.
        let normal = if point == 0 { (0..Quarter::POINTS).fold(normal, |normal, _| unit(normal)) } else { normal };
        let tangent = normal * -normal.dot(tangents[point]) + tangents[point];
        let other_tangent = unit(normal.cross(tangent));
        let tangent = unit(tangent);
        let halves = places[point].extend((tangent.x + 1.0) * 0.5).to_array().into_iter();
        let halves = halves.chain(texture_place(point));
        corners.extend(halves.flat_map(|number| f16::from_f32(number).to_le_bytes()));
        corners.extend(normals[point].map(|part| part.wrapping_add(-128) as u8));
        corners.push(packed(tangent.y));
        corners.extend(other_tangent.to_array().map(packed));
        corners.push(packed(tangent.z));
        corners.extend(land.colors.as_ref().map_or(WHITE, |colors| colors[of_land(point)]));
        corners.push(255);
        corners.extend((0..ROOM).map(|ground| amounts.get(ground).map_or(0, |amounts| amounts[point])));
        corners.extend([0; 2]);
    }
    (corners, Sphere::around(&places))
}

/// How many points are west and south of one.
fn square(point: usize) -> [f32; 2] {
    [point % Quarter::WIDTH, point / Quarter::WIDTH].map(|place| place as f32)
}

/// The place in the texture for a point.
fn texture_place(point: usize) -> [f32; 2] {
    /// How many points a texture covers. The game's settings can change it.
    const POINTS: f32 = 4.0 / 1.5;
    square(point).map(|place| place / POINTS)
}

/// Where the horizontal axis of the texture points, as the sum for all triangles with a corner.
fn tangents(places: &[Vec3; Quarter::POINTS]) -> [Vec3; Quarter::POINTS] {
    let mut sums = [Vec3::ZERO; Quarter::POINTS];
    for corners in Ground::triangles() {
        let corners = corners.map(usize::from);
        let [first, second, third] = corners.map(|corner| places[corner]);
        let [to_second, to_third] = [second - first, third - first];
        let [first, second, third] = corners.map(|corner| Vec2::from(texture_place(corner)));
        let [on_second, on_third] = [second - first, third - first];
        let scale = 1.0 / (on_second.x * on_third.y - on_third.x * on_second.y);
        let tangent = (on_third.y * to_second - on_second.y * to_third) * scale;
        for corner in corners {
            sums[corner] += tangent;
        }
    }
    sums
}

/// A direction with a length of 1, or 0 if it is none.
fn unit(direction: Vec3) -> Vec3 {
    const LEAST: f32 = 1e-6;
    let length = direction.length();
    if length > LEAST { direction * (1.0 / length) } else { Vec3::ZERO }
}

/// A number from -1 to 1 as a byte.
fn packed(number: f32) -> u8 {
    ((number + 1.0) * 0.5 * 255.0) as u8
}

#[cfg(test)]
mod tests {
    use f4_forms::{
        form::FormId,
        land::{Heights, Layer},
    };

    use super::*;

    #[test]
    fn land_has_a_lowest_point() {
        let mut land = Land::default();
        assert_eq!(lowest(&land, 2.0), 2.0);
        land.heights = Some(Heights { points: vec![5.0, -3.0, 9.0], base: 7.0 });
        assert_eq!(lowest(&land, 2.0), -3.0);
    }

    #[test]
    fn missing_layers_do_not_matter() {
        let id = |number| Some(Link::new(FormId(number)));
        let layer = |number, amount| Some(Layer { texture: id(number), amounts: Box::new([amount; Quarter::POINTS]) });
        let mut quarter = Quarter { texture: id(1), ..Quarter::default() };
        quarter.layers[0] = layer(2, 50);
        quarter.layers[2] = layer(3, 70);
        let (grounds, amounts) = mix(&quarter, |ground| ground.and_then(|ground| ground.id.link()));
        assert_eq!(
            grounds,
            [id(1).and_then(|it: Link<GroundTexture>| it.id.link()), FormId(2).link(), FormId(3).link()]
        );
        // The original has 0 for the last one, whose amount it gives to ground that is not there.
        assert_eq!(amounts.iter().map(|amounts| amounts[0]).collect::<Vec<_>>(), [135, 50, 70]);
    }

    #[test]
    fn same_ground_is_there_once() {
        let id = |number| Some(Link::new(FormId(number)));
        let layer = |number, amount| Some(Layer { texture: id(number), amounts: Box::new([amount; Quarter::POINTS]) });
        let mut land = Land::default();
        let quarter = &mut land.quarters[0];
        quarter.texture = id(1);
        // Two numbers of ground have the same textures, and one is what is below.
        for (place, layer) in [layer(2, 50), layer(12, 60), layer(1, 70)].into_iter().enumerate() {
            quarter.layers[place] = layer;
        }
        let textures = |ground: Link<GroundTexture>| Some(Link::new(FormId(ground.id.0 % 10)));
        let [mixed, plain, ..] = grounds(&land, 0.0, textures);
        assert_eq!(mixed.textures, [1, 2].map(|number| Some(Link::new(FormId(number)))));
        assert_eq!(plain.textures, [None]);
        // The amounts are the last bytes of a corner.
        let size = Ground::LAYOUT.size();
        assert_eq!(mixed.corners.len(), size * Quarter::POINTS);
        let amounts = mixed.corners.chunks(size).map(|corner| corner[size - 8..size - 4].to_vec());
        assert!(amounts.into_iter().all(|amounts| amounts == [145, 110, 0, 0]));
    }
}
