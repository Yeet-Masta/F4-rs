//! Fewer triangles for what is far away.

use std::ops::Range;

use f4_core::settings::settings;

settings! {
    /// From where on meshes have fewer triangles.
    pub struct DetailSettings {
        /// Farther than this, only the first group of triangles is drawn.
        first: f32 = Preferences("fMeshLODLevel1FadeDist:Display", 3500.0),
        /// Farther than this, only the first two are.
        second: f32 = Preferences("fMeshLODLevel2FadeDist:Display", 2000.0),
        /// As `first`, for trees whose branches move.
        first_of_trees: f32 = Preferences("fMeshLODLevel1FadeTreeDistance:Display", 2844.0),
        /// As `second`, for trees whose branches move.
        second_of_trees: f32 = Preferences("fMeshLODLevel2FadeTreeDistance:Display", 2048.0),
        /// As `first`, in rooms.
        first_in_rooms: f32 = Preferences("fInteriorMeshLODLevel1FadeDist:Display", 2600.0),
        /// As `second`, in rooms.
        second_in_rooms: f32 = Preferences("fInteriorMeshLODLevel2FadeDist:Display", 1950.0),
        /// The factor for all of these.
        scale: f32 = Preferences("fMeshLODFadeScalar:Display", 1.0),
        /// The radius of a mesh for which the distances are right.
        radius: f32 = Preferences("fMeshLODFadeBoundDefault:Display", 256.0),
        /// The factor for the distances of something that is twice as large.
        factor_for_double: f32 = Preferences("fMeshLODFadePercentDefault:Display", 1.2),
        /// How long a group takes to appear or to disappear, in seconds.
        seconds: f32 = Ini("fMeshLODFadeTime:Display", 1.0),
    }
}

/// What the distances for the triangles of something depend on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    /// Most things. Those in rooms have other distances.
    Thing {
        /// Whether it is in a room.
        is_in_room: bool,
    },
    /// A tree whose branches move. Its size does not count.
    Tree {
        /// Whether it is in a room.
        is_in_room: bool,
    },
}

impl DetailSettings {
    /// From where on something with this radius has one group of triangles, and from where on two.
    pub fn distances(&self, build: Build, radius: f32) -> [f32; 2] {
        let in_rooms = [self.first_in_rooms, self.second_in_rooms];
        let (distances, factor) = match build {
            Build::Thing { is_in_room } => {
                let outside = [self.first, self.second];
                let doublings = (radius / self.radius).ln() * std::f32::consts::LN_2.recip();
                (if is_in_room { in_rooms } else { outside }, self.factor_for_double.powf(doublings))
            }
            Build::Tree { is_in_room: false } => ([self.first_of_trees, self.second_of_trees], 1.0),
            Build::Tree { is_in_room: true } => (in_rooms, 1.0),
        };
        distances.map(|distance| distance * self.scale * factor)
    }

    /// How much of a group appears or disappears in a time.
    fn step(&self, seconds: f32) -> f32 {
        const SHORTEST: f32 = 0.001;
        seconds / if self.seconds > 0.0 { self.seconds } else { SHORTEST }
    }
}

/// How many of the three groups of triangles of a mesh are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detail {
    groups: u8,
    change: Change,
}

/// What happens to the group after those that are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    /// It is not drawn.
    None,
    /// This much of it has appeared.
    Appears(f32),
    /// This much of it is left.
    Disappears(f32),
}

/// Which triangles of a mesh are drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Triangles {
    /// Those that are drawn as they are.
    pub solid: Range<u32>,
    /// Those that appear or disappear now, and how much of them is there, from 0 to 1.
    pub fading: Option<(Range<u32>, f32)>,
}

/// Something that nobody has looked at yet: it has only the first group.
impl Default for Detail {
    fn default() -> Self {
        Self { groups: 1, change: Change::None }
    }
}

impl Detail {
    /// All groups.
    pub const MOST: u8 = 3;

    /// Something that always has this many groups.
    pub fn with_groups(groups: u8) -> Self {
        Self { groups, change: Change::None }
    }

    /// How many groups are drawn in full.
    pub fn groups(self) -> u8 {
        self.groups
    }

    /// How much of the next group is there, from 0 to 1, if that one appears or disappears.
    pub fn next_group(self) -> Option<f32> {
        match self.change {
            Change::None => None,
            Change::Appears(part) | Change::Disappears(part) => Some(part),
        }
    }

    /// The triangles of a mesh whose groups have these sizes.
    pub fn triangles(self, groups: [u32; 3]) -> Triangles {
        let start = |group: u8| groups.iter().take(group.into()).fold(0_u32, |sum, &size| sum.saturating_add(size));
        let fading = self.next_group().map(|part| (start(self.groups)..start(self.groups + 1), part));
        Triangles { solid: 0..start(self.groups), fading }
    }

    /// Follows the distance. Something with `solidity` has been seen lately and is this solid. Its groups then fade one
    /// after the other, and otherwise they change at once.
    pub(super) fn update(
        &mut self,
        distance: f32,
        [first, second]: [f32; 2],
        solidity: Option<f32>,
        seconds: f32,
        settings: &DetailSettings,
    ) {
        // While it is not solid, it stays as it is.
        let wanted = match solidity {
            Some(solidity) if solidity != 1.0 => self.groups,
            _ if distance > first => 1,
            _ if distance > second => 2,
            _ => Self::MOST,
        };
        if solidity.is_none() {
            // A group that fades comes to its end first, as in the original.
            if self.change == Change::None {
                self.groups = wanted;
            }
            self.change = Change::None;
            return;
        }
        self.change = match self.change {
            Change::Appears(part) => match (part + settings.step(seconds)).min(1.0) {
                1.0 => {
                    self.groups += 1;
                    Change::None
                }
                part => Change::Appears(part),
            },
            Change::Disappears(part) => match (part - settings.step(seconds)).max(0.0) {
                0.0 => Change::None,
                part => Change::Disappears(part),
            },
            Change::None if self.groups < wanted => Change::Appears(0.0),
            Change::None if self.groups > wanted => {
                self.groups = wanted;
                Change::Disappears(1.0)
            }
            Change::None => Change::None,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_appear_one_after_the_other() {
        let settings = DetailSettings { seconds: 0.5, ..DetailSettings::default() };
        let mut detail = Detail::default();
        let mut go = |distance: f32, solidity| {
            detail.update(distance, [3500.0, 2000.0], solidity, 0.25, &settings);
            (detail.groups(), detail.next_group())
        };
        assert_eq!(go(100.0, Some(0.5)), (1, None));
        let steps = [(1, Some(0.0)), (1, Some(0.5)), (2, None), (2, Some(0.0)), (2, Some(0.5)), (3, None), (3, None)];
        for step in steps {
            assert_eq!(go(100.0, Some(1.0)), step);
        }
        // Two groups go at once, but only the nearer one fades.
        for step in [(1, Some(1.0)), (1, Some(0.5)), (1, None)] {
            assert_eq!(go(4000.0, Some(1.0)), step);
        }
        assert_eq!(go(3000.0, None), (2, None));
    }

    #[test]
    fn triangles_are_in_groups() {
        let detail = Detail { groups: 1, change: Change::Appears(0.25) };
        let sizes = [10, 20, 30];
        assert_eq!(detail.triangles(sizes), Triangles { solid: 0..10, fading: Some((10..30, 0.25)) });
        let detail = Detail::with_groups(Detail::MOST);
        assert_eq!(detail.triangles(sizes), Triangles { solid: 0..60, fading: None });
    }
}
