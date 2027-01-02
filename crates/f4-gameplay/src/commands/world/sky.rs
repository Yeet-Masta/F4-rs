//! Weather.

use f4_script::console::Call;

use super::{DONE, Given, Running};

/// `SetWeather weather is_forced`. The weather turns into this one. What is forced stays, also in another region.
pub fn change_weather(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let given = Given::to(call);
    if let Some(weather) = given.link(0) {
        game.engine.weather.change_to(weather, given.whole(1, 0) != 0, false, game.engine.calendar.hour);
    }
    DONE
}

/// `ForceWeather weather is_forced`. The weather is this one at once.
pub fn set_weather(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let given = Given::to(call);
    if let Some(weather) = given.link(0) {
        game.engine.weather.set(weather, given.whole(1, 0) != 0, game.engine.calendar.hour);
    }
    DONE
}

/// `ReleaseWeatherOverride`. The region or the climate chooses again, if a weather was forced.
pub fn release_weather(game: &mut Running<'_>) -> Option<f32> {
    game.engine.weather.release();
    DONE
}
