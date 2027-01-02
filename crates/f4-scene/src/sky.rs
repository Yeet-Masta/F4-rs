//! The light outside, and the sky it comes from.

mod clouds;
mod emittance;
mod exposure;
mod look;
mod models;
mod moon;
mod objects;
mod rays;
mod seen;

use f4_core::settings::settings;
use f4_forms::{
    light::Color,
    sky::Climate,
    weather::{SkyColor, Weather, WeatherFog},
};
use f4_render::{
    frame::Fog,
    light::{Ambient, Sun},
};
use glam::{Mat3, Vec2, Vec3};

pub use clouds::{Drift, textures as cloud_textures};
pub use emittance::{LightSource, LitFromOutside, RegionWeathers};
pub use exposure::Exposure;
pub use look::ColorTable;
pub use models::SkyModels;
pub use moon::{Moon, MoonKind, MoonSettings, Phase};
pub use objects::{Aurora, AuroraSettings, ObjectSettings};
pub use rays::Rays;

use crate::light::{FOG_POWER, color};

/// The sky at a moment.
#[derive(Clone, Copy, Debug)]
pub struct Sky<'a> {
    /// The weather, or the one that there will be when a change is over.
    pub weather: &'a Weather,
    /// The change from another weather, if it goes on.
    pub change: Option<Change<'a>>,
    /// When the sun rises and sets.
    pub climate: &'a Climate,
    /// The hours since midnight.
    pub hour: f32,
    /// The light of a lightning.
    pub flash: Flash,
    /// How much of the sky one sees.
    pub exposure: Exposure,
}

/// A change of the weather.
#[derive(Clone, Copy, Debug)]
pub struct Change<'a> {
    /// The weather that there was.
    pub from: &'a Weather,
    /// How much of the change is over, from 0 to 1.
    pub progress: f32,
}

/// How much brighter a lightning makes things. 1 is as bright as possible.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flash {
    /// The lowest layer of clouds.
    pub clouds: f32,
    /// The light of the sun.
    pub sunlight: f32,
    /// The light from all sides, as far as it has one color.
    pub ambient: f32,
}

settings! {
    /// How bright lightning is.
    pub struct FlashSettings {
        /// The factor for the light of the sun.
        sunlight: f32 = Game("fWeatherFlashDirectional", 1.0),
        /// The factor for the light from all sides.
        ambient: f32 = Game("fWeatherFlashAmbient", 0.3),
    }
}

impl FlashSettings {
    /// What a lightning does whose flash is still there to some part, from 0 to 1.
    pub fn flash(&self, strength: f32) -> Flash {
        Flash { clouds: strength, sunlight: self.sunlight * strength, ambient: self.ambient * strength }
    }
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

    /// The sky outside in a weather that does not change.
    pub fn new(weather: &'a Weather, climate: &'a Climate, hour: f32) -> Self {
        Self { weather, change: None, climate, hour, flash: Flash::default(), exposure: Exposure::Open }
    }

    /// The weathers that the sky is made of, and how much of each there is.
    fn weathers(&self) -> impl Iterator<Item = (&'a Weather, f32)> + use<'a> {
        let Self { weather, change, .. } = *self;
        let part = change.map_or(1.0, |change| change.progress);
        [Some((weather, part)), change.map(|change| (change.from, 1.0 - part))].into_iter().flatten()
    }

    /// The two times of each weather that the sky is made of, and how much of each there is.
    fn parts(&self) -> impl Iterator<Item = (&'a Weather, usize, f32)> + use<'a> {
        let times = self.times();
        self.weathers().flat_map(move |(weather, part)| times.map(|(time, share)| (weather, time, share * part)))
    }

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
        let color = self.mixed_color(|weather, time| weather.colors[which as usize][time]);
        match which {
            SkyColor::Sunlight => self.lit_up(color, self.flash.sunlight),
            SkyColor::Ambient => self.lit_up(color, self.flash.ambient),
            _ => color,
        }
    }

    /// The color that lies between those of all parts as eyes see it.
    fn mixed_color(&self, color_of: impl Fn(&Weather, usize) -> Color) -> Vec3 {
        from_lab(self.mix(|weather, time| to_lab(color(color_of(weather, time))))).clamp(Vec3::ZERO, Vec3::ONE)
    }

    /// A color in the light of a flash. There is none while the weather changes.
    fn lit_up(&self, lit: Vec3, flash: f32) -> Vec3 {
        if self.change.is_some() || flash <= 0.0 {
            return lit;
        }
        let [red, green, blue] = self.weather.numbers.lightning;
        (lit + flash.min(1.0)).min(color([red, green, blue, 0]))
    }

    fn mix(&self, value: impl Fn(&Weather, usize) -> Vec3) -> Vec3 {
        self.parts().map(|(weather, time, part)| value(weather, time) * part).sum()
    }

    fn number(&self, value: impl Fn(&Weather, usize) -> f32) -> f32 {
        self.parts().map(|(weather, time, part)| value(weather, time) * part).sum()
    }

    /// The light of the sun, or of the moon at night.
    pub fn sun(&self) -> Sun {
        let direction = self.direction();
        Sun {
            direction,
            color: self.color(SkyColor::Sunlight),
            effect_color: self.color(SkyColor::EffectLighting),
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

    /// How much of the sun is there to see, from 0 to 1.
    fn visible_sun(&self) -> f32 {
        let Twilight { begin, end } = self.sun_time();
        ((self.hour - begin).min(end - self.hour) / Self::APPEARING).clamp(0.0, 1.0)
    }

    /// Where the light of the sun goes. As in the original, this is 0 before sunrise if day and twilight last 24 hours.
    fn direction(&self) -> Vec3 {
        /// How far it is up at least.
        const LEAST_HEIGHT: f32 = 30.0;
        let to_sun = self.sun_place().normalize();
        -to_sun.with_z(to_sun.z.max(LEAST_HEIGHT.to_radians())).normalize_or_zero()
    }

    /// The light from all sides.
    pub fn ambient(&self) -> Ambient {
        let sides =
            |axis: usize, side: usize| self.mix(|weather, time| color(weather.ambient[time].colors[axis][side]));
        Ambient { sides: [0, 1, 2].map(|axis| [0, 1].map(|side| sides(axis, side))) }
    }

    /// The fog.
    pub fn fog(&self) -> Fog {
        const COLORS: [SkyColor; 4] =
            [SkyColor::FogNear, SkyColor::FogFar, SkyColor::HighFogNear, SkyColor::HighFogFar];
        let [near_low, far_low, near_high, far_high] = [0, 1, 2, 3].map(|number| {
            self.color(COLORS[number]) * self.number(|weather, time| weather.fog_color_scales[number][time])
        });
        let day = self.daylight();
        let mix = |value: &dyn Fn(&WeatherFog) -> f32| -> f32 {
            let at_this_hour =
                |[of_day, of_night]: &[WeatherFog; 2]| (1.0 - day) * value(of_night) + day * value(of_day);
            self.weathers().map(|(weather, part)| at_this_hour(&weather.fog) * part).sum()
        };
        let mix_both =
            |value: fn(&WeatherFog) -> [f32; 2]| Vec2::new(mix(&|fog| value(fog)[0]), mix(&|fog| value(fog)[1]));
        Fog {
            range: mix_both(|fog| fog.distance),
            near_low,
            near_high,
            far_low,
            far_high,
            power: mix(&|fog| fog.power),
            limit: mix(&|fog| fog.limit),
            high_density: mix(&|fog| fog.high_density),
            near_height: mix_both(|fog| fog.border),
            far_height: mix_both(|fog| fog.far_border),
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
        let [day, night] = [RED, BLUE].map(u32::to_le_bytes);
        weather.colors[SkyColor::Sunlight as usize] = [day, day, day, night, day, day, day, day];
        (climate, weather)
    }

    #[test]
    fn the_sun_appears_slowly() {
        let (climate, weather) = climate_and_weather();
        // The original has 1 for the first and the last one.
        for (hour, expected) in [(5.0, 0.0), (6.0, 0.5), (12.0, 1.0), (18.5, 0.25), (19.0, 0.0)] {
            assert_eq!(Sky::new(&weather, &climate, hour).sun().glare, expected, "{hour}");
        }
    }

    #[test]
    fn colors_depend_on_the_hour() {
        let (climate, weather) = climate_and_weather();
        let sun = |hour| Sky::new(&weather, &climate, hour).sun().color;
        for (hour, expected) in [(12.0, Vec3::X), (0.0, Vec3::Z), (23.0, Vec3::Z), (18.0, Vec3::X)] {
            assert!(sun(hour).abs_diff_eq(expected, 0.002), "{hour}: {}", sun(hour));
        }
    }

    #[test]
    fn weathers_turn_into_each_other() {
        let (climate, weather) = climate_and_weather();
        let mut from = weather.clone();
        from.fog[0].distance = [0.0, 1000.0];
        let sky =
            |progress| Sky { change: Some(Change { from: &from, progress }), ..Sky::new(&weather, &climate, 12.0) };
        assert_eq!([0.0, 0.25, 1.0].map(|progress| sky(progress).fog().range.y), [1000.0, 750.0, 0.0]);
    }

    #[test]
    fn lightning_makes_light_brighter() {
        let (climate, mut weather) = climate_and_weather();
        weather.numbers.lightning = [255, 255, 51];
        let flash = FlashSettings::default().flash(0.5);
        let sky = Sky { flash, ..Sky::new(&weather, &climate, 12.0) };
        assert!(sky.sun().color.abs_diff_eq(Vec3::new(1.0, 0.5, 0.2), 0.002), "{}", sky.sun().color);
        let change = Some(Change { from: &weather, progress: 0.5 });
        assert!(Sky { change, ..sky }.sun().color.abs_diff_eq(Vec3::X, 0.002));
    }

    #[test]
    fn the_sun_goes_from_east_to_west() {
        let (climate, weather) = climate_and_weather();
        let direction = |hour| Sky::new(&weather, &climate, hour).direction();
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
