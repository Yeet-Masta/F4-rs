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
pub fn apply_change(positions: &mut [Vec3], file: &FaceShape, name: Name, strength: f32) {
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

#[cfg(test)]
mod tests {
    use f4_forms::race::{Head, ShapeChoice, ShapeGroup};

    use super::*;

    #[test]
    fn numbers_stand_for_choices_and_sliders() {
        let choice = ShapeChoice { id: 7, title: String::new(), shape: "Nose".into(), textures: None, is_playable: 1 };
        let group = ShapeGroup { name: String::new(), choices: vec![choice], sliders: Vec::new(), mask: u16::MAX };
        let mut race = Form::<Race> { name: Some(Name::new("Human")), ..Form::default() };
        // People can have what their race has for the other sex.
        race.data.heads[1] = Head { shapes: vec![group], ..Head::default() };
        let names = |names: [&str; 2]| names.map(str::to_owned);
        race.data.sliders = vec![(8, names(["Thin", "Fat"])), (9, names(["", "Up"])), (10, names(["", ""]))];
        let mut person = Person::default();
        person.looks.face_shapes = vec![(7, 0.5), (8, -0.25), (8, 0.75), (9, -1.0), (10, 1.0), (11, 1.0)];
        let changes = changes(&person, &race, true);
        let expected = [("HumanFemale", 1.0), ("Nose", 0.5), ("Thin", 0.25), ("Fat", 0.75), ("Up", 1.0)];
        assert_eq!(changes, expected.map(|(name, strength)| (Name::new(name), strength)));
    }

    /// A file with a change that moves corners by these parts of a hundredth to the right.
    fn file(offsets: &[i16]) -> FaceShape {
        let offsets = offsets.iter().map(|&x| [x, 0, 0]).collect::<Vec<_>>();
        FaceShape {
            vertices: vec![Vec3::ZERO; offsets.len()],
            triangles: Vec::new(),
            texture_points: Vec::new(),
            texture_triangles: Vec::new(),
            morphs: vec![FaceMorph { name: "Nose".into(), scale: 1.0 / 128.0, offsets }],
        }
    }

    fn moved(offsets: &[i16], corners: usize, strength: f32) -> Vec<f32> {
        let mut positions = vec![Vec3::ZERO; corners];
        apply_change(&mut positions, &file(offsets), Name::new("nose"), strength);
        positions.iter().map(|position| position.x).collect()
    }

    #[test]
    fn small_changes_are_left_out_in_fours() {
        // 1 is less than a hundredth here, and 2 is more.
        assert_eq!(
            moved(&[1, 1, 1, 1, 1, 2, 1, 1, 1], 9, 0.5),
            [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 1.0, 1.0, 1.0].map(|x| x / 256.0)
        );
    }

    #[test]
    fn changes_need_a_strength_that_makes_sense() {
        assert_eq!(moved(&[128; 2], 1, -1.0), [-1.0]);
        assert_eq!(moved(&[128; 2], 3, 1.0), [1.0, 1.0, 0.0]);
        for strength in [1.5, -1.5, f32::NAN] {
            assert_eq!(moved(&[128; 2], 2, strength), [0.0; 2]);
        }
    }
}
