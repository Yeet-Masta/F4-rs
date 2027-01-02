//! What one sees in the sky. All places are relative to the camera, which the sky moves with.

use std::f32::consts::TAU;

use f4_forms::weather::SkyColor;
use f4_render::sky_pass::{Kind, Look};
use glam::{Mat3, Vec2, Vec3, Vec4};

use super::{Exposure, Sky};

/// How many hours a day has.
pub(super) const DAY: f32 = 24.0;

impl Sky<'_> {
    /// The look of the sky itself, from its horizon up. `strength` is a factor for its brightness.
    pub fn dome(&self, strength: f32) -> Look {
        let colors = [SkyColor::Horizon, SkyColor::SkyLower, SkyColor::SkyUpper];
        let colors = colors.map(|which| self.color(which).extend(1.0));
        Look { kind: Kind::Dome, colors, offset: Vec2::ZERO, image_strength: strength }
    }

    /// The look of the sun, if it is there.
    pub fn disc(&self, strength: f32) -> Option<Look> {
        look(Kind::Sun, self.color(SkyColor::Sun).extend(self.disc_alpha()), strength)
    }

    /// The look of the light around the sun, if it is there.
    pub fn glare(&self) -> Option<Look> {
        let strength: f32 =
            self.weathers().map(|(weather, part)| f32::from(weather.numbers.sun_glare) / 255.0 * part).sum();
        look(Kind::Glare, self.color(SkyColor::SunGlare).extend(self.disc_alpha() * strength), 0.0)
    }

    /// How much of the sun one sees. There is none in the sky over a room.
    fn disc_alpha(&self) -> f32 {
        if self.exposure == Exposure::Open { self.visible_sun() } else { 0.0 }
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
        let color = self.color(SkyColor::Stars);
        look(Kind::Stars, color.extend(self.visible_stars()), strength).filter(|_| color != Vec3::ZERO)
    }

    /// How much one sees of the stars, from 0 at day to 1 at night.
    pub(super) fn visible_stars(&self) -> f32 {
        let [sunrise, sunset] = self.twilights();
        let [gone, back] = [sunrise, sunset].map(|twilight| twilight.end - (twilight.end - twilight.begin) * 0.5);
        if sunrise.begin < self.hour && self.hour < gone {
            (gone - self.hour) / (gone - sunrise.begin)
        } else if gone <= self.hour && self.hour <= back {
            0.0
        } else if back < self.hour && self.hour < sunset.end {
            (self.hour - back) / (sunset.end - back)
        } else {
            1.0
        }
    }

    /// How the stars are turned when so many days are over.
    pub fn stars_turn(&self, days: u32) -> Mat3 {
        /// They take so many days to turn once.
        const TURN: f32 = 4.0;
        Mat3::from_rotation_z(-((self.hour / DAY + days as f32) % TURN * TAU / TURN))
    }
}

/// How something with one color looks, if one can see it at all.
pub(super) fn look(kind: Kind, color: Vec4, strength: f32) -> Option<Look> {
    let colors = [color, Vec4::ZERO, Vec4::ZERO];
    (color.w > 0.0).then_some(Look { kind, colors, offset: Vec2::ZERO, image_strength: strength })
}
