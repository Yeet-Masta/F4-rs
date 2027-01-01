//! What one sees in the sky. All places are relative to the camera, which the sky moves with.

use std::f32::consts::TAU;

use f4_forms::weather::{CloudLayer, SkyColor};
use f4_render::sky_pass::{Kind, Look};
use glam::{Mat3, Vec2, Vec3, Vec4};

use super::Sky;

/// How many hours a day has.
const DAY: f32 = 24.0;

impl<'a> Sky<'a> {
    /// The look of the sky itself, from its horizon up. `strength` is a factor for its brightness.
    pub fn dome(&self, strength: f32) -> Look {
        let colors = [SkyColor::Horizon, SkyColor::SkyLower, SkyColor::SkyUpper];
        let colors = colors.map(|which| self.color(which).extend(1.0));
        Look { kind: Kind::Dome, colors, offset: Vec2::ZERO, image_strength: strength }
    }

    /// The look of the sun, if it is there.
    pub fn disc(&self, strength: f32) -> Option<Look> {
        look(Kind::Sun, self.color(SkyColor::Sun).extend(self.visible_sun()), strength)
    }

    /// The look of the light around the sun, if it is there.
    pub fn glare(&self) -> Option<Look> {
        let strength = f32::from(self.weather.numbers.sun_glare) / 255.0;
        look(Kind::Glare, self.color(SkyColor::SunGlare).extend(self.visible_sun() * strength), 0.0)
    }

    /// Where the sun is.
    pub fn sun_place(&self) -> Vec3 {
        /// How far in the east and in the north it is at most.
        const EXTREME: [f32; 2] = [400.0, 25.0];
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
        Vec3::new(place * east, north, east - (place * east).abs())
    }

    /// The look of the stars, if there are any.
    pub fn stars(&self, strength: f32) -> Option<Look> {
        let [sunrise, sunset] = self.twilights();
        let [gone, back] = [sunrise, sunset].map(|twilight| twilight.end - (twilight.end - twilight.begin) * 0.5);
        let visible = if sunrise.begin < self.hour && self.hour < gone {
            (gone - self.hour) / (gone - sunrise.begin)
        } else if gone <= self.hour && self.hour <= back {
            0.0
        } else if back < self.hour && self.hour < sunset.end {
            (self.hour - back) / (sunset.end - back)
        } else {
            1.0
        };
        let color = self.color(SkyColor::Stars);
        look(Kind::Stars, color.extend(visible), strength).filter(|_| color != Vec3::ZERO)
    }

    /// How the stars are turned when so many days are over.
    pub fn stars_turn(&self, days: u32) -> Mat3 {
        /// They take so many days to turn once.
        const TURN: f32 = 4.0;
        Mat3::from_rotation_z(-((self.hour / DAY + days as f32) % TURN * TAU / TURN))
    }

    /// The texture of a layer of clouds, if this weather has it.
    pub fn cloud_texture(&self, layer: usize) -> Option<&'a str> {
        let texture = self.weather.clouds.get(layer)?.texture.as_deref()?;
        (self.weather.hidden_clouds >> layer & 1 == 0).then_some(texture)
    }

    /// The texture and the look of a layer of clouds, if this weather has it. Clouds move as long as the game runs.
    pub fn clouds(&self, layer: usize, seconds: f32, strength: f32) -> Option<(&'a str, Look)> {
        const SPEED: f32 = 0.1;
        let texture = self.cloud_texture(layer)?;
        // Layers after the last one of the weather look like the first. The game has colors for weathers without any
        // layer, but there are none.
        let source = if layer < self.weather.cloud_count as usize { layer } else { 0 };
        let CloudLayer { speed, colors, alphas, .. } = &self.weather.clouds[source];
        let color = self.mixed_color(colors).extend(self.number(alphas));
        let speed = Vec2::from(speed.map(cloud_speed));
        let look = Look { offset: speed * (seconds * SPEED), ..look(Kind::Clouds, color, strength)? };
        Some((texture, look))
    }
}

/// How fast clouds move along an axis. The number is 127 if they do not.
fn cloud_speed(number: u8) -> f32 {
    const MOST: f32 = 0.1;
    f32::from(number) / 254.0 * (MOST * 2.0) - MOST
}

/// How something with one color looks, if one can see it at all.
fn look(kind: Kind, color: Vec4, strength: f32) -> Option<Look> {
    let colors = [color, Vec4::ZERO, Vec4::ZERO];
    (color.w > 0.0).then_some(Look { kind, colors, offset: Vec2::ZERO, image_strength: strength })
}
