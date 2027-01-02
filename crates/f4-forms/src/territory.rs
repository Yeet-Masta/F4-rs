//! Which area with enemies somebody or something is in.

use std::collections::HashMap;

use crate::{
    FormId, Forms, Link, cast::whole, cell::Cell, levels::Place, world::World, world_location::WorldLocation,
    zone::EncounterZone, zone_state::ZoneState,
};

/// The form that stands for no area. Cells and references can say it, so that what is around them does not count.
pub const NO_ZONE: FormId = FormId(0x1e);

/// Where somebody or something is, as far as its level depends on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Surroundings {
    /// The area that it belongs to by itself.
    pub zone: Option<Link<EncounterZone>>,
    /// The location that it belongs to by itself. It only counts outside of worlds.
    pub location: Option<Link<WorldLocation>>,
    /// Its cell, if that is known.
    pub cell: Option<Link<Cell>>,
    /// The world, for what is in none of its rooms.
    pub world: Option<Link<World>>,
    /// The place in the world, as x and y.
    pub position: [f32; 2],
}

/// The areas and locations of all cells.
#[derive(Debug)]
pub struct Territories<'a> {
    forms: &'a Forms,
    /// The areas of locations.
    zones: HashMap<Link<WorldLocation>, Link<EncounterZone>>,
    /// The locations of cells in worlds, by the place of the cell as x and y.
    locations: HashMap<(Link<World>, [i16; 2]), Link<WorldLocation>>,
}

impl<'a> Territories<'a> {
    /// Collects what areas and locations say about the places that belong to them.
    ///
    /// If several say it about the same place, the last one counts. For cells that plugins move from one location to
    /// another, the order is that of the locations, as it is not known which plugin said what.
    pub fn new(forms: &'a Forms) -> Self {
        let zones = forms.encounter_zones.iter().filter_map(|zone| {
            let location = forms.locations.get(zone.data.location?.id)?;
            Some((Link::new(location.id), Link::new(zone.id)))
        });
        let mut locations = HashMap::new();
        for location in &forms.locations {
            for change in &location.data.cells {
                let Some(world) = change.world.map(|world| Link::new(world.id)) else { continue };
                for &cell in &change.cells {
                    if change.do_belong {
                        locations.insert((world, cell), Link::new(location.id));
                    } else {
                        locations.remove(&(world, cell));
                    }
                }
            }
        }
        Self { forms, zones: zones.collect(), locations }
    }

    /// What the level of somebody or something there follows from. `state` says what has happened in an area.
    pub fn place(&self, at: Surroundings, state: impl FnOnce(Link<EncounterZone>) -> ZoneState) -> Place<'a> {
        if let Some(link) = self.zone(at).filter(|zone| zone.id != NO_ZONE)
            && let Some(zone) = self.forms.get(link)
        {
            return Place::Zone(&zone.data, state(link));
        }
        let world = at.world.and_then(|world| self.forms.get(world));
        match world.and_then(|world| world.data.levels.as_ref()) {
            Some(levels) => Place::Cell(levels, cell_at(at.position)),
            None => Place::Anywhere,
        }
    }

    /// The area that somebody or something is in, which can be [`NO_ZONE`].
    pub fn zone(&self, at: Surroundings) -> Option<Link<EncounterZone>> {
        self.existing(at.zone).or_else(|| self.zone_of_cell(at.cell?)).or_else(|| match at.world {
            Some(world) => self
                .location_at(world, cell_at(at.position))
                .and_then(|location| self.zone_of_location(location))
                .or_else(|| self.zone_of_world(world)),
            None => self.zone_of_location(at.location?),
        })
    }

    /// The area that a cell is in, which can be [`NO_ZONE`].
    pub fn zone_of_cell(&self, cell: Link<Cell>) -> Option<Link<EncounterZone>> {
        let cell = &self.forms.get(cell)?.data;
        self.existing(cell.encounter_zone).or_else(|| self.zone_of_location(cell.location?)).or_else(|| {
            let world = cell.world.filter(|_| cell.flags & Cell::IS_ROOM == 0)?;
            self.zone_of_world(world)
        })
    }

    /// The area that a location is in, or the next greater location that is in one.
    ///
    /// The original never ends if a location is a part of itself and in no area.
    pub fn zone_of_location(&self, location: Link<WorldLocation>) -> Option<Link<EncounterZone>> {
        let parent = |location: &Link<WorldLocation>| self.forms.get(*location)?.data.parent;
        std::iter::successors(Some(location), parent)
            .take(self.forms.locations.len() + 1)
            .find_map(|location| self.zones.get(&location).copied())
    }

    /// The area that a world is in, as far as its cells say nothing else. It can be [`NO_ZONE`].
    pub fn zone_of_world(&self, world: Link<World>) -> Option<Link<EncounterZone>> {
        let own = self.forms.get(world)?.data.encounter_zone;
        self.existing(own).or_else(|| self.zone_of_location(self.location_of_world(world)?))
    }

    /// The location of a cell in a world, or that of the world.
    pub fn location_at(&self, world: Link<World>, cell: [i32; 2]) -> Option<Link<WorldLocation>> {
        // The original only keeps the lowest bytes.
        let cell = cell.map(|place| place as i16);
        self.locations.get(&(world, cell)).copied().or_else(|| self.location_of_world(world))
    }

    /// The location of a world, which can be that of its area.
    fn location_of_world(&self, world: Link<World>) -> Option<Link<WorldLocation>> {
        let world = &self.forms.get(world)?.data;
        let own = world.location.filter(|location| self.forms.get(*location).is_some());
        own.or_else(|| {
            let zone = world.encounter_zone.filter(|zone| zone.id != NO_ZONE)?;
            let location = self.forms.get(zone)?.data.location?;
            Some(Link::new(location.id)).filter(|location| self.forms.get(*location).is_some())
        })
    }

    fn existing(&self, zone: Option<Link<EncounterZone>>) -> Option<Link<EncounterZone>> {
        // No plugin has to define the one that stands for none.
        zone.filter(|zone| zone.id == NO_ZONE || self.forms.get(*zone).is_some())
    }
}

/// The cell of a place in a world, as x and y.
fn cell_at(position: [f32; 2]) -> [i32; 2] {
    /// The width of a cell is 2 to the power of this.
    const WIDTH_BITS: i32 = 12;
    position.map(|place| whole(place.floor()) >> WIDTH_BITS)
}

#[cfg(test)]
mod tests {
    use super::{NO_ZONE, Surroundings, Territories, cell_at};
    use crate::{
        FormId, FormType, Link,
        levels::Place,
        made_up::{forms, numbers, record},
        world::World,
        world_location::WorldLocation,
        zone::EncounterZone,
        zone_state::ZoneState,
    };

    const WORLD: u32 = 1;
    const TOWN: u32 = 2;
    const HOUSE: u32 = 3;
    const CIRCLE: u32 = 4;
    const ZONE: u32 = 5;

    #[test]
    fn greater_places_count_if_smaller_ones_say_nothing() {
        // The house is in the cell one to the east and two to the south.
        let cell = [(-2_i16).to_le_bytes(), 1_i16.to_le_bytes()].concat();
        let forms = forms(&[
            record(World::TAG, WORLD, &[]),
            record(WorldLocation::TAG, TOWN, &[]),
            record(
                WorldLocation::TAG,
                HOUSE,
                &[(b"PNAM", numbers(&[TOWN])), (b"LCEC", [numbers(&[WORLD]), cell].concat())],
            ),
            // The original never ends here.
            record(WorldLocation::TAG, CIRCLE, &[(b"PNAM", numbers(&[CIRCLE]))]),
            record(EncounterZone::TAG, ZONE, &[(b"DATA", numbers(&[0, TOWN, 0]))]),
        ]);
        let territories = Territories::new(&forms);
        let zone_of = |id| territories.zone_of_location(Link::new(FormId(id))).map(|zone| zone.id.0);
        assert_eq!([TOWN, HOUSE, CIRCLE].map(zone_of), [Some(ZONE), Some(ZONE), None]);

        let inside = Surroundings {
            world: Some(Link::new(FormId(WORLD))),
            position: [4096.0, -4096.5],
            ..Surroundings::default()
        };
        let zone = |at| territories.zone(at).map(|zone| zone.id.0);
        assert_eq!(zone(inside), Some(ZONE));
        assert_eq!(zone(Surroundings { position: [4095.0, -4096.5], ..inside }), None);
        let on_purpose = Surroundings { zone: Some(Link::new(NO_ZONE)), ..inside };
        assert_eq!(zone(on_purpose), Some(NO_ZONE.0));
        let place = |at| territories.place(at, |_| ZoneState::default());
        assert!(matches!(place(inside), Place::Zone(..)) && matches!(place(on_purpose), Place::Anywhere));
    }

    #[test]
    fn cells_begin_at_their_west_and_south() {
        assert_eq!(cell_at([0.0, 4095.9]), [0, 0]);
        assert_eq!(cell_at([-0.5, -4096.5]), [-1, -2]);
    }
}
