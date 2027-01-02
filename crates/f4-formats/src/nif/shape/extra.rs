//! Questions about the groups of a shape, its levels and its vertices that nothing in the game asks, but plugins may.

use f4_core::crc::crc32;

use super::{LevelsTriShape, Segments, VertexLayout, VertexPart};

/// What the levels of a [`LevelsTriShape`] are asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Levels {
    /// This many, from the simplest on.
    First(usize),
    /// Only the one with this number.
    Only(usize),
}

impl LevelsTriShape {
    /// How many triangles are drawn for levels.
    pub fn triangles_of(&self, levels: Levels) -> u32 {
        match levels {
            Levels::First(count) => self.triangles.iter().take(count).copied().fold(0, u32::wrapping_add),
            Levels::Only(level) => self.triangles.get(level).copied().unwrap_or(0),
        }
    }

    /// Where the triangles of levels start among the indices of the shape.
    pub fn first_index_of(&self, levels: Levels) -> u32 {
        const CORNERS: u32 = 3;
        match levels {
            Levels::First(_) => 0,
            Levels::Only(level) => self.triangles_of(Levels::First(level)).wrapping_mul(CORNERS),
        }
    }

    /// Whether there is anything to draw for levels, or for those that it is fading to.
    pub fn is_drawn(&self, levels: Levels, fading_to: Option<Levels>) -> bool {
        [Some(levels), fading_to].into_iter().flatten().any(|levels| self.triangles_of(levels) != 0)
    }
}

impl Segments {
    /// How many groups there are that are not parts of others.
    fn top_count(&self) -> usize {
        if self.has_parts() { self.tops.len() } else { self.segments.len() }
    }

    /// Whether groups have parts. Only then it is known what they are of.
    fn has_parts(&self) -> bool {
        !self.uses.is_empty()
    }

    /// The place in the list of the group with this number, without counting parts.
    fn place_of_top(&self, group: usize) -> Option<usize> {
        if self.has_parts() { self.tops.get(group).map(|&top| top as usize) } else { Some(group) }
    }

    /// How many triangles are in groups. Some files say twice that in [`Self::triangles`].
    pub fn total_triangles(&self) -> u32 {
        let places = (0..self.top_count()).filter_map(|group| self.place_of_top(group));
        places.filter_map(|place| self.segments.get(place)).map(|segment| segment.triangles).fold(0, u32::wrapping_add)
    }

    /// The group that a triangle is in, and which of its parts, if it is in one.
    pub fn group_of_triangle(&self, triangle: u32) -> Option<(usize, Option<usize>)> {
        let has_it = |place: usize| {
            self.segments.get(place).is_some_and(|segment| {
                triangle.checked_sub(segment.start / 3).is_some_and(|number| number < segment.triangles)
            })
        };
        let group = (0..self.top_count()).find(|&group| self.place_of_top(group).is_some_and(has_it))?;
        let place = self.place_of_top(group)?;
        let parts = if self.has_parts() { self.segments.get(place)?.parts as usize } else { 0 };
        // A wrong file can say any number.
        let parts = parts.min(self.segments.len());
        Some((group, (0..parts).find(|part| has_it(place + 1 + part))))
    }

    /// The numbers of the parts of a group that belong to a bone.
    pub fn parts_of_bone(&self, group: usize, bone: &str) -> Vec<usize> {
        let bone = crc32(0, bone.bytes().map(|letter| letter.to_ascii_lowercase()));
        let Some(place) = self.place_of_top(group).filter(|_| self.has_parts()) else { return Vec::new() };
        let parts = self.segments.get(place).map_or(0, |segment| segment.parts as usize);
        let uses = self.uses.iter().skip(place + 1).take(parts);
        uses.enumerate().filter(|(_, part)| part.bone == bone).map(|(number, _)| number).collect()
    }

    /// Whether groups and parts refer to each other as they should, and no part has more than what it is a part of.
    pub fn is_valid(&self) -> bool {
        const NONE: u32 = u32::MAX;
        let count = self.segments.len();
        let tops_are_right = self.tops.iter().all(|&top| {
            let segment = self.segments.get(top as usize);
            segment.is_some_and(|segment| segment.parent == NONE)
        });
        tops_are_right
            && self.segments.iter().enumerate().all(|(number, segment)| {
                let fits = match self.segments.get(segment.parent as usize) {
                    _ if segment.parent == NONE => true,
                    Some(parent) => {
                        segment.parts == 0
                            && parent.triangles >= segment.triangles
                            && (segment.triangles == 0 || parent.start <= segment.start)
                    }
                    None => false,
                };
                let parts = segment.parts as usize;
                let mut children = (number + 1..).take(parts.min(count)).map(|child| self.segments.get(child));
                let has_children = children.all(|child| child.is_some_and(|child| child.parent as usize == number));
                fits && parts < count && has_children
            })
    }
}

impl VertexLayout {
    /// The first bit that says that a part is there, and the first that says that it has full precision.
    const IS_THERE: u32 = 44;
    const IS_FULL: u32 = 54;

    /// Whether the two bits for a part are both set or both clear.
    pub fn has_same_bits(self, part: VertexPart) -> bool {
        let bit = |first: u32| self.bits >> (first + part as u32) & 1;
        bit(Self::IS_THERE) == bit(Self::IS_FULL)
    }
}

/// Puts a [`VertexLayout`] together, part by part.
///
/// Parts of full precision are in a buffer of their own, so each of the two has its own places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Packing {
    /// The layout so far, without the size of a vertex.
    pub bits: u64,
    /// The size so far of a vertex in each buffer, in bytes: of half floats and bytes, and of full precision.
    pub sizes: [u32; 2],
}

impl Packing {
    /// Adds a part with this many bytes, and gives its place.
    pub fn add(&mut self, part: VertexPart, size: u32, is_full: bool) -> u32 {
        let part = part as u32;
        let own = &mut self.sizes[usize::from(is_full)];
        let place = *own;
        *own += size;
        // Positions are always at the start, so there is no place for theirs.
        if part != 0 {
            let first = part * 4 + 4;
            // A place is stored in units of four bytes. The original does not cut off what does not fit.
            self.bits = self.bits & !(0xf << first) | u64::from(place) << (first - 2);
        }
        let bit = if is_full { VertexLayout::IS_FULL } else { VertexLayout::IS_THERE };
        self.bits |= 1 << (bit + part);
        place
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nif::shape::{Segment, SegmentUse};

    fn segments() -> Segments {
        let segment = |start, triangles, parent, parts| Segment { start, triangles, parent, parts };
        let of = |bone: &[u8]| SegmentUse { slot: 0, bone: crc32(0, bone.iter().copied()), cuts: Vec::new() };
        Segments {
            triangles: 20,
            segments: vec![
                segment(0, 4, u32::MAX, 0),
                segment(12, 6, u32::MAX, 2),
                segment(12, 2, 1, 0),
                segment(21, 3, 1, 0),
            ],
            tops: vec![0, 1],
            uses: vec![of(b""), of(b""), of(b"arm"), of(b"arm")],
            file: Box::default(),
        }
    }

    #[test]
    fn triangles_are_in_groups() {
        let segments = segments();
        assert_eq!(segments.total_triangles(), 10);
        let groups = [3, 4, 6, 7, 9, 10].map(|triangle| segments.group_of_triangle(triangle));
        let expected = [(0, None), (1, Some(0)), (1, None), (1, Some(1)), (1, Some(1))].map(Some);
        assert_eq!(groups[..5], expected);
        assert_eq!(groups[5], None);
        assert_eq!(segments.parts_of_bone(1, "Arm"), [0, 1]);
        assert!(segments.parts_of_bone(0, "Arm").is_empty() && segments.parts_of_bone(9, "Arm").is_empty());
    }

    #[test]
    fn wrong_groups_are_found() {
        assert!(segments().is_valid());
        let is_valid = |change: fn(&mut Segments)| {
            let mut segments = segments();
            change(&mut segments);
            segments.is_valid()
        };
        assert!(!is_valid(|segments| segments.tops[1] = 2));
        assert!(!is_valid(|segments| segments.segments[1].parts = 3));
        assert!(!is_valid(|segments| segments.segments[2].triangles = 7));
        assert!(!is_valid(|segments| segments.segments[3].start = 9));
        assert!(!is_valid(|segments| segments.segments[3].parent = 0));
    }

    #[test]
    fn wrong_numbers_do_no_harm() {
        let mut segments = segments();
        (segments.segments[0].triangles, segments.segments[1].parts) = (u32::MAX, u32::MAX);
        assert_eq!(segments.total_triangles(), 5);
        segments.segments[0].triangles = 4;
        assert_eq!(segments.group_of_triangle(6), Some((1, None)));
    }

    #[test]
    fn layouts_grow() {
        let mut packing = Packing::default();
        let places = [
            packing.add(VertexPart::Position, 8, false),
            packing.add(VertexPart::Texture, 4, false),
            packing.add(VertexPart::Normal, 4, false),
            packing.add(VertexPart::Color, 16, true),
        ];
        assert_eq!((places, packing.sizes), ([0, 8, 12, 0], [16, 16]));
        let layout = VertexLayout { bits: packing.bits };
        assert_eq!(layout.offset(VertexPart::Texture), Some(8));
        assert_eq!(layout.offset(VertexPart::Normal), Some(12));
        assert!(layout.has_same_bits(VertexPart::Bones) && !layout.has_same_bits(VertexPart::Color));
    }
}
