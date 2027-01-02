//! What one may ask of a world and its cells.
//!
//! - [`Worldspace`] is a world with what it takes from its parents: land, water, climate and map.
//! - [`cell::CellNow`] is a cell as it is now: its water, music and sky, whose it is, and what one may do there.
//! - [`large::LargeReferences`] says which large things reach into which squares of land.
//!
//! Locations, areas with enemies and borders are in [`places`](crate::places), and what the player saw for the map is in
//! [`seen`](crate::seen).

pub mod cell;
pub mod extra;
pub mod large;
#[cfg(test)]
mod tests;

use std::iter;

use f4_forms::{
    Form, FormId, Forms, Link,
    cell::{Cell, CellKind, LandCell},
    sky::Climate,
    store::Stored,
    water::Water,
    world::{FromParent, World, WorldMap},
};
use glam::{Vec2, Vec3};

use crate::places::square_at;

/// A world together with its parents, from which it can take a part of what it has.
#[derive(Clone, Copy, Debug)]
pub struct Worldspace<'a> {
    form: &'a Form<World>,
    forms: &'a Forms,
}

/// How high somebody has to fly at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightHeight {
    /// The height of the highest thing around the place, or [`f32::MIN`] if nothing is known there.
    pub height: f32,
    /// Whether that is known everywhere around the place.
    pub is_known: bool,
}

/// What somebody wants who looks for a place to fly to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightWish {
    /// How much room they need to each side.
    pub radius: f32,
    /// The least and the greatest distance, not counting the height.
    pub distance: [f32; 2],
    /// How high they want to fly at most.
    pub ceiling: f32,
}

impl<'a> Worldspace<'a> {
    /// The flag of a world from which one cannot travel with the map.
    const NO_TRAVEL: u8 = 1 << 1;
    /// The flag of a world without grass.
    const NO_GRASS: u8 = 1 << 7;
    /// The bit in the flags of a record for a world or a room where one cannot wait.
    const NO_WAITING: u32 = 1 << 19;
    /// How far apart the places are whose highest things are known.
    const HEIGHT_STEP: f32 = 128.0;

    /// A world of the plugins.
    pub fn new(world: Link<World>, forms: &'a Forms) -> Option<Self> {
        Some(Self::of(forms.get(world)?, forms))
    }

    /// The world with this record.
    pub fn of(form: &'a Form<World>, forms: &'a Forms) -> Self {
        Self { form, forms }
    }

    /// Its record.
    pub fn form(&self) -> &'a Form<World> {
        self.form
    }

    /// The world that it takes something from: itself, its parent, or a parent of that.
    pub fn source(&self, what: FromParent) -> &'a World {
        &self.source_form(what).data
    }

    /// The record of the world that it takes something from.
    pub fn source_form(&self, what: FromParent) -> &'a Form<World> {
        let parent = |world: &&'a Form<World>| {
            let parent = world.data.parent.filter(|_| world.data.uses_parent(what))?;
            self.forms.get(parent)
        };
        // The original never comes back from worlds that are parents of each other.
        let sources = iter::successors(Some(self.form), parent).take(self.forms.worlds.len());
        sources.last().unwrap_or(self.form)
    }

    /// Its climate.
    pub fn climate(&self) -> Option<Link<Climate>> {
        known(self.source(FromParent::Climate).climate, self.forms)
    }

    /// How high its ground is where there is no land.
    pub fn land_height(&self) -> f32 {
        self.source(FromParent::Land).land_height
    }

    /// How high its water is where a cell does not say. It comes from the world that the land comes from, and not from
    /// the one that the [water](Self::water) comes from.
    pub fn water_height(&self) -> f32 {
        self.source(FromParent::Land).water_height
    }

    /// Its water.
    pub fn water(&self) -> Link<Water> {
        known(self.source(FromParent::Water).water, self.forms).unwrap_or_else(usual_water)
    }

    /// Its water far away.
    pub fn far_water(&self) -> Link<Water> {
        known(self.source(FromParent::FarView).far_water, self.forms).unwrap_or_else(usual_water)
    }

    /// Whether it has water far away.
    pub fn has_far_water(&self) -> bool {
        self.form.data.flags & World::HAS_NO_FAR_WATER == 0
    }

    /// Whether it has a sky.
    pub fn has_sky(&self) -> bool {
        self.form.data.flags & World::HAS_NO_SKY == 0
    }

    /// Whether grass grows there.
    pub fn has_grass(&self) -> bool {
        self.form.data.flags & Self::NO_GRASS == 0
    }

    /// Whether one may travel away with the map.
    pub fn allows_travel(&self) -> bool {
        self.form.data.flags & Self::NO_TRAVEL == 0
    }

    /// Whether one may wait and sleep there.
    pub fn allows_waiting(&self) -> bool {
        self.form.flags & Self::NO_WAITING == 0
    }

    /// The part of it that is on the map, and where.
    pub fn map(&self) -> &'a WorldMap {
        &self.source(FromParent::Map).map
    }

    /// The picture of its map. Unlike everything else, this never comes from a parent of its parent.
    pub fn map_image(&self) -> Option<&'a str> {
        let world = &self.form.data;
        let parent = world.parent.filter(|_| world.uses_parent(FromParent::Map));
        let parent = parent.and_then(|parent| self.forms.get(parent));
        parent.map_or(world, |parent| &parent.data).map_image.as_deref()
    }

    /// Whether the player is shown on the map. Worlds with a scale of -1 and no offset are not on it.
    pub fn is_on_map(&self) -> bool {
        const NOT_ON_MAP: f32 = -1.0;
        let map = &self.form.data.map;
        map.offset != Vec3::ZERO || map.scale != NOT_ON_MAP
    }

    /// Where a place in this world is on the map, which may be that of its parent.
    pub fn to_map(&self, place: Vec3) -> Vec3 {
        let map = &self.form.data.map;
        self.scaled(place, |scale| scale) + map.offset
    }

    /// Which place in this world is at a place on the map.
    pub fn from_map(&self, place: Vec3) -> Vec3 {
        let map = &self.form.data.map;
        self.scaled(place - map.offset, f32::recip)
    }

    /// Moves a place away from the middle of the world, or towards it.
    fn scaled(&self, place: Vec3, factor: impl FnOnce(f32) -> f32) -> Vec3 {
        let World { map: WorldMap { scale, .. }, bounds: [least, greatest], .. } = &self.form.data;
        if *scale == 1.0 || *scale == 0.0 {
            return place;
        }
        let middle = (Vec2::from(*least) + Vec2::from(*greatest)) * 0.5;
        let middle = middle.extend(0.0);
        (place - middle) * factor(*scale) + middle
    }

    /// The worlds whose markers are on its map: itself and those that take the map from it, or those of its parent if
    /// it takes the map from there.
    pub fn on_same_map(&self) -> Vec<Link<World>> {
        let map = |world: &Form<World>| world.data.parent.filter(|_| world.data.uses_parent(FromParent::Map));
        let outer = iter::successors(Some(self.form), |world| self.forms.get(map(world)?));
        let Some(shown) = outer.take(self.forms.worlds.len()).last() else { return Vec::new() };
        let others = self.forms.worlds.iter().filter(|world| map(world).is_some_and(|parent| parent.id == shown.id));
        iter::once(shown).chain(others).map(|world| Link::new(world.id)).collect()
    }

    /// The squares in its south-west and north-east corner.
    pub fn corners(&self) -> [[i32; 2]; 2] {
        self.form.data.bounds.map(|corner| square_at(corner.into()))
    }

    /// The cell at a place, if a record has one there.
    pub fn cell_at(&self, place: Vec2) -> Option<Link<Cell>> {
        let [Ok(x), Ok(y)] = square_at(place).map(i16::try_from) else { return None };
        self.form.data.cells.get(&[x, y]).copied()
    }

    /// How high the highest thing around a place is, if that is known.
    ///
    /// Cells know it every 128 units. Where they do not, the world knows it for each quarter of a cell.
    pub fn highest_at(&self, place: Vec2) -> Option<f32> {
        // The original only keeps so much of the numbers.
        let square = square_at(place).map(|number| number as i16);
        let cell = self.form.data.cells.get(&square).and_then(|cell| self.forms.get(*cell));
        let exact = cell.and_then(|cell| land_of(&cell.data)).and_then(|land| highest_in(land, place));
        exact.or_else(|| self.form.data.max_heights.as_ref()?.at(place.to_array()))
    }

    /// How high somebody has to fly at a place who needs so much room to each side.
    ///
    /// `avoid` gives the upper end of whatever one must not fly through at a place, such as a tower that is only there
    /// for this.
    pub fn flight_height(&self, place: Vec3, radius: f32, avoid: impl Fn(Vec3) -> Option<f32>) -> FlightHeight {
        let rounded = (radius / Self::HEIGHT_STEP).trunc() * Self::HEIGHT_STEP;
        let rounded = if radius.trunc() > rounded { rounded + Self::HEIGHT_STEP } else { rounded };
        let steps = (rounded * 2.0 / Self::HEIGHT_STEP) as u32;
        let corner = place.truncate().trunc() - rounded;
        let mut found = FlightHeight { height: f32::MIN, is_known: true };
        for row in 0..=steps {
            for column in 0..=steps {
                let at = corner + Vec2::new(column as f32, row as f32) * Self::HEIGHT_STEP;
                let highest = self.highest_at(at);
                found.is_known &= highest.is_some();
                let obstacles = highest.into_iter().chain(avoid(at.extend(place.z)));
                found.height = obstacles.fold(found.height, f32::max);
            }
        }
        found
    }

    /// The places around one where somebody can fly who has these wishes, with the lowest height for each. They are from
    /// west to east, and from south to north in each column of a cell.
    pub fn flight_places(&self, around: Vec3, wish: &FlightWish, avoid: impl Fn(Vec3) -> Option<f32>) -> Vec<Vec3> {
        let [_, farthest] = wish.distance;
        let ceiling = wish.ceiling - wish.radius;
        let squares = [-farthest, farthest].map(|distance| square_at(around.truncate() + distance));
        let cells = cells_between(&self.form.data, squares).filter_map(|(_, cell)| self.forms.get(cell));
        let places = cells.filter_map(|cell| land_of(&cell.data)).flat_map(|land| {
            lower_than(land, ceiling).filter(|place| {
                let distance = place.truncate().distance(around.truncate());
                (wish.distance[0]..=farthest).contains(&distance)
            })
        });
        let flown = places.filter_map(|place| {
            let height = self.flight_height(place, wish.radius, &avoid).height;
            (height <= ceiling).then(|| place.with_z(height + wish.radius))
        });
        flown.collect()
    }
}

/// The water that is where nothing says which it is.
fn usual_water() -> Link<Water> {
    Link::new(FormId(0x18))
}

/// A link if something is there. The original looks for it once all plugins are read, and forgets it otherwise.
fn known<T: Stored>(link: Option<Link<T>>, forms: &Forms) -> Option<Link<T>> {
    link.filter(|&link| forms.get(link).is_some())
}

/// The cells of a world from the square in the south-west to the one in the north-east: from south to north, and then the
/// next ones to the east.
fn cells_between(world: &World, [first, last]: [[i32; 2]; 2]) -> impl Iterator<Item = ([i16; 2], Link<Cell>)> {
    let is_between = move |square: [i16; 2]| {
        let square = square.map(i32::from);
        (first[0]..=last[0]).contains(&square[0]) && (first[1]..=last[1]).contains(&square[1])
    };
    world.cells.iter().map(|(&square, &cell)| (square, cell)).filter(move |&(square, _)| is_between(square))
}

/// What only squares of land have.
fn land_of(cell: &Cell) -> Option<&LandCell> {
    match cell.kind.as_ref()? {
        CellKind::Land(land) => Some(land),
        CellKind::Room(_) => None,
    }
}

/// How many parts of a cell are beside each other for which the highest thing is known.
const PARTS: usize = 32;
/// How wide such a part is, which is also what a step of its height means.
const PART: f32 = 128.0;

/// How high the highest thing around a place is, or nothing if the cell does not know it or the place is not in it.
fn highest_in(land: &LandCell, place: Vec2) -> Option<f32> {
    let heights = land.heights.as_ref()?;
    // To the west and south of the middle of the world, the last unit of a cell counts as the next one.
    let corner = Vec2::from(land.position.map(|place| place as f32)) * Cell::SIZE;
    let in_cell = place.trunc() - corner;
    if in_cell.cmplt(Vec2::ZERO).any() || in_cell.cmpge(Vec2::splat(Cell::SIZE)).any() {
        return None;
    }
    let [column, row] = (in_cell / PART).to_array().map(|part| part as usize);
    let steps = *heights.steps.get(column * PARTS + row)?;
    Some(f32::from(steps) * PART + heights.lowest)
}

/// The parts of a cell with nothing higher than a limit: their middles, with the height of the highest thing.
fn lower_than(land: &LandCell, limit: f32) -> impl Iterator<Item = Vec3> {
    let corner = Vec2::from(land.position.map(|place| place as f32)) * Cell::SIZE + PART / 2.0;
    let parts = land.heights.iter().flat_map(|heights| {
        heights.steps.iter().take(PARTS * PARTS).map(|&steps| f32::from(steps) * PART + heights.lowest).enumerate()
    });
    parts.filter(move |&(_, height)| height <= limit).map(move |(part, height)| {
        let [column, row] = [part / PARTS, part % PARTS].map(|place| place as f32 * PART);
        (corner + Vec2::new(column, row)).extend(height)
    })
}
