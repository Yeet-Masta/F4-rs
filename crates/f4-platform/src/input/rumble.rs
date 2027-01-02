//! What makes a gamepad shake, and how strongly it should.

use f4_core::settings::settings;

settings! {
    /// How strongly a gamepad shakes.
    pub struct Settings {
        /// Multiplies what the heavy motor does.
        heavy: f32 = Ini("fBigVibrationFactor:Controls", 1.0),
        /// Multiplies what the light motor does.
        light: f32 = Ini("fSmallVibrationFactor:Controls", 1.0),
    }
}

/// One of the two motors in a gamepad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Motor {
    /// The one that shakes slowly and strongly.
    Heavy,
    /// The one that shakes fast and weakly.
    Light,
}

/// How a shaking goes up and down. Each takes a period, whose first half differs from its second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pattern {
    /// Always the same strength.
    Steady,
    /// Nothing, then full strength.
    Pulse,
    /// Rises in the first half and falls in the second.
    ///
    /// This is so only in the first period. Later ones begin too strong, as the original takes the time from the start
    /// and not from the period to see which half it is.
    Wave,
    /// Rises in each half.
    Saw,
}

/// How strongly the two motors should run, from 0 to 65,535.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Strength {
    /// The heavy motor.
    pub heavy: u16,
    /// The light motor.
    pub light: u16,
}

/// A shaking that goes on until somebody changes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContinuousId(u32);

#[derive(Clone, Copy, Debug)]
struct Patterned {
    intensity: f32,
    pattern: Pattern,
    /// How long it lasts, in milliseconds.
    duration: f32,
    /// In milliseconds.
    period: u32,
    /// In milliseconds.
    elapsed: u32,
}

/// What shakes one motor.
#[derive(Clone, Debug, Default)]
struct Shaking {
    continuous: Vec<(ContinuousId, f32)>,
    /// Intensities, with how many seconds are left.
    timed: Vec<(f32, f32)>,
    patterned: Vec<Patterned>,
}

/// Everything that makes the gamepad shake at the moment. Of several, the strongest counts.
#[derive(Clone, Debug)]
pub struct Rumble {
    /// Whether the player wants it.
    pub is_on: bool,
    heavy: Shaking,
    light: Shaking,
    next_id: u32,
    pauses: u32,
}

impl Default for Rumble {
    fn default() -> Self {
        Self { is_on: true, heavy: Shaking::default(), light: Shaking::default(), next_id: 0, pauses: 0 }
    }
}

impl Rumble {
    /// Shakes until [`Self::change`] sets another intensity. 1 is the strongest.
    pub fn start(&mut self, motor: Motor, intensity: f32) -> ContinuousId {
        let id = ContinuousId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        self.shaking(motor).continuous.push((id, intensity));
        id
    }

    /// Gives another intensity to what [`Self::start`] began. With 0 it does nothing for now.
    pub fn change(&mut self, id: ContinuousId, intensity: f32) {
        let mut all = self.light.continuous.iter_mut().chain(&mut self.heavy.continuous);
        if let Some((_, current)) = all.find(|(other, _)| *other == id) {
            *current = intensity;
        }
    }

    /// Shakes for some seconds.
    pub fn shake(&mut self, motor: Motor, intensity: f32, seconds: f32) {
        self.shaking(motor).timed.push((intensity, seconds));
    }

    /// Shakes for some seconds, and goes up and down meanwhile. `period` is in milliseconds; 0 stands for the whole time.
    pub fn shake_in_pattern(&mut self, motor: Motor, intensity: f32, seconds: f32, pattern: Pattern, period: u32) {
        let duration = seconds * 1000.0;
        let period = if period == 0 { duration as u32 } else { period };
        // The original divides by zero in this case.
        if period > 0 {
            self.shaking(motor).patterned.push(Patterned { intensity, pattern, duration, period, elapsed: 0 });
        }
    }

    /// Keeps the gamepad still while a menu is open. Each call needs its own [`Self::resume`].
    pub fn pause(&mut self) {
        self.pauses += 1;
    }

    /// Ends what one call of [`Self::pause`] began.
    pub fn resume(&mut self) {
        self.pauses = self.pauses.saturating_sub(1);
    }

    /// How strongly the gamepad should shake now, `seconds` after the last call.
    ///
    /// Time stands still during a [pause](Self::pause), but not while it is turned off.
    pub fn update(&mut self, seconds: f32, settings: &Settings) -> Strength {
        if self.pauses > 0 {
            return Strength::default();
        }
        let heavy = self.heavy.update(seconds) * settings.heavy;
        let light = self.light.update(seconds) * settings.light;
        if !self.is_on {
            return Strength::default();
        }
        let speed = |intensity: f32| (f32::from(u16::MAX) * intensity.clamp(0.0, 1.0)) as u16;
        Strength { heavy: speed(heavy), light: speed(light) }
    }

    fn shaking(&mut self, motor: Motor) -> &mut Shaking {
        match motor {
            Motor::Heavy => &mut self.heavy,
            Motor::Light => &mut self.light,
        }
    }
}

impl Shaking {
    /// The strongest intensity. What is over is removed after it has counted once more.
    fn update(&mut self, seconds: f32) -> f32 {
        let mut strongest =
            self.continuous.iter().fold(0.0, |strongest: f32, (_, intensity)| strongest.max(*intensity));
        self.timed.retain_mut(|(intensity, left)| {
            strongest = strongest.max(*intensity);
            *left -= seconds;
            *left > 0.0
        });
        self.patterned.retain_mut(|shaking| {
            strongest = strongest.max(shaking.intensity());
            shaking.elapsed = shaking.elapsed.saturating_add((seconds * 1000.0) as u32);
            shaking.elapsed as f32 <= shaking.duration
        });
        strongest
    }
}

impl Patterned {
    fn intensity(&self) -> f32 {
        let half = self.period as f32 * 0.5;
        let phase = (self.elapsed % self.period) as f32;
        match self.pattern {
            Pattern::Steady => self.intensity,
            Pattern::Pulse if phase > half => self.intensity,
            Pattern::Pulse => 0.0,
            Pattern::Wave if self.elapsed as f32 >= half => (1.0 - (phase - half) / half) * self.intensity,
            Pattern::Saw if phase >= half => (phase - half) / half * self.intensity,
            Pattern::Wave | Pattern::Saw => phase / half * self.intensity,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Motor, Pattern, Rumble, Settings, Strength};

    fn update(rumble: &mut Rumble, seconds: f32) -> [u16; 2] {
        let Strength { heavy, light } = rumble.update(seconds, &Settings::default());
        [heavy, light]
    }

    #[test]
    fn the_strongest_counts_as_long_as_it_lasts() {
        let mut rumble = Rumble::default();
        let id = rumble.start(Motor::Heavy, 0.5);
        rumble.shake(Motor::Heavy, 2.0, 0.5);
        rumble.shake(Motor::Light, 1.0, 0.25);
        assert_eq!(update(&mut rumble, 0.25), [65535, 65535]);
        assert_eq!(update(&mut rumble, 0.25), [65535, 0]);
        assert_eq!(update(&mut rumble, 0.25), [32767, 0]);
        rumble.change(id, 0.0);
        assert_eq!(update(&mut rumble, 0.25), [0, 0]);
    }

    #[test]
    fn a_wave_is_right_only_once() {
        let mut rumble = Rumble::default();
        rumble.shake_in_pattern(Motor::Light, 0.5, 1.0, Pattern::Wave, 400);
        let strengths = [0; 6].map(|_| update(&mut rumble, 0.125)[1]);
        // At 0, 125, 250, 375, 500 (100 in its period) and 625 milliseconds.
        assert_eq!(strengths, [0, 20479, 24575, 4095, 49151, 28671]);
    }

    #[test]
    fn a_pause_stops_time() {
        let mut rumble = Rumble::default();
        rumble.shake(Motor::Heavy, 1.0, 0.5);
        rumble.pause();
        rumble.pause();
        rumble.resume();
        assert_eq!(update(&mut rumble, 9.0), [0, 0]);
        rumble.resume();
        assert_eq!(update(&mut rumble, 0.25), [65535, 0]);
    }

    #[test]
    fn a_pattern_without_time_is_ignored() {
        let mut rumble = Rumble::default();
        rumble.shake_in_pattern(Motor::Heavy, 1.0, 0.0, Pattern::Steady, 0);
        assert_eq!(update(&mut rumble, 0.1), [0, 0]);
    }
}
