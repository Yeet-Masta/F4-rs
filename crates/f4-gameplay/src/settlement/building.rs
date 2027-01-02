//! What it costs to build in a settlement, how much may stand there, and what one gets back.

use f4_core::{formulas::items::Scrapping, settings::settings};
use f4_formats::plugin::Tag;
use f4_forms::{
    Any, FormId, FormType, Link,
    equipment::{Armor, Weapon},
    item::MiscItem,
};

use crate::crafting::{
    Catalog, Needs,
    bench::{Bench, Bill},
};

settings! {
    /// How much may be built.
    pub struct SizeLimits {
        /// How many triangles everything together may have, if the workbench has no value of its own.
        triangles: u32 = Ini("uWorkshopBudgetTriangleCount:Workshop", 10_000_000),
        /// How many times something may be drawn, if the workbench has no value of its own.
        draws: u32 = Ini("uWorkshopBudgetDrawCount:Workshop", 10_000),
        /// How much a mesh with an effect counts. Others count as 1.
        effect_draws: f32 = Ini("fEffectShaderDrawCountPerGeometry:Workshop", 0.75),
    }

    /// What repairs cost.
    pub struct RepairCosts {
        /// The part of what it took to build something.
        factor: f32 = Game("fWorkshopRepairComponentMult", 0.1),
    }

    /// What one learns from building.
    pub struct BuildingExperience {
        /// Points for each cap that the thing is worth.
        factor: f32 = Game("fWorkshopExperienceMult", 0.5),
        /// Points that are added for everything.
        base: f32 = Game("fWorkshopExperienceBase", 0.0),
        /// The most points for one thing.
        most: f32 = Game("fWorkshopExperienceMax", 200.0),
    }

    /// How long one has to wait after building something, in seconds.
    pub struct BuildingPause {
        /// After most things.
        ordinary: f32 = Game("fWorkshopBuildBaseTimer", 0.1),
        /// After things that change the resources of the settlement.
        resource: f32 = Game("fWorkshopBuildResourceTimer", 0.4),
    }
}

/// How much work it is to draw things. This limits how much can be built.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Size {
    /// How many triangles they have.
    pub triangles: u32,
    /// How many times something is drawn.
    pub draws: u32,
}

impl Size {
    /// The size of one thing with so many meshes, of which some have effects. Hidden meshes do not count, and neither
    /// do people.
    pub fn of_thing(triangles: u32, meshes: u32, effects: u32, limits: &SizeLimits) -> Self {
        let draws = meshes as f32 + effects as f32 * limits.effect_draws;
        Self { triangles, draws: draws.ceil() as u32 }
    }

    /// Adds the size of a thing that was built.
    pub fn add(&mut self, thing: Self) {
        self.triangles = self.triangles.wrapping_add(thing.triangles);
        self.draws = self.draws.wrapping_add(thing.draws);
    }

    /// Takes off the size of a thing that is gone.
    pub fn remove(&mut self, thing: Self) {
        // What was there before can be counted in other ways, so that there can be less than nothing.
        let less = |all: u32, part: u32| (all.wrapping_sub(part) as i32).max(0) as u32;
        self.triangles = less(self.triangles, thing.triangles);
        self.draws = less(self.draws, thing.draws);
    }

    /// How full a settlement of this size is: 1 if nothing more may be built.
    pub fn part_of(self, most: Self) -> f32 {
        let triangles = self.triangles as f32 / most.triangles as f32;
        let draws = self.draws as f32 / most.draws as f32;
        let part = if draws > triangles { draws } else { triangles };
        if part >= 1.0 { 1.0 } else { part }
    }
}

impl RepairCosts {
    /// How much of something one needs to repair a thing that took `count` of it.
    pub fn count(&self, count: u32) -> u32 {
        let part = count as f32 * self.factor;
        if part < 1.0 { 1 } else { part as u32 }
    }

    /// What is taken from the containers for a repair: things, and how many of each. `ingredients` are those of the
    /// recipe by which the thing was built. Nothing if there is not enough.
    ///
    /// As in the original, the part is taken of a part: what was chosen for the repair is enough for it already, and of
    /// that only a part goes again, but one at least. So one goes of junk that is in the choice without any, too. The junk
    /// that is left over is given back in full.
    pub fn bill(&self, ingredients: &[(Link<Any>, u32)], bench: &mut Bench, catalog: &Catalog<'_>) -> Option<Bill> {
        let needs = Needs { ingredients, repair_factor: Some(self.factor) };
        let mut bill = bench.bill(&needs, catalog)?;
        for (_, count) in &mut bill.used {
            *count = self.count(*count);
        }
        Some(bill)
    }
}

/// How often something can be built, by what it takes and what there is of that: pairs of `(needed, available)`.
///
/// Nothing if something is missing. Things that take nothing can be built without end, which is `u32::MAX`.
pub fn possible_count(parts: impl IntoIterator<Item = (u32, u32)>) -> Option<u32> {
    let mut count = u32::MAX;
    for (needed, available) in parts.into_iter().filter(|(needed, _)| *needed > 0) {
        if available < needed {
            return None;
        }
        // The original does not divide whole numbers, which can be off for more than 16 million.
        count = count.min((available as f32 / needed as f32).floor() as u32);
    }
    Some(count)
}

impl BuildingExperience {
    /// What one learns from building something with this value, in caps.
    pub fn points(&self, value: i32) -> f32 {
        let points = (value as f32 * self.factor + self.base).floor();
        let points = if points >= 0.0 { points } else { 0.0 };
        if points >= self.most { self.most } else { points }
    }
}

impl BuildingPause {
    /// How long one has to wait after building something.
    pub fn after(&self, has_resources: bool) -> f32 {
        if has_resources { self.resource } else { self.ordinary }
    }
}

/// What is known about the base of a thing that is taken apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scrapped {
    /// The type of its base.
    pub base: Tag,
    /// Whether it can be carried.
    pub is_item: bool,
    /// Whether a recipe says what it gives, and not what it is made of.
    pub has_scrap_recipe: bool,
}

impl Scrapped {
    /// Whether one gets only a part back: of what can be built, and of weapons and armor.
    pub fn was_built(&self) -> bool {
        if self.is_item { [Weapon::TAG, Armor::TAG].contains(&self.base) } else { !self.has_scrap_recipe }
    }
}

/// A part of something that is taken apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrapPart {
    /// The item that one gets. For a component, that is its scrap.
    pub item: FormId,
    /// How many are in the thing.
    pub count: u32,
    /// The part that is left, if it is a component: a global variable of the game's data.
    pub component_factor: Option<f32>,
}

/// What one gets for `things` of the same kind. `perks` change the part that is left.
pub fn scrap(
    base: Scrapped,
    things: u32,
    parts: impl IntoIterator<Item = ScrapPart>,
    scrapping: &Scrapping,
    perks: impl Fn(f32) -> f32,
) -> Vec<(FormId, u32)> {
    let is_junk = base.base == MiscItem::TAG;
    let mut items: Vec<(FormId, u32)> = Vec::new();
    for part in parts {
        // Junk gives all of its components.
        let factor = part.component_factor.filter(|_| !is_junk);
        let count = scrapping.count(part.count, base.was_built(), factor, &perks).wrapping_mul(things);
        match items.iter_mut().find(|(item, _)| *item == part.item) {
            _ if count == 0 => {}
            Some((_, sum)) => *sum = sum.wrapping_add(count),
            None => items.push((part.item, count)),
        }
    }
    items
}

/// Things that were stored in the workbench, to be built again for nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    /// The bases of the things, with how many there are, in the order in which they came. Saves have the same.
    things: Vec<(FormId, u32)>,
}

impl Stored {
    /// What a save says.
    pub fn new(things: Vec<(FormId, u32)>) -> Self {
        Self { things }
    }

    /// All of them.
    pub fn things(&self) -> &[(FormId, u32)] {
        &self.things
    }

    /// How many things with this base are there.
    pub fn count(&self, base: FormId) -> u32 {
        self.things.iter().find(|(id, _)| *id == base).map_or(0, |&(_, count)| count)
    }

    /// Stores things with this base: one at least.
    pub fn add(&mut self, base: FormId, count: u32) {
        let count = count.max(1);
        match self.things.iter_mut().find(|(id, _)| *id == base) {
            Some((_, sum)) => *sum = sum.wrapping_add(count),
            None => self.things.push((base, count)),
        }
    }

    /// Takes one out. Says whether there was one. If it was the last one of its kind, the newest kind takes its place.
    pub fn take(&mut self, base: FormId) -> bool {
        let Some(place) = self.things.iter().position(|(id, _)| *id == base) else { return false };
        let count = &mut self.things[place].1;
        let was_there = *count > 0;
        *count = count.saturating_sub(1);
        if *count == 0 {
            self.things.swap_remove(place);
        }
        was_there
    }
}

#[cfg(test)]
mod tests {
    use f4_core::formulas::items::Scrapping;
    use f4_formats::plugin::Tag;
    use f4_forms::FormId;

    use super::{ScrapPart, Scrapped, Size, SizeLimits, Stored, possible_count, scrap};

    const STEEL: FormId = FormId(1);
    const WOOD: FormId = FormId(2);

    #[test]
    fn the_scarcest_part_decides() {
        assert_eq!(possible_count([(2, 9), (3, 10), (0, 0)]), Some(3));
        assert_eq!(possible_count([(2, 9), (3, 2)]), None);
        assert_eq!(possible_count([]), Some(u32::MAX));
    }

    #[test]
    fn stored_things_can_be_used_up() {
        let mut stored = Stored::default();
        stored.add(STEEL, 0);
        stored.add(WOOD, 2);
        stored.add(STEEL, 1);
        assert_eq!(stored.things(), [(STEEL, 2), (WOOD, 2)]);
        assert!(stored.take(STEEL) && stored.take(STEEL) && !stored.take(STEEL));
        assert_eq!([stored.count(STEEL), stored.count(WOOD)], [0, 2]);
    }

    #[test]
    fn effects_count_less() {
        let size = Size::of_thing(100, 1, 1, &SizeLimits::default());
        assert_eq!(size, Size { triangles: 100, draws: 2 });
        let mut all = Size { triangles: 150, draws: 1 };
        assert_eq!(all.part_of(Size { triangles: 300, draws: 10 }), 0.5);
        all.remove(size);
        assert_eq!(all, Size { triangles: 50, draws: 0 });
    }

    #[test]
    fn the_same_scrap_is_one_item() {
        let wall = Scrapped { base: Tag(*b"STAT"), is_item: false, has_scrap_recipe: false };
        let part = |item, count| ScrapPart { item, count, component_factor: None };
        let parts = [part(STEEL, 4), part(WOOD, 1), part(STEEL, 3)];
        assert_eq!(scrap(wall, 2, parts, &Scrapping::default(), |part| part), [(STEEL, 6)]);
    }
}
