//! The edges of the meshes, and others who move, as what somebody would run into at a velocity.

use glam::{Vec3, Vec3Swizzles};

use crate::plane;

/// Slower than this, a velocity leads nowhere. This is the square of it.
const STILL_SQUARED: f32 = 0.010_000_001;

/// From when to when somebody would be where they should not be, in seconds from now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    /// When it begins. 0 if they are there already.
    pub start: f32,
    /// When it is over. [`f32::MAX`] if it never is.
    pub end: f32,
}

impl Impact {
    /// Somebody is there already, and stays.
    const NOW: Self = Self { start: 0.0, end: f32::MAX };
}

/// Edges that follow each other, which somebody should not cross.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    /// The corners. Heights do not count.
    pub points: Vec<Vec3>,
    /// What the edges keep somebody out of.
    pub side: Side,
}

/// Where somebody is not to be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    /// Inside of the edges, which go around something. The last point has to be the first one again.
    Inside,
    /// To the right of them, as seen along them. All edges of meshes are like that.
    #[default]
    Right,
}

/// Where a way crosses an outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    /// How far along the way it is, as a part of it. It can be more than 1.
    pub part: f32,
    /// The edge, by the number of its first point.
    pub edge: usize,
    /// Whether the way begins to the left of this edge.
    pub is_from_left: bool,
}

/// All crossings of a way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossings {
    /// How many there are.
    pub count: usize,
    /// The one that comes first.
    pub first: Crossing,
    /// The one that comes last.
    pub last: Crossing,
}

impl Outline {
    /// The edges, each from its start to its end.
    pub fn edges(&self) -> impl Iterator<Item = [Vec3; 2]> {
        let closing = match (self.side, self.points.as_slice()) {
            (Side::Inside, [first, .., last]) => Some([*last, *first]),
            _ => None,
        };
        self.points.windows(2).map(|ends| [ends[0], ends[1]]).chain(closing)
    }

    /// Where a way that goes on for ever in its direction crosses the edges. Nothing if it does not.
    pub fn crossings(&self, [start, end]: [Vec3; 2]) -> Option<Crossings> {
        let mut found: Option<Crossings> = None;
        for (edge, ends) in self.points.windows(2).enumerate() {
            let Some((part, is_from_left)) = part_at_edge([start, end], [ends[0], ends[1]]) else { continue };
            let crossing = Crossing { part, edge, is_from_left };
            let Some(Crossings { count, first, last }) = &mut found else {
                found = Some(Crossings { count: 1, first: crossing, last: crossing });
                continue;
            };
            *count += 1;
            if part < first.part {
                *first = crossing;
            }
            if part > last.part {
                *last = crossing;
            }
        }
        found
    }

    /// When somebody gets to where they should not be if they go on like this, or nothing if they never do.
    pub fn impact(&self, position: Vec3, velocity: Vec3) -> Option<Impact> {
        if velocity.x * velocity.x + velocity.y * velocity.y < STILL_SQUARED {
            return self.contains(position).then_some(Impact::NOW);
        }
        let crossings = self.crossings([position, position + velocity]);
        let is_inside = match (self.side, &crossings) {
            (Side::Inside, None) => return None,
            (Side::Inside, Some(crossings)) => crossings.count % 2 == 1,
            (Side::Right, None) => return self.contains(position).then_some(Impact::NOW),
            (Side::Right, Some(crossings)) => !crossings.first.is_from_left,
        };
        let Crossings { first, last, .. } = crossings?;
        Some(match self.side {
            _ if is_inside => Impact { start: 0.0, end: first.part },
            Side::Inside => Impact { start: first.part, end: last.part },
            Side::Right => Impact { start: first.part, end: f32::MAX },
        })
    }

    /// Whether a position is where nobody should be.
    pub fn contains(&self, position: Vec3) -> bool {
        match self.side {
            Side::Inside => {
                // Any way out will do. This one leads away from the corner that is the farthest to the north-east.
                let (low, high) = self.bounds();
                let crossings = self.crossings([position, high * 2.0 - low]);
                crossings.is_some_and(|crossings| crossings.count % 2 == 1)
            }
            Side::Right => !self.is_left(position),
        }
    }

    /// Whether a position is to the left of the closest edge.
    fn is_left(&self, position: Vec3) -> bool {
        let mut nearest: Option<(f32, [Vec3; 2])> = None;
        for ends in self.points.windows(2) {
            let ends = [ends[0], ends[1]];
            let distance = (position - plane::closest_on_segment(position, ends)).length();
            if nearest.is_none_or(|(least, _)| distance < least) {
                nearest = Some((distance, ends));
            }
        }
        nearest.is_none_or(|(_, ends)| is_left_of(ends, position))
    }

    /// The smallest and the largest of all coordinates.
    pub(super) fn bounds(&self) -> (Vec3, Vec3) {
        let points = self.points.iter();
        points.fold((Vec3::MAX, Vec3::MIN), |(low, high), &point| (low.min(point), high.max(point)))
    }
}

/// Whether a position is to the left of a line, as seen from above along it. On the line it is not.
pub(super) fn is_left_of([start, end]: [Vec3; 2], position: Vec3) -> bool {
    (end - start).xy().perp_dot((position - start).xy()) > 0.0
}

/// How far along a way it crosses an edge, and whether it begins to the left of that. Nothing behind its start.
fn part_at_edge([start, end]: [Vec3; 2], [first, second]: [Vec3; 2]) -> Option<(f32, bool)> {
    /// What is between edges and ways that are parallel.
    const LEAST_CROSS: f32 = 0.001;
    let side = |origin: Vec3| (start.x - origin.x) * (end.y - origin.y) - (end.x - origin.x) * (start.y - origin.y);
    let (at_second, at_first) = (side(second), side(first));
    if at_first * at_second > 0.0 {
        return None;
    }
    let from_start = (first.x - start.x) * (second.y - start.y) - (second.x - start.x) * (first.y - start.y);
    let cross = from_start - (from_start + at_first - at_second);
    let part = (cross.abs() > LEAST_CROSS).then_some(from_start / cross)?;
    (part >= 0.0).then_some((part, from_start >= 0.0))
}

/// Somebody who moves and is as wide as both they and who looks out for them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MovingBall {
    /// Where its middle is now.
    pub center: Vec3,
    /// How wide it is, from the middle.
    pub radius: f32,
    /// How it moves, in game units per second.
    pub velocity: Vec3,
}

impl MovingBall {
    /// When somebody hits it who goes on like this, or nothing if they never do. Heights do not count.
    pub fn impact(&self, position: Vec3, velocity: Vec3) -> Option<Impact> {
        if velocity.x * velocity.x + velocity.y * velocity.y + velocity.z * velocity.z <= STILL_SQUARED {
            let offset = position - self.center;
            let is_apart = offset.x * offset.x + offset.y * offset.y > self.radius * self.radius;
            return (!is_apart).then_some(Impact::NOW);
        }
        let way = position + velocity - self.velocity - position;
        let offset = position - self.center;
        let square = way.y * way.y + way.x * way.x;
        let along = 2.0 * (offset.y * way.y + offset.x * way.x);
        let apart = offset.y * offset.y + offset.x * offset.x - self.radius * self.radius;
        let rest = along * along - 4.0 * square * apart;
        if rest <= 0.0 || rest.is_nan() {
            return None;
        }
        let (inverse, root) = (1.0 / (2.0 * square), rest.sqrt());
        let (start, end) = ((-along - root) * inverse, (root - along) * inverse);
        if end < 0.0 {
            return None;
        }
        let start = if start > end { end } else { start };
        Some(Impact { start: if start < 0.0 { 0.0 } else { start }, end })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline(side: Side, points: &[[f32; 2]]) -> Outline {
        Outline { points: points.iter().map(|&[x, y]| Vec3::new(x, y, 0.0)).collect(), side }
    }

    #[test]
    fn edges_keep_somebody_on_their_left() {
        // The edge goes west at 10 to the north, so its left is the south.
        let edge = outline(Side::Right, &[[50.0, 10.0], [-50.0, 10.0]]);
        let impact = |y, speed| edge.impact(Vec3::Y * y, Vec3::Y * speed);
        assert_eq!(impact(0.0, 5.0), Some(Impact { start: 2.0, end: f32::MAX }));
        assert_eq!((impact(0.0, -5.0), impact(0.0, 0.0)), (None, None));
        // Who is beyond it is where they should not be until they come back.
        assert_eq!(impact(20.0, -5.0), Some(Impact { start: 0.0, end: 2.0 }));
        assert_eq!((impact(20.0, 5.0), impact(20.0, 0.0)), (Some(Impact::NOW), Some(Impact::NOW)));
    }

    #[test]
    fn what_is_closed_has_an_inside() {
        let square = outline(Side::Inside, &[[1.0, -1.0], [3.0, -1.0], [3.0, 1.0], [1.0, 1.0], [1.0, -1.0]]);
        let impact = |x, speed| square.impact(Vec3::X * x, Vec3::X * speed);
        assert_eq!(impact(0.0, 0.5), Some(Impact { start: 2.0, end: 6.0 }));
        assert_eq!(impact(2.0, 0.5), Some(Impact { start: 0.0, end: 2.0 }));
        assert_eq!((impact(2.5, 0.0), impact(0.0, 0.0), impact(0.0, -1.0)), (Some(Impact::NOW), None, None));
    }

    #[test]
    fn balls_meet_if_neither_turns() {
        let ball = MovingBall { center: Vec3::Y * 100.0, radius: 20.0, velocity: Vec3::Y * -10.0 };
        assert_eq!(ball.impact(Vec3::ZERO, Vec3::Y * 10.0), Some(Impact { start: 4.0, end: 6.0 }));
        // One who flees as fast is never reached.
        assert_eq!(ball.impact(Vec3::ZERO, Vec3::Y * -10.0), None);
        assert_eq!(ball.impact(Vec3::ZERO, Vec3::Y * -20.0), None);
        // Nobody runs into others while they stand, unless they are there already.
        assert_eq!(ball.impact(Vec3::ZERO, Vec3::ZERO), None);
        assert_eq!(ball.impact(Vec3::Y * 90.0, Vec3::ZERO), Some(Impact::NOW));
    }
}
