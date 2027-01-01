//! The light outside.

use f4_forms::{
    Forms,
    form::FormId,
    image::ImageSpace,
    sky::Climate,
    weather::{SkyColor, Times, Weather},
};
use f4_render::{
    frame::Fog,
    light::{Ambient, Sun},
};
use glam::{Mat3, Vec2, Vec3};

use crate::light::{FOG_POWER, color};

/// The sky at an hour of a day with the same weather all the time.
#[derive(Clone, Copy, Debug)]
pub struct Sky<'a> {
    /// The weather.
    pub weather: &'a Weather,
    /// When the sun rises and sets.
    pub climate: &'a Climate,
    /// The hours since midnight.
    pub hour: f32,
}

/// When the sun rises or sets, in hours since midnight.
#[derive(Clone, Copy, Debug)]
struct Twilight {
    begin: f32,
    end: f32,
}

impl Twilight {
    /// From a record, which counts in 10 minutes.
    fn new(times: [u8; 2]) -> Self {
        let [begin, end] = times.map(|time| f32::from(time) * (1.0 / 6.0));
        Self { begin, end }
    }

    fn middle(self) -> f32 {
        (self.end + self.begin) * 0.5
    }

    fn contains(self, hour: f32) -> bool {
        self.begin < hour && hour < self.end
    }

    /// Between which two of five times an hour is, and how near it is to the first of them.
    fn times(self, hour: f32, times: [usize; 5]) -> [(usize, f32); 2] {
        let quarter = (self.end - self.begin) * 0.5 * 0.5;
        let middle = (self.end - self.begin) * 0.5 + self.begin;
        let ends = [quarter + self.begin, middle, middle + quarter, self.end];
        let part = ends.iter().position(|&end| hour < end).unwrap_or(ends.len() - 1);
        let first = (ends[part] - hour) / quarter;
        [(times[part], first), (times[part + 1], 1.0 - first)]
    }
}

impl<'a> Sky<'a> {
    /// How long the sun takes to appear, in hours.
    const APPEARING: f32 = 2.0;

    /// The sunrise and the sunset, each with the time around it that has special colors.
    fn twilights(&self) -> [Twilight; 2] {
        /// How much earlier colors change than the sun rises, and how much later than it sets.
        const EXTENSION: f32 = 0.5;
        const LAST: f32 = 23.99;
        let [sunrise, sunset] = [self.climate.sunrise, self.climate.sunset].map(Twilight::new);
        [
            Twilight { begin: (sunrise.begin - EXTENSION).max(0.0), ..sunrise },
            Twilight { end: (sunset.end + EXTENSION).min(LAST), ..sunset },
        ]
    }

    /// Which two of the [`Times`] make up this hour, and how much of each.
    fn times(&self) -> [(usize, f32); 2] {
        const SUNRISE: usize = 0;
        const DAY: usize = 1;
        const SUNSET: usize = 2;
        const NIGHT: usize = 3;
        const BEFORE_SUNRISE: usize = 4;
        const AFTER_SUNRISE: usize = 5;
        const BEFORE_SUNSET: usize = 6;
        const AFTER_SUNSET: usize = 7;
        let [sunrise, sunset] = self.twilights();
        if sunrise.contains(self.hour) {
            sunrise.times(self.hour, [NIGHT, BEFORE_SUNRISE, SUNRISE, AFTER_SUNRISE, DAY])
        } else if sunrise.end <= self.hour && self.hour <= sunset.begin {
            [(DAY, 1.0), (DAY, 0.0)]
        } else if sunset.contains(self.hour) {
            sunset.times(self.hour, [DAY, BEFORE_SUNSET, SUNSET, AFTER_SUNSET, NIGHT])
        } else {
            [(NIGHT, 1.0), (NIGHT, 0.0)]
        }
    }

    /// A color of the sky.
    pub fn color(&self, which: SkyColor) -> Vec3 {
        let colors = &self.weather.colors[which as usize];
        let mixed = self.mix(|time| to_lab(color(colors[time])));
        from_lab(mixed).clamp(Vec3::ZERO, Vec3::ONE)
    }

    fn mix(&self, value: impl Fn(usize) -> Vec3) -> Vec3 {
        self.times().into_iter().map(|(time, part)| value(time) * part).sum()
    }

    fn number(&self, values: &Times<f32>) -> f32 {
        self.times().into_iter().map(|(time, part)| values[time] * part).sum()
    }

    /// The light of the sun, or of the moon at night.
    pub fn sun(&self) -> Sun {
        let direction = self.direction();
        Sun {
            direction,
            color: self.color(SkyColor::Sunlight),
            strength: 1.0,
            image_strength: 1.0,
            glare: self.visible_sun(),
            fog_power: FOG_POWER,
            has_shadows: direction != Vec3::ZERO,
        }
    }

    /// From when it starts to appear until it is gone.
    fn sun_time(&self) -> Twilight {
        let [sunrise, sunset] = [self.climate.sunrise, self.climate.sunset].map(|times| Twilight::new(times).middle());
        Twilight { begin: sunrise - Self::APPEARING * 0.5, end: sunset + Self::APPEARING * 0.5 }
    }

    /// How much of the sun is there to see, from 0 to 1. As in the original, it is all there in the very moment in which
    /// it starts to appear, and in the one in which it is gone.
    fn visible_sun(&self) -> f32 {
        let Twilight { begin, end } = self.sun_time();
        let is_between = |begin, end| Twilight { begin, end }.contains(self.hour);
        if self.hour < begin || self.hour > end {
            0.0
        } else if is_between(begin, begin + Self::APPEARING) {
            (self.hour - begin) / Self::APPEARING
        } else if is_between(end - Self::APPEARING, end) {
            (end - self.hour) / Self::APPEARING
        } else {
            1.0
        }
    }

    /// Where the light of the sun goes. As in the original, this is 0 before sunrise if day and twilight last 24 hours.
    fn direction(&self) -> Vec3 {
        /// How far in the east and in the north the sun is at most.
        const EXTREME: [f32; 2] = [400.0, 25.0];
        /// How far it is up at least.
        const LEAST_HEIGHT: f32 = 30.0;
        const DAY: f32 = 24.0;
        let day = self.sun_time();
        let length = day.end - day.begin;
        // From 1 to -1, and back in the night.
        let place = if day.contains(self.hour) {
            1.0 - (self.hour - day.begin) / length * 2.0
        } else {
            let since_sunset = if self.hour >= day.end { self.hour - day.end } else { DAY - day.end + self.hour };
            since_sunset / (DAY - length) * 2.0 - 1.0
        };
        let [east, north] = EXTREME;
        let to_sun = Vec3::new(place * east, north, east - (place * east).abs()).normalize();
        -to_sun.with_z(to_sun.z.max(LEAST_HEIGHT.to_radians())).normalize_or_zero()
    }

    /// The light from all sides.
    pub fn ambient(&self) -> Ambient {
        let sides = |axis: usize, side: usize| self.mix(|time| color(self.weather.ambient[time].colors[axis][side]));
        Ambient { sides: [0, 1, 2].map(|axis| [0, 1].map(|side| sides(axis, side))) }
    }

    /// The fog.
    pub fn fog(&self) -> Fog {
        const COLORS: [SkyColor; 4] =
            [SkyColor::FogNear, SkyColor::FogFar, SkyColor::HighFogNear, SkyColor::HighFogFar];
        let [near_low, far_low, near_high, far_high] =
            [0, 1, 2, 3].map(|number| self.color(COLORS[number]) * self.number(&self.weather.fog_color_scales[number]));
        let day = self.daylight();
        let [of_day, of_night] = &self.weather.fog;
        let mix = |of_day: f32, of_night: f32| (1.0 - day) * of_night + day * of_day;
        let mix_both =
            |of_day: [f32; 2], of_night: [f32; 2]| Vec2::new(mix(of_day[0], of_night[0]), mix(of_day[1], of_night[1]));
        Fog {
            range: mix_both(of_day.distance, of_night.distance),
            near_low,
            near_high,
            far_low,
            far_high,
            power: mix(of_day.power, of_night.power),
            limit: mix(of_day.limit, of_night.limit),
            high_density: mix(of_day.high_density, of_night.high_density),
            near_height: mix_both(of_day.border, of_night.border),
            far_height: mix_both(of_day.far_border, of_night.far_border),
        }
    }

    /// How much of the day there is, and not of the night.
    fn daylight(&self) -> f32 {
        let [sunrise, sunset] = self.twilights();
        if sunrise.contains(self.hour) {
            (self.hour - sunrise.begin) / (sunrise.end - sunrise.begin)
        } else if sunrise.end <= self.hour && self.hour <= sunset.begin {
            1.0
        } else if sunset.contains(self.hour) {
            (sunset.end - self.hour) / (sunset.end - sunset.begin)
        } else {
            0.0
        }
    }

    /// How the picture looks.
    ///
    /// The original mixes the looks of two times. This takes the one that there is more of.
    pub fn image_space(&self, forms: &'a Forms) -> Option<&'a ImageSpace> {
        const USUAL: FormId = FormId(0x167);
        let [(first, part), (second, _)] = self.times();
        let own = self.weather.image_spaces[if part >= 0.5 { first } else { second }];
        own.and_then(|space| forms.get(space)).or_else(|| forms.image_spaces.get(USUAL)).map(|form| &form.data)
    }
}

/// The white that has the lightness 100, in the colors that eyes see.
const WHITE: Vec3 = Vec3::new(95.047, 100.0, 108.883);
/// Below this part of the white, lightness does not follow a cubic root.
const LINEAR_PART: f32 = 0.008_856;
const LINEAR_SLOPE: f32 = 7.787;
const LINEAR_START: f32 = 16.0 / 116.0;

/// A color as screens show it, as its lightness, how red and not green it is, and how yellow and not blue (`CIELAB`).
fn to_lab(color: Vec3) -> Vec3 {
    const TO_EYE: Mat3 =
        Mat3::from_cols_array(&[0.4124, 0.2126, 0.0193, 0.3576, 0.7152, 0.1192, 0.1805, 0.0722, 0.9505]);
    let linear = color.map(|part| if part > 0.04045 { ((part + 0.055) / 1.055).powf(2.4) } else { part / 12.92 });
    let Vec3 { x, y, z } = (TO_EYE * (linear * 100.0) / WHITE)
        .map(|part| if part > LINEAR_PART { part.powf(1.0 / 3.0) } else { LINEAR_SLOPE * part + LINEAR_START });
    Vec3::new(116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z))
}

/// The other way than [`to_lab`].
fn from_lab(lab: Vec3) -> Vec3 {
    const FROM_EYE: Mat3 =
        Mat3::from_cols_array(&[3.2406, -0.9689, 0.0557, -1.5372, 1.8758, -0.2040, -0.4986, 0.0415, 1.0570]);
    let y = (lab.x + 16.0) / 116.0;
    let eye = Vec3::new(lab.y / 500.0 + y, y, y - lab.z / 200.0).map(|part| {
        let cube = part * part * part;
        if cube > LINEAR_PART { cube } else { (part - LINEAR_START) / LINEAR_SLOPE }
    });
    let linear = FROM_EYE * (WHITE * eye / 100.0);
    linear.map(|part| if part > 0.003_130_8 { 1.055 * part.powf(1.0 / 2.4) - 0.055 } else { 12.92 * part })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: u32 = 0xff;
    const BLUE: u32 = 0xff_0000;

    /// A climate from 6 to 18 o'clock, and a weather whose sun is red by day and blue at night.
    fn climate_and_weather() -> (Climate, Weather) {
        let climate = Climate { sunrise: [36, 36], sunset: [108, 108], ..Climate::default() };
        let mut weather = Weather::default();
        let [day, night] = [RED, BLUE].map(|color| color.to_le_bytes());
        weather.colors[SkyColor::Sunlight as usize] = [day, day, day, night, day, day, day, day];
        (climate, weather)
    }

    #[test]
    fn colors_depend_on_the_hour() {
        let (climate, weather) = climate_and_weather();
        let sun = |hour| Sky { weather: &weather, climate: &climate, hour }.sun().color;
        for (hour, expected) in [(12.0, Vec3::X), (0.0, Vec3::Z), (23.0, Vec3::Z), (18.0, Vec3::X)] {
            assert!(sun(hour).abs_diff_eq(expected, 0.002), "{hour}: {}", sun(hour));
        }
    }

    #[test]
    fn the_sun_goes_from_east_to_west() {
        let (climate, weather) = climate_and_weather();
        let direction = |hour| Sky { weather: &weather, climate: &climate, hour }.direction();
        assert!(direction(7.0).x < -0.5 && direction(17.0).x > 0.5);
        assert!(direction(12.0).z < -0.99, "{}", direction(12.0));
        // It is always up a bit, also as the moon.
        assert!([0.0, 5.0, 6.0, 18.0, 23.0].map(direction).iter().all(|direction| direction.z < -0.4));
    }

    #[test]
    fn colors_survive_the_way_to_the_eye_and_back() {
        for color in [Vec3::ZERO, Vec3::ONE, Vec3::new(0.02, 0.5, 0.9)] {
            assert!(from_lab(to_lab(color)).abs_diff_eq(color, 0.001), "{color}");
        }
    }
}
