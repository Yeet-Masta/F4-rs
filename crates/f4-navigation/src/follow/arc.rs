//! The curves on which something flies.

use glam::Vec3;

/// A curve that begins at its first point, ends at the last one, and is drawn toward those between them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlightArc {
    points: Vec<Vec3>,
    /// Places on it, and how far it is along the curve to each.
    samples: Vec<(Vec3, f32)>,
}

impl FlightArc {
    /// How many points a curve can have.
    pub const MOST_POINTS: usize = 8;

    /// The curve of some points, measured at so many places.
    pub fn new(points: Vec<Vec3>, count: usize) -> Self {
        let mut arc = Self { points, samples: Vec::with_capacity(count) };
        if let (1, [first, .., last]) = (count, arc.points.as_slice()) {
            arc.samples.push((*last, last.distance(*first)));
            return arc;
        }
        for number in 0..count {
            let place = arc.at(number as f32 / (count - 1) as f32);
            let length = arc.samples.last().map_or(0.0, |&(before, length)| length + place.distance(before));
            arc.samples.push((place, length));
        }
        arc
    }

    /// The place after a part of the curve, from 0 to 1.
    fn at(&self, part: f32) -> Vec3 {
        let last = self.points.len().saturating_sub(1);
        let weighted = self.points.iter().enumerate().map(|(number, &point)| point * weight(last, number, part));
        weighted.fold(Vec3::ZERO, |sum, point| sum + point)
    }

    /// The points that make it.
    pub fn points(&self) -> &[Vec3] {
        &self.points
    }

    /// At how many places it was measured.
    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    /// Whether it ends at a place.
    pub fn ends_at(&self, place: Vec3) -> bool {
        self.points.last() == Some(&place)
    }

    /// How long it is.
    pub fn length(&self) -> f32 {
        self.samples.last().map_or(0.0, |&(_, length)| length)
    }

    /// Where something is that has flown so far: the start or the end if that is not on the curve. Nothing without a curve.
    pub fn position(&self, distance: f32) -> Option<Vec3> {
        let (first, last) = (self.points.first()?, self.points.last()?);
        let Some(next) = self.samples.iter().position(|&(_, length)| distance < length) else { return Some(*last) };
        let Some(number) = next.checked_sub(1) else { return Some(*first) };
        let step = 1.0 / (self.samples.len() as f32 - 1.0);
        let (before, after) = (self.samples[number].1, self.samples[next].1);
        let part = number as f32 * step + (distance - before) / (after - before) * step;
        Some(match part {
            0.0 => *first,
            1.0 => *last,
            part => self.at(part),
        })
    }

    /// The way from the last measured place to the next, for something that has flown so far. Nothing without a curve.
    pub fn way(&self, distance: f32) -> Option<Vec3> {
        let distance = if distance > self.length() {
            self.length()
        } else if distance >= 0.0 {
            distance
        } else {
            0.0
        };
        let pair = self.samples.windows(2).find(|pair| distance <= pair[1].1)?;
        Some(pair[1].0 - pair[0].0)
    }
}

/// How much a point counts at a part of a curve: a Bernstein polynomial.
fn weight(last: usize, number: usize, part: f32) -> f32 {
    let factorial = |number: usize| (1..=number).map(|factor| factor as f32).product::<f32>();
    let toward = if part == 0.0 && number == 0 { 1.0 } else { part.powf(number as f32) };
    let away = if last == number && part == 1.0 { 1.0 } else { (1.0 - part).powf((last - number) as f32) };
    factorial(last) / (factorial(last - number) * factorial(number)) * toward * away
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arcs_are_round() {
        let arc = FlightArc::new(vec![Vec3::ZERO, Vec3::new(50.0, 100.0, 0.0), Vec3::new(100.0, 0.0, 0.0)], 101);
        // The middle has a quarter of both ends, and half of the point between them.
        let middle = arc.position(arc.length() / 2.0).unwrap();
        assert!(middle.abs_diff_eq(Vec3::new(50.0, 50.0, 0.0), 0.1), "{middle}");
        assert!(arc.ends_at(Vec3::new(100.0, 0.0, 0.0)));
        assert!(arc.length() > 141.0 && arc.length() < 200.0, "{}", arc.length());
        let way = arc.way(arc.length() / 2.0).unwrap();
        assert!(way.x > 0.0 && way.y.abs() < 0.1, "{way}");
        assert_eq!(FlightArc::default().position(1.0), None);
        assert_eq!(
            [-1.0, 1000.0].map(|distance| arc.position(distance)),
            [arc.points.first(), arc.points.last()].map(|end| end.copied())
        );
    }
}
