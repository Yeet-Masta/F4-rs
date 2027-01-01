//! What one does not see of a head because of what somebody wears.

use f4_core::name::Name;
use f4_formats::nif::{
    Block, Nif,
    shape::{Segments, TriShape},
};
use f4_forms::{Form, Forms, head::HeadPart, person::Person, race::RaceNumbers};

use super::parts::{self, kind, parts};

/// Hides what clothes cover of a head. `covered` has a bit for each place of the body that somebody wears something on.
///
/// The shapes in the mesh have the names of the parts that they are, as in the game's own files.
pub fn hide_covered(mesh: &mut Nif, person: &Person, forms: &Forms, covered: u32) {
    /// The flag of something in a mesh that one does not see.
    const HIDDEN: u32 = 1;
    let Some((race, _)) = parts::race(person, forms) else { return };
    let covers = Covers { numbers: &race.data.numbers, covered };
    let parts = parts(person, forms);
    let [hair, beard] = [kind::HAIR, kind::BEARD].map(|kind| {
        let first = parts.iter().find(|part| part.data.kind == kind);
        first.map(|first| names_with_extras(first, forms)).unwrap_or_default()
    });
    for block in &mut mesh.blocks {
        let (shape, segments): (&mut TriShape, Option<&Segments>) = match block {
            Block::BSTriShape(shape) => (shape, None),
            Block::BSSubIndexTriShape(segmented) => (&mut segmented.shape, Some(&segmented.segments)),
            _ => continue,
        };
        let name = shape.geometry.placed.object.name;
        let places = if hair.contains(&name) {
            covers.hair()
        } else if beard.contains(&name) {
            covers.beard()
        } else {
            Vec::new()
        };
        if covers.whole_head() || hide_groups(&mut shape.triangles, segments, &places) {
            shape.geometry.placed.flags |= HIDDEN;
        }
    }
}

/// The names of a part and of all that belongs to it.
fn names_with_extras(part: &Form<HeadPart>, forms: &Forms) -> Vec<Name> {
    let (mut names, mut left) = (Vec::new(), vec![part]);
    while let Some(part) = left.pop() {
        let Some(name) = part.name.filter(|name| !names.contains(name)) else { continue };
        names.push(name);
        left.extend(part.data.extra_parts.iter().flatten().filter_map(|&extra| forms.get(extra)));
    }
    names
}

/// Which places of the body are covered, for a race.
struct Covers<'a> {
    numbers: &'a RaceNumbers,
    covered: u32,
}

/// A place of the body, and whether something covers it.
type Place = (i32, bool);

impl Covers<'_> {
    /// Whether something covers a place. Races have -1 for places that they do not have.
    fn place(&self, number: i32) -> Place {
        let bit = u32::try_from(number).ok().and_then(|number| 1_u32.checked_shl(number));
        (number, bit.is_some_and(|bit| self.covered & bit != 0))
    }

    fn whole_head(&self) -> bool {
        self.place(self.numbers.head).1
    }

    /// The top of the hair, and its sides.
    fn hair(&self) -> Vec<Place> {
        vec![self.place(self.numbers.hair), self.place(self.numbers.hair.wrapping_add(1))]
    }

    fn beard(&self) -> Vec<Place> {
        vec![self.place(self.numbers.beard)]
    }
}

/// Takes away the triangles of groups at places that are covered. Gives whether all of the shape has to be hidden.
///
/// That is so if the shape has no group for a covered place. The last place decides about it: hair without groups is
/// there under a hat that only covers its top. This is how the original does it.
fn hide_groups(triangles: &mut Vec<[u16; 3]>, segments: Option<&Segments>, places: &[Place]) -> bool {
    /// What the original adds to a place for the number of its groups.
    const FIRST: i32 = 30;
    /// What a group has in place of another one if it is not a part of any.
    const NO_PARENT: u32 = u32::MAX;
    let mut is_hidden = false;
    let mut hidden = Vec::new();
    for &(number, is_covered) in places {
        let groups = segments.into_iter().flat_map(|segments| segments.segments.iter().zip(&segments.uses));
        let number = number.wrapping_add(FIRST);
        let mut groups = groups
            .filter(|(group, of)| group.parent != NO_PARENT && i64::from(of.slot) == i64::from(number))
            .peekable();
        if groups.peek().is_none() {
            is_hidden = is_covered;
        } else if is_covered {
            hidden.extend(groups.map(|(group, _)| {
                let start = group.start as usize / 3;
                start..start.saturating_add(group.triangles as usize)
            }));
        }
    }
    let mut number = 0;
    triangles.retain(|_| {
        let is_kept = !hidden.iter().any(|group| group.contains(&number));
        number += 1;
        is_kept
    });
    is_hidden
}

#[cfg(test)]
mod tests {
    use f4_formats::nif::shape::{Segment, SegmentUse};

    use super::*;

    /// A shape with two triangles in each of these groups, which are parts of another one.
    fn groups(slots: &[u32]) -> Segments {
        let count = slots.len() as u32;
        let whole = Segment { start: 0, triangles: count * 2, parent: u32::MAX, parts: count };
        let parts = (0..count).map(|place| Segment { start: place * 6, triangles: 2, parent: 0, parts: 0 });
        let of = |slot| SegmentUse { slot, bone: 0, cuts: Vec::new() };
        Segments {
            triangles: count * 2,
            segments: [whole].into_iter().chain(parts).collect(),
            tops: vec![0],
            uses: [0].iter().chain(slots).map(|&slot| of(slot)).collect(),
            file: Box::default(),
        }
    }

    #[test]
    fn hats_hide_the_groups_below_them() {
        // The top of the hair is at the first place of the body, and its sides at the second one.
        let segments = groups(&[30, 31, 7]);
        let left = |top, sides| {
            let mut triangles: Vec<_> = (0..6).map(|number| [number; 3]).collect();
            let is_hidden = hide_groups(&mut triangles, Some(&segments), &[(0, top), (1, sides)]);
            (is_hidden, triangles.iter().map(|[number, ..]| *number).collect::<Vec<_>>())
        };
        assert_eq!(left(false, false), (false, vec![0, 1, 2, 3, 4, 5]));
        assert_eq!(left(true, false), (false, vec![2, 3, 4, 5]));
        assert_eq!(left(false, true), (false, vec![0, 1, 4, 5]));
        assert_eq!(left(true, true), (false, vec![4, 5]));
    }

    #[test]
    fn hair_without_groups_goes_by_its_sides() {
        let is_hidden = |places: &[Place]| hide_groups(&mut vec![[0; 3]], None, places);
        assert!(!is_hidden(&[(0, true), (1, false)]));
        assert!(is_hidden(&[(0, false), (1, true)]));
        assert!(!is_hidden(&[]));
    }

    #[test]
    fn races_can_lack_places() {
        let numbers = RaceNumbers { head: -1, hair: 31, beard: 5, ..RaceNumbers::default() };
        let covers = Covers { numbers: &numbers, covered: u32::MAX };
        assert!(!covers.whole_head());
        // There are only 32 places.
        assert_eq!(covers.hair(), [(31, true), (32, false)]);
        assert_eq!(covers.beard(), [(5, true)]);
    }
}
