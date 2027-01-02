//! Where the player goes whom one sees from behind.
//!
//! Then the hands mean the directions of the picture, and not those of the body: who wants to go back walks towards the
//! camera. The body turns there, and always goes ahead.

use f4_core::settings::settings;
use f4_navigation::walk::angles::wrapped;
use glam::Vec2;

settings! {
    /// How the player turns to where the hands want to go.
    pub struct SteeringSettings {
        /// From how many degrees on they turn as fast as they can.
        widest: f32 = Ini("fMaxAngleToConsiderFullInput:Controls", 60.0),
        /// How many times faster that is than what they can in the first person.
        factor: f32 = Ini("fFirstToThirdPersonAngularScalar:Controls", 4.0),
    }
}

/// The heading of somebody after they turned for some seconds to where the hands want to go, which is how far ahead and
/// to the right in the picture of a camera with the heading `seen`. `fastest` is in radians per second.
pub fn turned(heading: f32, (seen, way): (f32, Vec2), fastest: f32, seconds: f32, settings: &SteeringSettings) -> f32 {
    let left = wrapped(seen + way.y.atan2(way.x) - heading);
    let part = (left / settings.widest.to_radians()).clamp(-1.0, 1.0);
    let turn = part * part.abs() * settings.factor * fastest * seconds;
    // In a long frame, nobody turns further than they want to.
    heading + if turn.abs() < left.abs() { turn } else { left }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI};

    use super::*;

    const SETTINGS: SteeringSettings = SteeringSettings { widest: 60.0, factor: 4.0 };

    #[test]
    fn hands_mean_the_directions_of_the_picture() {
        // The camera looks to the east. A whole second is long enough to turn anywhere.
        let heading = |ahead, side| turned(1.0, (FRAC_PI_2, Vec2::new(ahead, side)), PI, 1.0, &SETTINGS);
        for (way, expected) in
            [((1.0, 0.0), FRAC_PI_2), ((0.0, 1.0), PI), ((0.0, -0.5), 0.0), ((-1.0, 0.0), -FRAC_PI_2)]
        {
            assert!((heading(way.0, way.1) - expected).abs() < 1e-5, "{way:?} leads to {}", heading(way.0, way.1));
        }
    }

    #[test]
    fn the_last_degrees_take_longer() {
        let turn = |degrees: f32| turned(0.0, (degrees.to_radians(), Vec2::X), PI, 0.01, &SETTINGS).to_degrees();
        // Half a turn in a second, times 4, and a hundredth of that.
        assert!((turn(60.0) - 7.2).abs() < 1e-4 && (turn(150.0) - 7.2).abs() < 1e-4, "{}", turn(60.0));
        assert!((turn(-30.0) + 7.2 / 4.0).abs() < 1e-4, "{}", turn(-30.0));
        // The shorter way around.
        assert!((turn(200.0) + 7.2).abs() < 1e-4, "{}", turn(200.0));
    }
}
