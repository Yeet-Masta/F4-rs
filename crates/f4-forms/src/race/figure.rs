//! The body of a race: its skeletons, its movements, its parts, and what it can hold.

use crate::{
    Form, Forms, Link,
    body::BodyParts,
    combat::EquipSlot,
    equipment::WeaponKind,
    race::{Race, RaceNumbers, existing},
};

impl RaceNumbers {
    /// The flag of races that the player can choose.
    pub const IS_PLAYABLE: u32 = 1 << 0;
    /// The flag of races that never move, such as turrets.
    pub const IS_IMMOBILE: u32 = 1 << 9;
    /// The flag of races that get health back in a fight as fast as otherwise.
    pub const RECOVERS_IN_COMBAT: u32 = 1 << 19;
    /// The flag in `more_flags` of races whose women move as the men do.
    pub const MOVES_ALIKE: u32 = 1 << 9;
}

/// How bones differ for somebody thin, muscular and large, by their names.
pub type BoneScales = [(String, [[f32; 3]; 3])];

impl Race {
    /// Whether the player can choose it.
    pub fn is_playable(&self) -> bool {
        self.numbers.flags & RaceNumbers::IS_PLAYABLE != 0
    }

    /// The file with the skeleton of men (0) or women (1), or that with bones for the face.
    ///
    /// If there is none, it is the usual skeleton of men.
    pub fn skeleton(&self, sex: usize, has_face_bones: bool) -> Option<&str> {
        let files = if has_face_bones { &self.face_skeletons } else { &self.skeletons };
        let own = files.get(sex).and_then(Option::as_deref).filter(|file| !file.is_empty());
        own.or(self.skeletons[0].as_deref())
    }

    /// The folder and the name of the project that says how men (0) or women (1) move, without the end of the file's
    /// name. Both are empty if the race says nothing.
    pub fn project(&self, sex: usize) -> (&str, &str) {
        let moves_alike = self.numbers.more_flags & RaceNumbers::MOVES_ALIKE != 0;
        let model = self.behaviors.get(if moves_alike { 0 } else { sex });
        let path = model.and_then(|model| model.path.as_deref()).unwrap_or_default();
        let (folder, file) = path.rsplit_once(['\\', '/']).unwrap_or(("", path));
        // A file whose name begins with its only dot keeps it.
        let name = file.rfind('.').filter(|dot| *dot > 0).map_or(file, |dot| &file[..dot]);
        (folder, name)
    }

    /// The parts of the body. Nothing if neither the race nor the game has any.
    pub fn parts<'a>(&self, forms: &'a Forms) -> Option<&'a Form<BodyParts>> {
        self.body_part_data.and_then(|parts| forms.get(parts)).or_else(|| BodyParts::usual(forms))
    }

    /// The slots that the race has, each with the name of the bone that holds things.
    pub fn equip_slots(&self, forms: &Forms) -> Vec<(Link<EquipSlot>, &str)> {
        let slots = existing(&self.slots, |(slot, _)| slot.is_some_and(|slot| forms.get(slot).is_some()));
        slots.into_iter().filter_map(|(slot, bone)| Some(((*slot)?, bone.as_str()))).collect()
    }

    /// Whether the race can use weapons of a kind.
    pub fn can_use(&self, kind: WeaponKind) -> bool {
        self.usable_weapons & 1 << kind as u32 != 0
    }

    /// Whether the race can use weapons for hitting, bows or staffs. Fists do not count, and neither do guns.
    pub fn can_use_weapons(&self) -> bool {
        self.can_use_melee_weapons() || [WeaponKind::Bow, WeaponKind::Staff].into_iter().any(|kind| self.can_use(kind))
    }

    /// Whether the race can use any weapon for hitting. Fists do not count.
    pub fn can_use_melee_weapons(&self) -> bool {
        use WeaponKind::{Dagger, Mace, OneHandAxe, OneHandSword, TwoHandAxe, TwoHandSword};

        [OneHandSword, Dagger, OneHandAxe, Mace, TwoHandSword, TwoHandAxe].into_iter().any(|kind| self.can_use(kind))
    }

    /// How the bones of men (0) or women (1) differ with the build of the body. Women have those of men if the race
    /// says nothing about them.
    pub fn bone_scales(&self, sex: usize) -> &BoneScales {
        let [men, women] = &self.body_shapes;
        if sex == 1 && !women.scales.is_empty() { &women.scales } else { &men.scales }
    }

    /// The numbers that limit how people change a bone: the least change along the second and third axis, and the
    /// greatest.
    pub fn bone_limits(&self, sex: usize, bone: &str) -> Option<[f32; 4]> {
        let limits = &self.body_shapes.get(sex)?.limits;
        limits.iter().find(|(name, _)| name.eq_ignore_ascii_case(bone)).map(|(_, limits)| *limits)
    }
}

#[cfg(test)]
mod tests {
    use crate::{equipment::WeaponKind, model::Model, race::Race};

    use super::RaceNumbers;

    #[test]
    fn women_take_what_only_men_have() {
        let mut race = Race {
            skeletons: [Some("man.nif".to_owned()), None],
            face_skeletons: [None, Some("woman_faceBones.nif".to_owned())],
            ..Race::default()
        };
        race.body_shapes[0].scales = vec![("Head".to_owned(), [[1.0; 3]; 3])];
        assert_eq!([race.skeleton(1, false), race.skeleton(0, true)], [Some("man.nif"); 2]);
        assert_eq!(race.skeleton(1, true), Some("woman_faceBones.nif"));
        assert_eq!(race.bone_scales(1).len(), 1);
    }

    #[test]
    fn projects_are_named_like_their_files() {
        let file = |path: &str| Model { path: Some(path.to_owned()), ..Model::default() };
        let behaviors = [file("Actors\\Dog\\Dog.Project.hkx"), file(".hkx")];
        let mut race = Race { behaviors, ..Race::default() };
        assert_eq!([race.project(0), race.project(1)], [("Actors\\Dog", "Dog.Project"), ("", ".hkx")]);
        race.numbers.more_flags = RaceNumbers::MOVES_ALIKE;
        assert_eq!(race.project(1), race.project(0));
    }

    #[test]
    fn guns_are_no_weapons_here() {
        let race = |kind: WeaponKind| Race { usable_weapons: 1 << kind as u32, ..Race::default() };
        assert!(race(WeaponKind::Gun).can_use(WeaponKind::Gun) && !race(WeaponKind::Gun).can_use_weapons());
        assert!(race(WeaponKind::Bow).can_use_weapons() && !race(WeaponKind::Bow).can_use_melee_weapons());
        assert!(!race(WeaponKind::HandToHand).can_use_melee_weapons());
    }
}
