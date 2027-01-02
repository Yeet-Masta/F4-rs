//! Tints on a face: make-up, scars, brows, and the color of the skin.

use f4_forms::{
    person::{Tint, TintLook},
    race::{TintChoice, TintFiles, TintGroup},
};

use super::choices::{Choices, flag};

/// How a strength in percent is counted in the menu.
const PERCENT: f32 = 0.01;

/// The color of a tint.
pub(super) type Color = [u8; 4];

impl Choices {
    /// The colors of a tint that can be chosen, each with its strength and its number. Nothing for what has no colors.
    pub(super) fn colors_of<'a>(
        &'a self,
        tint: &'a TintChoice,
    ) -> Option<impl ExactSizeIterator<Item = (Option<Color>, f32, u16)> + 'a> {
        let TintFiles::Palette { colors, .. } = &tint.look else { return None };
        let of = |color: &f4_forms::race::TintColor| {
            let look = color.color.and_then(|link| self.color(link)).map(|color| color.value.1);
            (look, color.strength, color.id)
        };
        Some(colors.iter().map(of))
    }

    /// The color of a tint that is chosen first. White if there is none.
    pub(super) fn first_color(&self, tint: &TintChoice) -> Color {
        /// What the original has for no color, as a number without a fourth byte.
        const WHITE: Color = [255, 255, 255, 0];

        let first = first_place(tint);
        let color = self.colors_of(tint).and_then(|mut colors| colors.nth(first?));
        color.and_then(|(color, ..)| color).unwrap_or(WHITE)
    }

    /// The tint of the race with a number.
    fn tint(&self, id: u16) -> Option<&TintChoice> {
        self.head.tints.iter().flat_map(|group| &group.choices).find(|tint| tint.id == id)
    }

    /// Gives a face a tint, by its number in the race, with a strength from 0 to 1. What is as it is without the tint is
    /// not kept.
    ///
    /// Of the strength, whole percents are left. Without a color, that of a tint with colors becomes no color at all.
    pub(super) fn set_tint(&self, tints: &mut Vec<Tint>, id: u16, strength: f32, color: Option<Color>) {
        /// What the original has for no color, which is white with a full fourth byte.
        const NO_COLOR: Color = [255; 4];
        /// The number of a color that the race does not have.
        const NO_NUMBER: u16 = u16::MAX;

        let Some(tint) = self.tint(id) else { return };
        let place = tints.iter().position(|tint| tint.id == id);
        let color = color.unwrap_or(NO_COLOR);
        let has_usual_color = self.colors_of(tint).is_none() || strength <= 0.0 || color == self.first_color(tint);
        if strength == usual_strength(tint) && has_usual_color {
            if let Some(place) = place {
                tints.remove(place);
            }
            return;
        }

        let strength = match tint.flags & flag::IS_ALL_OR_NOTHING {
            0 => strength,
            _ if strength > 0.0 => 1.0,
            _ => 0.0,
        };
        let look = match self.colors_of(tint) {
            Some(mut colors) => {
                let number = colors.find(|(other, ..)| *other == Some(color)).map_or(NO_NUMBER, |(.., id)| id);
                TintLook::Palette(color, number)
            }
            None if matches!(tint.look, TintFiles::Mask { .. }) => TintLook::Mask,
            None => TintLook::Textures,
        };
        let new = Tint { id, strength: in_percent(strength), look };
        match place {
            Some(place) => tints[place] = new,
            None => tints.insert(place_among(&self.head.tints, tints, id), new),
        }
    }
}

/// The place of a color that is chosen first.
pub(super) fn first_place(tint: &TintChoice) -> Option<usize> {
    match tint.look {
        TintFiles::Palette { first, .. } => usize::try_from(first).ok(),
        TintFiles::Mask { .. } | TintFiles::Textures { .. } => None,
    }
}

/// How strong a tint is on a face that does not say anything about it.
pub(super) fn usual_strength(tint: &TintChoice) -> f32 {
    match &tint.look {
        TintFiles::Mask { .. } => 0.0,
        TintFiles::Palette { colors, .. } => {
            first_place(tint).and_then(|place| colors.get(place)).map_or(0.0, |color| color.strength)
        }
        TintFiles::Textures { strength, .. } => *strength,
    }
}

/// How strong a tint of a face is, from 0 to 1.
pub(super) fn strength(tint: &Tint) -> f32 {
    f32::from(tint.strength) * PERCENT
}

/// A strength in whole percents. Of a number that is too high, the lowest byte is left, or 0 if an `i32` cannot hold it.
fn in_percent(strength: f32) -> u8 {
    const TOO_HIGH: f32 = 2_147_483_648.0;
    let percents = strength * 100.0;
    if (-TOO_HIGH..TOO_HIGH).contains(&percents) { percents as i32 as u8 } else { 0 }
}

/// The color that a tint of a face has, if it can have one.
pub(super) fn color(tint: &Tint) -> Option<Color> {
    match tint.look {
        TintLook::Palette(color, _) => Some(color),
        TintLook::Mask | TintLook::Textures => None,
    }
}

/// Where a new tint goes among those of a face: they are in the order of the race.
fn place_among(groups: &[TintGroup], tints: &[Tint], id: u16) -> usize {
    let mut place = 0;
    for choice in groups.iter().flat_map(|group| &group.choices) {
        if choice.id == id {
            return place;
        }
        if tints.get(place).is_some_and(|tint| tint.id == choice.id) {
            place += 1;
        }
    }
    tints.len()
}
