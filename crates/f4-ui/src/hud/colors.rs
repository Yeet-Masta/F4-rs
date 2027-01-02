//! Which colors the HUD and menus have, by the settings of the player and the game.

use f4_core::settings::settings;

use crate::objects::color::{Color, GameColors, from_bytes};

settings! {
    /// The colors. Red, green and blue are from 0 to 255, but those of power armor from 0 to 1.
    pub struct Palette {
        /// Red of what the player has chosen.
        chosen_red: i32 = Preferences("iHUDColorR:Interface", 18),
        /// Its green.
        chosen_green: i32 = Preferences("iHUDColorG:Interface", 255),
        /// Its blue.
        chosen_blue: i32 = Preferences("iHUDColorB:Interface", 21),
        /// Red of warnings.
        warning_red: i32 = Ini("iHUDColorWarningR:Interface", 238),
        /// Green of warnings.
        warning_green: i32 = Ini("iHUDColorWarningG:Interface", 86),
        /// Blue of warnings.
        warning_blue: i32 = Ini("iHUDColorWarningB:Interface", 55),
        /// Red of the other warnings.
        other_warning_red: i32 = Ini("iHUDColorAltWarningR:Interface", 255),
        /// Green of the other warnings.
        other_warning_green: i32 = Ini("iHUDColorAltWarningG:Interface", 242),
        /// Blue of the other warnings.
        other_warning_blue: i32 = Ini("iHUDColorAltWarningB:Interface", 0),
        /// Red of what one sees in power armor.
        power_armor_red: f32 = Ini("fPAEffectColorR:Pipboy", 1.0),
        /// Green of what one sees in power armor.
        power_armor_green: f32 = Ini("fPAEffectColorG:Pipboy", 0.82),
        /// Blue of what one sees in power armor.
        power_armor_blue: f32 = Ini("fPAEffectColorB:Pipboy", 0.41),
        /// How much darker it is behind something than the thing itself.
        backdrop_dimming: f32 = Ini("fShadedBackgroundDimFactor:Interface", 4.5),
    }

    /// How the HUD is drawn.
    pub struct Look {
        /// How little transparent it is, from 0 to 1. Who draws the HUD multiplies all of it with this.
        opacity: f32 = Preferences("fHUDOpacity", 1.0),
    }
}

impl Palette {
    /// All colors. The HUD has those of power armor while the player wears one.
    ///
    /// Of a setting that does not fit into a byte, the lowest eight bits count, as in the original.
    pub fn colors(&self, wears_power_armor: bool) -> GameColors {
        let whole = |parts: [i32; 3]| from_bytes(parts.map(|part| part.cast_unsigned() as u8));
        let chosen = whole([self.chosen_red, self.chosen_green, self.chosen_blue]);
        let power_armor = [self.power_armor_red, self.power_armor_green, self.power_armor_blue];
        let power_armor = from_bytes(power_armor.map(lowest_byte));
        let hud = if wears_power_armor { power_armor } else { chosen };
        GameColors {
            hud,
            chosen,
            power_armor,
            warning: whole([self.warning_red, self.warning_green, self.warning_blue]),
            other_warning: whole([self.other_warning_red, self.other_warning_green, self.other_warning_blue]),
            hud_background: self.dimmed(hud),
            chosen_background: self.dimmed(chosen),
            power_armor_background: self.dimmed(power_armor),
        }
    }

    fn dimmed(&self, color: Color) -> Color {
        let factor = 1.0 / self.backdrop_dimming;
        color.map(|share| share * factor)
    }
}

/// A share of 255 as a byte. What does not fit loses its upper bits, and what is beyond all whole numbers is 0, as on the
/// processor of the original.
fn lowest_byte(share: f32) -> u8 {
    const TOO_HIGH: f32 = 9_223_372_036_854_775_808.0;
    let number = share * 255.0;
    if (-TOO_HIGH..TOO_HIGH).contains(&number) { number as i64 as u8 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::{Palette, lowest_byte};

    #[test]
    fn the_hud_is_yellow_in_power_armor() {
        let palette = Palette { backdrop_dimming: 2.0, ..Palette::default() };
        let [outside, inside] = [false, true].map(|wears| palette.colors(wears));
        assert_eq!((outside.hud, inside.hud), (outside.chosen, outside.power_armor));
        assert_eq!(inside.hud[0], 1.0);
        assert_eq!(inside.hud_background[0], 0.5);
        assert_eq!(inside.chosen, outside.chosen);
    }

    #[test]
    fn shares_that_are_too_large_lose_their_upper_bits() {
        let shares = [0.5, 1.0, 2.0, -1.0, f32::NAN, f32::INFINITY, 1e30];
        assert_eq!(shares.map(lowest_byte), [127, 255, 254, 1, 0, 0, 0]);
    }
}
