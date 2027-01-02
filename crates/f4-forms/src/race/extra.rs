//! Limits for the bones of a race that come from a file of its own instead of a plugin.

use super::BodyShapes;

/// The name of the file with the limits of a race for men or women. `race` is its name in the plugins.
pub fn bone_limits_file(race: &str, is_female: bool) -> String {
    let sex = if is_female { "Female" } else { "Male" };
    format!(r"Meshes\Actors\Character\CharacterAssets\{race}BoneModifiers{sex}.txt")
}

impl BodyShapes {
    /// Takes the limits of a file instead of those that were there. Of several for a bone, the last ones count.
    ///
    /// Without a file, the old ones stay, unless `needs_file`. They also go if nothing says how large the bones are, as in
    /// the original.
    pub fn take_limits(&mut self, file: Option<Vec<(String, [f32; 4])>>, needs_file: bool) {
        if file.is_some() || needs_file || self.scales.is_empty() {
            self.limits.clear();
        }
        for (bone, limits) in file.into_iter().flatten() {
            super::set(&mut self.limits, &bone, limits);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::BodyShapes, bone_limits_file};

    #[test]
    fn the_last_limits_for_a_bone_count() {
        let mut shapes = BodyShapes { scales: vec![("Chest".into(), [[1.0; 3]; 3])], ..BodyShapes::default() };
        shapes.take_limits(Some(vec![("Chest".into(), [1.0; 4]), ("chest".into(), [2.0; 4])]), false);
        shapes.take_limits(None, false);
        assert_eq!(shapes.limits, [("Chest".to_owned(), [2.0; 4])]);
        shapes.take_limits(None, true);
        assert!(shapes.limits.is_empty());
    }

    #[test]
    fn files_are_named_after_the_race_and_the_sex() {
        let name = bone_limits_file("HumanRace", true);
        assert_eq!(name, r"Meshes\Actors\Character\CharacterAssets\HumanRaceBoneModifiersFemale.txt");
    }
}
