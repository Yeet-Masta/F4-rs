//! What the player may do with a thing in a settlement: move it, store it, scrap it or repair it.

use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Forms, Link,
    equipment::{Armor, Weapon},
    item::MiscItem,
    keyword::Keyword,
};

use super::recipes::{Recipes, is_for};
use crate::crafting::Judge;

/// Something that the player looks at while building.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Item {
    /// Its base. For somebody, it is the one of their record and not the one that the game made for them from that.
    pub base: FormId,
    /// Whether it flies or has been thrown, so that nobody can pick it up.
    pub is_projectile: bool,
    /// Whether it is a weapon or armor with parts of its own.
    pub has_parts: bool,
    /// Whether it has the keyword that forbids scrapping it, the default object `WorkshopNoScrapKeyword_DO`.
    pub is_kept: bool,
    /// Whether it belongs to a settlement.
    pub is_in_settlement: bool,
    /// Whether it is a wire.
    pub is_wire: bool,
    /// What it is beside a thing.
    pub life: Life,
    /// Whether it is so broken that it is of no use any more.
    pub is_destroyed: bool,
    /// Whether it explodes soon.
    pub is_about_to_explode: bool,
}

/// Whether something lives, and how.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Life {
    /// It is no actor.
    #[default]
    Thing,
    /// It is an actor who is alive.
    Alive,
    /// It is a turret, or another actor that cannot move and is no mannequin. It counts as broken without health.
    Turret {
        /// Whether it has health left.
        has_health: bool,
        /// Whether it is dead as others are.
        is_dead: bool,
    },
    /// It is a dead actor.
    Dead,
}

impl Life {
    /// Whether it is an actor who is dead.
    pub fn is_dead(self) -> bool {
        matches!(self, Self::Dead | Self::Turret { is_dead: true, .. })
    }
}

impl Item {
    /// Whether one can carry it in an inventory.
    pub fn can_be_carried(&self, forms: &Forms) -> bool {
        !self.is_projectile && forms.can_be_carried(self.base)
    }

    /// Whether it belongs to a settlement and is not dead.
    pub fn belongs_to_settlement(&self) -> bool {
        self.is_in_settlement && !self.life.is_dead()
    }

    /// Whether the player can choose it, to move it or to have it built again. What can only be scrapped cannot be.
    pub fn can_be_selected(&self, recipes: &Recipes<'_>) -> bool {
        recipes.scrapping(self.base).is_none()
    }

    /// Whether the player can scrap it. `with_items` is whether things count that one can carry.
    pub fn can_be_scrapped(&self, with_items: bool, recipes: &Recipes<'_>, forms: &Forms) -> bool {
        const SCRAPPED_ITEMS: [Tag; 3] = [Armor::TAG, MiscItem::TAG, Weapon::TAG];
        let is_item = self.can_be_carried(forms);
        let is_scrap = forms.type_of(self.base).is_some_and(|base| SCRAPPED_ITEMS.contains(&base));
        if self.is_kept || is_item && !(with_items && is_scrap) {
            return false;
        }
        let is_junk = forms.misc_items.get(self.base).is_some_and(|junk| !junk.data.components.is_empty());
        recipes.is_product(self.base) || is_junk || is_item && self.has_parts
    }

    /// Whether the player can build another one like this at a workbench. `workbench` has its labels, if one is known,
    /// and `stored` says how many of these are in it.
    pub fn can_be_built_again(
        &self,
        workbench: Option<&[Link<Keyword>]>,
        stored: u32,
        judge: Judge<'_>,
        recipes: &Recipes<'_>,
        forms: &Forms,
    ) -> bool {
        !self.can_be_carried(forms)
            && recipes.building(self.base).is_some_and(|recipe| {
                workbench.is_none_or(|labels| is_for(&recipe.data, labels))
                    && (stored > 0 || recipe.data.conditions.hold(judge))
            })
    }

    /// Whether the player can put it into the workbench.
    pub fn can_be_stored(&self, judge: Judge<'_>, recipes: &Recipes<'_>, forms: &Forms) -> bool {
        let recipe = recipes.building(self.base);
        let is_whole = !self.is_destroyed && !self.life.is_dead() && !self.is_about_to_explode;
        is_whole
            && recipe.is_none_or(|recipe| recipes.allows_storing(&recipe.data, judge))
            && (self.can_be_carried(forms) || recipe.is_some() || self.is_wire && self.belongs_to_settlement())
    }

    /// Whether the player can move it.
    pub fn can_be_moved(&self, recipes: &Recipes<'_>, forms: &Forms) -> bool {
        recipes.scrapping(self.base).is_some()
            || recipes.building(self.base).is_some()
            || has_scrap_components(self.base, forms)
    }

    /// Whether it has to be repaired before it is of use again.
    pub fn needs_repair(&self, recipes: &Recipes<'_>) -> bool {
        let has_no_health = matches!(self.life, Life::Turret { has_health: false, .. });
        (self.is_destroyed || self.life.is_dead() || has_no_health) && self.can_be_selected(recipes)
    }
}

/// Whether something is junk of which at least one component can be taken out.
pub fn has_scrap_components(base: FormId, forms: &Forms) -> bool {
    let components = forms.misc_items.get(base).map_or(&[][..], |junk| &junk.data.components);
    let has_scrap = |id: FormId| forms.components.get(id).is_some_and(|component| component.data.scrap.is_some());
    components.iter().any(|(component, _)| has_scrap(component.id))
}
