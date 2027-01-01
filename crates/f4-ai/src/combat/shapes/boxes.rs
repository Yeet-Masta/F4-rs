//! What both kinds of boxes can do, and the smallest box around places.

use f4_core::maths::{AngleOrder, direction, rotation};
use glam::Vec3;

use super::{AlignedBox, OrientedBox, Part, Segment};

impl AlignedBox {
    /// Whether a point is in it or on its surface.
    pub fn contains(&self, point: Vec3) -> bool {
        point.cmpge(self.min).all() && point.cmple(self.max).all()
    }

    /// Whether another box has a point in common with it.
    pub fn overlaps(&self, other: &Self) -> bool {
        other.min.cmple(self.max).all() && other.max.cmpge(self.min).all()
    }

    /// The squared distance of a point from it, which is 0 inside.
    pub fn distance_squared_to(&self, point: Vec3) -> f32 {
        self.distance_squared_between(&Self { min: point, max: point })
    }

    /// The squared distance between two boxes, which is 0 if they overlap.
    pub fn distance_squared_between(&self, other: &Self) -> f32 {
        (other.min - self.max).max(self.min - other.max).max(Vec3::ZERO).length_squared()
    }

    /// The part of a line that is in it, out of the part that counts.
    pub(super) fn part_of(&self, line: &Segment, mut part: Part) -> Option<Part> {
        for axis in 0..3 {
            let (start, step) = (line.start[axis], line.vector[axis]);
            let (min, max) = (self.min[axis], self.max[axis]);
            if step != 0.0 {
                let scale = 1.0 / step;
                let (one, other) = ((min - start) * scale, (max - start) * scale);
                part = Part { from: part.from.max(one.min(other)), to: part.to.min(one.max(other)) };
                if part.to < part.from {
                    return None;
                }
            } else if start < min || start > max {
                return None;
            }
        }
        Some(part)
    }
}

impl OrientedBox {
    /// The smallest box around places that looks in the direction of a heading, and is larger by `margin` on all sides.
    ///
    /// The heading is in radians, clockwise from north. Without any place, the box is around the middle of the world.
    pub fn around(places: &[Vec3], heading: f32, margin: Vec3) -> Self {
        let center = places.iter().fold(Vec3::ZERO, |sum, place| sum + place) * (1.0 / places.len().max(1) as f32);
        let forward = Vec3::new(heading.sin(), heading.cos(), 0.0);
        let right = direction(forward.cross(Vec3::Z));
        // The middle is among them, which changes nothing: it is never outside of the places.
        let (min, max) = places.iter().fold((Vec3::ZERO, Vec3::ZERO), |(min, max), &place| {
            let offset = place - center;
            let local = Vec3::new(offset.dot(right), offset.dot(forward), offset.z);
            (min.min(local), max.max(local))
        });
        let (min, max) = (min - margin, max + margin);
        let to_world = rotation::from_angles(AngleOrder::Zyx, Vec3::new(0.0, 0.0, heading));
        Self {
            axes: to_world.to_cols_array_2d().map(Vec3::from_array),
            center: to_world * ((min + max) * 0.5) + center,
            half_size: (max - min) * 0.5,
        }
    }

    /// Makes it large enough for a ball around a point, as the game does it.
    ///
    /// The game has an error here: the new size is right, but the middle goes away from the point instead of towards it,
    /// and along the axes of the world instead of those of the box. So the ball may still be partly outside.
    pub fn grow(&mut self, point: Vec3, radius: f32) {
        let local = self.to_local(point - self.center);
        let min = (-self.half_size).min(local - radius);
        let max = self.half_size.max(local + radius);
        self.center -= (max + min) * 0.5;
        self.half_size = (max - min) * 0.5;
    }

    /// Whether a point is in it or on its surface.
    pub fn contains(&self, point: Vec3) -> bool {
        self.around_itself().contains(self.to_local(point - self.center))
    }

    /// The squared distance of a point from it, which is 0 inside.
    pub fn distance_squared_to(&self, point: Vec3) -> f32 {
        self.around_itself().distance_squared_to(self.to_local(point - self.center))
    }

    /// The part of a line that is in it, out of the part that counts.
    pub(super) fn part_of(&self, line: &Segment, part: Part) -> Option<Part> {
        let local = Segment {
            start: self.to_local(line.start - self.center),
            vector: self.to_local(line.vector),
            length_squared: line.length_squared,
        };
        self.around_itself().part_of(&local, part)
    }

    /// The box as seen from itself.
    fn around_itself(&self) -> AlignedBox {
        AlignedBox { min: -self.half_size, max: self.half_size }
    }

    /// A vector of the world along the axes of the box.
    fn to_local(&self, vector: Vec3) -> Vec3 {
        Vec3::from_array(self.axes.map(|axis| axis.dot(vector)))
    }
}
