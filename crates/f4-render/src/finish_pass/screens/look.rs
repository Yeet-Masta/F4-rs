//! Which look a whole picture has at a moment: that of a place or a weather, changed by effects for a time.

use super::super::Finish;

/// How the light and the colors of a picture are, as in a record `IMGS`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// What is done to light and colors.
    pub finish: Finish,
    /// A factor for the light of the sun.
    pub sunlight_scale: f32,
    /// A factor for the light of the sky.
    pub sky_scale: f32,
    /// What is not sharp.
    pub focus: Focus,
}

impl Default for Look {
    /// That of a place before its record says anything.
    fn default() -> Self {
        /// The sky has no blur of its own.
        const ALL_BUT_THE_SKY: f32 = 2.0;
        Self {
            finish: Finish {
                exposure: [0.15; 2],
                average: 3.5,
                adapt_speed: 3.0,
                toe: 7.0,
                bloom_threshold: 0.6,
                bloom_scale: 0.5,
                saturation: 0.9,
                brightness: 1.5,
                contrast: 1.1,
                tint: [0.0; 4],
            },
            sunlight_scale: 1.8,
            sky_scale: 1.5,
            focus: Focus { mode: ALL_BUT_THE_SKY, ..Focus::default() },
        }
    }
}

/// What is not sharp in a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Focus {
    /// How much is blurred.
    pub strength: f32,
    /// How far away things are sharp.
    pub distance: f32,
    /// How deep the sharp part is.
    pub range: f32,
    /// What is blurred, as a number. Its bits from the fourth on are how much the sky is, if that has its own blur.
    pub mode: f32,
    /// How far from the middle of the picture the blur at its border begins.
    pub vignette_radius: f32,
    /// How strong the blur at the border is.
    pub vignette_strength: f32,
}

/// How many numbers a [`Look`] has.
const NUMBERS: usize = 22;
/// Where the number for what is blurred is among them.
const MODE: usize = 19;

impl Look {
    fn numbers(&self) -> [f32; NUMBERS] {
        let Self { finish, sunlight_scale, sky_scale, focus } = *self;
        let Finish { exposure: [most, least], average, adapt_speed, toe, bloom_threshold, bloom_scale, .. } = finish;
        let Finish { saturation, brightness, contrast, tint: [amount, red, green, blue], .. } = finish;
        let Focus { strength, distance, range, mode, vignette_radius, vignette_strength } = focus;
        [
            adapt_speed,
            toe,
            bloom_threshold,
            bloom_scale,
            most,
            least,
            sunlight_scale,
            sky_scale,
            average,
            saturation,
            brightness,
            contrast,
            amount,
            red,
            green,
            blue,
            strength,
            distance,
            range,
            mode,
            vignette_radius,
            vignette_strength,
        ]
    }

    fn from_numbers(numbers: [f32; NUMBERS]) -> Self {
        let [
            adapt_speed,
            toe,
            bloom_threshold,
            bloom_scale,
            most,
            least,
            sunlight_scale,
            sky_scale,
            average,
            saturation,
            brightness,
            contrast,
            amount,
            red,
            green,
            blue,
            strength,
            distance,
            range,
            mode,
            vignette_radius,
            vignette_strength,
        ] = numbers;
        Self {
            finish: Finish {
                exposure: [most, least],
                average,
                adapt_speed,
                toe,
                bloom_threshold,
                bloom_scale,
                saturation,
                brightness,
                contrast,
                tint: [amount, red, green, blue],
            },
            sunlight_scale,
            sky_scale,
            focus: Focus { strength, distance, range, mode, vignette_radius, vignette_strength },
        }
    }

    fn with(&self, other: &Self, change: impl Fn(f32, f32) -> f32) -> [f32; NUMBERS] {
        let other = other.numbers();
        let mut numbers = self.numbers();
        numbers.iter_mut().zip(other).for_each(|(number, other)| *number = change(*number, other));
        numbers
    }

    /// The look on the way to another one, from 0 to 1.
    #[must_use]
    pub fn toward(&self, other: &Self, part: f32) -> Self {
        Self::from_numbers(self.with(other, |from, to| (1.0 - part) * from + part * to))
    }

    /// Adds a part of another look, as when several count together.
    #[must_use]
    pub fn plus(&self, other: &Self, weight: f32) -> Self {
        /// Which bits of a mode are no amount.
        const SINGLE: u32 = !0x78;
        let mut numbers = self.with(other, |own, other| own + weight * other);
        let [own, other] = [self, other].map(|look| whole(look.focus.mode));
        let amount = (other >> 3) as f32 * weight + (own >> 3) as f32;
        numbers[MODE] = (whole(amount) << 3 | (own | other) & SINGLE) as f32;
        Self::from_numbers(numbers)
    }
}

/// The whole number before the point, as the game gets it: 0 for what is too large, and for what is no number.
pub(in crate::finish_pass) fn whole(number: f32) -> u32 {
    /// From here on, numbers do not fit into 64 bits with a sign.
    const END: f32 = 9_223_372_036_854_775_808.0;
    if number.abs() < END { number as i64 as u32 } else { 0 }
}

/// What effects do to a picture that no look of a place has, as in a record `IMAD`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Change {
    /// How much there is of the color that the picture fades to, and its red, green and blue.
    pub fade: [f32; 4],
    /// How much all is blurred.
    pub blur: f32,
    /// How far apart things are that are seen twice.
    pub double_vision: f32,
    /// How much is blurred away from a point.
    pub radial_blur: RadialBlur,
    /// What is not sharp.
    pub focus: Focus,
    /// How much is blurred by movement.
    pub motion_blur: f32,
}

/// Blur away from a point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RadialBlur {
    /// How strong it is.
    pub strength: f32,
    /// Over what distance it gets stronger.
    pub ramp_up: f32,
    /// How far from the point it begins.
    pub start: f32,
    /// Over what distance it gets weaker again.
    pub ramp_down: f32,
    /// How far from the point it begins to get weaker.
    pub down_start: f32,
    /// The point.
    pub center: [f32; 2],
}

/// A look while effects change it.
///
/// Colors count by how much there is of each. The most of any effect is how much there is in the end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    look: Look,
    change: Change,
    most_tint: f32,
    most_fade: f32,
}

/// A color by how much there is of it.
fn weighted([amount, color @ ..]: [f32; 4]) -> [f32; 4] {
    let [red, green, blue] = color.map(|part| part * amount);
    [amount, red, green, blue]
}

/// The mean of the colors that were added, with the most that there was of any.
fn mean([sum, color @ ..]: [f32; 4], most: f32) -> [f32; 4] {
    let [red, green, blue] = color;
    if sum > 0.0 { [most, red / sum, green / sum, blue / sum] } else { [sum, red, green, blue] }
}

impl Mix {
    /// Begins with the look of a place, which blurs movement so much.
    pub fn new(look: &Look, motion_blur: f32) -> Self {
        let tint = look.finish.tint;
        Self {
            look: Look { finish: Finish { tint: weighted(tint), ..look.finish }, ..*look },
            change: Change { motion_blur, ..Change::default() },
            most_tint: tint[0],
            most_fade: 0.0,
        }
    }

    /// Multiplies the numbers for light and colors by those of a look, adds those of another one, and goes so much of the
    /// way there. The tint is that of the first one. What is sharp stays.
    pub fn scale(&mut self, factors: &Look, added: &Look, part: f32) {
        /// How many numbers change.
        const CHANGED: usize = 12;
        let [factors, added] = [factors, added].map(Look::numbers);
        let mut numbers = self.look.numbers();
        for ((number, factor), added) in numbers.iter_mut().zip(factors).zip(added).take(CHANGED) {
            *number -= (*number - (*number * factor + added)) * part;
        }
        let tint = [factors[CHANGED], factors[CHANGED + 1], factors[CHANGED + 2], factors[CHANGED + 3]];
        self.most_tint = self.most_tint.max(tint[0]);
        for (number, tint) in numbers[CHANGED..].iter_mut().zip(weighted(tint)) {
            *number += tint;
        }
        self.look = Look::from_numbers(numbers);
    }

    /// Adds what an effect does besides. Of most, only the strongest counts.
    pub fn add(&mut self, other: &Change) {
        let own = &mut self.change;
        self.most_fade = self.most_fade.max(other.fade[0]);
        for (own, other) in own.fade.iter_mut().zip(weighted(other.fade)) {
            *own += other;
        }
        own.blur = own.blur.max(other.blur);
        own.double_vision = own.double_vision.max(other.double_vision);
        if other.radial_blur.strength > own.radial_blur.strength {
            own.radial_blur = other.radial_blur;
        }
        let Focus { vignette_radius, vignette_strength, .. } = own.focus;
        if other.focus.strength > own.focus.strength {
            own.focus = other.focus;
        }
        own.focus.vignette_radius = vignette_radius.max(other.focus.vignette_radius);
        own.focus.vignette_strength = vignette_strength.max(other.focus.vignette_strength);
        own.motion_blur *= other.motion_blur;
    }

    /// Adds only the blur at the border of an effect, if it has one.
    pub fn add_vignette(&mut self, other: &Focus) {
        if other.vignette_strength > 0.0 {
            let own = &mut self.change.focus;
            own.vignette_radius = own.vignette_radius.max(other.vignette_radius);
            own.vignette_strength = own.vignette_strength.max(other.vignette_strength);
        }
    }

    /// What the picture looks like in the end. What is sharp is in the second: that of effects if they say it, and
    /// otherwise that of the place.
    pub fn finish(&self) -> (Look, Change) {
        let Self { mut look, mut change, most_tint, most_fade } = *self;
        look.finish.tint = mean(look.finish.tint, most_tint);
        change.fade = mean(change.fade, most_fade);
        let (of_place, own) = (look.focus, change.focus);
        if own.strength == 0.0 {
            change.focus = of_place;
        }
        change.focus.vignette_radius = of_place.vignette_radius.max(own.vignette_radius);
        change.focus.vignette_strength = of_place.vignette_strength.max(own.vignette_strength);
        (look, change)
    }
}
