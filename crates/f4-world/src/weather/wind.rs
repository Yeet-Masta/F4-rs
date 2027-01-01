//! Wind.

use std::f32::consts::TAU;

use f4_core::{random::Random, settings::settings};
use f4_forms::{Forms, weather::Weather};
use glam::Vec2;

use super::{Course, part};

settings! {
    /// How uneven wind is.
    pub struct WindSettings {
        /// How often even wind changes.
        lowest_frequency: f32 = Ini("fWindLowestFrequency:Weather", 0.5),
        /// How often uneven wind changes.
        highest_frequency: f32 = Ini("fWindHighestFrequency:Weather", 4.0),
        /// The factor for the weakest moment of uneven wind.
        weakest: f32 = Ini("fWindSpeedLowestLowMultiplier:Weather", 0.0),
        /// The factor for the strongest moment of uneven wind.
        strongest: f32 = Ini("fWindSpeedHighestHighMultiplier:Weather", 1.5),
        /// The speed of wind in rooms.
        room_speed: f32 = Ini("fWindInteriorCellSpeed:Weather", 0.1),
        /// How uneven wind in rooms is.
        room_turbulence: f32 = Ini("fWindInteriorCellTurbulence:Weather", 0.1),
    }
}

/// The wind now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wind {
    /// How fast it is, from 0 to 1.
    pub speed: f32,
    /// How uneven it is, from 0 to 1.
    pub turbulence: f32,
    /// Where it blows, in radians from the east over the north.
    pub angle: f32,
    /// The direction and its range that the angle was chosen from, both in degrees.
    chosen_from: [f32; 2],
}

/// How wind comes and goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gusts {
    /// How often it changes.
    pub frequency: f32,
    /// Its speed in the weakest moment.
    pub weakest: f32,
    /// Its speed in the strongest moment.
    pub strongest: f32,
}

/// The wind before there is any weather.
impl Default for Wind {
    fn default() -> Self {
        Self { speed: 0.0, turbulence: 0.2, angle: 1.0, chosen_from: [0.0; 2] }
    }
}

impl Wind {
    /// The wind in rooms.
    pub fn in_rooms(settings: &WindSettings) -> Self {
        Self { speed: settings.room_speed, turbulence: settings.room_turbulence, angle: 0.0, ..Self::default() }
    }

    /// Follows the weather. The direction changes at once if another weather begins.
    pub fn go_on(&mut self, course: &Course, forms: &Forms, dice: &mut Random) {
        let [Some(weather), before] = course.records(forms) else { return };
        let mix = |value: fn(&Weather) -> u8| match before {
            Some(before) => part(value(weather)) * course.progress + part(value(before)) * (1.0 - course.progress),
            None => part(value(weather)),
        };
        self.speed = mix(|weather| weather.numbers.wind_speed);
        self.turbulence = mix(|weather| weather.numbers.wind_turbulence);
        let direction = part(weather.numbers.wind_direction) * 360.0;
        let range = part(weather.numbers.wind_direction_range) * 180.0;
        if course.is_new() || self.chosen_from != [direction, range] {
            self.chosen_from = [direction, range];
            let angle = (direction + deviation(direction, range * 0.5, dice)).to_radians();
            self.angle = if angle >= TAU {
                angle - TAU
            } else if angle < 0.0 {
                angle + TAU
            } else {
                angle
            };
        }
    }

    /// How it comes and goes.
    pub fn gusts(&self, settings: &WindSettings) -> Gusts {
        let mix = |even: f32, uneven: f32| (1.0 - self.turbulence) * even + self.turbulence * uneven;
        Gusts {
            frequency: mix(settings.lowest_frequency, settings.highest_frequency),
            weakest: mix(1.0, settings.weakest) * self.speed,
            strongest: mix(1.0, settings.strongest) * self.speed,
        }
    }

    /// Where it blows, with the length 1.
    pub fn direction(&self) -> Vec2 {
        Vec2::from_angle(self.angle)
    }
}

/// How far the wind turns away from its usual direction, in degrees: the smallest of four random changes.
fn deviation(direction: f32, most: f32, dice: &mut Random) -> f32 {
    const TRIES: usize = 4;
    if most <= 0.0 {
        return 0.0;
    }
    let mut smallest = most;
    for _ in 0..TRIES {
        let change = dice.between(direction - most, direction + most) - direction;
        if change.abs() < smallest.abs() {
            smallest = change;
        }
    }
    smallest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wind_stays_close_to_its_direction() {
        let mut dice = Random::new(3);
        let changes: Vec<_> = (0..1000).map(|_| deviation(350.0, 40.0, &mut dice)).collect();
        assert!(changes.iter().all(|change| change.abs() <= 40.0));
        // Of four, the smallest one is a fifth of the range on average.
        let average = changes.iter().map(|change| change.abs()).sum::<f32>() / 1000.0;
        assert!((average - 8.0).abs() < 1.0, "{average}");
        assert_eq!(deviation(350.0, 0.0, &mut dice), 0.0);
    }

    #[test]
    fn uneven_wind_has_gusts() {
        let wind = Wind { speed: 0.5, turbulence: 1.0, ..Wind::default() };
        let gusts = wind.gusts(&WindSettings::default());
        assert_eq!(gusts, Gusts { frequency: 4.0, weakest: 0.0, strongest: 0.75 });
    }
}
