//! Questions about weapons and armor, and the bones that armor changes.

use f4_core::name::Name;
use glam::Vec3;

use super::{Armor, ArmorModel, Weapon, WeaponStats};
use crate::Forms;

impl Weapon {
    /// How long the gamepad shakes after a shot, in seconds.
    pub fn rumble_seconds(&self) -> f32 {
        self.shooting.unwrap_or_default().rumble_seconds
    }
}

impl WeaponStats {
    /// Whether an attack with the weapon is only a minor crime.
    pub fn is_minor_crime(&self) -> bool {
        self.flags & Weapon::IS_MINOR_CRIME != 0
    }
}

/// Men or women, who can have other models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sex {
    /// Men.
    Male,
    /// Women.
    Female,
}

impl Armor {
    /// The files of all models that the armor can have on bodies of this sex, or of both. The last ones come first.
    /// The text is empty for a model without a file.
    pub fn model_files<'a>(&self, sex: Option<Sex>, forms: &'a Forms) -> Vec<&'a str> {
        let models = self.worn.iter().filter_map(|worn| Some(&forms.get(worn.model?)?.data));
        let sexes = if let Some(sex) = &sex { std::slice::from_ref(sex) } else { &[Sex::Male, Sex::Female] };
        let mut files: Vec<_> = models.flat_map(|model| sexes.iter().map(|&sex| model.file_for(sex))).collect();
        files.reverse();
        files
    }
}

impl ArmorModel {
    /// The file for bodies of a sex. Women wear what men do if there is nothing for them.
    fn file_for(&self, sex: Sex) -> &str {
        let [men, women] = self.models.each_ref().map(|model| model.model.path.as_deref().unwrap_or_default());
        if sex == Sex::Female && !women.is_empty() { women } else { men }
    }

    /// Takes the changes of bones from the file beside the model of a sex, and says whether there is one.
    ///
    /// `read` gives what [`read_bone_scales`](f4_formats::body::read_bone_scales) finds in a file of the folder
    /// `Meshes`, or nothing if there is no such file or nothing in it. Then the old changes stay, unless they should go.
    pub fn import_bone_scales(
        &mut self,
        sex: Sex,
        clear_if_missing: bool,
        read: impl FnOnce(&str) -> Option<Vec<(Name, Vec3)>>,
    ) -> bool {
        let old = &mut self.bone_scales[sex as usize];
        if clear_if_missing {
            old.clear();
        }
        let Some(model) = self.models[sex as usize].model.path.as_deref().filter(|path| !path.is_empty()) else {
            return false;
        };
        let without_ending = model.rsplit_once('.').map_or(model, |(name, _)| name);
        let Some(new) = read(&format!("{without_ending}.sclp")) else { return false };
        *old = new.into_iter().map(|(bone, scale)| (bone.to_string(), scale.to_array())).collect();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_of_bones_are_beside_the_model() {
        let mut model = ArmorModel::default();
        let read = |_: &str| Some(vec![(Name::new("Spine"), Vec3::splat(2.0))]);
        assert!(!model.import_bone_scales(Sex::Female, true, read));
        model.models[Sex::Female as usize].model.path = Some("Coat\\F.nif".into());
        let found = model.import_bone_scales(Sex::Female, true, |path| {
            assert_eq!(path, "Coat\\F.sclp");
            read(path)
        });
        assert!(found);
        assert_eq!(model.bone_scales[1], [("Spine".into(), [2.0; 3])]);

        // Without a file, the old ones stay if they should.
        assert!(!model.import_bone_scales(Sex::Female, false, |_| None));
        assert_eq!(model.bone_scales[1].len(), 1);
        assert!(!model.import_bone_scales(Sex::Female, true, |_| None));
        assert!(model.bone_scales[1].is_empty());
    }
}
