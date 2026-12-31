//! Regions: parts of a world with their own weather and sounds.

use f4_formats::plugin::Tag;

use crate::{
    Any, FormType, Link,
    music::MusicType,
    record::Field,
    sky::{ClimateWeather, read_weathers},
    sound::Sound,
};

/// A part of a world.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Region {
    /// The world.
    pub world: Option<Link<Any>>,
    /// Its areas. Those whose border crosses itself are not here.
    pub areas: Vec<RegionArea>,
    /// What it has.
    pub entries: Vec<RegionEntry>,
    /// How much farther or nearer the game draws simpler objects.
    pub distance_change: f32,
    /// How precisely the game looks for what is hidden behind something.
    pub occlusion_accuracy: f32,
    /// Whether the last entry of the record is in `entries`. The game does not have those for the editor.
    has_last_entry: bool,
}

/// An area of a [`Region`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegionArea {
    /// The corners.
    pub corners: Vec<[f32; 2]>,
    /// How far from the border the region begins to be as strong as it gets.
    pub fade_distance: u32,
}

/// Something that a [`Region`] has.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionEntry {
    /// Whether it counts instead of that of other regions.
    pub is_override: bool,
    /// Which region counts if there are several. The greatest number wins, at most 100.
    pub priority: u8,
    /// What it is.
    pub kind: RegionEntryKind,
}

/// What a [`RegionEntry`] is.
#[derive(Clone, Debug, PartialEq)]
pub enum RegionEntryKind {
    /// Its weathers, the likeliest first.
    Weather(Vec<ClimateWeather>),
    /// Its name on the map.
    Map(String),
    /// The texture for the shadows of trees.
    Landscape(String),
    /// Grass.
    Grass,
    /// What can be heard.
    Sound {
        /// The music.
        music: Option<Link<MusicType>>,
        /// The sounds.
        sounds: Vec<RegionSound>,
    },
}

/// A sound of a [`Region`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RegionSound {
    /// The sound.
    pub sound: Option<Link<Sound>>,
    /// Bits for the kinds of weather in which it can be heard.
    pub flags: u32,
    /// How likely it is, from 0 to 1.
    pub chance: f32,
}

impl RegionArea {
    /// Whether it has at least three corners and no two parts of its border touch, except where they meet.
    fn is_valid(&self) -> bool {
        // The original goes through the corners from the last to the first, which only matters for rounding.
        let corners: Vec<_> = self.corners.iter().rev().copied().collect();
        let count = corners.len();
        let side = |place: usize| (corners[place], corners[(place + 1) % count]);
        count >= 3
            && (0..count).all(|first| {
                // The last side touches the first one.
                let last = if first == 0 { count - 1 } else { count };
                (first + 2..last).all(|second| !do_touch(side(first), side(second)))
            })
    }
}

/// Whether two straight lines have a point in common.
fn do_touch((start, end): ([f32; 2], [f32; 2]), (other_start, other_end): ([f32; 2], [f32; 2])) -> bool {
    let is_apart = |axis: usize| {
        let (low, high) =
            if end[axis] - start[axis] < 0.0 { (end[axis], start[axis]) } else { (start[axis], end[axis]) };
        if other_start[axis] - other_end[axis] > 0.0 {
            high < other_end[axis] || other_start[axis] < low
        } else {
            high < other_start[axis] || other_end[axis] < low
        }
    };
    if is_apart(0) || is_apart(1) {
        return false;
    }
    let (along_x, along_y) = (end[0] - start[0], end[1] - start[1]);
    let (other_x, other_y) = (other_start[0] - other_end[0], other_start[1] - other_end[1]);
    let (between_x, between_y) = (start[0] - other_start[0], start[1] - other_start[1]);
    let whole = along_y * other_x - along_x * other_y;
    let on_other = along_x * between_y - along_y * between_x;
    let on_this = other_y * between_x - other_x * between_y;
    if whole == 0.0 {
        // They are parallel. For the original, they then touch even if they do not.
        true
    } else if whole > 0.0 {
        !(on_this < 0.0 || on_this > whole || on_other < 0.0 || on_other > whole)
    } else {
        !(on_this > 0.0 || on_this < whole || on_other > 0.0 || on_other < whole)
    }
}

impl RegionEntry {
    /// Reads what kind of entry it is, or gives nothing if there is no such kind.
    fn read(field: &mut Field<'_>) -> Option<Self> {
        const HIGHEST_PRIORITY: u8 = 100;
        const USUAL_PRIORITY: u8 = 50;

        let kind = match field.number::<u32>()? {
            // Objects for the editor.
            2 => {
                field.skip();
                return None;
            }
            3 => RegionEntryKind::Weather(Vec::new()),
            4 => RegionEntryKind::Map("Default Region Name".to_owned()),
            5 => RegionEntryKind::Landscape("Trees\\CanopyShadow.dds".to_owned()),
            6 => RegionEntryKind::Grass,
            7 => RegionEntryKind::Sound { music: None, sounds: Vec::new() },
            _ => {
                field.reject();
                return None;
            }
        };
        let is_override = field.number::<u8>()? != 0;
        let priority = field.number().filter(|&priority| priority <= HIGHEST_PRIORITY).unwrap_or(USUAL_PRIORITY);
        // Two bytes without a meaning.
        field.skip();
        Some(Self { is_override, priority, kind })
    }
}

impl FormType for Region {
    const TAG: Tag = Tag(*b"REGN");

    fn again(&self) -> Self {
        Self { areas: Vec::new(), entries: Vec::new(), has_last_entry: false, ..self.clone() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        // What belongs to an entry comes after it.
        let entry = self.entries.last_mut().filter(|_| self.has_last_entry).map(|entry| &mut entry.kind);
        match (&field.tag.0, entry) {
            (b"WNAM", _) => self.world = field.link(),
            (b"RLDM", _) => field.set(&mut self.distance_change),
            (b"ANAM", _) => field.set(&mut self.occlusion_accuracy),
            // A color for the editor.
            (b"RCLR", _) => field.skip(),
            (b"RPLI", _) => {
                self.areas.push(RegionArea { corners: Vec::new(), fade_distance: field.number().unwrap_or(0) });
            }
            (b"RPLD", _) => {
                if let Some(area) = self.areas.last_mut() {
                    while field.left() >= 8 {
                        let mut corner = [0.0; 2];
                        field.set_all(&mut corner);
                        area.corners.push(corner);
                    }
                }
            }
            (b"RDAT", _) => {
                let entry = RegionEntry::read(field);
                self.has_last_entry = entry.is_some();
                self.entries.extend(entry);
            }
            (b"RDWT", Some(RegionEntryKind::Weather(weathers))) => read_weathers(weathers, field),
            (b"RDMP", Some(RegionEntryKind::Map(name))) => *name = field.translated(),
            (b"ICON", Some(RegionEntryKind::Landscape(shadow))) => *shadow = field.text(),
            (b"RDMO", Some(RegionEntryKind::Sound { music, .. })) => *music = field.link(),
            (b"RDSA", Some(RegionEntryKind::Sound { sounds, .. })) => {
                while field.left() >= 12 {
                    let mut sound = RegionSound { sound: field.link(), ..RegionSound::default() };
                    field.set(&mut sound.flags);
                    field.set(&mut sound.chance);
                    sounds.push(sound);
                }
            }
            // Those of the owner's plugins are empty.
            (b"RDOT" | b"RDGS", _) if field.left() == 0 => field.skip(),
            _ => {}
        }
    }

    fn finish(&mut self, _: u32) {
        self.areas.retain(RegionArea::is_valid);
    }
}
