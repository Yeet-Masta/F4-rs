//! What people change about the shape of a face.

use f4_core::name::Name;
use f4_formats::face::{FaceMorph, FaceShape};
use f4_forms::{Form, person::Person, race::Race};
use glam::Vec3;

/// The names of the changes that somebody has, with their strengths.
///
/// A person has numbers, which stand for a choice of the race, such as one of several noses, or for a slider between two
/// opposites. All of a race and sex can have one change more, which is the first.
pub(super) fn changes(person: &Person, race: &Form<Race>, is_woman: bool) -> Vec<(Name, f32)> {
    let sex = if is_woman { "Female" } else { "Male" };
    let of_race = race.name.map(|race| (Name::new(&format!("{race}{sex}")), 1.0));
    let own = person.looks.face_shapes.iter().filter_map(|&(number, strength)| change(&race.data, number, strength));
    of_race.into_iter().chain(own).collect()
}

/// The change that a number stands for, if the race has it.
fn change(race: &Race, number: u32, strength: f32) -> Option<(Name, f32)> {
    let mut choices = race.heads.iter().flat_map(|head| &head.shapes).flat_map(|group| &group.choices);
    if let Some(choice) = choices.find(|choice| choice.id == number) {
        return Some((Name::new(&choice.shape), strength));
    }
    let (_, [below, above]) = race.sliders.iter().find(|(other, _)| *other == number)?;
    let (wanted, other) = if strength >= 0.0 { (above, below) } else { (below, above) };
    let name = if wanted.is_empty() { other } else { wanted };
    (!name.is_empty()).then(|| (Name::new(name), strength.abs()))
}

/// Moves the corners of a shape as a change with this name says, if the file has one.
///
/// Changes that are stronger than 1, or are not numbers, do nothing.
pub(super) fn apply(positions: &mut [Vec3], file: &FaceShape, (name, strength): (Name, f32)) {
    /// The original leaves out four corners in a row if none of them would move so far along an axis, at full strength.
    const LEAST: f32 = 0.01;
    /// How many corners it looks at together.
    const TOGETHER: usize = 4;
    let Some(morph) = file.morphs.iter().find(|morph| Name::new(&morph.name) == name) else { return };
    let FaceMorph { scale, offsets, .. } = morph;
    if !(-1.0..=1.0).contains(&strength) {
        return;
    }
    let count = offsets.len().min(positions.len());
    let moves = |offset: &[i16; 3]| offset.iter().any(|&part| (f32::from(part) * scale).abs() >= LEAST);
    let blocks = positions[..count].chunks_mut(TOGETHER).zip(offsets[..count].chunks(TOGETHER));
    let factor = strength * scale;
    for (positions, offsets) in blocks {
        // The last corners, if there are fewer than four, always count.
        if offsets.len() == TOGETHER && !offsets.iter().any(moves) {
            continue;
        }
        for (position, offset) in positions.iter_mut().zip(offsets) {
            *position += Vec3::from_array(offset.map(f32::from)) * factor;
        }
    }
}
