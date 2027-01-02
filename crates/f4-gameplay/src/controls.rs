//! What the player's hands do to the view: how fast the mouse or a stick turns it, and how far.
//!
//! Dead zones of sticks are taken off before, by the library for devices. Where the camera is, and whether it turns the
//! player or only itself, is not decided here.

use std::f32::consts::TAU;

use f4_core::settings::settings;
use f4_forms::movement::Speeds;
use glam::Vec2;

settings! {
    /// How looking around feels.
    pub struct Settings {
        /// Whether moving the mouse or the stick up looks down.
        is_inverted: bool = Preferences("bInvertYValues:Controls", false),
        /// How fast the mouse turns the view.
        mouse_speed: f32 = Preferences("fMouseHeadingSensitivity:Controls", 0.03),
        /// Factor for the mouse to the sides.
        mouse_sideways: f32 = Ini("fMouseHeadingXScale:Controls", 0.021),
        /// Factor for the mouse up and down.
        mouse_upwards: f32 = Ini("fMouseHeadingYScale:Controls", 0.021),
        /// How far the mouse has to move in a frame to count as moved all the way.
        mouse_full: f32 = Ini("fMouseHeadingNormalizeMax:Controls", 20.0),
        /// Factor for the mouse while the player rides and moves.
        riding: f32 = Ini("fHorseHeadingMovementMult:Controls", 0.75),
        /// How fast the stick turns the view, as part of the fastest that the player can turn.
        stick_speed: f32 = Preferences("fGamepadHeadingSensitivity:Controls", 0.66672),
        /// The speed of the stick for which the times and factors of its acceleration are meant.
        usual_stick_speed: f32 = Ini("fGamepadHeadingSensitivityDefault:Controls", 0.66672),
        /// How close to an axis the stick counts as being on it, between 0 and 1.
        snap: f32 = Ini("fLookSnapToAxisStrength:Controls", 0.15),
        /// The curve from how far the stick is moved to how fast the view turns: what it counts for itself.
        curve_linear: f32 = Ini("fLookGraphCoefficient1:Controls", 0.115141),
        /// What its square counts.
        curve_square: f32 = Ini("fLookGraphCoefficient2:Controls", -0.382666),
        /// What its third power counts.
        curve_cube: f32 = Ini("fLookGraphCoefficient3:Controls", 2.02865),
        /// What its fourth power counts.
        curve_fourth: f32 = Ini("fLookGraphCoefficient4:Controls", -0.754499),
        /// How far the stick is moved counts once more with this power.
        curve_exponent: f32 = Ini("fGamepadLookMultExponent:Controls", 0.0),
        /// From where on `stick_speed` begins to count. With 0 or less it never does.
        speed_threshold: f32 = Ini("fLookCurveSensitivityThreshold:Controls", 0.1),
        /// How long the stick has to be at its edge until the view turns fastest, in seconds.
        acceleration_time: f32 = Ini("fGamepadLookAccelSec:Controls", 1.1),
        /// How many times faster it then turns to the sides.
        acceleration_sideways: f32 = Ini("fGamepadLookAccelYawMult:Controls", 3.0),
        /// How many times faster it then turns up and down.
        acceleration_upwards: f32 = Ini("fGamepadLookAccelPitchMult:Controls", 3.0),
        /// How quickly the stick follows when the player can suddenly turn faster, as after sprinting.
        limit_spring: f32 = Ini("fGamepadLookMaxRotationSpring:Controls", 20.0),
        /// Factor for turning up and down.
        pitch_factor: f32 = Ini("fPitchSpeedRatio:Controls", 0.5625),
        /// The same while aiming over the sights.
        sights_pitch_factor: f32 = Ini("fIronSightsPitchSpeedRatio:Controls", 0.8),
        /// Factor for turning while aiming over the sights.
        sights_factor: f32 = Ini("fIronSightsFOVRotateMult", 1.0),
        /// The usual field of view, in degrees. With a narrower one, aiming turns more slowly.
        usual_field_of_view: f32 = Ini("fDefaultFOV:Display", 80.0),
        /// How far up the player can look, in degrees.
        highest: f32 = Ini("fPlayerMaxLookUp:Controls", 80.0),
        /// How far down the player can look, as degrees below 0.
        lowest: f32 = Ini("fPlayerMaxLookDown:Controls", -80.0),
    }
}

/// What the player did in a frame to look somewhere else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hand {
    /// How far the mouse was moved to the right and down.
    Mouse([i32; 2]),
    /// How far the right stick is to the right and up, between -1 and 1, without its dead zone.
    Stick([f32; 2]),
}

/// What decides in a frame how fast the player can turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Situation {
    /// How long the frame takes, in seconds.
    pub seconds: f32,
    /// The fastest that the player can turn, as [`fastest_turn`] gives it.
    pub fastest: Vec2,
    /// Whether the player rides, and wanted to move in the frame before.
    pub is_riding: bool,
    /// The field of view in degrees, if the player aims over the sights of a weapon.
    pub sights: Option<f32>,
}

/// How the view turns in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    /// How fast, to the right and up, in radians per second.
    pub speed: Vec2,
    /// The same as a part of the fastest turn, before what slows it down up and down or while aiming. The camera turns
    /// by this while the player does not.
    pub part: Vec2,
    /// How far the hand moved to the right and up, from -1 to 1. Animations of the weapon in the hand follow it.
    pub strength: Vec2,
}

/// What looking around has to remember from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct Looking {
    /// How long the stick has been at its edge, in seconds.
    at_edge: f32,
    /// Follows the fastest turn. There is none before a stick is used.
    limit: Option<Spring>,
    drift: Vec2,
}

impl Looking {
    /// Lets the view turn without the player, until the next call. This much is added to what the hand does in each
    /// frame, to the right and up: steps of the mouse, or parts of the way of a stick. Menus do so when the pointer is
    /// at the edge of the picture.
    pub fn set_drift(&mut self, drift: Vec2) {
        self.drift = drift;
    }

    /// How fast the view turns because of what the player did.
    pub fn turn(&mut self, hand: Hand, situation: &Situation, settings: &Settings) -> Turn {
        let (part, strength) = match hand {
            Hand::Mouse([right, down]) => {
                self.at_edge = 0.0;
                let moved = upright(Vec2::new(right as f32, -(down as f32)) + self.drift, settings);
                (settings.mouse(moved, situation), settings.mouse_strength(moved))
            }
            Hand::Stick(position) => {
                let position = Vec2::from(position);
                self.count_time_at_edge(position, situation.seconds);
                let position = snap_to_axis(upright(position + self.drift, settings), settings.snap);
                let part = settings.stick(position, self.at_edge) * self.ease(situation, settings);
                (part, Vec2::new(limit(position.x), limit(position.y)))
            }
        };
        Turn { speed: part * situation.fastest * settings.factors(situation.sights), part, strength }
    }

    fn count_time_at_edge(&mut self, position: Vec2, seconds: f32) {
        const TOLERANCE: f32 = 1e-4;
        let is_at_edge = (position.x * position.x + position.y * position.y - 1.0).abs() <= TOLERANCE;
        self.at_edge = if is_at_edge { self.at_edge + seconds } else { 0.0 };
    }

    /// Which part of the fastest turn counts, as it only slowly follows if that becomes faster.
    fn ease(&mut self, situation: &Situation, settings: &Settings) -> Vec2 {
        let fastest = situation.fastest;
        if !(fastest.x > 0.0 && fastest.y > 0.0) {
            return Vec2::ONE;
        }
        let limit = self.limit.get_or_insert(Spring { position: fastest, velocity: Vec2::ZERO });
        limit.follow(fastest, settings.limit_spring, situation.seconds);
        let part = limit.position / fastest;
        Vec2::new(at_most(part.x, 1.0), at_most(part.y, 1.0))
    }
}

impl Settings {
    /// The part of the fastest turn that the mouse asks for. It can be more than 1, and does not depend on how long the
    /// frame takes once it is multiplied with that.
    fn mouse(&self, moved: Vec2, situation: &Situation) -> Vec2 {
        if situation.seconds == 0.0 {
            return Vec2::ZERO;
        }
        let scale = Vec2::new(self.mouse_sideways, self.mouse_upwards) * self.mouse_speed / situation.seconds;
        let part = scale * moved;
        if situation.is_riding { part * self.riding } else { part }
    }

    fn mouse_strength(&self, moved: Vec2) -> Vec2 {
        let part = 1.0 / if self.mouse_full > 0.0 { self.mouse_full } else { 1.0 };
        Vec2::new(limit(part * moved.x), limit(part * moved.y))
    }

    /// The part of the fastest turn that a stick asks for, which has been at its edge for some seconds.
    fn stick(&self, position: Vec2, at_edge: f32) -> Vec2 {
        const MIDDLE: f32 = 1e-6;
        let length = (position.x * position.x + position.y * position.y).sqrt();
        if length <= MIDDLE {
            return Vec2::ZERO;
        }
        let direction = position * (1.0 / length);
        let mut part = direction * self.curve(length) * length.powf(self.curve_exponent);
        if at_edge > 0.0 {
            part *= self.acceleration(at_edge);
        }
        if self.speed_threshold > 0.0 {
            let beyond = (1.0 / (1.0 - self.speed_threshold)) * (length - self.speed_threshold);
            part *= (self.stick_speed - 1.0) * at_least(at_most(beyond, 1.0), 0.0) + 1.0;
        }
        part
    }

    fn curve(&self, length: f32) -> f32 {
        let square = length * length;
        self.curve_linear * length
            + self.curve_square * square
            + self.curve_cube * length * square
            + self.curve_fourth * square * square
    }

    /// How many times faster the view turns after the stick has been at its edge for some seconds. Who has set a faster
    /// stick gets there sooner, and gains less.
    fn acceleration(&self, at_edge: f32) -> Vec2 {
        let slowness = self.usual_stick_speed / self.stick_speed;
        let time = self.acceleration_time * slowness;
        let progress = (1.0 / time) * at_most(at_edge, time);
        let factor = |most: f32| (at_least(most * slowness, 1.0) - 1.0) * progress + 1.0;
        Vec2::new(factor(self.acceleration_sideways), factor(self.acceleration_upwards))
    }

    /// Factors for turning to the sides, and up and down.
    fn factors(&self, sights: Option<f32>) -> Vec2 {
        let Some(field_of_view) = sights else { return Vec2::new(1.0, self.pitch_factor) };
        let zoom = if self.usual_field_of_view > 0.0 {
            self.sights_factor * field_of_view / self.usual_field_of_view
        } else {
            1.0
        };
        Vec2::new(zoom, self.sights_pitch_factor * zoom)
    }
}

/// The direction in which the player looks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Facing {
    /// The angle from north, clockwise, in radians. It is never negative and below a whole turn.
    pub heading: f32,
    /// How far down one looks, in radians. It is negative for looking up.
    pub pitch: f32,
}

impl Facing {
    /// Turns to the right and up by these angles in radians, as far as somebody can who stands or walks.
    ///
    /// `steepest` is how far people of the player's race can look up and down, in degrees.
    pub fn turn(&mut self, by: Vec2, steepest: f32, settings: &Settings) {
        self.heading = (self.heading + by.x).rem_euclid(TAU);
        let steepest = steepest.to_radians();
        let pitch = between(-by.y + self.pitch, -steepest, steepest);
        self.pitch = between(pitch, -settings.highest.to_radians(), -settings.lowest.to_radians());
    }
}

/// The fastest that somebody can turn, to the right or left and up or down, in radians per second.
///
/// `speeds` is what the way to move allows, and `speed` how fast the person moves, in game units per second.
pub fn fastest_turn(speeds: &Speeds, speed: f32, is_sprinting: bool) -> Vec2 {
    /// Who is slower stands.
    const SLOWEST: f32 = 5.0;
    // To the left, to the right, forward, backward, and around three axes.
    let [_, _, [_, walking_speed, running_speed, _], _, pitch, _, heading] = *speeds;
    let [standing, walking, running, sprinting] = std::array::from_fn(|pace| Vec2::new(heading[pace], pitch[pace]));
    if is_sprinting {
        return sprinting;
    }
    if speed < SLOWEST {
        return standing;
    }
    let pace = pace(speed, walking_speed, running_speed);
    if pace <= 1.0 {
        walking
    } else if pace <= 2.0 {
        running * (pace - 1.0) + walking * (2.0 - pace)
    } else {
        running
    }
}

/// How fast somebody moves, where 1 is walking and 2 is running.
fn pace(speed: f32, walking: f32, running: f32) -> f32 {
    if speed <= walking {
        if walking > 0.0 { speed / walking } else { 0.0 }
    } else if speed >= running {
        if running > 0.0 { speed / running + 1.0 } else { 0.0 }
    } else {
        // Running is faster than walking here, or `speed` would be one of the cases above.
        (speed - walking) / (running - walking) + 1.0
    }
}

/// What follows a value without swinging beyond it.
#[derive(Clone, Copy, Debug)]
struct Spring {
    position: Vec2,
    velocity: Vec2,
}

impl Spring {
    fn follow(&mut self, target: Vec2, strength: f32, seconds: f32) {
        let frequency = strength.sqrt();
        let decay = (-(frequency * seconds)).exp();
        let distance = self.position - target;
        let momentum = (self.velocity + distance * frequency) * seconds;
        let pull = (distance * strength + self.velocity * frequency) * seconds;
        self.position = (momentum + distance) * decay + target;
        self.velocity = (self.velocity - pull) * decay;
    }
}

/// Turns up into down if the player wants it.
fn upright(moved: Vec2, settings: &Settings) -> Vec2 {
    if settings.is_inverted { Vec2::new(moved.x, -moved.y) } else { moved }
}

/// Lets a stick that is nearly upright or level be exactly that. `strength` is how wide that is, between 0 and 1.
fn snap_to_axis(position: Vec2, strength: f32) -> Vec2 {
    if !(strength > 0.0 && strength < 1.0) {
        return position;
    }
    let along = |axis: f32, other: f32| {
        // The further the stick is from the other axis, the more of this one counts as being on that.
        let closeness = at_least((strength - other.abs()) * (1.0 / strength), 0.0);
        let cut = (1.0 - closeness) * strength;
        let sign = if axis < 0.0 { -1.0 } else { 1.0 };
        at_least(axis.abs() - cut, 0.0) * sign / (1.0 - cut)
    };
    Vec2::new(along(position.x, position.y), along(position.y, position.x))
}

fn at_least(value: f32, lowest: f32) -> f32 {
    if value > lowest { value } else { lowest }
}

fn at_most(value: f32, highest: f32) -> f32 {
    if value > highest { highest } else { value }
}

fn limit(value: f32) -> f32 {
    between(value, -1.0, 1.0)
}

/// Like `clamp`, but settings can have the limits the wrong way around. Then the higher one is asked first.
fn between(value: f32, lowest: f32, highest: f32) -> f32 {
    if value > highest {
        highest
    } else if value < lowest {
        lowest
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::*;

    fn standing(seconds: f32) -> Situation {
        Situation { seconds, fastest: Vec2::splat(PI), is_riding: false, sights: None }
    }

    #[test]
    fn the_mouse_turns_as_far_at_any_speed_of_pictures() {
        let settings = Settings::default();
        for seconds in [0.004, 0.02, 0.1] {
            let turn = Looking::default().turn(Hand::Mouse([10, 0]), &standing(seconds), &settings);
            // 10 steps, times 0.03 and 0.021, of half a turn in a second.
            assert!((turn.speed.x * seconds - 10.0 * 0.03 * 0.021 * PI).abs() < 1e-7, "{turn:?}");
            assert_eq!(turn.strength, Vec2::new(0.5, 0.0));
            assert!((turn.part.x * seconds - 10.0 * 0.03 * 0.021).abs() < 1e-7, "{turn:?}");
        }
        assert_eq!(Looking::default().turn(Hand::Mouse([10, 0]), &standing(0.0), &settings).speed, Vec2::ZERO);
    }

    #[test]
    fn a_stick_at_its_edge_accelerates() {
        let settings = Settings::default();
        let mut looking = Looking::default();
        let mut speed = || looking.turn(Hand::Stick([1.0, 0.0]), &standing(0.1), &settings).speed.x;
        let first = speed();
        let speeds: Vec<f32> = (0..20).map(|_| speed()).collect();
        assert!(first < speeds[0] && speeds[0] < speeds[5]);
        // After 1.1 seconds it has reached 3 times the speed, of which the first frame already had a part.
        let without = PI * 0.66672 * (0.115141 - 0.382666 + 2.02865 - 0.754499);
        assert!((speeds[19] - 3.0 * without).abs() < 1e-3, "{} for {without}", speeds[19]);
        assert_eq!(speeds[19], speeds[12]);
    }

    #[test]
    fn a_stick_close_to_an_axis_is_on_it() {
        assert_eq!(snap_to_axis(Vec2::new(0.9, 0.1), 0.15).y, 0.0);
        assert!(snap_to_axis(Vec2::new(0.7, 0.7), 0.15).y > 0.6);
        // A setting of 1 would leave nothing of the stick, so that it does not count.
        assert_eq!(snap_to_axis(Vec2::new(0.9, 0.1), 1.0), Vec2::new(0.9, 0.1));
    }

    #[test]
    fn nobody_looks_behind_themselves_from_below() {
        let settings = Settings::default();
        let mut facing = Facing { heading: 0.1, pitch: 0.0 };
        facing.turn(Vec2::new(-0.2, 9.0), 90.0, &settings);
        assert!((facing.heading - (TAU - 0.1)).abs() < 1e-5, "{facing:?}");
        assert_eq!(facing.pitch, -(80_f32.to_radians()));
        facing.turn(Vec2::new(0.0, -9.0), 45.0, &settings);
        assert_eq!(facing.pitch, 45_f32.to_radians());
    }

    #[test]
    fn who_runs_turns_differently() {
        let mut speeds = [[0.0; 4]; 7];
        speeds[2] = [0.0, 100.0, 300.0, 600.0];
        speeds[4] = [8.0, 4.0, 2.0, 1.0];
        speeds[6] = [16.0, 8.0, 4.0, 2.0];
        let fastest = |speed, is_sprinting| fastest_turn(&speeds, speed, is_sprinting).to_array();
        assert_eq!(fastest(0.0, false), [16.0, 8.0]);
        assert_eq!(fastest(50.0, false), [8.0, 4.0]);
        assert_eq!(fastest(200.0, false), [6.0, 3.0], "between walking and running");
        assert_eq!(fastest(900.0, false), [4.0, 2.0]);
        assert_eq!(fastest(0.0, true), [2.0, 1.0]);
    }
}
