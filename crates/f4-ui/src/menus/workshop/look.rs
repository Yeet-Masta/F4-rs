//! The colors of the menu.

use crate::{
    menu::Reach,
    menus::lock::BarHost,
    movie::Object,
    objects::{
        Clip,
        color::{Backdrop, Colored, GameColors, Tint},
    },
};

/// Parts that can have the color that warns.
pub(super) mod part {
    pub const FOOD: &str = "HappinessFoodBase_mc";
    pub const WATER: &str = "HappinessWaterBase_mc";
    pub const POWER: &str = "HappinessPowerBase_mc";
    pub const SAFETY: &str = "HappinessSafetyBase_mc";
    pub const BEDS: &str = "HappinessBedsBase_mc";
    pub const SIZE: &str = "HappinessSizeBase_mc";
    pub const TREND: &str = "HappinessHappyBase_mc.HappyArrow_mc";
    pub const GIVES: &str = "IconCardBase_mc.ProducesIcons_mc";
    pub const FIRST_NEED: &str = "IconCardBase_mc.RequirementIcons_mc.RequiresIcon1_mc";
    pub const SECOND_NEED: &str = "IconCardBase_mc.RequirementIcons_mc.RequiresIcon2_mc";
    pub const JOB: &str = "IconCardBase_mc.AssignmentIcon_mc";
}

/// What has the color of the HUD.
const PAINTED: [&str; 27] = [
    "HappinessPeopleBase_mc",
    part::FOOD,
    part::WATER,
    part::POWER,
    part::SAFETY,
    part::BEDS,
    "HappinessHappyBase_mc.HappyValue_tf",
    "HappinessHappyBase_mc.HappyLabel_tf",
    "HappinessHappyBase_mc.HappyIcon_mc",
    part::TREND,
    part::SIZE,
    "HappinessBarBrackets_mc",
    "RequirementsBase_mc",
    "ItemNameBase_mc",
    "SelectionBracket_mc",
    "BuiltItemCountText_mc",
    "NewRecipeIcon_mc",
    "IconCardBase_mc.IconBackgroundClip_mc",
    part::GIVES,
    part::FIRST_NEED,
    part::SECOND_NEED,
    part::JOB,
    "RowBrackets_mc",
    "DisplayPathBase_mc",
    "PerkPanel0_mc",
    "PerkPanel1_mc",
    "DescriptionBase_mc",
];

/// What has a dark area behind it.
const SHADED: [&str; 15] = [
    "HappyBarBackground1_mc",
    "HappyBarBackground2_mc",
    "HappyBarBackground3_mc",
    "HappyBarBackground4_mc",
    "HappyBarBackground5_mc",
    "HappyBarBackground6_mc",
    "HappyBarBackground7_mc",
    "HappyBarBackground8_mc",
    "ButtonBackground_mc",
    "IconCardBase_mc.IconBackgroundClip_mc",
    "RequirementsBase_mc.RequirementsListBackground_mc",
    "PerkPanel0_mc",
    "PerkPanel1_mc",
    "DescriptionBase_mc",
    "IconBackground_mc",
];

/// See the module.
#[derive(Debug)]
pub(super) struct Look {
    /// The menu, which has no color itself, with its parts.
    pub menu: Colored,
    /// Where each part is in the menu.
    paths: Vec<&'static str>,
    colors: GameColors,
}

impl Look {
    /// Gives all parts that the movie has their colors.
    pub fn new<E: BarHost>(root: &Object, reach: &mut Reach<'_, E>) -> Self {
        let colors = reach.engine.colors();
        let menu = Clip::new(reach.movie, root.clone());
        let mut look = Self { menu: Colored::new(reach.movie, menu.clone(), &colors), paths: Vec::new(), colors };
        let only_shaded = SHADED.into_iter().filter(|path| !PAINTED.contains(path));
        for path in only_shaded.chain(PAINTED) {
            let Some(clip) = menu.part(reach.movie, path) else { continue };
            let mut part = Colored::new(reach.movie, clip, &colors);
            if SHADED.contains(&path) {
                part.shade(Backdrop::Hud, 1.0, &colors);
            }
            if PAINTED.contains(&path) {
                part.paint(reach.movie, Tint::Hud, 1.0, &colors);
            }
            look.menu.parts.push(part);
            look.paths.push(path);
        }
        look
    }

    /// Gives a part the color that warns, which is another one for the size, or that of the HUD.
    pub fn warn<E>(&mut self, path: &str, is_bad: bool, reach: &mut Reach<'_, E>) {
        let warning = if path == part::SIZE { Tint::OtherWarning } else { Tint::Warning };
        let tint = if is_bad { warning } else { Tint::Hud };
        let place = self.paths.iter().position(|other| *other == path);
        let part = place.and_then(|place| self.menu.parts.get_mut(place));
        if let Some(part) = part.filter(|part| part.tint().is_none_or(|paint| paint.tint != tint)) {
            part.paint(reach.movie, tint, 1.0, &self.colors);
        }
    }

    /// Takes over the colors of the game, and gives them if they are different.
    pub fn follow<E: BarHost>(&mut self, reach: &mut Reach<'_, E>) -> Option<GameColors> {
        let colors = reach.engine.colors();
        if colors == self.colors {
            return None;
        }
        self.colors = colors;
        self.menu.recolor(reach.movie, &colors);
        Some(colors)
    }
}
