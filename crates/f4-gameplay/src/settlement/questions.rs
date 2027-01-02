//! What others ask about settlements: the menu, conditions, the console and plugins.

use f4_forms::{FormId, Forms};
use glam::Vec3;

use super::{
    building::{Size, SizeLimits},
    handling::Item,
    recipes::Recipes,
    resources::{Missing, Supply},
};
use crate::crafting::Judge;

/// What the menu shows in red, as something is missing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shortage {
    /// Somebody has nothing to eat.
    pub food: bool,
    /// Somebody has nothing to drink.
    pub water: bool,
    /// The settlement is not safe enough.
    pub safety: bool,
    /// Somebody has no bed.
    pub beds: bool,
}

impl Shortage {
    /// What a settlement lacks. `missing` is what was written down when the resources were added up last, and can be
    /// older than `supply`.
    pub fn new(missing: &Missing, supply: &Supply) -> Self {
        Self {
            food: missing.food > 0.0,
            water: missing.water > 0.0,
            safety: missing.safety > 0.0,
            beds: !supply.has_enough_beds(),
        }
    }
}

/// The workbench where somebody can build: the nearest one in whose area they are. Of two that are as far away, the
/// first one counts.
///
/// `workbenches` has those in loaded cells, each with its place and whether somebody is in its area.
pub fn nearest_workbench(from: Vec3, workbenches: impl IntoIterator<Item = (FormId, Vec3, bool)>) -> Option<FormId> {
    let mut nearest = None;
    for (workbench, place, _) in workbenches.into_iter().filter(|&(_, _, is_inside)| is_inside) {
        let distance = place.distance_squared(from);
        if nearest.is_none_or(|(_, least)| distance < least) {
            nearest = Some((workbench, distance));
        }
    }
    nearest.map(|(workbench, _)| workbench)
}

/// How many things with this base stand in a settlement. `bases` are those of everything in it.
pub fn count_built(base: FormId, bases: impl IntoIterator<Item = FormId>) -> u32 {
    bases.into_iter().filter(|other| *other == base).count() as u32
}

/// How large a settlement can be and how large it is, by the actor values of its workbench.
pub fn size_of(most: [f32; 2], current: [f32; 2], limits: &SizeLimits) -> (Size, Size) {
    let [triangles, draws] = most.map(whole_part);
    let most = Size {
        triangles: if triangles == 0 { limits.triangles } else { triangles },
        draws: if draws == 0 { limits.draws } else { draws },
    };
    let [triangles, draws] = current.map(whole_part);
    (most, Size { triangles, draws })
}

/// The whole part of a number, in 32 bits. As on x86, what does not even fit into 64 bits becomes 0.
fn whole_part(value: f32) -> u32 {
    const TOO_LARGE: f32 = (1_u64 << 63) as f32;
    if value.abs() < TOO_LARGE { value as i64 as u32 } else { 0 }
}

/// What the command that clears a whole settlement does with a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clearing {
    /// It is scrapped.
    Scrap,
    /// It is stored in the workbench.
    Store,
}

/// How a thing is cleared away, if it is. What can be scrapped is never stored, and stays where it is outside the area of
/// the settlement. What can only be stored goes from everywhere.
pub fn clearing(
    item: &Item,
    is_in_area: bool,
    judge: Judge<'_>,
    recipes: &Recipes<'_>,
    forms: &Forms,
) -> Option<Clearing> {
    if item.can_be_scrapped(true, recipes, forms) {
        is_in_area.then_some(Clearing::Scrap)
    } else {
        item.can_be_stored(judge, recipes, forms).then_some(Clearing::Store)
    }
}

/// The cells whose references are looked at, to find a workbench or to clear a settlement. Inside, it is that cell alone.
/// Outside, it is those of the grid around the player that are ready, and at last the one that holds what is in no other.
///
/// The cells outside come with whether they are ready.
pub fn searched_cells<Cell>(
    inside: Option<Cell>,
    grid: impl IntoIterator<Item = (Cell, bool)>,
    persistent: Option<(Cell, bool)>,
) -> Vec<Cell> {
    match inside {
        Some(cell) => vec![cell],
        None => grid.into_iter().chain(persistent).filter(|(_, is_ready)| *is_ready).map(|(cell, _)| cell).collect(),
    }
}
