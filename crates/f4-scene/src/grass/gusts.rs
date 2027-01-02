//! How the wind of a weather moves grass.

use std::f32::consts::TAU;

use f4_core::settings::settings;
use f4_forms::weather::WeatherNumbers;
use f4_render::grass::Wind;

settings! {
    /// How gusts depend on how turbulent a weather is.
    pub struct Gusts {
        /// How fast gusts follow each other if it is not turbulent at all.
        slowest: f32 = Ini("fWindLowestFrequency:Weather", 0.5),
        /// How fast they do if it is as turbulent as can be.
        fastest: f32 = Ini("fWindHighestFrequency:Weather", 4.0),
        /// How much of the wind is left between gusts if it is as turbulent as can be.
        least: f32 = Ini("fWindSpeedLowestLowMultiplier:Weather", 0.0),
        /// How much stronger the wind is in gusts then.
        most: f32 = Ini("fWindSpeedHighestHighMultiplier:Weather", 1.5),
    }
}

impl Gusts {
    /// The wind of a weather.
    ///
    /// In the original, the direction changes a bit each time the weather does. Here it stays in the middle.
    pub fn wind(&self, weather: &WeatherNumbers) -> Wind {
        let [speed, turbulence, direction] =
            [weather.wind_speed, weather.wind_turbulence, weather.wind_direction].map(|part| f32::from(part) / 255.0);
        let between = |calm: f32, turbulent: f32| (1.0 - turbulence) * calm + turbulence * turbulent;
        Wind {
            angle: direction * TAU % TAU,
            speeds: [self.least, self.most].map(|part| between(1.0, part) * speed),
            frequency: between(self.slowest, self.fastest),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turbulent_weather_has_gusts() {
        let wind = |wind_turbulence| {
            let weather =
                WeatherNumbers { wind_speed: 51, wind_direction: 51, wind_turbulence, ..WeatherNumbers::default() };
            Gusts::default().wind(&weather)
        };
        let calm = wind(0);
        assert_eq!((calm.speeds, calm.frequency), ([0.2; 2], 0.5));
        assert!((calm.angle - TAU / 5.0).abs() < 1e-6);
        let turbulent = wind(255);
        assert_eq!(turbulent.frequency, 4.0);
        assert!(turbulent.speeds[0] == 0.0 && (turbulent.speeds[1] - 0.3).abs() < 1e-6, "{turbulent:?}");
    }
}
