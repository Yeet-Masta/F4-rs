//! Stretches of an edge that protect somebody, and the places behind them.

use std::fmt;

use bitflags::bitflags;
use glam::Vec3;

use super::{
    CoverSettings, Edge, Heights, Kind, MeshEdge, Seeker, Side, Stance, Wishes,
    edges::{LEDGE_HEIGHT, Pieces},
};

/// So much is left to the end of a stretch, or two places count as one.
pub(super) const TINY: f32 = 0.0001;

bitflags! {
    /// More about a stretch. Saves have these numbers.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct StretchFlags: u16 {
        /// One can lean past its left end.
        const USES_LEFT = 1;
        /// One can lean past its right end.
        const USES_RIGHT = 1 << 1;
        /// It is narrower than the fighter, so there is just one place behind it.
        const IS_NARROW = 1 << 2;
        /// Beyond its left end, cover goes on around a corner.
        const GOES_ON_LEFT = 1 << 3;
        /// Beyond its right end, cover goes on around a corner.
        const GOES_ON_RIGHT = 1 << 4;
    }
}

impl StretchFlags {
    fn uses(side: Side) -> Self {
        match side {
            Side::Left => Self::USES_LEFT,
            Side::Right => Self::USES_RIGHT,
        }
    }

    fn goes_on(side: Side) -> Self {
        match side {
            Side::Left => Self::GOES_ON_LEFT,
            Side::Right => Self::GOES_ON_RIGHT,
        }
    }
}

/// A stretch of an edge that protects somebody in one way. All offsets are from the left end of the edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    /// How one hides there.
    pub kind: Kind,
    /// The least and the greatest height.
    pub heights: [u8; 2],
    /// More about it.
    pub flags: StretchFlags,
    /// Where it begins and ends.
    pub ends: [f32; 2],
    /// From where on one looks past each end. Nothing if one cannot.
    pub sight: [Option<f32>; 2],
}

/// How far from the left end of an edge a place behind it is.
///
/// The last two bits of the number say on which side one fights there, and whether one leans past an end for that. So
/// it can be off by three steps of an `f32`. Saves have it like this.
#[derive(Clone, Copy, PartialEq)]
pub struct Offset(f32);

impl Offset {
    const IS_RIGHT: u32 = 1;
    const IS_AT_END: u32 = 2;

    /// A place for somebody who fights on a side.
    pub fn new(along: f32, side: Side, is_at_end: bool) -> Self {
        let side = if side == Side::Right { Self::IS_RIGHT } else { 0 };
        let end = if is_at_end { Self::IS_AT_END } else { 0 };
        Self(f32::from_bits(along.to_bits() & !(Self::IS_RIGHT | Self::IS_AT_END) | side | end))
    }

    /// The number that saves have.
    pub fn from_saved(number: f32) -> Self {
        Self(number)
    }

    /// The distance, which is also the number for saves.
    pub fn along(self) -> f32 {
        self.0
    }

    /// The side on which one fights.
    pub fn side(self) -> Side {
        if self.0.to_bits() & Self::IS_RIGHT != 0 { Side::Right } else { Side::Left }
    }

    /// Whether one leans past the end of the stretch on that side.
    pub fn is_at_end(self) -> bool {
        self.0.to_bits() & Self::IS_AT_END != 0
    }
}

impl fmt::Debug for Offset {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {:?}{}", self.0, self.side(), if self.is_at_end() { " end" } else { "" })
    }
}

impl Stretch {
    pub(super) fn is_narrow(&self) -> bool {
        self.flags.contains(StretchFlags::IS_NARROW)
    }

    pub(super) fn uses(&self, side: Side) -> bool {
        self.flags.contains(StretchFlags::uses(side))
    }

    /// Whether cover goes on around a corner beyond an end.
    pub(super) fn goes_on(&self, side: Side) -> bool {
        self.flags.contains(StretchFlags::goes_on(side))
    }

    pub(super) fn width(&self) -> f32 {
        self.ends[1] - self.ends[0]
    }

    pub(super) fn middle(&self) -> f32 {
        (self.ends[1] + self.ends[0]) * 0.5
    }

    /// Where somebody stands to lean past an end, whose weapon is so far from their middle. They do not get closer to the
    /// other end than their radius.
    pub(super) fn beside_end(&self, side: Side, end: f32, reach: f32, radius: f32) -> f32 {
        if self.is_narrow() {
            return self.middle();
        }
        match side {
            Side::Left => (end + reach).min(self.ends[1] - radius - TINY),
            Side::Right => (end - reach).max(radius + self.ends[0] + TINY),
        }
    }

    /// The same for somebody who looks for cover. Nothing if they cannot look past that end, or have no room there.
    pub(super) fn end_for(&self, seeker: &Seeker, side: Side, settings: &CoverSettings) -> Option<f32> {
        let sight = self.sight[side.index()]?;
        let (end, reach) = if seeker.can_lean() {
            (sight, seeker.reach(self.kind).unwrap_or(f32::MAX))
        } else {
            (self.ends[side.index()], settings.room + seeker.radius)
        };
        let place = self.beside_end(side, end, reach, seeker.radius);
        let room = match side {
            Side::Left => place,
            Side::Right => self.ends[1] - place,
        };
        (self.is_narrow() || room >= seeker.radius).then_some(place)
    }

    /// How somebody stands at a place behind it.
    pub(super) fn stance(&self, seeker: &Seeker, offset: Offset) -> Stance {
        // In the middle of something that is just high enough to lean on, one stays down.
        let is_low = self.kind == Kind::Mid
            && !offset.is_at_end()
            && seeker.kind_of(self.heights[1], self.width()) == Some(Kind::Low);
        let kind = if is_low { Kind::Low } else { self.kind };
        match kind {
            Kind::Ledge | Kind::Crouch => Stance::Crouched,
            Kind::High if !seeker.can_lean() => Stance::Standing,
            _ if !seeker.can_lean() => Stance::Crouched,
            Kind::VeryLow => Stance::VeryLow,
            Kind::Low => Stance::Low,
            Kind::Mid => Stance::Mid,
            Kind::High => Stance::High,
        }
    }

    /// Whether something behind it, at a place on a side, is protected from a threat.
    pub(super) fn protects(
        &self,
        edge: &Edge,
        place: Vec3,
        side: Side,
        threat: Vec3,
        settings: &CoverSettings,
    ) -> bool {
        let Some(crossing) = crossing_with_line([place, threat], edge.ends) else { return false };
        let offset = edge.offset_of(crossing);
        // Who fights on one side is protected by what goes on beyond the other one.
        let extension = |end: Side| if side != end && self.goes_on(end) { settings.extended_end } else { 0.0 };
        let (from, to) = (self.ends[0] - extension(Side::Left), self.ends[1] + extension(Side::Right));
        let height = f32::from(self.heights[0]).max(settings.least_height);
        (from..=to).contains(&offset) && place.z + height > crossing.z + settings.height_margin
    }
}

/// Where a segment crosses an endless line, as seen from above. The height is that of the segment.
fn crossing_with_line([start, end]: [Vec3; 2], [line_start, line_end]: [Vec3; 2]) -> Option<Vec3> {
    let (way, line) = (end - start, line_end - line_start);
    let cross = line.x * way.y - line.y * way.x;
    let offset = start - line_start;
    let part = (offset.x * line.y - offset.y * line.x) / cross;
    (cross != 0.0 && (0.0..=1.0).contains(&part)).then(|| start + way * part)
}

/// A run of pieces that are high enough.
#[derive(Clone, Copy, Debug)]
struct Run {
    kind: Kind,
    /// Its first and last piece.
    pieces: [u16; 2],
    heights: [u8; 2],
}

/// How high and how long each piece of an edge is.
struct Profile {
    first: u16,
    pieces: Vec<(u8, f32)>,
}

impl Profile {
    /// Adds all runs of pieces whose height is right, if they are long enough together.
    fn find(
        &self,
        seeker: &Seeker,
        kind: Kind,
        is_high_enough: impl Fn(u8) -> bool,
        is_long_enough: impl Fn(f32) -> bool,
        found: &mut Vec<Run>,
    ) {
        if !seeker.uses(kind) {
            return;
        }
        let is_right = |&(height, _): &(u8, f32)| height != 0 && is_high_enough(height);
        let mut first = self.first;
        for run in self.pieces.chunk_by(|one, other| is_right(one) == is_right(other)) {
            let next = first + run.len() as u16;
            let length = run.iter().fold(0.0, |sum, (_, length)| sum + length);
            if is_right(&run[0]) && is_long_enough(length) {
                let heights = run
                    .iter()
                    .fold([u8::MAX, 0], |[least, greatest], &(height, _)| [least.min(height), greatest.max(height)]);
                found.push(Run { kind, pieces: [first, next - 1], heights });
            }
            first = next;
        }
    }

    /// All runs that are cover of some kind. One can be several.
    fn runs(&self, seeker: &Seeker) -> Vec<Run> {
        let Heights { least, very_low, low, low_narrow, mid, high, .. } = seeker.heights;
        let (radius, width) = (seeker.radius, seeker.width());
        let is_wide = |length| length >= width;
        let mut found = Vec::new();
        self.find(seeker, Kind::Ledge, |height| height == LEDGE_HEIGHT, is_wide, &mut found);
        self.find(seeker, Kind::Crouch, |height| (least..=very_low).contains(&height), is_wide, &mut found);
        self.find(seeker, Kind::VeryLow, |height| (low..=very_low).contains(&height), is_wide, &mut found);
        let below_mid = mid.wrapping_sub(1);
        self.find(seeker, Kind::Low, |height| (low..=below_mid).contains(&height), is_wide, &mut found);
        let below_low = low.wrapping_sub(1);
        let is_narrow = |length| (radius..=width).contains(&length);
        self.find(seeker, Kind::Mid, |height| (low_narrow..=below_low).contains(&height), is_narrow, &mut found);
        self.find(seeker, Kind::Mid, |height| height >= low, |length| length >= radius, &mut found);
        self.find(seeker, Kind::High, |height| height >= high, |length| length >= radius, &mut found);
        found
    }
}

/// The edge that begins with a piece, and the kinds of cover that it is for somebody who is alone.
fn runs(seeker: &Seeker, pieces: Pieces<'_>, place: &MeshEdge) -> Option<(Edge, Vec<Run>)> {
    let first = place.piece;
    let piece = pieces.get(first)?;
    let is_whole = !Side::BOTH.into_iter().any(|side| piece.goes_on(side));
    let last = if is_whole { first } else { pieces.last(first.checked_add(1)?, Side::Right) };
    let edge = Edge::new(place.mesh, place.triangle, [first, last], pieces.corners(first, last)?);
    if edge.length < seeker.radius {
        return None;
    }
    if !is_whole {
        let length = |piece: super::edges::Piece| (piece.part(Side::Right) - piece.part(Side::Left)) * edge.length;
        let pieces = pieces.between(first, last).map(|piece| (piece.height(), length(piece))).collect();
        return Some((edge, Profile { first, pieces }.runs(seeker)));
    }
    let height = piece.height();
    let kind = seeker.kind_of(height, (edge.ends[1] - edge.ends[0]).length()).filter(|&kind| seeker.uses(kind))?;
    let run = |kind| Run { kind, pieces: [first; 2], heights: [height; 2] };
    let mut runs = vec![run(kind)];
    if kind == Kind::VeryLow {
        runs.push(run(Kind::Low));
    }
    let can_look = Side::BOTH.into_iter().any(|side| piece.sight(side).is_some());
    if matches!(kind, Kind::VeryLow | Kind::Low | Kind::High)
        && can_look
        && seeker.heights.mid < u8::MAX
        && !seeker.wishes.contains(Wishes::ONLY_HIGH)
    {
        runs.push(run(Kind::Mid));
    }
    Some((edge, runs))
}

/// The stretches of an edge that protect somebody, if there are any.
pub(super) fn stretches(
    seeker: &Seeker,
    pieces: Pieces<'_>,
    place: &MeshEdge,
    settings: &CoverSettings,
) -> Option<(Edge, Vec<Stretch>)> {
    let (edge, runs) = runs(seeker, pieces, place)?;
    let stretches: Vec<_> = runs
        .into_iter()
        .filter_map(|Run { kind, pieces: [first, last], heights }| {
            let at_end = [pieces.get(first)?, pieces.get(last)?];
            let ends = Side::BOTH.map(|side| edge.length * at_end[side.index()].part(side));
            let width = ends[1] - ends[0];
            if width < seeker.radius {
                return None;
            }
            let mut flags = StretchFlags::empty();
            flags.set(StretchFlags::IS_NARROW, seeker.width() > width);
            for side in Side::BOTH {
                flags.set(StretchFlags::goes_on(side), at_end[side.index()].is_extended(side));
            }
            let sight = Side::BOTH.map(|side| {
                let distance = at_end[side.index()].sight(side)?;
                Some(match side {
                    Side::Left => ends[0] - distance,
                    Side::Right => ends[1] + distance,
                })
            });
            let mut stretch = Stretch { kind, heights, flags, ends, sight };
            if !seeker.uses_ends(kind) {
                return (!stretch.is_narrow()).then_some(stretch);
            }
            for side in Side::BOTH {
                let place = stretch.end_for(seeker, side, settings);
                let is_possible = place.is_some_and(|place| (ends[0]..=ends[1]).contains(&place));
                stretch.flags.set(StretchFlags::uses(side), is_possible);
            }
            let is_useful = Side::BOTH.into_iter().any(|side| stretch.uses(side))
                || seeker.uses_middle(kind) && !stretch.is_narrow();
            is_useful.then_some(stretch)
        })
        .collect();
    (!stretches.is_empty()).then_some((edge, stretches))
}
