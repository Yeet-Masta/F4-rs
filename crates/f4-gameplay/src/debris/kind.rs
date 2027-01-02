//! What debris is made of, which depends on what was hit.

/// A kind of debris.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it all")]
pub enum Kind {
    Bone,
    Cloth,
    Creature,
    Dirt,
    Egg,
    Glass,
    Ceramic,
    Goo,
    Metal,
    Paper,
    Plastic,
    Stone,
    Brick,
    Concrete,
    Tire,
    Wood,
    Explosion,
    Deathclaw,
    /// For the lists of mods, from A to F.
    Extra(ExtraKind),
}

/// A kind of debris that only lists can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "they are only letters")]
pub enum ExtraKind {
    A,
    B,
    C,
    D,
    E,
    F,
}

/// The words in names of materials that tell what something is made of, for impacts that do not say it. The first one that
/// fits counts.
const MATERIALS: [(&str, Kind); 11] = [
    ("plastic", Kind::Plastic),
    ("bone", Kind::Bone),
    ("cloth", Kind::Cloth),
    ("tire", Kind::Tire),
    ("paper", Kind::Paper),
    ("wood", Kind::Wood),
    ("stone", Kind::Stone),
    ("concrete", Kind::Concrete),
    ("brick", Kind::Brick),
    ("ceramic", Kind::Ceramic),
    ("metal", Kind::Metal),
];

impl Kind {
    /// The kind with a name in the list of debris, such as `DT_STONE`.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "DT_BONE" => Self::Bone,
            "DT_CLOTH" => Self::Cloth,
            "DT_CREATURE" => Self::Creature,
            "DT_DIRT" => Self::Dirt,
            "DT_EGG" => Self::Egg,
            "DT_GLASS" => Self::Glass,
            "DT_GLASS_CERAMIC" => Self::Ceramic,
            "DT_GOO" => Self::Goo,
            "DT_METAL" => Self::Metal,
            "DT_PAPER" => Self::Paper,
            "DT_PLASTIC" => Self::Plastic,
            "DT_STONE" => Self::Stone,
            "DT_STONE_BRICK" => Self::Brick,
            "DT_STONE_CONCRETE" => Self::Concrete,
            "DT_TIRE" => Self::Tire,
            "DT_WOOD" => Self::Wood,
            "DT_EXPLOSION" => Self::Explosion,
            "DT_DEATHCLAW" => Self::Deathclaw,
            "DT_EXTRA_A" => Self::Extra(ExtraKind::A),
            "DT_EXTRA_B" => Self::Extra(ExtraKind::B),
            "DT_EXTRA_C" => Self::Extra(ExtraKind::C),
            "DT_EXTRA_D" => Self::Extra(ExtraKind::D),
            "DT_EXTRA_E" => Self::Extra(ExtraKind::E),
            "DT_EXTRA_F" => Self::Extra(ExtraKind::F),
            _ => return None,
        })
    }

    /// What flies off something that was hit, or nothing for effects other than those of bullets.
    ///
    /// The model of the impact's effect says most of it, such as `Effects\ImpactBallisticMetal01.nif`. Then the name of
    /// the material counts, and for glass also that of the thing.
    pub fn of_hit(effect: &str, material: &str, thing: &str) -> Option<Self> {
        let [effect, material, thing] = [without_ballistic(effect)?, material, thing].map(str::to_ascii_lowercase);
        let is = |name: &str| effect.starts_with(name);
        if is("dirt") {
            Some(Self::Dirt)
        } else if is("glass") {
            Some(match () {
                () if thing.contains("egg") => Self::Egg,
                () if material.contains("ceramic") => Self::Ceramic,
                () => Self::Glass,
            })
        } else if is("metal") {
            Some(Self::Metal)
        } else if is("generic") {
            MATERIALS.iter().find(|(word, _)| material.contains(word)).map(|&(_, kind)| kind)
        } else if is("stone") {
            Some(match () {
                () if material.contains("brick") => Self::Brick,
                () if material.contains("concrete") => Self::Concrete,
                () => Self::Stone,
            })
        } else {
            is("wood").then_some(Self::Wood)
        }
    }

    /// The name of the file for a picture of a hit that [`of_hit`](Self::of_hit) may know nothing for, with the same
    /// arguments. The makers of the game looked for such hits with it. `seconds` tells pictures of the same thing apart.
    pub fn picture_name(effect: &str, material: &str, thing: &str, seconds: u64) -> Option<String> {
        let effect = without_ballistic(effect)?;
        let effect = effect.get(..effect.len().checked_sub(".nif".len())?)?;
        Some(format!("FlexScreenShot\\{effect}_{material}_{thing}_{:6}.png", seconds % 1_000_000))
    }
}

/// What tells the model of a bullet's effect from those of other bullets.
fn without_ballistic(effect: &str) -> Option<&str> {
    const BALLISTIC: &str = r"Effects\ImpactBallistic";
    let (start, rest) = effect.split_at_checked(BALLISTIC.len())?;
    start.eq_ignore_ascii_case(BALLISTIC).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::Kind;

    #[test]
    fn what_was_hit_says_what_flies_off() {
        let hit = |effect: &str, material: &str, thing: &str| {
            Kind::of_hit(&format!(r"Effects\ImpactBallistic{effect}01.nif"), material, thing)
        };
        assert_eq!(hit("Metal", "MaterialWood", ""), Some(Kind::Metal));
        assert_eq!(hit("GLASS", "MaterialGlass", "Mirelurk Egg"), Some(Kind::Egg));
        assert_eq!(hit("Glass", "MaterialCeramicMed", "Plate"), Some(Kind::Ceramic));
        assert_eq!(hit("Generic", "MaterialClothStone", ""), Some(Kind::Cloth));
        assert_eq!(hit("Stone", "MaterialConcrete", ""), Some(Kind::Concrete));
        assert_eq!(hit("Generic", "MaterialWater", ""), None);
        assert_eq!(hit("Blood", "MaterialStone", ""), None);
        assert_eq!(Kind::of_hit(r"Effects\ImpactEnergyStone01.nif", "MaterialStone", ""), None);
    }
}
