//! Containers that glow because something is in them that the player looks for, for who has the perk for that.

use f4_core::settings::settings;
use f4_world::ReferenceKey;

settings! {
    /// When containers glow.
    pub struct RadarSettings {
        /// How much farther away than the perk reaches something is looked at closely, in game units.
        margin: f32 = Game("fPerkComponentRadarCheckDistance", 192.0),
        /// How much farther away something has to be before it glows no more, in game units.
        leaving: f32 = Game("fPerkComponentRadarDeactivateDistance", 96.0),
        /// How much the colors burst while something glows.
        burst: f32 = Game("fPerkComponentRadarVATSBurstAmount", -1.5),
        /// How bright everything else is meanwhile.
        brightness: f32 = Game("fPerkComponentRadarVATSBrightness", 0.33),
    }
}

impl RadarSettings {
    /// Whether something is near enough to glow, for a perk that reaches so far in game units.
    ///
    /// `places` is the square of its distance to the player, and `surfaces` gives that from one surface to the other, as
    /// the boxes around both say. This only has to be worked out if the places are near enough.
    pub fn reaches(&self, reach: f32, places: f32, glows: bool, surfaces: impl FnOnce() -> f32) -> bool {
        let square = |distance: f32| distance * distance;
        let limit = if glows { self.leaving + reach } else { reach };
        places < square(self.margin + reach) && square(limit) > surfaces()
    }
}

/// How the picture looks while something glows, or [as always](Self::default).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// See [`RadarSettings::burst`].
    pub burst: f32,
    /// See [`RadarSettings::brightness`].
    pub brightness: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self { burst: 0.0, brightness: 1.0 }
    }
}

/// What changed about what glows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    /// What begins to glow.
    pub began: Vec<ReferenceKey>,
    /// What glows no more.
    pub ended: Vec<ReferenceKey>,
    /// How the picture looks from now on, if another number of things glows than before.
    pub look: Option<Look>,
}

/// What glows for the player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Radar {
    glowing: Vec<ReferenceKey>,
}

impl Radar {
    /// Whether something glows.
    pub fn has(&self, container: ReferenceKey) -> bool {
        self.glowing.contains(&container)
    }

    /// Takes over what is [near enough](RadarSettings::reaches) now and has something that the player
    /// [looks for](crate::crafting::tags::Tags::marks).
    ///
    /// Nothing glows in V.A.T.S., in a workshop, and while the menu of a workbench is open. Give nothing then.
    pub fn update(&mut self, found: &[ReferenceKey], settings: &RadarSettings) -> Changes {
        let mut began: Vec<ReferenceKey> = Vec::new();
        for &container in found {
            if !self.has(container) && !began.contains(&container) {
                began.push(container);
            }
        }
        let count = self.glowing.len();
        let ended: Vec<_> = self.glowing.extract_if(.., |container| !found.contains(container)).collect();
        self.glowing.extend(&began);
        let look = (self.glowing.len() != count).then(|| {
            if self.glowing.is_empty() {
                Look::default()
            } else {
                Look { burst: settings.burst, brightness: settings.brightness }
            }
        });
        Changes { began, ended, look }
    }
}

#[cfg(test)]
mod tests {
    use f4_world::ReferenceKey;
    use slotmap::KeyData;

    use super::{Changes, Look, Radar, RadarSettings};

    #[test]
    fn what_is_no_longer_found_glows_no_more() {
        let [first, second, third] = [1, 2, 3].map(|place| ReferenceKey::from(KeyData::from_ffi(1 << 32 | place)));
        let settings = RadarSettings::default();
        let dark = Look { burst: -1.5, brightness: 0.33 };
        let mut radar = Radar::default();
        // A reference can be found twice, once among those that are always there.
        let changes = radar.update(&[first, second, first], &settings);
        assert_eq!(changes, Changes { began: vec![first, second], ended: vec![], look: Some(dark) });
        // As many as before glow, so the picture stays as it is.
        let changes = radar.update(&[second, third], &settings);
        assert_eq!(changes, Changes { began: vec![third], ended: vec![first], look: None });
        let changes = radar.update(&[], &settings);
        assert_eq!(changes, Changes { began: vec![], ended: vec![second, third], look: Some(Look::default()) });
        assert!(!radar.has(second));
    }
}
