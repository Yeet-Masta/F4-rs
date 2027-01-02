//! Who has which cover, so that nobody goes where somebody else hides.

use std::collections::BTreeMap;

use f4_navigation::Meshes;
use slotmap::SlotMap;

use super::{
    CoverPlace, CoverSettings, Edge, Offset, PlaceFlags, PlaceKey, Seeker, Side, Stretch, Wishes, stretches::TINY,
};

/// A part of an edge, by the distances from its left end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Claim {
    /// Where it begins and ends. That can be a little beyond the ends of the edge.
    pub ends: [f32; 2],
    /// Who has it. Nothing if it is free.
    pub holder: Option<PlaceKey>,
}

impl Claim {
    /// Whether there is room for somebody who takes so much around a place. The smallest differences do not count.
    fn has_room(&self, along: f32, width: f32) -> bool {
        let half = width * 0.5 - TINY;
        self.holder.is_none() && along - half >= self.ends[0] && along + half <= self.ends[1]
    }
}

/// A part of an edge that is free.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Free(pub [f32; 2]);

impl Free {
    pub(super) fn contains(&self, along: f32) -> bool {
        along >= self.0[0] && along <= self.0[1]
    }

    pub(super) fn overlaps(&self, [from, to]: [f32; 2]) -> bool {
        self.0[1] >= from && to >= self.0[0]
    }
}

/// An edge, and who has its parts.
#[derive(Clone, Debug, PartialEq)]
struct Claimed {
    edge: Edge,
    /// All of it from left to right. Two free parts are never side by side.
    claims: Vec<Claim>,
}

/// The cover that is taken.
///
/// Every place that somebody has found is kept here under a key, until they do not need it any more. It can be
/// [free for others](Self::release) before that.
#[derive(Clone, Debug, Default)]
pub struct Reservations {
    places: SlotMap<PlaceKey, CoverPlace>,
    /// By [`Edge::key`], and only edges that somebody uses.
    edges: BTreeMap<u32, Claimed>,
}

impl Reservations {
    /// A place that somebody has found.
    pub fn place(&self, key: PlaceKey) -> Option<&CoverPlace> {
        self.places.get(key)
    }

    /// The same, to change it.
    pub fn place_mut(&mut self, key: PlaceKey) -> Option<&mut CoverPlace> {
        self.places.get_mut(key)
    }

    /// Who has which part of an edge, from left to right. There is nothing if nobody has any.
    pub fn claims(&self, edge: u32) -> &[Claim] {
        self.edges.get(&edge).map_or(&[], |claimed| &claimed.claims)
    }

    /// Takes a place that has been found, if there is still room.
    pub(super) fn add(&mut self, mut place: CoverPlace, width: f32, settings: &CoverSettings) -> Option<PlaceKey> {
        // Everybody at an edge comes to it from the same triangle, as far as anybody asks.
        if let Some(claimed) = self.edges.get(&place.edge.key()) {
            place.edge = claimed.edge;
        }
        let key = self.places.insert(place);
        let is_taken = self.claim(key, width, settings);
        if !is_taken {
            self.places.remove(key);
        }
        is_taken.then_some(key)
    }

    /// Takes a place again that was free for others. `width` is that of the fighter. Says whether they have it now.
    pub fn claim_again(&mut self, key: PlaceKey, width: f32, settings: &CoverSettings) -> bool {
        let Some(place) = self.places.get(key) else { return false };
        place.flags.contains(PlaceFlags::IS_RESERVED) || self.claim(key, width, settings)
    }

    fn claim(&mut self, key: PlaceKey, width: f32, settings: &CoverSettings) -> bool {
        let Some(place) = self.places.get_mut(key) else { return false };
        let width = if place.stretch.is_narrow() { place.stretch.width() } else { width };
        let edge = place.edge;
        let claimed = self.edges.entry(edge.key()).or_insert_with(|| Claimed::new(edge, settings));
        let is_taken = claimed.claim(key, place.offset.along(), width_with_room(width, settings));
        place.flags.set(PlaceFlags::IS_RESERVED, is_taken);
        if claimed.is_free() {
            self.edges.remove(&edge.key());
        }
        is_taken
    }

    /// Lets others have a place.
    pub fn release(&mut self, key: PlaceKey) {
        let Some(place) = self.places.get_mut(key).filter(|place| place.flags.contains(PlaceFlags::IS_RESERVED)) else {
            return;
        };
        place.flags.remove(PlaceFlags::IS_RESERVED);
        let edge = place.edge.key();
        if let Some(claimed) = self.edges.get_mut(&edge)
            && claimed.release(key)
        {
            self.edges.remove(&edge);
        }
    }

    /// Forgets a place that nobody needs any more, and lets others have it.
    pub fn remove(&mut self, key: PlaceKey) -> Option<CoverPlace> {
        self.release(key);
        self.places.remove(key)
    }

    /// Looks whether all edges are still there after meshes have changed. Who hides behind one that is not has a
    /// [place without cover](PlaceFlags::IS_GONE).
    pub fn check_edges(&mut self, meshes: &Meshes, settings: &CoverSettings) {
        let mut moved = Vec::new();
        self.edges.retain(|_, claimed| {
            if claimed.edge.is_there(meshes, settings) {
                return true;
            }
            let holders = claimed.claims.iter().filter_map(|claim| claim.holder);
            let again = claimed.edge.found_again(meshes, settings);
            for holder in holders {
                let Some(place) = self.places.get_mut(holder) else { continue };
                match again {
                    Some(edge) => place.edge = edge,
                    None => place.flags |= PlaceFlags::IS_GONE,
                }
            }
            if let Some(edge) = again {
                moved.push(Claimed { edge, claims: std::mem::take(&mut claimed.claims) });
            }
            again.is_none()
        });
        self.edges.extend(moved.into_iter().map(|claimed| (claimed.edge.key(), claimed)));
    }

    /// The places behind a stretch that are free for somebody. They want to be `near` this far from the left end of the
    /// edge: below 0 stands for the middle, and the greatest number for the right end.
    pub(super) fn free_places(
        &self,
        edge: &Edge,
        stretch: &Stretch,
        seeker: &Seeker,
        near: f32,
        settings: &CoverSettings,
    ) -> Vec<Offset> {
        let claims = self.claims(edge.key());
        let width = if stretch.is_narrow() { stretch.width() } else { seeker.width() };
        let width = width_with_room(width, settings);
        let mut places = Vec::new();
        if seeker.uses_ends(stretch.kind) {
            for side in Side::BOTH.into_iter().filter(|&side| stretch.uses(side)) {
                let along = stretch.end_for(seeker, side, settings).unwrap_or(f32::MAX);
                if claims.is_empty() || claims.iter().any(|claim| claim.has_room(along, width)) {
                    places.push(Offset::new(along, side, true));
                }
            }
        }
        if !seeker.uses_middle(stretch.kind) || stretch.is_narrow() {
            return places;
        }
        // Everybody gets an equal part of the stretch, and stands in the middle of it.
        let [start, end] = stretch.ends;
        let count = (stretch.width() / width).floor().max(1.0);
        let step = stretch.width() / count;
        let in_middle = |along: f32| {
            let is_right = edge.along.dot(seeker.threat - edge.at(along)) >= 0.0;
            Offset::new(along, if is_right { Side::Right } else { Side::Left }, false)
        };
        let free = |along: f32| {
            let Free([from, to]) = nearest_free(claims, stretch.ends, width, along)?;
            Some(clamp(along, [from, to]))
        };
        if !seeker.wishes.contains(Wishes::ALL_PLACES) {
            let wanted = if near >= 0.0 { clamp(near, stretch.ends) } else { (start + end) * 0.5 };
            let part = (wanted - start - step * 0.5) / step;
            let whole = part as i32;
            let number = whole + i32::from(part - whole as f32 >= 0.5);
            let along = (number as f32 * step).min(stretch.width() - step) + step * 0.5 + start;
            let along = if claims.is_empty() { Some(clamp(along, stretch.ends)) } else { free(along) };
            places.extend(along.map(in_middle));
            return places;
        }
        let base = start + step - TINY;
        let scale = 1.0 / step;
        let number = |along: f32| (along - base) * scale;
        let mut last = f32::MIN;
        for number in number(start).ceil() as i32..=number(end).floor() as i32 {
            let along = number as f32 * step + step * 0.5 + start;
            if claims.is_empty() {
                places.push(in_middle(along));
            } else if let Some(along) = free(along).filter(|along| (along - last).abs() > TINY) {
                places.push(in_middle(along));
                last = along;
            }
        }
        places
    }

    /// How far one could go from a place behind an edge to both sides without coming to somebody else.
    pub fn free_around(&self, edge: &Edge, along: f32) -> Free {
        let claims = self.claims(edge.key());
        // Who is beyond an end comes from there.
        let (before, after) = if along <= 0.0 || along.is_nan() {
            (0, 0)
        } else if along >= edge.length {
            (claims.len(), claims.len())
        } else {
            match claims.iter().position(|claim| along >= claim.ends[0] && along <= claim.ends[1]) {
                Some(here) => (here, here + 1),
                None => (0, 0),
            }
        };
        let from =
            claims[..before].iter().rev().find(|claim| claim.holder.is_some()).map_or(0.0, |claim| claim.ends[1]);
        let to = claims.get(after..).unwrap_or_default().iter().find(|claim| claim.holder.is_some());
        Free([from, to.map_or(edge.length, |claim| claim.ends[0])])
    }
}

/// How much of an edge somebody needs who is so wide.
fn width_with_room(width: f32, settings: &CoverSettings) -> f32 {
    2.0 * settings.room + width
}

/// Keeps a number between two others.
fn clamp(number: f32, [least, greatest]: [f32; 2]) -> f32 {
    if number > greatest {
        greatest
    } else if number < least {
        least
    } else {
        number
    }
}

/// Where somebody who takes so much can stand in a stretch, in the free part that is the nearest to a place.
fn nearest_free(claims: &[Claim], [start, end]: [f32; 2], width: f32, along: f32) -> Option<Free> {
    let mut nearest = f32::MAX;
    let mut found = None;
    for claim in claims.iter().filter(|claim| claim.holder.is_none() && claim.ends[1] - claim.ends[0] >= width) {
        let distance = if along > claim.ends[1] {
            along - claim.ends[1]
        } else if along < claim.ends[0] {
            claim.ends[0] - along
        } else {
            0.0
        };
        let (from, to) = (start.max(claim.ends[0] + width * 0.5), end.min(claim.ends[1] - width * 0.5));
        if distance < nearest && from < to {
            found = Some(Free([from, to]));
            nearest = distance;
        }
    }
    found
}

impl Claimed {
    /// An edge that is all free, and a little beyond it on both sides.
    fn new(edge: Edge, settings: &CoverSettings) -> Self {
        Self { edge, claims: vec![Claim { ends: [-settings.room, edge.length + settings.room], holder: None }] }
    }

    fn is_free(&self) -> bool {
        matches!(self.claims[..], [Claim { holder: None, .. }])
    }

    /// Gives somebody so much around a place, if it is free.
    fn claim(&mut self, holder: PlaceKey, along: f32, width: f32) -> bool {
        /// Free parts that would be smaller than this are not kept.
        const LEAST: f32 = 0.1;
        let Some(number) = self.claims.iter().position(|claim| claim.has_room(along, width)) else { return false };
        let old = self.claims[number].ends;
        let ends = [along - width * 0.5, width * 0.5 + along];
        let free = |ends: [f32; 2]| ((ends[1] - ends[0]).abs() > LEAST).then_some(Claim { ends, holder: None });
        let parts = [free([old[0], ends[0]]), Some(Claim { ends, holder: Some(holder) }), free([ends[1], old[1]])];
        self.claims.splice(number..=number, parts.into_iter().flatten());
        true
    }

    /// Makes the part that somebody has free again. Says whether all is free now.
    fn release(&mut self, holder: PlaceKey) -> bool {
        if let Some(number) = self.claims.iter().position(|claim| claim.holder == Some(holder)) {
            let is_free = |number: usize| self.claims.get(number).is_some_and(|claim| claim.holder.is_none());
            let first = if number > 0 && is_free(number - 1) { number - 1 } else { number };
            let last = if is_free(number + 1) { number + 1 } else { number };
            let ends = [self.claims[first].ends[0], self.claims[last].ends[1]];
            self.claims.splice(first..=last, [Claim { ends, holder: None }]);
        }
        self.is_free()
    }
}
