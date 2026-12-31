//! What is above the ground.

use std::cmp::Reverse;

use f4_formats::plugin::Tag;

use crate::{Any, FormType, Link, global::Global, record::Field};

/// The weathers, the sun and the times of day of a world.
#[derive(Clone, Debug, PartialEq)]
pub struct Climate {
    /// Its weathers, the likeliest first.
    pub weathers: Vec<ClimateWeather>,
    /// The model of the sky at night.
    pub night_sky: Option<String>,
    /// The picture of the sun.
    pub sun: Option<String>,
    /// The picture of the light around the sun.
    pub sun_glare: Option<String>,
    /// When the sun begins to rise, and when it has risen, in 10 minutes since midnight.
    pub sunrise: [u8; 2],
    /// When the sun begins to set, and when it has set, in 10 minutes since midnight.
    pub sunset: [u8; 2],
    /// How often the weather changes.
    pub volatility: u8,
    /// The two highest bits say which moons there are, the others how many days they need for each of their phases.
    pub moons: u8,
}

/// A weather of a [`Climate`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClimateWeather {
    /// The weather.
    pub weather: Link<Any>,
    /// How likely it is.
    pub chance: u32,
    /// What has the chance instead.
    pub chance_from: Option<Link<Global>>,
}

impl Default for Climate {
    fn default() -> Self {
        Self {
            weathers: Vec::new(),
            night_sky: None,
            sun: None,
            sun_glare: None,
            sunrise: [0; 2],
            sunset: [0; 2],
            volatility: 0,
            moons: 3,
        }
    }
}

impl FormType for Climate {
    const TAG: Tag = Tag(*b"CLMT");

    fn again(&self) -> Self {
        self.clone()
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"WLST" if field.left() >= 12 => {
                self.weathers.clear();
                while field.left() >= 12 {
                    let weather = field.link();
                    let (chance, chance_from) = (field.number().unwrap_or(0), field.link());
                    self.weathers.extend(weather.map(|weather| ClimateWeather { weather, chance, chance_from }));
                }
                // With more than ten weathers, the original may have those with the same chance in another order.
                self.weathers.reverse();
                self.weathers.sort_by_key(|weather| Reverse(weather.chance));
            }
            b"FNAM" => self.sun = Some(field.text()),
            b"GNAM" => self.sun_glare = Some(field.text()),
            b"MODL" => self.night_sky = Some(field.text()),
            // The original does not read the files of the model.
            b"MODT" => field.skip(),
            b"TNAM" => {
                field.set_all(&mut self.sunrise);
                field.set_all(&mut self.sunset);
                field.set(&mut self.volatility);
                field.set(&mut self.moons);
            }
            _ => {}
        }
    }
}
