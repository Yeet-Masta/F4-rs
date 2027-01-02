//! Regions: which one the weather of a place comes from.

use f4_forms::{
    Forms, Link,
    cell::Cell,
    region::{Region, RegionEntry, RegionEntryKind},
    sky::ClimateWeather,
};
use glam::Vec2;

use super::{Surroundings, WeatherChances};
use crate::places::regions::is_inside;

/// The weathers of a region, if it has any, and the entry that they are in.
fn weathers(region: &Region) -> Option<(&RegionEntry, &[ClimateWeather])> {
    region.entries.iter().find_map(|entry| match &entry.kind {
        RegionEntryKind::Weather(weathers) => Some((entry, &**weathers)),
        RegionEntryKind::Map(_)
        | RegionEntryKind::Landscape(_)
        | RegionEntryKind::Grass
        | RegionEntryKind::Sound { .. } => None,
    })
}

/// The chances of the weathers in a region.
pub(super) fn chances<'a>(region: Link<Region>, around: &Surroundings<'a>) -> WeatherChances<'a> {
    let weathers = around.forms.get(region).and_then(|region| weathers(&region.data));
    around.chances(weathers.map_or(&[], |(_, weathers)| weathers))
}

/// The region that a place in a cell outside has its weather from. One that overrides others wins, and then the one
/// with the highest priority.
pub(super) fn with_weather(cell: &Cell, place: Vec2, forms: &Forms) -> Option<Link<Region>> {
    let mut found: Option<(Link<Region>, (bool, u8))> = None;
    for &link in &cell.regions {
        let Some(region) = forms.get(link).filter(|region| !region.is_deleted()) else { continue };
        let region = &region.data;
        if region.world.is_some_and(|world| cell.world.is_none_or(|own| own.id != world.id)) {
            continue;
        }
        let Some((entry, _)) = weathers(region) else { continue };
        let rank = (entry.is_override, entry.priority);
        if found.is_none_or(|(_, best)| rank > best) && region.areas.iter().any(|area| is_inside(area, place)) {
            found = Some((link, rank));
        }
    }
    found.map(|(region, _)| region)
}
