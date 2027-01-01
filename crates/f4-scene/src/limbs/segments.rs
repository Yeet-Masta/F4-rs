//! Which triangles of a shape are shown, segment by segment.

use std::ops::Range;

use f4_formats::nif::shape::Segments;

/// What a part of a segment is for.
///
/// Skin has parts for the places where clothes can be, and only one of both is shown. A few parts are only shown where
/// a limb is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot(pub u32);

impl Slot {
    /// The end of a limb that came off.
    pub const LIMB_CAP: Self = Self(100);
    /// The end of a body where a limb came off.
    pub const BODY_CAP: Self = Self(101);
    /// The wound of a limb that is crippled.
    pub const WOUND: Self = Self(102);

    /// The part for a place on the body where things are worn. They are counted from 0 here, and from 30 in plugins.
    pub fn worn_at(place: u32) -> Self {
        Self(Self::FIRST_WORN + place)
    }

    /// The part that is shown if there is a Pip-Boy at this place, and only then.
    pub fn with_pip_boy_at(place: u32) -> Self {
        /// The Pip-Boy's own number is 60 in plugins, and these parts have 160.
        const WITH_PIP_BOY: u32 = 130;
        Self(WITH_PIP_BOY + place)
    }

    /// The place on the body that this is for.
    pub fn place(self) -> Option<u32> {
        const PLACES: u32 = 32;
        self.0.checked_sub(Self::FIRST_WORN).filter(|&place| place < PLACES)
    }

    /// Whether it is only shown where a limb is missing or crippled.
    pub fn is_gore(self) -> bool {
        (Self::LIMB_CAP.0..=Self::WOUND.0).contains(&self.0)
    }

    /// The number that the first place has in plugins.
    const FIRST_WORN: u32 = 30;
}

/// Some triangles of a shape, and whether they are shown.
#[derive(Clone, Debug)]
struct Group {
    /// Its triangles among those of the shape.
    triangles: Range<usize>,
    is_hidden: bool,
}

/// A group with the parts that it is divided into.
#[derive(Clone, Debug)]
struct Segment {
    whole: Group,
    parts: Vec<Part>,
}

#[derive(Clone, Debug)]
struct Part {
    group: Group,
    slot: Slot,
    cuts: Vec<f32>,
}

/// The segments of a shape, and which of them are shown.
///
/// A segment that is hidden can still have parts that are shown. One that is shown is drawn as a whole, which is more
/// than its parts in some meshes.
#[derive(Clone, Debug)]
pub struct ShownSegments {
    segments: Vec<Segment>,
}

impl ShownSegments {
    /// The segments of a mesh with this many triangles, all of them shown.
    ///
    /// Triangles that the mesh does not have are left out, as some segments have a few too many.
    pub fn new(segments: &Segments, triangles: usize) -> Self {
        let group = |index: usize| {
            let segment = segments.segments.get(index)?;
            let start = segment.start as usize / 3;
            let end = start.saturating_add(segment.triangles as usize).min(triangles);
            Some((Group { triangles: start.min(end)..end, is_hidden: false }, segment.parts as usize))
        };
        let part = |index: usize| {
            let (group, _) = group(index)?;
            let of = segments.uses.get(index)?;
            Some(Part { group, slot: Slot(of.slot), cuts: of.cuts.clone() })
        };
        let segment = |index: usize| {
            let (whole, parts) = group(index)?;
            Some(Segment { whole, parts: (index + 1..).take(parts).map_while(part).collect() })
        };
        // Without parts, there is no list of those that are not parts.
        let segments = if segments.tops.is_empty() {
            (0..segments.segments.len()).filter_map(segment).collect()
        } else {
            segments.tops.iter().filter_map(|&top| segment(top as usize)).collect()
        };
        Self { segments }
    }

    /// How many segments there are, without their parts.
    pub fn len(&self) -> usize {
        self.segments.len()
    }

    /// Whether there are no segments.
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// What the parts of a segment are for. Empty if it has none.
    pub fn slots(&self, segment: usize) -> impl ExactSizeIterator<Item = Slot> {
        self.parts(segment).iter().map(|part| part.slot)
    }

    /// Whether a mesh has anything of a segment, be it shown or not.
    pub fn has_triangles(&self, segment: usize) -> bool {
        self.segments.get(segment).is_some_and(|segment| !segment.whole.triangles.is_empty())
    }

    /// The triangles of a segment, be they shown or not.
    pub fn triangles(&self, segment: usize) -> Range<usize> {
        self.segments.get(segment).map_or(0..0, |segment| segment.whole.triangles.clone())
    }

    /// The triangles of a part, be they shown or not.
    pub fn triangles_of_part(&self, segment: usize, part: usize) -> Range<usize> {
        self.parts(segment).get(part).map_or(0..0, |part| part.group.triangles.clone())
    }

    /// Where a cut through a part may be: how far along the bone, in game units.
    pub fn cuts(&self, segment: usize, part: usize) -> &[f32] {
        self.parts(segment).get(part).map_or(&[], |part| &part.cuts)
    }

    /// Whether a segment is shown as a whole.
    pub fn is_shown(&self, segment: usize) -> bool {
        self.segments.get(segment).is_some_and(|segment| !segment.whole.is_hidden)
    }

    /// Whether a part is shown.
    pub fn is_part_shown(&self, segment: usize, part: usize) -> bool {
        self.parts(segment).get(part).is_some_and(|part| !part.group.is_hidden)
    }

    /// Shows everything.
    pub fn show_all(&mut self) {
        for segment in 0..self.len() {
            self.show(segment);
        }
    }

    /// Shows a segment with all its parts.
    pub fn show(&mut self, segment: usize) {
        self.set_hidden(segment, false);
    }

    /// Hides a segment with all its parts.
    pub fn hide(&mut self, segment: usize) {
        self.set_hidden(segment, true);
    }

    /// Shows a part. The segment is shown as a whole again when none of its parts is hidden any more.
    pub fn show_part(&mut self, segment: usize, part: usize) {
        let Some(segment) = self.segments.get_mut(segment) else { return };
        let Some(Part { group, .. }) = segment.parts.get_mut(part) else { return };
        if group.is_hidden {
            group.is_hidden = false;
            segment.whole.is_hidden = segment.parts.iter().any(|part| part.group.is_hidden);
        }
    }

    /// Hides a part. The others stay as they are.
    pub fn hide_part(&mut self, segment: usize, part: usize) {
        let Some(segment) = self.segments.get_mut(segment) else { return };
        let Some(Part { group, .. }) = segment.parts.get_mut(part) else { return };
        group.is_hidden = true;
        segment.whole.is_hidden = true;
    }

    /// The triangles that are drawn, in order and without gaps between ranges that touch.
    pub fn ranges(&self) -> Vec<Range<usize>> {
        let mut shown: Vec<_> = self.segments.iter().flat_map(Segment::shown).collect();
        shown.sort_unstable_by_key(|range| range.start);
        let mut ranges: Vec<Range<usize>> = Vec::with_capacity(shown.len());
        for range in shown {
            match ranges.last_mut() {
                Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
                _ => ranges.push(range),
            }
        }
        ranges
    }

    fn parts(&self, segment: usize) -> &[Part] {
        self.segments.get(segment).map_or(&[], |segment| &segment.parts)
    }

    fn set_hidden(&mut self, segment: usize, is_hidden: bool) {
        let Some(segment) = self.segments.get_mut(segment) else { return };
        segment.whole.is_hidden = is_hidden;
        for part in &mut segment.parts {
            part.group.is_hidden = is_hidden;
        }
    }
}

impl Segment {
    /// What is drawn of it.
    fn shown(&self) -> Vec<Range<usize>> {
        let shown = |group: &Group| (!group.is_hidden && !group.triangles.is_empty()).then(|| group.triangles.clone());
        match shown(&self.whole) {
            Some(whole) => vec![whole],
            None => self.parts.iter().filter_map(|part| shown(&part.group)).collect(),
        }
    }
}
