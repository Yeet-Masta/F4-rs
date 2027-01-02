//! Which place something is in: its location, its area with enemies, and its regions.
//!
//! Locations are places that people have names for, one inside the other, such as a room in a town. Areas with enemies
//! say how strong who is there is. Regions have weather, sounds and the borders of a world.
//!
//! What plugins say about them stays in their records. [`Atlas`] has what only all records together say, and is made
//! once. [`Places`] has what changes while the game runs.

use std::collections::{HashMap, HashSet};

use f4_formats::{
    Result,
    plugin::{self, GroupKind, Item},
};
use f4_forms::{
    Any, Form, FormId, FormType, Forms, Link,
    cell::Cell,
    load_order::Plugin,
    world::World,
    world_location::{self, WorldLocation},
    zone::EncounterZone,
};
use glam::Vec2;

use self::zones::{LevelSpread, Levels, NEVER, Respawn};
use crate::{Reference, ReferenceKey, References, cell::Cells, ownership::Around};

pub mod fates;
pub mod linked;
pub mod locations;
#[cfg(test)]
mod made_up;
pub mod markers;
pub mod regions;
pub mod zones;

pub use fates::{Fate, Fates};
pub use linked::LocationLinks;
pub use locations::{LocationState, Locations};
pub use zones::{ZoneState, Zones};

/// The area with enemies that the game itself makes. What belongs to it is in none, whatever is around it.
pub const NO_ZONE: FormId = FormId(0x1e);

/// What changes about places while the game runs.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// How strong the enemies are, and when the player was there.
    pub zones: Zones,
    /// What was cleared, and what scripts wrote down about locations.
    pub locations: Locations,
    /// What became of the special objects of locations.
    pub fates: Fates,
    /// Which locations are linked to which, such as settlements that share their supplies.
    pub links: LocationLinks,
}

impl Places {
    /// Notes that the player went from one area with enemies to another.
    pub fn change_zone(
        &mut self,
        from: Option<Link<EncounterZone>>,
        to: Option<Link<EncounterZone>>,
        now: u32,
        respawn: &Respawn,
        forms: &Forms,
    ) {
        if from == to {
            return;
        }
        if let Some(from) = from {
            self.zones.get_or_add(from).leave(now);
        }
        if let Some(to) = to {
            let is_cleared = self.locations.is_cleared(location_of_zone(to, forms));
            self.zones.get_or_add(to).enter(now, is_cleared, respawn);
        }
    }

    /// Forgets an object that the game made and deletes now.
    pub fn forget_made(&mut self, key: ReferenceKey, references: &References) {
        if let Some(object) = self.locations.forget_made(key, references) {
            self.fates.forget(object);
        }
    }

    /// Makes everything in a location come back when the player comes again, as a script wants it: in its areas with
    /// enemies, and in the rooms that the player was in.
    pub fn reset_location(&mut self, location: Link<WorldLocation>, atlas: &Atlas, cells: &mut Cells, forms: &Forms) {
        for zone in &forms.encounter_zones {
            if location_of_record(&zone.data, forms) == Some(location) {
                self.zones.get_or_add(Link::new(zone.id)).leave(NEVER);
            }
        }
        for room in forms.cells.iter().filter(|cell| cell.data.is_room()) {
            let link = Link::new(room.id);
            let was_there = cells.get(link).is_some_and(|cell| cell.left_at != 0);
            if was_there && atlas.location_of_cell(link, forms) == Some(location) {
                cells.get_or_add(room).left_at = NEVER;
            }
        }
    }
}

/// What the records of all places say together.
///
/// It has to [follow](Self::follow) the plugins one by one: if two records say something else about the same square of
/// land, the later one counts, whichever locations they are about.
#[derive(Clone, Debug, Default)]
pub struct Atlas {
    /// The area with enemies of each location that has one of its own.
    zones: HashMap<Link<WorldLocation>, Link<EncounterZone>>,
    /// The locations of squares of land.
    squares: HashMap<(FormId, [i16; 2]), Link<WorldLocation>>,
    /// The special objects that are not there at first.
    disabled: HashSet<FormId>,
    /// The special objects that are only there with another one.
    enable_parents: HashMap<FormId, world_location::EnableParent>,
    /// How much of each location is here already.
    followed: HashMap<FormId, Followed>,
}

/// How many entries of a location an [`Atlas`] has. Later plugins only add some at the end.
#[derive(Clone, Copy, Debug, Default)]
struct Followed {
    cells: usize,
    disabled: usize,
    enable_parents: usize,
}

/// Where something is, as far as it decides which place that is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    /// In a room, or on a square of land that is loaded.
    Cell(Link<Cell>),
    /// Somewhere in a world whose squares need not be loaded.
    World(Link<World>, Vec2),
}

impl Atlas {
    /// Takes over what a plugin says. This has to be called for each one, right after it was [loaded](Forms::load).
    ///
    /// # Errors
    ///
    /// If a record of the plugin is broken.
    pub fn follow(&mut self, plugin: &Plugin, data: &[u8], forms: &Forms) -> Result<()> {
        // If several areas have the same location, the last one counts.
        self.zones.clear();
        for zone in &forms.encounter_zones {
            if let Some(location) = location_of_record(&zone.data, forms) {
                self.zones.insert(location, Link::new(zone.id));
            }
        }
        // Forms are in the order of the first plugin that had them, and what counts here is that of this one.
        for id in locations_of(data)? {
            let Some(location) = forms.locations.get(plugin.form_id(id)) else { continue };
            let followed = self.followed.entry(location.id).or_default();
            let WorldLocation { cells, disabled, enable_parents, .. } = &location.data;
            for change in cells.iter().skip(followed.cells) {
                let Some(world) = change.world else { continue };
                let squares = change.cells.iter().map(|&square| (world.id, square));
                if change.do_belong {
                    self.squares.extend(squares.map(|square| (square, Link::new(location.id))));
                } else {
                    squares.for_each(|square| _ = self.squares.remove(&square));
                }
            }
            self.disabled.extend(disabled.iter().skip(followed.disabled).map(|object| object.id));
            let children = enable_parents.iter().skip(followed.enable_parents);
            self.enable_parents.extend(children.filter_map(|child| Some((child.reference?.id, *child))));
            *followed = Followed { cells: cells.len(), disabled: disabled.len(), enable_parents: enable_parents.len() };
        }
        Ok(())
    }

    /// The area with enemies of a location, or of the nearest one around it that has one.
    pub fn zone_of_location(&self, location: Link<WorldLocation>, forms: &Forms) -> Option<Link<EncounterZone>> {
        locations::outwards(location, forms).find_map(|location| self.zones.get(&Link::new(location.id)).copied())
    }

    /// The location that all of a world belongs to, if no square says something else.
    pub fn location_of_world(&self, world: Link<World>, forms: &Forms) -> Option<Link<WorldLocation>> {
        let world = &forms.get(world)?.data;
        let own = world.location.filter(|&location| forms.get(location).is_some());
        own.or_else(|| location_of_zone(world.encounter_zone?, forms))
    }

    /// The area with enemies that all of a world belongs to, if nothing there says something else.
    pub fn zone_of_world(&self, world: Link<World>, forms: &Forms) -> Option<Link<EncounterZone>> {
        let own = forms.get(world)?.data.encounter_zone.filter(|&zone| is_zone(zone, forms));
        own.or_else(|| self.zone_of_location(self.location_of_world(world, forms)?, forms))
    }

    /// The location at a point of a world.
    pub fn location_at(&self, world: Link<World>, position: Vec2, forms: &Forms) -> Option<Link<WorldLocation>> {
        // The original only keeps so much of the numbers.
        let square = square_at(position).map(|number| number as i16);
        let own = self.squares.get(&(world.id, square)).copied();
        own.or_else(|| self.location_of_world(world, forms))
    }

    /// The area with enemies that a room or a square of land belongs to.
    pub fn zone_of_cell(&self, cell: Link<Cell>, forms: &Forms) -> Option<Link<EncounterZone>> {
        let cell = &forms.get(cell)?.data;
        let own = cell.encounter_zone.filter(|&zone| is_zone(zone, forms));
        own.or_else(|| self.zone_of_location(cell.location?, forms))
            .or_else(|| self.zone_of_world(world_of(cell)?, forms))
    }

    /// The location that a room or a square of land belongs to.
    ///
    /// That of its area with enemies wins over the one that it says itself.
    pub fn location_of_cell(&self, cell: Link<Cell>, forms: &Forms) -> Option<Link<WorldLocation>> {
        let of_zone = self.zone_of_cell(cell, forms).and_then(|zone| location_of_zone(zone, forms));
        let cell = &forms.get(cell)?.data;
        of_zone
            .or_else(|| cell.location.filter(|&location| forms.get(location).is_some()))
            .or_else(|| self.location_of_world(world_of(cell)?, forms))
    }

    /// The location that a reference is in now.
    ///
    /// For the player, the game remembers the last one that they [entered](locations::PlayerLocation).
    pub fn location_of(
        &self,
        key: ReferenceKey,
        references: &References,
        forms: &Forms,
    ) -> Option<Link<WorldLocation>> {
        match Spot::of(references.get(key)?, forms) {
            Some(Spot::Cell(cell)) => self.location_of_cell(cell, forms),
            Some(Spot::World(world, position)) => self.location_at(world, position, forms),
            None => references.extra.roles.get(key)?.location,
        }
    }

    /// The location where the editor put a reference, which was at `start` then.
    pub fn first_location_of(
        &self,
        key: ReferenceKey,
        start: Vec2,
        references: &References,
        forms: &Forms,
    ) -> Option<Link<WorldLocation>> {
        let role = references.extra.roles.get(key);
        let of_zone = role.and_then(|role| location_of_zone(role.encounter_zone?, forms));
        if of_zone.is_some() {
            return of_zone;
        }
        let Some(spot) = Spot::of(references.get(key)?, forms) else { return role?.location };
        match (spot, spot.world(forms)) {
            (_, Some(world)) => self.location_at(world, start, forms),
            (Spot::Cell(cell), None) => self.location_of_cell(cell, forms),
            (Spot::World(..), None) => None,
        }
    }

    /// The area with enemies that a reference belongs to: it says so itself, or its cell, its location or its world
    /// does.
    pub fn zone_of(&self, key: ReferenceKey, references: &References, forms: &Forms) -> Option<Link<EncounterZone>> {
        let role = references.extra.roles.get(key);
        let own = role.and_then(|role| role.encounter_zone);
        if own.is_some() {
            return own;
        }
        let reference = references.get(key)?;
        let spot = Spot::of(reference, forms);
        if let Some(Spot::Cell(cell)) = spot
            && let Some(zone) = self.zone_of_cell(cell, forms)
        {
            return Some(zone);
        }
        match spot.and_then(|spot| spot.world(forms)) {
            Some(world) => self
                .location_at(world, reference.position.truncate(), forms)
                .and_then(|location| self.zone_of_location(location, forms))
                .or_else(|| self.zone_of_world(world, forms)),
            None => self.zone_of_location(role?.location?, forms),
        }
    }

    /// What is around a reference and can own it. A cell that the game did not come across yet has no owner.
    pub fn around<'a>(
        &self,
        key: ReferenceKey,
        references: &References,
        cells: &'a Cells,
        forms: &'a Forms,
    ) -> Around<'a> {
        let record = |zone: Option<Link<EncounterZone>>| Some(&forms.get(zone?)?.data);
        let spot = references.get(key).and_then(|reference| Spot::of(reference, forms));
        // What can be anywhere in a world is in no cell as long as that is not loaded.
        let cell = spot.and_then(|spot| match spot {
            Spot::Cell(cell) => Some(cell),
            Spot::World(..) => None,
        });
        Around {
            zone: record(self.zone_of(key, references, forms)),
            cell: cell.and_then(|cell| cells.get(cell)).map(|cell| &cell.ownership),
            cell_zone: record(cell.and_then(|cell| self.zone_of_cell(cell, forms))),
        }
    }

    /// The level of a thing or a person without one of their own, which is that of their place. It is at least 1.
    ///
    /// With a `spread`, it differs a little from one to the next.
    pub fn level_of(
        &self,
        key: ReferenceKey,
        levels: &Levels<'_>,
        spread: Option<&mut LevelSpread>,
        references: &References,
        forms: &Forms,
    ) -> u16 {
        let zone = self.zone_of(key, references, forms).filter(|&zone| zone.id != NO_ZONE);
        let of_zone = zone.and_then(|zone| levels.of_zone(zone, forms));
        let level = of_zone.unwrap_or_else(|| {
            let reference = references.get(key);
            let world = reference.and_then(|reference| Spot::of(reference, forms)?.world(forms));
            let squares = world.and_then(|world| forms.get(world)?.data.levels.as_ref());
            match (squares, reference) {
                (Some(squares), Some(reference)) => levels.at(squares, reference.position.truncate()),
                _ => levels.player,
            }
        });
        spread.map_or(level, |spread| spread.next(level, levels.settings)).max(1)
    }

    /// What a special object is only there with, and whether it is there when that is not.
    fn enable_parent(&self, object: FormId) -> Option<(Link<Any>, bool)> {
        const IS_OPPOSITE: u8 = 1;
        let parent = self.enable_parents.get(&object)?;
        Some((parent.parent?, parent.flags & IS_OPPOSITE != 0))
    }
}

impl Spot {
    /// Where a reference is, or nothing if it is in no cell.
    ///
    /// What is in the cell for objects that are always there can be anywhere in its world.
    pub fn of(reference: &Reference, forms: &Forms) -> Option<Self> {
        let link = reference.cell?;
        let cell = forms.get(link)?;
        let is_anywhere = cell.flags & Cell::IS_PERSISTENT != 0;
        Some(match world_of(&cell.data).filter(|_| is_anywhere) {
            Some(world) => Self::World(world, reference.position.truncate()),
            None => Self::Cell(link),
        })
    }

    /// The world, or nothing for rooms.
    pub fn world(self, forms: &Forms) -> Option<Link<World>> {
        match self {
            Self::Cell(cell) => world_of(&forms.get(cell)?.data),
            Self::World(world, _) => Some(world),
        }
    }
}

/// The numbers of the locations in a plugin, in the order of their records.
fn locations_of(data: &[u8]) -> Result<Vec<u32>> {
    let mut ids = Vec::new();
    for item in plugin::read(data)?.1 {
        let Item::Group(group) = item? else { continue };
        if group.kind == GroupKind::Type(WorldLocation::TAG) {
            for item in group.items {
                if let Item::Record(record) = item? {
                    ids.push(record.id);
                }
            }
        }
    }
    Ok(ids)
}

/// The world of a square of land. Rooms have none.
fn world_of(cell: &Cell) -> Option<Link<World>> {
    cell.world.filter(|_| !cell.is_room())
}

fn is_zone(zone: Link<EncounterZone>, forms: &Forms) -> bool {
    zone.id == NO_ZONE || forms.get(zone).is_some()
}

/// The location of an area with enemies.
pub fn location_of_zone(zone: Link<EncounterZone>, forms: &Forms) -> Option<Link<WorldLocation>> {
    location_of_record(&forms.get(zone)?.data, forms)
}

fn location_of_record(zone: &EncounterZone, forms: &Forms) -> Option<Link<WorldLocation>> {
    let location = Link::new(zone.location?.id);
    forms.get(location).map(|location: &Form<WorldLocation>| Link::new(location.id))
}

/// The square of land at a point, in squares to the east and to the north.
pub fn square_at(position: Vec2) -> [i32; 2] {
    /// A square is 4096 units wide, which is this power of 2.
    const WIDTH: u32 = 12;
    let square = |number: f32| {
        // What does not fit becomes the lowest number, as in the original.
        let whole = if number.abs() < 2_147_483_648.0 { number.floor() as i32 } else { i32::MIN };
        whole >> WIDTH
    };
    position.to_array().map(square)
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Forms};
    use glam::{Vec2, Vec3};

    use super::{Atlas, made_up::*, square_at};
    use crate::{Reference, References};

    /// The square to the east of the middle of a world and the one to the north of that, y before x.
    const EAST: u32 = 1 << 16;
    const NORTH_EAST: u32 = 1 << 16 | 1;

    fn load(plugins: &[(f4_forms::load_order::Plugin, Vec<u8>)]) -> (Forms, Atlas) {
        let (mut forms, mut atlas) = (Forms::default(), Atlas::default());
        for (plugin, data) in plugins {
            forms.load(plugin, data, None).unwrap();
            atlas.follow(plugin, data, &forms).unwrap();
        }
        (forms, atlas)
    }

    #[test]
    fn the_last_record_says_whose_a_square_is() {
        let first = plugin(
            0,
            &[
                record(b"WRLD", 0x860, 0, &[field(b"XLCN", &[0x900])]),
                record(b"LCTN", 0x900, 0, &[]),
                record(b"LCTN", 0x901, 0, &[field(b"LCEC", &[0x860, EAST, NORTH_EAST])]),
            ],
        );
        // A new location gets both squares, and then the older one gives one of them back to the world.
        let second = plugin(
            1,
            &[
                record(b"LCTN", 0x0100_0902, 0, &[field(b"ACEC", &[0x860, EAST, NORTH_EAST])]),
                record(b"LCTN", 0x901, IS_PART, &[field(b"RCEC", &[0x860, EAST])]),
            ],
        );
        let places = |(forms, atlas): (Forms, Atlas)| {
            [[5000.0, 1.0], [5000.0, 5000.0], [-1.0, 1.0]]
                .map(|point| atlas.location_at(link(0x860), Vec2::from(point), &forms).map(|location| location.id.0))
        };
        assert_eq!(places(load(&[first.clone()])), [Some(0x901), Some(0x901), Some(0x900)]);
        assert_eq!(places(load(&[first, second])), [Some(0x900), Some(0x0100_0902), Some(0x900)]);
    }

    #[test]
    fn a_place_is_looked_for_from_the_inside_out() {
        const IS_PERSISTENT: u32 = 0x400;
        let room = bytes_field(b"DATA", &[1, 0]);
        let (forms, atlas) = load(&[plugin(
            0,
            &[
                record(b"WRLD", 0x860, 0, &[field(b"XEZN", &[0x851])]),
                cell_of_world(
                    0x860,
                    0x8a0,
                    IS_PERSISTENT,
                    &[bytes_field(b"DATA", &[2, 0]), field(b"XCLC", &[0, 0, 0])],
                ),
                record(b"ECZN", 0x850, 0, &[field(b"DATA", &[0, 0x900, 0])]),
                record(b"ECZN", 0x851, 0, &[field(b"DATA", &[0, 0, 0])]),
                record(b"LCTN", 0x900, 0, &[]),
                record(b"LCTN", 0x901, 0, &[field(b"PNAM", &[0x900]), field(b"LCEC", &[0x860, EAST])]),
                record(b"CELL", 0x880, 0, &[room, field(b"XLCN", &[0x901])]),
            ],
        )]);
        // The area with enemies of the greater location says which location it is.
        assert_eq!(atlas.zone_of_cell(link(0x880), &forms), Some(link(0x850)));
        assert_eq!(atlas.location_of_cell(link(0x880), &forms), Some(link(0x900)));

        let mut references = References::default();
        let mut place = |id: u32, x: f32| {
            let mut reference = Reference::object(FormId(id));
            reference.cell = Some(link(0x8a0));
            reference.position = Vec3::new(x, 1.0, 0.0);
            references.add(reference).unwrap()
        };
        let [east, west] = [place(1, 5000.0), place(2, -5000.0)];
        assert_eq!(atlas.location_of(east, &references, &forms), Some(link(0x901)));
        assert_eq!(atlas.zone_of(east, &references, &forms), Some(link(0x850)));
        assert_eq!(atlas.location_of(west, &references, &forms), None);
        assert_eq!(atlas.zone_of(west, &references, &forms), Some(link(0x851)));
        assert_eq!(atlas.first_location_of(west, Vec2::new(5000.0, 1.0), &references, &forms), Some(link(0x901)));
    }

    #[test]
    fn squares_are_counted_from_the_middle() {
        let squares = [[0.0, -0.5], [4095.9, 4096.0], [-4096.0, -4096.5]].map(|point| square_at(Vec2::from(point)));
        assert_eq!(squares, [[0, -1], [0, 1], [-1, -2]]);
        assert_eq!(square_at(Vec2::new(f32::NAN, f32::INFINITY)), [i32::MIN >> 12; 2]);
    }
}
