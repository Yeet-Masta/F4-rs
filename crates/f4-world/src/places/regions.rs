//! Regions: which ones a point is in, and what of theirs counts there.

use f4_forms::{
    Form, Forms, Link,
    cell::Cell,
    music::MusicType,
    region::{Region, RegionArea, RegionEntry, RegionEntryKind, RegionSound},
    world::World,
};
use glam::Vec2;

/// The flag in the record of a region outside of which players cannot go.
const IS_BORDER: u32 = 1 << 6;

/// What a region can have. Only the first entry of each kind counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Weather,
    Map,
    Sound,
}

fn entry(region: &Region, kind: Kind) -> Option<&RegionEntry> {
    region.entries.iter().find(|entry| match entry.kind {
        RegionEntryKind::Weather(_) => kind == Kind::Weather,
        RegionEntryKind::Map(_) => kind == Kind::Map,
        RegionEntryKind::Sound { .. } => kind == Kind::Sound,
        RegionEntryKind::Landscape(_) | RegionEntryKind::Grass => false,
    })
}

/// Whether a point is inside of an area.
pub fn is_inside(area: &RegionArea, point: Vec2) -> bool {
    let corners = &area.corners;
    if corners.len() < 3 {
        return false;
    }
    let is_near = |axis: usize| {
        let (least, highest) = corners.iter().fold((f32::MAX, f32::MIN), |(least, highest), corner| {
            (
                if corner[axis] < least { corner[axis] } else { least },
                if corner[axis] > highest { corner[axis] } else { highest },
            )
        });
        !(point[axis] < least || point[axis] > highest)
    };
    if !is_near(0) || !is_near(1) {
        return false;
    }
    // From the last corner to the first, as the original has them. That only matters for rounding.
    let starts = corners.iter().rev();
    let ends = corners.iter().rev().cycle().skip(1);
    // A line to the east leaves the area an odd number of times if it begins inside.
    starts.zip(ends).filter(|&(&start, &end)| is_crossed(start, end, point)).count() % 2 == 1
}

/// Whether a line from `point` to the east crosses a side of an area.
fn is_crossed(start: [f32; 2], end: [f32; 2], point: Vec2) -> bool {
    let are_east = [start[0] > point.x, end[0] > point.x];
    let is_east = match are_east {
        [true, true] => true,
        [false, false] => false,
        _ => {
            let along = [start[0] - end[0], start[1] - end[1]];
            end[0] - along[0] / along[1] * (end[1] - point.y) > point.x
        }
    };
    is_east && (start[1] > point.y) != (end[1] > point.y)
}

fn is_in_region(region: &Region, point: Vec2) -> bool {
    region.areas.iter().any(|area| is_inside(area, point))
}

fn is_in(region: &Region, world: Link<World>) -> bool {
    region.world.is_some_and(|other| other.id == world.id)
}

/// The regions of a world, the last one of the plugins first.
fn regions_of(world: Link<World>, forms: &Forms) -> impl Iterator<Item = &Form<Region>> {
    let regions = forms.regions.iter().rev().filter(|region| !region.is_deleted());
    regions.filter(move |region| is_in(&region.data, world))
}

/// Whether a player may be at a point of a world. They may be anywhere if it has no borders.
pub fn is_within_borders(world: Link<World>, point: Vec2, forms: &Forms) -> bool {
    let mut has_borders = false;
    for region in regions_of(world, forms).filter(|region| region.flags & IS_BORDER != 0) {
        has_borders = true;
        if is_in_region(&region.data, point) {
            return true;
        }
    }
    !has_borders
}

/// The name that players see for a point of a world: that of a region on the map, or of the world. It is empty if
/// none has one; the original then shows the setting `sDefaultCellName`.
///
/// If there is a `cell` at the point, only its regions count, mixed with each other. The names of squares of land
/// themselves are never shown.
pub fn map_name(world: Link<World>, cell: Option<Link<Cell>>, point: Vec2, forms: &Forms) -> &str {
    let is_there = |region: &&Form<Region>| is_in_region(&region.data, point);
    let name = match cell.and_then(|cell| forms.get(cell)) {
        Some(cell) => {
            let regions = cell.data.regions.iter().filter_map(|&region| forms.get(region));
            let regions = regions.filter(|region| !region.is_deleted() && is_in(&region.data, world));
            blended_name(regions.filter(is_there))
        }
        None => highest_name(regions_of(world, forms).filter(is_there)),
    };
    let title = || forms.get(world).and_then(|world| world.data.title.as_deref());
    name.filter(|name| !name.is_empty()).or_else(title).unwrap_or_default()
}

fn names<'a>(regions: impl Iterator<Item = &'a Form<Region>>) -> impl Iterator<Item = (&'a RegionEntry, &'a str)> {
    regions.filter_map(|region| match entry(&region.data, Kind::Map)? {
        entry @ RegionEntry { kind: RegionEntryKind::Map(name), .. } => Some((entry, name.as_str())),
        _ => None,
    })
}

/// The name of the region that counts most.
fn highest_name<'a>(regions: impl Iterator<Item = &'a Form<Region>>) -> Option<&'a str> {
    let mut found: Option<(&RegionEntry, &str)> = None;
    for (entry, name) in names(regions) {
        let counts_more =
            |(old, _): (&RegionEntry, _)| (entry.is_override, entry.priority) > (old.is_override, old.priority);
        if found.is_none_or(counts_more) {
            found = Some((entry, name));
        }
    }
    found.map(|(_, name)| name)
}

/// The name that the game gets if it mixes what all these regions say.
fn blended_name<'a>(regions: impl DoubleEndedIterator<Item = &'a Form<Region>>) -> Option<&'a str> {
    // Each one was put in front of the others.
    let regions: Vec<_> = names(regions.rev()).collect();
    if regions.iter().any(|(entry, _)| entry.is_override) {
        let overrides = regions.iter().filter(|(entry, _)| entry.is_override);
        // One with the priority 0 never counts.
        return overrides
            .fold(
                (0, None),
                |(highest, name), (entry, other)| {
                    if entry.priority > highest { (entry.priority, Some(*other)) } else { (highest, name) }
                },
            )
            .1;
    }
    let mut regions = regions.into_iter();
    let (first, mut name) = regions.next()?;
    let mut priority = first.priority;
    for (entry, other) in regions {
        if entry.priority > priority {
            name = other;
        }
        priority = mixed_priority(priority, entry.priority);
    }
    Some(name)
}

/// The priority of two regions together, between theirs, nearer to the one that is farther from the middle.
fn mixed_priority(one: u8, other: u8) -> u8 {
    const HIGHEST: f32 = 100.0;
    let [one, other] = [one, other].map(f32::from);
    let mixed = (HIGHEST - one) * other + one * one + ((HIGHEST - other) * one + other * other);
    (mixed * 0.005).floor() as u8
}

/// What regions do around the player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surroundings {
    /// What can be heard.
    pub sounds: Vec<RegionSound>,
    /// The regions with borders that belong to the square of land, wherever in it the player is.
    pub borders: Vec<Link<Region>>,
    /// The region whose weather there is. In rooms, it stays the last one outside.
    pub weather: Option<Link<Region>>,
    /// The music.
    pub music: Option<Link<MusicType>>,
    /// How precisely the game looks for what is hidden behind something.
    pub occlusion_accuracy: f32,
    /// How much farther or nearer the game draws simpler objects.
    pub distance_change: f32,
    /// Whether the player is within the borders of the world.
    pub is_within_borders: bool,
    /// Whether the whole square of land is.
    pub is_square_within_borders: bool,
}

impl Surroundings {
    /// What there is at a point of a cell. `before` is where the player was last, and `occlusion_accuracy` what the
    /// game uses without regions.
    pub fn at(cell: &Cell, point: Vec2, occlusion_accuracy: f32, before: &Self, forms: &Forms) -> Self {
        let mut found = Self { occlusion_accuracy, distance_change: 1.0, ..Self::default() };
        let Some(square) = cell.position() else {
            found.weather = before.weather;
            return found;
        };
        let mut loudest: Option<&RegionEntry> = None;
        for &link in &cell.regions {
            let Some(region) = forms.get(link).filter(|region| !region.is_deleted()) else { continue };
            let is_elsewhere = region.data.world.is_some_and(|world| cell.world.is_none_or(|own| own.id != world.id));
            if is_elsewhere || region.data.areas.is_empty() {
                continue;
            }
            found.draw(&region.data);
            let is_border = region.flags & IS_BORDER != 0;
            if is_border {
                found.borders.push(link);
            }
            let Some(area) = region.data.areas.iter().find(|area| is_inside(area, point)) else { continue };
            found.hear(&region.data, &mut loudest, forms);
            if is_border {
                found.is_within_borders = true;
                found.is_square_within_borders |= corners(square).iter().all(|&corner| is_inside(area, corner));
            }
            let weather = entry(&region.data, Kind::Weather);
            let old = found.weather.and_then(|old| entry(&forms.get(old)?.data, Kind::Weather));
            let rank = |entry: &RegionEntry| (entry.is_override, entry.priority);
            if weather.is_some_and(|new| old.is_none_or(|old| rank(new) > rank(old))) {
                found.weather = Some(link);
            }
        }
        found
    }

    /// Takes over how a region is drawn, which counts for the whole square of land.
    fn draw(&mut self, region: &Region) {
        if region.occlusion_accuracy >= self.occlusion_accuracy {
            self.occlusion_accuracy = region.occlusion_accuracy;
        }
        let change = if region.distance_change == 0.0 { 1.0 } else { region.distance_change };
        if change < self.distance_change {
            self.distance_change = change;
        }
    }

    /// Adds what can be heard in a region. `loudest` is the one that counts instead of others.
    fn hear<'a>(&mut self, region: &'a Region, loudest: &mut Option<&'a RegionEntry>, forms: &Forms) {
        let Some(entry) = entry(region, Kind::Sound) else { return };
        let RegionEntryKind::Sound { music, sounds } = &entry.kind else { return };
        let music = music.filter(|&music| forms.get(music).is_some());
        if entry.is_override && loudest.is_none_or(|old| old.priority < entry.priority) {
            self.sounds.clear();
            self.music = music.or(self.music);
            *loudest = Some(entry);
        } else if loudest.is_some() {
            return;
        }
        let exists = |sound: &&RegionSound| sound.sound.is_none_or(|sound| forms.get(sound).is_some());
        self.sounds.extend(sounds.iter().filter(exists));
        let priority = |music: Link<MusicType>| forms.get(music).map_or(u8::MAX, |music| music.data.priority);
        if let Some(music) = music
            && self.music.is_none_or(|old| priority(music) < priority(old))
        {
            self.music = Some(music);
        }
    }
}

/// The corners of a square of land.
fn corners(square: [i32; 2]) -> [Vec2; 4] {
    let [x, y] = square.map(|place| place as f32 * Cell::SIZE);
    [[0.0, 0.0], [0.0, Cell::SIZE], [Cell::SIZE, 0.0], [Cell::SIZE, Cell::SIZE]]
        .map(|[east, north]| Vec2::new(x + east, y + north))
}
