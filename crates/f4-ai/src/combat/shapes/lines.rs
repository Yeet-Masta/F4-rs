//! Straight lines, and where they go through solids.

use f4_core::maths::{Sphere, direction};
use glam::{Vec2, Vec3, Vec3Swizzles};

use super::{AlignedBox, HalfSpace, OrientedBox};

/// Below this, lines count as parallel, and a movement or an area as none.
const NOTHING: f32 = 0.0001;

/// A straight line between two points.
///
/// Places on it are given as fractions: 0 is its start and 1 its end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub(super) start: Vec3,
    pub(super) vector: Vec3,
    pub(super) length_squared: f32,
}

/// A straight line that goes on without end on both sides. Places on it are given as on a [`Segment`], which it goes
/// through, but can be less than 0 or more than 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line(pub Segment);

/// The part of a line that is inside something, as [fractions](Segment).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// Where the line comes in.
    pub from: f32,
    /// Where it goes out.
    pub to: f32,
}

impl Part {
    /// All of a [`Segment`].
    const WHOLE: Self = Self { from: 0.0, to: 1.0 };
    /// All of a [`Line`].
    const ENDLESS: Self = Self { from: f32::MIN, to: f32::MAX };
}

/// Keeps a fraction between 0 and 1. Of a division of nothing by nothing it makes 0.
pub(super) fn on_segment(fraction: f32) -> f32 {
    if fraction > 1.0 {
        1.0
    } else if fraction >= 0.0 {
        fraction
    } else {
        0.0
    }
}

impl Segment {
    /// The line from one point to another.
    pub fn between(start: Vec3, end: Vec3) -> Self {
        Self::along(start, end - start)
    }

    /// The line that begins at a point and goes as far as a vector.
    pub fn along(start: Vec3, vector: Vec3) -> Self {
        Self { start, vector, length_squared: vector.length_squared() }
    }

    /// Where it begins.
    pub fn start(&self) -> Vec3 {
        self.start
    }

    /// Where it ends.
    pub fn end(&self) -> Vec3 {
        self.start + self.vector
    }

    /// From its start to its end.
    pub fn vector(&self) -> Vec3 {
        self.vector
    }

    /// The point of the line that is nearest to another.
    pub fn nearest_to(&self, point: Vec3) -> Vec3 {
        let along = self.vector.dot(point - self.start);
        if along >= self.length_squared && along > 0.0 {
            self.end()
        } else if along > 0.0 {
            self.start + self.vector * (along / self.length_squared)
        } else {
            self.start
        }
    }

    /// The squared distance of a point from the line.
    pub fn distance_squared_to(&self, point: Vec3) -> f32 {
        let offset = point - self.start;
        let along = self.vector.dot(offset);
        if along >= self.length_squared && along > 0.0 {
            (self.end() - point).length_squared()
        } else if along > 0.0 {
            (offset.length_squared() - along * along / self.length_squared).max(0.0)
        } else {
            offset.length_squared()
        }
    }

    /// The squared distance between two lines.
    ///
    /// The game has an error here: if the other line has no length, the result is undefined (NaN).
    pub fn distance_squared_between(&self, other: &Self) -> f32 {
        let offset = self.start - other.start;
        let common = self.vector.dot(other.vector);
        let across = self.length_squared * other.length_squared - common * common;
        let own_along = self.vector.dot(offset);
        let other_along = other.vector.dot(offset);

        let mut here = if across > NOTHING {
            on_segment((common * other_along - other.length_squared * own_along) / across)
        } else {
            0.0
        };
        let mut there = here * common + other_along;
        if there < 0.0 {
            there = 0.0;
            here = on_segment(-own_along / self.length_squared);
        } else if there > other.length_squared {
            there = 1.0;
            here = on_segment((common - own_along) / self.length_squared);
        } else {
            there /= other.length_squared;
        }
        (self.start + self.vector * here - (other.start + other.vector * there)).length_squared()
    }

    /// The squared distance between another line and the area that this one covers when it moves along `path`.
    pub(super) fn swept_distance_squared(&self, path: Vec3, other: &Self) -> f32 {
        if path.length_squared() < NOTHING {
            return self.distance_squared_between(other);
        }

        // From here on, places are relative to the corner at which both edges of the area begin.
        let normal = direction(self.vector.cross(path));
        let across_line = direction(normal.cross(self.vector));
        let across_path = direction(path.cross(normal));
        let farthest = Vec2::new(path.dot(across_line), self.vector.dot(across_path));
        let place = |point: Vec3| Vec2::new(point.dot(across_line), point.dot(across_path));
        let is_inside = |place: Vec2| place.cmpge(Vec2::ZERO).all() && place.cmple(farthest).all();

        let start = other.start - self.start;
        let end = start + other.vector;
        let (start_height, end_height) = (start.dot(normal), end.dot(normal));
        let climb = other.vector.dot(normal);
        if climb.abs() > NOTHING {
            let hit = -(start_height / climb);
            if (0.0..=1.0).contains(&hit) && is_inside(place(start + other.vector * hit)) {
                return 0.0;
            }
        }

        let (start, end) = (place(start), place(end));
        let mut nearest = match (is_inside(start), is_inside(end)) {
            (true, true) if start_height.abs() < end_height.abs() => return start_height * start_height,
            (true, true) => return end_height * end_height,
            (true, false) => start_height * start_height,
            (false, true) => end_height * end_height,
            (false, false) => f32::MAX,
        };
        let (start_left, end_left) = (farthest - start, farthest - end);
        let (corner, line_end, path_end) = (self.start, self.end(), self.start + path);
        let opposite = line_end + path;
        let edges = [
            ([start.x, end.x], *self),
            ([start.y, end.y], Self::between(corner, path_end)),
            ([start_left.x, end_left.x], Self::between(path_end, opposite)),
            ([start_left.y, end_left.y], Self::between(line_end, opposite)),
        ];
        for (inside_of_edge, edge) in edges {
            let is_within = inside_of_edge.iter().all(|&distance| distance >= NOTHING);
            if !is_within {
                let distance = edge.distance_squared_between(other);
                // In this order, as an undefined distance counts as the nearest so far.
                nearest = if distance >= nearest { nearest } else { distance };
            }
        }
        nearest
    }

    /// The part of the line that is inside a ball.
    pub fn through_ball(&self, ball: &Sphere) -> Option<Part> {
        let reach = ball.radius * ball.radius;
        (self.distance_squared_to(ball.center) <= reach).then(|| {
            let offset = ball.center - self.start;
            part_in_circle(self.vector.dot(offset), self.length_squared, offset.length_squared(), reach)
        })
    }

    /// The part of the line that is inside a box.
    pub fn through_box(&self, solid: &OrientedBox) -> Option<Part> {
        solid.part_of(self, Part::WHOLE)
    }

    /// The part of the line that is inside a box along the axes of the world.
    pub fn through_aligned_box(&self, solid: &AlignedBox) -> Option<Part> {
        solid.part_of(self, Part::WHOLE)
    }

    /// The part of the line that is inside a half space.
    pub fn through_half_space(&self, solid: &HalfSpace) -> Option<Part> {
        let Part { from, to } = solid.part_of(self)?;
        (from <= 1.0 && to >= 0.0).then(|| Part { from: from.max(0.0), to: to.min(1.0) })
    }

    /// The squared distance of a point from the line as on a map, without heights.
    pub fn map_distance_squared_to(&self, point: Vec3) -> f32 {
        let (vector, offset) = (self.vector.xy(), (point - self.start).xy());
        let along = vector.dot(offset);
        let length_squared = vector.length_squared();
        if along >= length_squared && along > 0.0 {
            (self.end() - point).xy().length_squared()
        } else if along > 0.0 {
            (offset.length_squared() - along * along / length_squared).max(0.0)
        } else {
            offset.length_squared()
        }
    }

    /// The [fraction](Self) of the line that is nearest to a point as on a map, without heights.
    pub fn map_place_of(&self, point: Vec3) -> f32 {
        let vector = self.vector.xy();
        let along = vector.dot((point - self.start).xy());
        let length_squared = vector.length_squared();
        if along >= length_squared && along > 0.0 {
            1.0
        } else if along > 0.0 {
            along / length_squared
        } else {
            0.0
        }
    }

    /// The part of the line that is inside a ball as on a map, without heights.
    pub fn map_through_ball(&self, ball: &Sphere) -> Option<Part> {
        let reach = ball.radius * ball.radius;
        (self.map_distance_squared_to(ball.center) <= reach).then(|| {
            let (vector, offset) = (self.vector.xy(), (ball.center - self.start).xy());
            part_in_circle(vector.dot(offset), vector.length_squared(), offset.length_squared(), reach)
        })
    }

    /// Where the line crosses another as on a map, without heights. Lines that are nearly parallel never do.
    pub fn map_crossing(&self, other: &Self) -> Option<f32> {
        let (vector, other_vector) = (self.vector.xy(), other.vector.xy());
        let across = vector.perp_dot(other_vector);
        if across.abs() <= NOTHING {
            return None;
        }
        let offset = (other.start - self.start).xy();
        let scale = 1.0 / across;
        let here = offset.perp_dot(other_vector) * scale;
        let there = offset.perp_dot(vector) * scale;
        let on_both = (0.0..=1.0).contains(&here) && (0.0..=1.0).contains(&there);
        on_both.then_some(here)
    }
}

/// The part of a segment inside a circle or ball that it touches. `along` is the offset of the middle from the start,
/// multiplied with the segment's vector, and `reach` the squared radius.
fn part_in_circle(along: f32, length_squared: f32, offset_squared: f32, reach: f32) -> Part {
    let scale = if length_squared > 0.0 { 1.0 / length_squared } else { f32::MAX };
    // Where the line only just touches, rounding can make a little less than nothing of it.
    let half = ((along * along * scale - offset_squared + reach) * scale).max(0.0).sqrt();
    let middle = along * scale;
    Part { from: (middle - half).max(0.0), to: (middle + half).min(1.0) }
}

impl Line {
    /// The part of the line that is inside a ball.
    pub fn through_ball(&self, ball: &Sphere) -> Option<Part> {
        let Self(segment) = self;
        let offset = ball.center - segment.start;
        let along = offset.dot(segment.vector);
        let outside = (offset.length_squared() - ball.radius * ball.radius) * segment.length_squared;
        let root = along * along - outside;
        (root >= 0.0).then(|| {
            let half = root.sqrt().max(NOTHING);
            let scale = 1.0 / segment.length_squared;
            Part { from: ((along - half) * scale).max(f32::MIN), to: ((half + along) * scale).min(f32::MAX) }
        })
    }

    /// The part of the line that is inside a box.
    pub fn through_box(&self, solid: &OrientedBox) -> Option<Part> {
        solid.part_of(&self.0, Part::ENDLESS)
    }

    /// The part of the line that is inside a box along the axes of the world.
    pub fn through_aligned_box(&self, solid: &AlignedBox) -> Option<Part> {
        solid.part_of(&self.0, Part::ENDLESS)
    }

    /// The part of the line that is inside a half space. It ends at `f32::MIN` or `f32::MAX` where the line never
    /// leaves it.
    pub fn through_half_space(&self, solid: &HalfSpace) -> Option<Part> {
        solid.part_of(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Sphere;
    use glam::Vec3;

    use super::{Line, Part, Segment};
    use crate::combat::shapes::{AlignedBox, HalfSpace};

    const ALONG_X: Segment = Segment { start: Vec3::ZERO, vector: Vec3::new(10.0, 0.0, 0.0), length_squared: 100.0 };

    #[test]
    fn segments_end_and_lines_do_not() {
        let ball = Sphere { center: Vec3::X * 20.0, radius: 5.0 };
        assert_eq!(ALONG_X.through_ball(&ball), None);
        assert_eq!(Line(ALONG_X).through_ball(&ball), Some(Part { from: 1.5, to: 2.5 }));

        let solid = AlignedBox { min: Vec3::new(5.0, -1.0, -1.0), max: Vec3::new(20.0, 1.0, 1.0) };
        assert_eq!(ALONG_X.through_aligned_box(&solid), Some(Part { from: 0.5, to: 1.0 }));
        assert_eq!(Line(ALONG_X).through_aligned_box(&solid), Some(Part { from: 0.5, to: 2.0 }));

        let ground = HalfSpace::new(Vec3::X, Vec3::X * 4.0);
        assert_eq!(ALONG_X.through_half_space(&ground), Some(Part { from: 0.0, to: 0.4 }));
        assert_eq!(Line(ALONG_X).through_half_space(&ground), Some(Part { from: f32::MIN, to: 0.4 }));
    }

    #[test]
    fn maps_have_no_heights() {
        let above = Vec3::new(5.0, 3.0, 1000.0);
        assert_eq!(ALONG_X.map_distance_squared_to(above), 9.0);
        assert_eq!(ALONG_X.map_place_of(above), 0.5);
        let crossing = Segment::between(Vec3::new(2.0, -5.0, 100.0), Vec3::new(2.0, 5.0, 300.0));
        assert!(ALONG_X.map_crossing(&crossing).is_some_and(|place| (place - 0.2).abs() < 1e-6));
        assert_eq!(ALONG_X.map_crossing(&ALONG_X), None);
    }
}
