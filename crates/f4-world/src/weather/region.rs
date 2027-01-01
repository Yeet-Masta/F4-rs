//! Regions: which one the weather of a place comes from.

use f4_forms::{
    Forms, Link,
    cell::Cell,
    region::{Region, RegionArea, RegionEntry, RegionEntryKind},
    sky::ClimateWeather,
};
use glam::Vec2;

use super::{Surroundings, WeatherChances};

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

/// The region that a place in a cell outside has its weather from. One that overrides others wins, and then the one with
/// the highest priority.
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
        if found.is_none_or(|(_, best)| rank > best) && region.areas.iter().any(|area| contains(area, place)) {
            found = Some((link, rank));
        }
    }
    found.map(|(region, _)| region)
}

/// Whether a place is in an area.
fn contains(area: &RegionArea, place: Vec2) -> bool {
    let corners = || area.corners.iter().copied().map(Vec2::from);
    let Some((least, most)) = corners()
        .map(|corner| (corner, corner))
        .reduce(|(least, most), (corner, _)| (least.min(corner), most.max(corner)))
    else {
        return false;
    };
    if area.corners.len() < 3 || place.cmplt(least).any() || place.cmpgt(most).any() {
        return false;
    }
    // The original goes through the corners from the last to the first, which only matters for rounding.
    let starts = corners().rev();
    let ends = corners().rev().cycle().skip(1);
    // A line to the east crosses the border an odd number of times.
    let crossings = starts.zip(ends).filter(|&(start, end)| {
        let is_level = (start.y > place.y) != (end.y > place.y);
        let is_east = |x: f32| x > place.x;
        is_level
            && (is_east(start.x) && is_east(end.x)
                || (is_east(start.x) || is_east(end.x)) && is_east(crossing(start, end, place.y)))
    });
    crossings.count() % 2 == 1
}

/// How far in the east a side of an area is at some height.
fn crossing(start: Vec2, end: Vec2, y: f32) -> f32 {
    end.x - (start.x - end.x) / (start.y - end.y) * (end.y - y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn areas_can_have_a_dent() {
        let corners = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [5.0, 2.0], [0.0, 10.0]];
        let area = RegionArea { corners, fade_distance: 0 };
        let inside = [[5.0, 1.0], [1.0, 7.0], [5.0, 5.0], [11.0, 1.0]].map(|place| contains(&area, place.into()));
        assert_eq!(inside, [true, true, false, false]);
    }
}
