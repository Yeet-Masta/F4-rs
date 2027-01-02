//! Places on a path, some distance before or behind another one.

use f4_navigation::{PathPoint, Spline};
use glam::Vec3;

/// In which direction to look along a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Toward {
    Start,
    End,
}

/// A place on a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Found {
    /// How many points come before it, and the part of the curve behind the last of them.
    pub(super) part: f32,
    /// Where it is.
    pub(super) position: Vec3,
}

/// How far off the distance can be.
const TOLERANCE: f32 = 1.0;

/// The first place that is about as far away from another one as `distance`, as the crow flies. If the path is not that
/// long, this is its end, and for an empty path there is none.
pub(super) fn find(points: &[PathPoint], from: f32, distance: f32, toward: Toward) -> Option<Found> {
    let last = points.len().checked_sub(1)?;
    let end = match toward {
        Toward::Start => 0,
        Toward::End => last,
    };
    let at_end = Found { part: end as f32, position: points[end].position };
    let is_at_end = match toward {
        Toward::Start => from <= 0.0,
        Toward::End => from >= last as f32,
    };
    if is_at_end || last == 0 {
        return Some(at_end);
    }
    let curve = |first: usize| Spline::new(&points[first], &points[first + 1]);
    let first = (from as usize).min(last - 1);
    let part = (from - first as f32).clamp(0.0, 1.0);
    let center = if part == 1.0 { points[last].position } else { curve(first).point(part) };
    let search = |first: usize, part: f32| {
        let way = points[first + 1].position - points[first].position;
        let found = find_on_curve(&curve(first), way.length(), center, part, distance, toward)?;
        Some(Found { part: found.part + first as f32, ..found })
    };
    search(first, part)
        .or_else(|| match toward {
            Toward::Start => (0..first).rev().find_map(|first| search(first, 1.0)),
            Toward::End => (first + 1..last).find_map(|first| search(first, 0.0)),
        })
        .or(Some(at_end))
}

/// The same on a single curve, by halving what is left of it again and again.
fn find_on_curve(curve: &Spline, length: f32, center: Vec3, from: f32, distance: f32, toward: Toward) -> Option<Found> {
    /// A first guess: the curve is longer than the straight line by this factor.
    const LONGER: f32 = 1.5;
    /// How close to an end the search gives up, as part of the tolerance. It is earlier if one end is too close and the
    /// other too far away.
    const FINE: f32 = 0.01;
    const COARSE: f32 = 0.1;
    let found = |part| Found { part, position: curve.point(part) };
    if distance <= TOLERANCE {
        return Some(found(from));
    }
    let squared = |part: f32| (curve.point(part) - center).length_squared();
    let [least, most] = [distance - TOLERANCE, distance + TOLERANCE].map(|distance| distance * distance);
    let inverse = 1.0 / length;
    let guess = inverse * distance * LONGER;
    let (mut low, mut high, guess) = match toward {
        Toward::Start => (0.0, from, from - guess),
        Toward::End => (from, 1.0, from + guess),
    };
    let over = [low, high].map(|part| squared(part) - distance * distance);
    let precision = if over[0] * over[1] < 0.0 { COARSE } else { FINE };
    let margin = (inverse * TOLERANCE * precision).clamp(0.0001, 0.1);
    let mut part: f32 = guess.clamp(low, high);
    loop {
        let reached = squared(part);
        if (least..=most).contains(&reached) {
            return Some(found(part));
        }
        let is_too_close = reached < least;
        if is_too_close == (toward == Toward::End) {
            if part >= 1.0 - margin {
                return None;
            }
            low = part;
        } else {
            if part <= margin {
                return None;
            }
            high = part;
        }
        let middle = (high + low) * 0.5;
        if middle == part {
            return Some(found(part));
        }
        part = middle;
    }
}
