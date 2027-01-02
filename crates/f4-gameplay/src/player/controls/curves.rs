//! Curves from how far a stick is moved to how much that counts.

use f4_core::settings::settings;

settings! {
    /// Which curve counts.
    pub struct CurveSettings {
        /// Whether the curve for the first person counts in every view.
        always_first_person: bool = Ini("bForceFirstPersonLerpGraph:Controls", false),
    }
}

/// A line through a few points, from 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    /// The points by how far the stick is, with what it counts for. The last one is where both are 1.
    points: Vec<[f32; 2]>,
}

/// Without settings, a stick counts for what it is.
impl Default for Curve {
    fn default() -> Self {
        Self { points: vec![[0.0; 2], [1.0; 2]] }
    }
}

impl Curve {
    /// How many points there can be.
    pub const MOST: usize = 10;

    /// Puts a point before the last one. Gives back whether there was room for it.
    pub fn push(&mut self, point: [f32; 2]) -> bool {
        let has_room = self.points.len() < Self::MOST;
        if has_room {
            self.points.insert(self.points.len() - 1, point);
        }
        has_room
    }

    /// Reads the curve for `what` from settings such as `iNumLookGraphSettings:Controls`, `fLookGraphX1:Controls` and
    /// `fLookGraphY1:Controls`.
    ///
    /// The game itself has none of these settings, so its curves are straight. A point of which one is missing
    /// is too far away to count, except the first one, which then is at the end.
    pub fn read(what: &str, number: impl Fn(&str) -> Option<i32>, part: impl Fn(&str) -> Option<f32>) -> Self {
        let mut curve = Self::default();
        let count = number(&format!("iNum{what}GraphSettings:Controls")).unwrap_or(0);
        for index in 1..=count {
            let missing = if index == 1 { 1.0 } else { f32::MAX };
            let part = |axis| part(&format!("f{what}Graph{axis}{index}:Controls")).unwrap_or(missing);
            if !curve.push([part('X'), part('Y')]) {
                break;
            }
        }
        curve
    }

    /// What a stick counts for that is moved by `way`. It is 0 if no part of the line is there.
    pub fn at(&self, way: f32) -> f32 {
        let part = self.points.windows(2).find(|part| way >= part[0][0] && way <= part[1][0]);
        part.map_or(0.0, |part| {
            let [[begin, low], [end, high]] = [part[0], part[1]];
            (way - begin) / (end - begin) * (high - low) + low
        })
    }
}

/// The curves for walking.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curves {
    /// For the view from behind: `Move3rd` in the settings.
    pub third_person: Curve,
    /// For the view of the first person: `Move1st`.
    pub first_person: Curve,
}

impl Curves {
    /// Reads both from the settings, as [`Curve::read`] does. The original also reads one for looking, `Look`, and
    /// never uses it.
    pub fn read(number: impl Fn(&str) -> Option<i32>, part: impl Fn(&str) -> Option<f32>) -> Self {
        Self {
            third_person: Curve::read("Move3rd", &number, &part),
            first_person: Curve::read("Move1st", &number, &part),
        }
    }

    /// The one that counts for somebody.
    pub(super) fn of(&self, is_first_person: bool, settings: &CurveSettings) -> &Curve {
        if is_first_person || settings.always_first_person { &self.first_person } else { &self.third_person }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_goes_through_its_points() {
        let mut curve = Curve::default();
        assert_eq!(curve.at(0.3), 0.3);
        assert!(curve.push([0.5, 0.25]));
        assert_eq!(curve.at(0.25), 0.125);
        assert_eq!(curve.at(0.75), 0.625);
        assert_eq!(curve.at(1.5), 0.0);
    }

    #[test]
    fn there_is_room_for_ten_points() {
        let mut curve = Curve::default();
        assert_eq!((0..20).filter(|_| curve.push([0.5, 0.5])).count(), 8);
    }

    #[test]
    fn settings_make_a_curve() {
        let number = |name: &str| (name == "iNumLookGraphSettings:Controls").then_some(1);
        let part = |name: &str| match name {
            "fLookGraphX1:Controls" => Some(0.5),
            "fLookGraphY1:Controls" => Some(0.1),
            _ => None,
        };
        assert_eq!(Curve::read("Look", number, part).at(0.5), 0.1);
        assert_eq!(Curve::read("Move1st", number, part), Curve::default());
    }
}
