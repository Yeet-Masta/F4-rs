//! What an old monitor, such as that of the Pip-Boy, does as time goes by: it pulses and flickers, a bright bar runs over
//! it, and sometimes its picture shakes, rolls over or is full of static.

use std::ops::Range;

use f4_core::{random::Random, settings::settings};

use crate::finish_pass::screens::Monitor;

settings! {
    /// How the screen of the Pip-Boy behaves. Terminals have the same.
    pub struct Habits {
        /// How much its brightness goes up and down.
        pulse: f32 = Ini("fPipboyPulseIntensity:Pipboy", 0.5),
        /// How fast that goes.
        pulse_rate: f32 = Ini("fPipboyPulseRate:Pipboy", 0.5),
        /// How fast it flickers.
        flicker_rate: f32 = Ini("fPipboyFlickerFrequency:Pipboy", 22.0),
        /// How much brighter it is on average while it flickers.
        flicker_brightness: f32 = Ini("fPipboyFlickerBrightness:Pipboy", -0.1),
        /// After how many seconds it flickers again, at least.
        flicker_pause_min: f32 = Ini("fPipboyFlickerDelayMin:Pipboy", 15.0),
        /// After how many seconds it flickers again, at most.
        flicker_pause_max: f32 = Ini("fPipboyFlickerDelayMax:Pipboy", 25.0),
        /// For how many seconds it flickers, at least.
        flicker_min: f32 = Ini("fPipboyFlickerDurationMin:Pipboy", 0.1),
        /// For how many seconds it flickers, at most.
        flicker_max: f32 = Ini("fPipboyFlickerDurationMax:Pipboy", 0.6),
        /// How many heights of the screen the bar runs in a second.
        bar_rate: f32 = Ini("fPipboyVerticalScanRate:Pipboy", 0.5),
        /// After how many seconds there is a new bar, at least.
        bar_pause_min: f32 = Ini("fPipboyVerticalScanDelayMin:Pipboy", 3.0),
        /// After how many seconds there is a new bar, at most.
        bar_pause_max: f32 = Ini("fPipboyVerticalScanDelayMax:Pipboy", 10.0),
        /// How many lines there are from the top to the bottom.
        lines: f32 = Ini("fScanlineFrequency:Pipboy", 200.0),
    }
}

/// Where the bar is when there is none.
const NO_BAR: f32 = -1.0;
/// The bar runs from above the screen to below it.
const BAR: Range<f32> = -0.5..1.5;
/// When the picture does not shake.
const STILL: f32 = -1.0;

/// An old monitor.
#[derive(Clone, Debug)]
pub struct OldMonitor {
    /// Whether one sees lines. In power armor, the Pip-Boy has none.
    pub has_lines: bool,
    /// For how many seconds it has been on.
    seconds: f32,
    bar: f32,
    /// Seconds until there is a new bar.
    bar_pause: f32,
    is_flickering: bool,
    /// Seconds until it begins to flicker, or stops.
    flicker_change: f32,
    /// How much static there is, and how much of it goes away in a second.
    burst: [f32; 2],
    /// How often the picture still rolls over, and how often in a second.
    rolls: [f32; 2],
    /// How far the picture shakes, and for how long.
    shudder: [f32; 2],
    /// How long it has shaken by now.
    shaken: f32,
}

impl Default for OldMonitor {
    fn default() -> Self {
        Self {
            has_lines: true,
            seconds: 0.0,
            bar: NO_BAR,
            bar_pause: 1.0,
            is_flickering: false,
            flicker_change: 5.0,
            burst: [0.0; 2],
            rolls: [0.0; 2],
            shudder: [0.0; 2],
            shaken: STILL,
        }
    }
}

impl OldMonitor {
    /// Fills the picture with static, of which so much goes away in a second.
    pub fn burst(&mut self, strength: f32, fading: f32) {
        self.burst = [strength, fading];
    }

    /// Lets the picture shake. A 64th of a second counts as one of the `duration`.
    pub fn shake(&mut self, strength: f32, duration: f32) {
        self.shudder = [strength, duration];
        self.shaken = 0.0;
    }

    /// Lets the picture roll over so many times, and so many times in a second. It shakes when it is done.
    pub fn roll(&mut self, count: f32, rate: f32) {
        self.rolls = [count, rate];
    }

    /// Lets time go on, and says what one sees then. `noise` is a curve that goes up and down at random.
    pub fn advance(&mut self, seconds: f32, habits: &Habits, dice: &mut Random, noise: impl Fn(f32) -> f32) -> Monitor {
        self.seconds += seconds;
        let [strength, fading] = &mut self.burst;
        if *strength > 0.0 {
            *strength -= seconds * *fading;
        }
        *strength = strength.max(0.0);
        self.move_bar(seconds, habits, dice);
        self.flicker(seconds, habits, dice);
        let slip = self.slip(seconds);

        let mut brightness = 1.0 + noise(habits.pulse_rate * self.seconds) * habits.pulse;
        if self.is_flickering {
            brightness += noise(habits.flicker_rate * self.seconds) + habits.flicker_brightness;
        }
        let lines = if self.has_lines { habits.lines } else { 0.0 };
        // A burst of 0.25 already makes the glow twice as strong.
        Monitor { burst: self.burst[0] * 4.0, bar: self.bar, slip, brightness, lines }
    }

    fn move_bar(&mut self, seconds: f32, habits: &Habits, dice: &mut Random) {
        if self.bar_pause <= 0.0 {
            self.bar_pause = dice.between(habits.bar_pause_min, habits.bar_pause_max);
            self.bar = BAR.start;
        }
        if self.bar >= BAR.start {
            self.bar += seconds * habits.bar_rate;
            if self.bar > BAR.end {
                self.bar = NO_BAR;
            }
        } else {
            self.bar_pause -= seconds;
        }
    }

    fn flicker(&mut self, seconds: f32, habits: &Habits, dice: &mut Random) {
        /// How often there is static after it has flickered.
        const BURSTS: f32 = 0.15;
        self.flicker_change -= seconds;
        if self.flicker_change > 0.0 {
            return;
        }
        self.is_flickering = !self.is_flickering;
        self.flicker_change = if self.is_flickering {
            dice.between(habits.flicker_min, habits.flicker_max)
        } else {
            dice.between(habits.flicker_pause_min, habits.flicker_pause_max)
        };
        if !self.is_flickering && dice.unit() < BURSTS {
            self.burst(0.25, 2.0);
        }
    }

    /// How far the picture has slipped down.
    fn slip(&mut self, seconds: f32) -> f32 {
        const STEPS_IN_A_SECOND: f32 = 64.0;
        if self.shaken >= 0.0 {
            self.shaken += seconds * STEPS_IN_A_SECOND;
        }
        if self.shaken >= self.shudder[1] {
            self.shaken = STILL;
        }
        let [count, rate] = &mut self.rolls;
        if *count > 0.0 {
            *count -= seconds * *rate;
            if *count <= 0.0 {
                *count = 0.0;
                self.shake(0.2, 16.0);
            }
        }
        let [strength, duration] = self.shudder;
        let shaking =
            if self.shaken >= 0.0 { self.shaken.sin() * (duration - self.shaken) / duration * strength } else { 0.0 };
        self.rolls[0] % 1.0 - shaking
    }
}
