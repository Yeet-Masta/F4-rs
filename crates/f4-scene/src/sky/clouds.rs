//! Clouds, which move and change with the weather.

use f4_forms::{
    light::Color,
    weather::{CloudLayer, Weather},
};
use f4_render::sky_pass::{Kind, Look};
use glam::Vec2;

use super::{Sky, seen::look};

/// How many layers of clouds there can be.
const LAYERS: usize = 32;

/// How far each layer of clouds has moved. It goes on with the same clouds if another weather begins.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drift([Vec2; LAYERS]);

impl Drift {
    /// Lets clouds move for so many seconds.
    pub fn go_on(&mut self, sky: &Sky<'_>, seconds: f32) {
        const SPEED: f32 = 0.1;
        for (layer, offset) in self.0.iter_mut().enumerate() {
            let speed = |weather: &Weather| Vec2::from(drawn_as(weather, layer).speed.map(speed));
            *offset += sky.weathers().map(|(weather, part)| speed(weather) * part).sum::<Vec2>() * (seconds * SPEED);
        }
    }

    /// How far a layer has moved.
    pub fn offset(&self, layer: usize) -> Vec2 {
        self.0.get(layer).copied().unwrap_or_default()
    }
}

/// How fast clouds move along an axis. The number is 127 if they do not.
fn speed(number: u8) -> f32 {
    const MOST: f32 = 0.1;
    f32::from(number) / 254.0 * (MOST * 2.0) - MOST
}

/// The layer that a layer moves and looks like: those after the last one of a weather are like the first.
///
/// The original has colors for weathers without any layer, but there are none.
fn drawn_as(weather: &Weather, layer: usize) -> &CloudLayer {
    &weather.clouds[if layer < weather.cloud_count as usize { layer } else { 0 }]
}

/// The texture of a layer of clouds, if a weather has it.
fn texture(weather: &Weather, layer: usize) -> Option<&str> {
    let texture = weather.clouds.get(layer)?.texture.as_deref()?;
    (weather.hidden_clouds >> layer & 1 == 0).then_some(texture)
}

/// The textures of all layers of clouds that a weather has.
pub fn textures(weather: &Weather) -> impl Iterator<Item = &str> {
    (0..LAYERS).filter_map(|layer| texture(weather, layer))
}

impl<'a> Sky<'a> {
    /// The textures and looks of a layer of clouds, as far as the weathers have it.
    ///
    /// While the weather changes, the original mixes both textures. Here they lie over each other.
    pub fn clouds(&self, layer: usize, drift: &Drift, strength: f32) -> Vec<(&'a str, Look)> {
        let color = self.mixed_color(|weather, time| self.cloud_color(weather, layer, time));
        let color = if layer == 0 { self.lit_up(color, self.flash.clouds) } else { color };
        let alpha = self.number(|weather, time| drawn_as(weather, layer).alphas[time]);
        let mut clouds: Vec<(&str, f32)> = Vec::new();
        for (weather, part) in self.weathers() {
            let Some(texture) = texture(weather, layer) else { continue };
            match clouds.iter_mut().find(|(known, _)| *known == texture) {
                Some((_, known)) => *known += part,
                None => clouds.push((texture, part)),
            }
        }
        let look = |part| {
            Some(Look { offset: drift.offset(layer), ..look(Kind::Clouds, color.extend(alpha * part), strength)? })
        };
        clouds.into_iter().filter_map(|(texture, part)| Some((texture, look(part)?))).collect()
    }

    /// The color of a layer of clouds of one weather. One without any has that of the other weather.
    fn cloud_color(&self, weather: &Weather, layer: usize, time: usize) -> Color {
        const NONE: Color = [0; 4];
        let of = |weather| drawn_as(weather, layer).colors[time];
        let other = self.weathers().map(|(weather, _)| of(weather)).find(|&color| color != NONE);
        match of(weather) {
            NONE => other.unwrap_or(NONE),
            own => own,
        }
    }
}
