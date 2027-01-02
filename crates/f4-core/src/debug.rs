//! Pictures for finding errors: lines and triangles with colors, for whoever draws them over the game.

use glam::{BVec3, Quat, Vec3};

/// A color with its opacity, each part from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    /// How much red there is.
    pub red: f32,
    /// How much green there is.
    pub green: f32,
    /// How much blue there is.
    pub blue: f32,
    /// How much it covers what is behind it.
    pub opacity: f32,
}

/// A straight line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// Where it begins and ends.
    pub ends: [Vec3; 2],
    /// Its color.
    pub color: Color,
}

/// A filled triangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle {
    /// Its corners, counterclockwise when seen from the front.
    pub corners: [Vec3; 3],
    /// Its color.
    pub color: Color,
}

/// A list of what to draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    /// The lines, in the order in which they were added.
    pub lines: Vec<Line>,
    /// The triangles, in the order in which they were added.
    pub triangles: Vec<Triangle>,
}

/// The corners of the sides of a box, counterclockwise when seen from outside. Each is a number whose bits say on which
/// axes it is at the upper end, x first. The lower sides across x, y and z come first.
const SIDES: [[u8; 4]; 6] = [[0, 4, 6, 2], [0, 1, 5, 4], [0, 2, 3, 1], [1, 3, 7, 5], [2, 6, 7, 3], [4, 5, 7, 6]];

impl Color {
    /// A color that covers what is behind it, from parts of 0 to 255.
    pub fn opaque([red, green, blue]: [u8; 3]) -> Self {
        let [red, green, blue] = [red, green, blue].map(|part| f32::from(part) / 255.0);
        Self { red, green, blue, opacity: 1.0 }
    }

    /// The color in 32 bits: from the highest to the lowest 8 of them opacity, red, green and blue.
    pub fn to_bits(self) -> u32 {
        let parts = [self.opacity, self.red, self.green, self.blue];
        u32::from_be_bytes(parts.map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8))
    }
}

impl Drawing {
    /// Adds a line.
    pub fn line(&mut self, start: Vec3, end: Vec3, color: Color) {
        self.lines.push(Line { ends: [start, end], color });
    }

    /// Adds a triangle.
    pub fn triangle(&mut self, corners: [Vec3; 3], color: Color) {
        self.triangles.push(Triangle { corners, color });
    }

    /// Adds a flat shape with four corners, which follow each other around it.
    pub fn quad(&mut self, [a, b, c, d]: [Vec3; 4], color: Color) {
        self.triangle([a, b, c], color);
        self.triangle([a, c, d], color);
    }

    /// Adds an arrow with a head of four lines. One without a length is left out.
    pub fn arrow(&mut self, start: Vec3, way: Vec3, color: Color) {
        /// Where along the arrow its head begins. What is left is also how wide it is.
        const HEAD: f32 = 0.85;
        if way.length_squared() < f32::EPSILON {
            return;
        }
        let tip = start + way;
        self.line(start, tip, color);
        let across = beside(way).normalize();
        let other = way.cross(across);
        let back = start.lerp(tip, HEAD);
        for side in [across * way.length(), other] {
            self.line(tip, back + side * (1.0 - HEAD), color);
            self.line(tip, back - side * (1.0 - HEAD), color);
        }
    }

    /// Adds three lines that cross at a place and reach this far from it along the axes.
    pub fn star(&mut self, place: Vec3, reach: f32, color: Color) {
        for axis in Vec3::AXES {
            self.line(place + axis * reach, place - axis * reach, color);
        }
    }

    /// Adds a filled box along the axes.
    pub fn solid_box(&mut self, low: Vec3, high: Vec3, color: Color) {
        for corners in sides_of_box(low, high) {
            self.quad(corners, color);
        }
    }

    /// Adds the twelve edges of a box along the axes.
    pub fn edges_of_box(&mut self, low: Vec3, high: Vec3, color: Color) {
        let corner = |number| corner_of_box(low, high, number);
        for axis in [1, 2, 4] {
            for start in (0..8).filter(|number| number & axis == 0) {
                self.line(corner(start), corner(start | axis), color);
            }
        }
    }

    /// Adds a box along the axes. Each of its sides is a grid of lines, so that one sees it as a surface.
    pub fn box_of_grids(&mut self, low: Vec3, high: Vec3, color: Color) {
        /// How far apart the lines are, as a part of the side.
        const STEP: f32 = 0.1;
        for [a, b, c, d] in sides_of_box(low, high) {
            for (start, end) in [(a, b), (b, c), (c, d), (d, a)] {
                self.line(start, end, color);
            }
            for [start, end, other_start, other_end] in [[a, b, a, d], [b, c, d, c]] {
                let mut part = 0.0;
                while part <= 1.0 {
                    self.line(start.lerp(end, part), other_start.lerp(other_end, part), color);
                    part += STEP;
                }
            }
        }
    }

    /// Adds the edges of what a camera sees: the corners of the near side and, unless it sees without end, of the far one.
    ///
    /// The corners are at the lower left, lower right, upper left and upper right.
    pub fn view(&mut self, near: [Vec3; 4], far: Option<[Vec3; 4]>, color: Color) {
        for corners in [Some(near), far].into_iter().flatten() {
            for (from, to) in [(0, 1), (1, 3), (3, 2), (2, 0)] {
                self.line(corners[from], corners[to], color);
            }
        }
        for (near, far) in near.into_iter().zip(far.into_iter().flatten()) {
            self.line(near, far, color);
        }
    }

    /// Adds a line from a bone along one of its axes, with an arrow at its end.
    ///
    /// `place` and `rotation` are those of the bone in the world, and `axis` is its own.
    pub fn bone_axis(&mut self, place: Vec3, rotation: Quat, axis: Vec3, color: Color) {
        /// How long the line is.
        const LENGTH: f32 = 100.0;
        /// How long the arrow after it is.
        const ARROW: f32 = 10.0;
        let way = rotation * axis;
        let end = place + way * LENGTH;
        self.line(place, end, color);
        self.arrow(end, way * ARROW, color);
    }

    /// Adds how far a bone may turn, as a pyramid from its place with four edges.
    ///
    /// `middle` is the direction that it may turn away from, and `up` one across it. The angle is in radians.
    pub fn bone_limit(&mut self, place: Vec3, middle: Vec3, up: Vec3, angle: f32) {
        /// How long the edges are.
        const LENGTH: f32 = 50.0;
        let gray = Color::opaque([0x7f; 3]);
        let side = middle.cross(up).normalize_or_zero();
        let edge = |axis: Vec3, angle: f32| place + Quat::from_axis_angle(axis, angle) * middle * LENGTH;
        let corners = [edge(up, angle), edge(side, angle), edge(up, -angle), edge(side, -angle)];
        for corner in [corners[0], corners[2], corners[1], corners[3]] {
            self.line(place, corner, gray);
        }
        for (from, to) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
            self.line(corners[from], corners[to], gray);
        }
    }

    /// Adds where somebody looks.
    pub fn look_target(&mut self, place: Vec3) {
        self.star(place, 10.0, Color::opaque([0x49, 0x82, 0xb8]));
    }
}

/// A corner of a box, by a number as in [`SIDES`].
fn corner_of_box(low: Vec3, high: Vec3, number: u8) -> Vec3 {
    let is_high = BVec3::new(number & 1 != 0, number & 2 != 0, number & 4 != 0);
    Vec3::select(is_high, high, low)
}

fn sides_of_box(low: Vec3, high: Vec3) -> [[Vec3; 4]; 6] {
    SIDES.map(|side| side.map(|number| corner_of_box(low, high, number)))
}

/// Some direction across another one.
fn beside(way: Vec3) -> Vec3 {
    if way.y * way.y < way.z * way.z { Vec3::new(-way.z, 0.0, way.x) } else { Vec3::new(-way.y, way.x, 0.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Color = Color { red: 1.0, green: 1.0, blue: 1.0, opacity: 1.0 };

    #[test]
    fn the_sides_of_a_box_look_outward() {
        let mut drawing = Drawing::default();
        drawing.solid_box(Vec3::ZERO, Vec3::new(1.0, 2.0, 3.0), WHITE);
        assert_eq!(drawing.triangles.len(), 12);
        let middle = Vec3::new(0.5, 1.0, 1.5);
        for Triangle { corners: [a, b, c], .. } in drawing.triangles {
            assert!((b - a).cross(c - a).dot(a - middle) > 0.0, "{a} {b} {c}");
        }
    }

    #[test]
    fn a_box_has_twelve_edges() {
        let mut drawing = Drawing::default();
        drawing.edges_of_box(Vec3::ZERO, Vec3::ONE, WHITE);
        assert_eq!(drawing.lines.len(), 12);
        assert!(drawing.lines.iter().all(|line| line.ends[0].distance(line.ends[1]) == 1.0));
    }

    #[test]
    fn the_edges_of_a_limit_are_as_far_from_its_middle() {
        let mut drawing = Drawing::default();
        drawing.bone_limit(Vec3::ONE, Vec3::X, Vec3::Z, 0.5);
        assert_eq!(drawing.lines.len(), 8);
        for edge in &drawing.lines[..4] {
            let way = (edge.ends[1] - edge.ends[0]) / 50.0;
            assert!((way.x - 0.5_f32.cos()).abs() < 1e-6 && (way.length() - 1.0).abs() < 1e-6, "{way}");
        }
    }

    #[test]
    fn what_has_no_length_is_no_arrow() {
        let mut drawing = Drawing::default();
        drawing.arrow(Vec3::ONE, Vec3::ZERO, WHITE);
        assert_eq!(drawing, Drawing::default());
        drawing.arrow(Vec3::ZERO, Vec3::X * 10.0, WHITE);
        assert_eq!(drawing.lines.len(), 5);
        // The head begins at 85 % and is 15 % wide to each side.
        for head in &drawing.lines[1..] {
            assert!((head.ends[1].x - 8.5).abs() < 1e-5 && (head.ends[1].with_x(0.0).length() - 1.5).abs() < 1e-5);
        }
    }
}
