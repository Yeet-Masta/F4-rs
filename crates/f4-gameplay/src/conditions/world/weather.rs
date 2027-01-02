//! Questions about rain, snow and wind.

use f4_ai::conditions::{ParameterKind::Form, Question};
use f4_forms::{
    Link,
    weather::{Weather, WeatherNumbers},
};

use super::{Function, any, form, means, objects::Objects, one};

/// What these questions have to know.
pub trait Sky: Objects {
    /// The weather now, or the one that comes.
    fn weather(&self) -> Option<Link<Weather>>;

    /// The weather before, while it goes away.
    fn weather_before(&self) -> Option<Link<Weather>>;

    /// How much of the weather now is there already, from 0 to 1.
    fn transition(&self) -> f32;

    /// The numbers of a weather, as its record has them.
    fn numbers(&self, weather: Link<Weather>) -> WeatherNumbers;

    /// How strong the wind is. Nothing while there is no sky.
    fn wind_speed(&self) -> Option<f32>;
}

/// What a kind of weather is like: bits of [`WeatherNumbers::flags`].
mod kinds {
    pub const PLEASANT: u8 = 1;
    pub const CLOUDY: u8 = 1 << 1;
    pub const RAINY: u8 = 1 << 2;
    pub const SNOW: u8 = 1 << 3;
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Sky>(id: u16) -> Option<Function<W>> {
    Some(match id {
        62 => Function::<W>::whether_asked("IsRaining", |world, _| falls(world, kinds::RAINY)).without_subject(),
        75 => Function::<W>::whether_asked("IsSnowing", |world, _| falls(world, kinds::SNOW)).without_subject(),
        147 => Function::<W>::special("GetWindSpeed", |world, _| world.wind_speed()).without_subject(),
        148 => Function::<W>::asked("GetCurrentWeatherPercent", |world, _| world.transition()).without_subject(),
        149 => Function::<W>::whether_asked("GetIsCurrentWeather", is_weather_now).with(one(Form)).without_subject(),
        266 => Function::<W>::asked("IsPleasant", |world, _| share(world, kinds::PLEASANT)).without_subject(),
        267 => Function::<W>::asked("IsCloudy", |world, _| share(world, kinds::CLOUDY)).without_subject(),
        _ => return None,
    })
}

/// The numbers of a weather, if it is of a kind.
fn of_kind(world: &impl Sky, weather: Option<Link<Weather>>, kind: u8) -> Option<WeatherNumbers> {
    weather.map(|weather| world.numbers(weather)).filter(|numbers| numbers.flags & kind != 0)
}

/// Whether rain or snow falls. It begins some time after the weather came, and ends some time after it went, as the
/// records say.
fn falls(world: &impl Sky, kind: u8) -> bool {
    /// A little less than the record says, so that all of a transition is enough.
    const SCALE: f32 = 0.999;
    const SLACK: f32 = 0.001;

    let part = |number: u8| f32::from(number) * (1.0 / 255.0) * SCALE;
    let transition = world.transition();
    of_kind(world, world.weather(), kind).is_some_and(|now| part(now.precipitation[0]) < transition)
        || of_kind(world, world.weather_before(), kind)
            .is_some_and(|before| part(before.precipitation[1]) + SLACK > transition)
}

/// How much of the weather is of a kind, from 0 to 1.
fn share(world: &impl Sky, kind: u8) -> f32 {
    let transition = world.transition();
    let now = of_kind(world, world.weather(), kind).map_or(0.0, |_| transition);
    let before = of_kind(world, world.weather_before(), kind).map_or(0.0, |_| 1.0 - transition);
    now + before
}

fn is_weather_now(world: &impl Sky, question: &Question<'_>) -> bool {
    form(question, 0).zip(world.weather()).is_some_and(|(named, weather)| means(world, named, any(weather)))
}
