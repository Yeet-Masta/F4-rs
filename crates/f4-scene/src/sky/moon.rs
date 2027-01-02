//! The moons and their phases.

use f4_core::settings::settings;
use f4_forms::weather::SkyColor;
use f4_render::sky_pass::{Kind, Look};
use glam::{Vec3, Vec4};

use super::{Sky, seen::look};

settings! {
    /// When each of the two moons is there, and how large it is.
    ///
    /// The game also has settings for how fast and how high they move and when their shadow fades, which it does not
    /// use.
    pub struct MoonSettings {
        /// How many hours before the sun is there, or after it is gone, the large moon begins to appear.
        masser_start: f32 = Game("fMasserAngleFadeStart", 5.0),
        /// How many hours before the sun is there, or after it is gone, all of the large moon is there.
        masser_end: f32 = Game("fMasserAngleFadeEnd", 10.0),
        /// Half of the sides of the square for the large moon.
        masser_size: i32 = Game("iMasserSize", 94),
        /// The same as for the large moon.
        secunda_start: f32 = Game("fSecundaAngleFadeStart", 5.0),
        /// The same as for the large moon.
        secunda_end: f32 = Game("fSecundaAngleFadeEnd", 10.0),
        /// Half of the sides of the square for the small moon.
        secunda_size: i32 = Game("iSecundaSize", 40),
    }
}

/// Which moon it is. They have the names of those in Skyrim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "these are names")]
pub enum MoonKind {
    Masser,
    Secunda,
}

/// How much of a moon is lit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say all")]
pub enum Phase {
    Full,
    ThreeWaning,
    HalfWaning,
    OneWaning,
    New,
    OneWaxing,
    HalfWaxing,
    ThreeWaxing,
}

/// A moon that one sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moon {
    /// Which one it is.
    pub kind: MoonKind,
    /// How much of it is lit.
    pub phase: Phase,
    /// Where it is, relative to the camera.
    pub place: Vec3,
    /// Half of the sides of the square that it is drawn on.
    pub size: f32,
    /// Its color, and how much of it there is.
    pub color: Vec4,
    /// The color of what hides the stars behind it, and how much of that there is.
    pub shadow: Vec4,
}

impl Phase {
    /// All of them in their order.
    pub const ALL: [Self; 8] = [
        Self::Full,
        Self::ThreeWaning,
        Self::HalfWaning,
        Self::OneWaning,
        Self::New,
        Self::OneWaxing,
        Self::HalfWaxing,
        Self::ThreeWaxing,
    ];
}

impl MoonKind {
    /// Both of them.
    pub const ALL: [Self; 2] = [Self::Masser, Self::Secunda];

    /// The file of its texture in a phase. Two of them are missing in Fallout 4, and then there is no moon.
    pub fn texture(self, phase: Phase) -> String {
        let moon = match self {
            Self::Masser => "Masser",
            Self::Secunda => "Secunda",
        };
        let phase = match phase {
            Phase::Full => "full",
            Phase::ThreeWaning => "three_wan",
            Phase::HalfWaning => "half_wan",
            Phase::OneWaning => "one_wan",
            Phase::New => "new",
            Phase::OneWaxing => "one_wax",
            Phase::HalfWaxing => "half_wax",
            Phase::ThreeWaxing => "three_wax",
        };
        format!(r"Sky\{moon}_{phase}.dds")
    }
}

impl Moon {
    /// Its look. The original also has a shadow behind it, whose texture is missing in Fallout 4.
    pub fn look(&self, strength: f32) -> Option<Look> {
        // It has the shader of the sun.
        look(Kind::Sun, self.color, strength)
    }
}

impl Sky<'_> {
    /// The phase of the moons when so many days are over. Climates without a length for it always have the first one.
    pub fn phase(&self, days: u32) -> Phase {
        const LENGTH: u8 = 0x3f;
        let length = u32::from(self.climate.moons & LENGTH);
        let number = days.checked_div(length).unwrap_or(0) as usize % Phase::ALL.len();
        Phase::ALL[number]
    }

    /// The moons that one sees when so many days are over.
    pub fn moons(&self, days: u32, settings: &MoonSettings) -> Vec<Moon> {
        const MASSER: u8 = 0x80;
        const SECUNDA: u8 = 0x40;
        let &MoonSettings { masser_start, masser_end, masser_size, secunda_start, secunda_end, secunda_size } =
            settings;
        let moons = [
            (MASSER, MoonKind::Masser, [masser_start, masser_end], masser_size),
            (SECUNDA, MoonKind::Secunda, [secunda_start, secunda_end], secunda_size),
        ];
        let glow = self.color(SkyColor::MoonGlare);
        let is_there = |bit: u8| self.climate.moons & bit != 0 && glow != Vec3::ZERO;
        let moons = moons.into_iter().filter(|(bit, ..)| is_there(*bit));
        let moons = moons.map(|(_, kind, appearing, size)| {
            let visible = self.visible_moon(appearing);
            Moon {
                kind,
                phase: self.phase(days),
                place: self.moon_place(),
                size: size as f32,
                color: glow.extend(visible),
                shadow: self.color(SkyColor::SkyUpper).extend(visible.min(self.visible_stars())),
            }
        });
        moons.filter(|moon| moon.color.w > 0.0).collect()
    }

    /// Where moons are: in the direction of the sun, or in the night where it will be in half a day.
    pub fn moon_place(&self) -> Vec3 {
        const DISTANCE: f32 = 400.0;
        self.sun_place().normalize_or_zero() * DISTANCE
    }

    /// How much of a moon one sees that begins to appear, and is there, so many hours from the sun.
    fn visible_moon(&self, [start, end]: [f32; 2]) -> f32 {
        let day = self.sun_time();
        let since = |from: f32, to: f32| ((self.hour - from) / (to - from)).clamp(0.0, 1.0);
        if self.hour >= day.end + start {
            since(day.end + start, day.end + end)
        } else if self.hour <= day.begin - start {
            since(day.begin - start, day.begin - end)
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{sky::Climate, weather::Weather};

    use super::*;

    #[test]
    fn moons_change_over_weeks() {
        let weather = Weather::default();
        let phases = |moons| {
            let climate = Climate { moons, ..Climate::default() };
            [0, 2, 3, 23, 24].map(|days| Sky::new(&weather, &climate, 0.0).phase(days))
        };
        // Three days for each phase.
        assert_eq!(phases(3), [Phase::Full, Phase::Full, Phase::ThreeWaning, Phase::ThreeWaxing, Phase::Full]);
        assert_eq!(phases(0x40), [Phase::Full; 5]);
        // 32 days is the longest one that only has one bit.
        assert_eq!(phases(0x20), [Phase::Full; 5]);
    }

    #[test]
    fn moons_are_there_at_night() {
        let weather = Weather::default();
        // The sun is gone at 17 o'clock.
        let climate = Climate { sunrise: [54, 54], sunset: [96, 96], moons: 0x41, ..Climate::default() };
        let seen = |hour| Sky::new(&weather, &climate, hour).moons(0, &MoonSettings::default());
        assert!(seen(12.0).is_empty() && seen(20.0).is_empty());
        let [moon] = seen(23.0)[..] else { panic!("one moon") };
        assert_eq!((moon.kind, moon.size), (MoonKind::Secunda, 40.0));
        assert!((moon.color.w - 0.2).abs() < 1e-5, "{moon:?}");
        assert_eq!(moon.kind.texture(moon.phase), r"Sky\Secunda_full.dds");
    }
}
