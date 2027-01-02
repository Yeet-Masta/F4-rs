//! Outlines, balls and lists as the game has them in its memory.

use f4_navigation::avoid::outline::{MovingBall, Outline, Side};
use glam::Vec3;

use super::original::{Address, bits, get, memory, put};

/// The size of a `VelocityObstacle::ObstaclePolygon`.
pub const OUTLINE: usize = 0xa8;
/// Where it has its points, how many there are, and its kind.
const ROOM: usize = 0x18;
const POINTS: usize = 0x20;
const COUNT: usize = 0x98;
const KIND: usize = 0xa0;
/// A small list with this bit has its items inside of itself.
pub const IS_INSIDE: u32 = 1 << 31;

/// An outline for the game, which does not own its points.
pub fn outline(ours: &Outline) -> Address {
    let outline = memory(OUTLINE);
    write_outline(outline, ours);
    outline
}

pub fn write_outline(outline: Address, ours: &Outline) {
    let points = memory(12 * ours.points.len().max(1));
    for (number, point) in ours.points.iter().enumerate() {
        put(points, 12 * number, point.to_array());
    }
    let low = ours.points.iter().copied().fold(Vec3::MAX, Vec3::min);
    let high = ours.points.iter().copied().fold(Vec3::MIN, Vec3::max);
    put(outline, 0, low.to_array());
    put(outline, 0xc, high.to_array());
    put(outline, ROOM, ours.points.len() as u32);
    put(outline, POINTS, points);
    put(outline, COUNT, ours.points.len() as u32);
    put(outline, KIND, u32::from(ours.side == Side::Right));
}

/// The bits of all points of an outline, its bounds, and its kind.
pub type OutlineBits = (Vec<[u32; 3]>, [[u32; 3]; 2], Side);

pub fn outline_bits(ours: &Outline) -> OutlineBits {
    let low = ours.points.iter().copied().fold(Vec3::MAX, Vec3::min);
    let high = ours.points.iter().copied().fold(Vec3::MIN, Vec3::max);
    (ours.points.iter().map(|&point| bits(point)).collect(), [low, high].map(bits), ours.side)
}

/// Reads an outline that the game has made.
pub fn read_outline(outline: Address) -> OutlineBits {
    let points = small_list(outline, ROOM, get::<u32>(outline, COUNT), 12);
    let points = points.map(|point| bits(get::<[f32; 3]>(point, 0))).collect();
    let side = if get::<u32>(outline, KIND) == 0 { Side::Inside } else { Side::Right };
    (points, [0, 0xc].map(|place| bits(get::<[f32; 3]>(outline, place))), side)
}

/// The items of a `BSTSmallArray` that begins at an offset.
pub fn small_list(object: Address, offset: usize, count: u32, size: usize) -> impl Iterator<Item = Address> {
    let inside = object.wrapping_byte_add(offset + 8);
    let items = if get::<u32>(object, offset) & IS_INSIDE == 0 { get::<Address>(inside, 0) } else { inside };
    (0..count as usize).map(move |number| items.wrapping_byte_add(number * size))
}

/// A `VelocityObstacle::ObstacleMovingSphere`.
pub type BallNumbers = [f32; 7];

pub fn ball_numbers(ball: &MovingBall) -> BallNumbers {
    let (center, velocity) = (ball.center, ball.velocity);
    [center.x, center.y, center.z, ball.radius, velocity.x, velocity.y, velocity.z]
}
