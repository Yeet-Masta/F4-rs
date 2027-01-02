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
