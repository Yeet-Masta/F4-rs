//! Decals on what bones do not move: how many there can be, and which goes first.

use f4_core::{maths::Sphere, settings::settings};
use f4_forms::{FormId, Link, impact::Impact};
use glam::Vec3;

use super::Decal;

settings! {
    /// How many decals there can be.
    pub struct Limits {
        /// Whether there are decals at all, but for those that have to be there.
        is_on: bool = Ini("bDecals:Decals", true),
        /// How many there can be. The next one takes the place of the oldest.
        most: u32 = Preferences("uMaxDecals:Decals", 100),
        /// How many can be added in a frame.
        most_per_frame: i32 = Preferences("iMaxDecalsPerFrame:Display", 40),
        /// How far from the player they can be added.
        distance: f32 = Ini("fDecalLOD0:Display", 800.0),
    }
}

/// How long a decal is still there after another one has taken its place, in seconds.
const LAST_TIME: f32 = 30.0;
/// How long it takes to fade after that, in seconds.
const FADE_TIME: f32 = 1.0;

/// A decal, and what it is on. `K` names things that move.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark<K> {
    /// The decal, as the thing sees it that it is on.
    pub decal: Decal,
    /// The impact, which says what it looks like.
    pub impact: Link<Impact>,
    /// The cell, with which it goes away.
    pub cell: Option<FormId>,
    /// What takes it along.
    pub on: Option<K>,
}

/// Names a decal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkId(u32);

/// Whether a decal has to be there, as those that scripts ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// It can be left out if there are too many, or if it is too close to another or too far from the player.
    Optional,
    /// It has to be there.
    Required,
}

/// All decals on what bones do not move.
#[derive(Clone, Debug)]
pub struct Marks<K> {
    /// Those that are there until others take their places.
    marks: Vec<(MarkId, Mark<K>)>,
    /// Which one the next takes the place of, once there are as many as there can be.
    oldest: usize,
    /// Those that are about to go away, and for how long they have been.
    leaving: Vec<(Mark<K>, f32)>,
    /// Those that stay.
    lasting: Vec<(MarkId, Mark<K>)>,
    added_in_frame: u32,
    next_id: u32,
}

impl<K> Default for Marks<K> {
    fn default() -> Self {
        Self { marks: Vec::new(), oldest: 0, leaving: Vec::new(), lasting: Vec::new(), added_in_frame: 0, next_id: 0 }
    }
}

impl<K: PartialEq> Marks<K> {
    /// Adds a decal at a `place` in the world, unless it is left out. `room` is how close decals of this impact can be.
    pub fn add(
        &mut self,
        mark: Mark<K>,
        place: Vec3,
        room: f32,
        player: Vec3,
        need: Need,
        limits: &Limits,
    ) -> Option<MarkId> {
        if need == Need::Optional && !self.has_room(&mark, place, room, player, limits) {
            return None;
        }
        let id = self.new_id();
        let most = usize::try_from(limits.most).unwrap_or(usize::MAX);
        let is_full = self.marks.len() >= most;
        match self.marks.get_mut(self.oldest) {
            Some(oldest) if is_full => {
                let (_, old) = std::mem::replace(oldest, (id, mark));
                self.leaving.push((old, 0.0));
                self.oldest += 1;
                if self.oldest >= most {
                    self.oldest = 0;
                }
            }
            _ => self.marks.push((id, mark)),
        }
        Some(id)
    }

    /// Adds a decal that stays until somebody takes it away.
    pub fn add_lasting(&mut self, mark: Mark<K>) -> MarkId {
        let id = self.new_id();
        self.lasting.push((id, mark));
        id
    }

    /// Names a new decal, and counts it.
    fn new_id(&mut self) -> MarkId {
        self.added_in_frame = self.added_in_frame.saturating_add(1);
        self.next_id = self.next_id.wrapping_add(1);
        MarkId(self.next_id)
    }

    fn has_room(&self, mark: &Mark<K>, place: Vec3, room: f32, player: Vec3, limits: &Limits) -> bool {
        // As in the original, a negative limit is a very large one.
        let most_per_frame = limits.most_per_frame as u32;
        limits.is_on
            && place.distance(player) <= limits.distance
            && self.added_in_frame < most_per_frame
            && !(room > 0.0 && self.marks.iter().any(|(_, other)| is_too_close(mark, other, room)))
    }

    /// Goes on with the time and lets old decals fade. Each frame begins with this.
    pub fn update(&mut self, seconds: f32) {
        self.added_in_frame = 0;
        self.leaving.retain_mut(|(_, age)| {
            *age += seconds;
            *age <= LAST_TIME + FADE_TIME
        });
    }

    /// All decals, and how visible each is.
    pub fn iter(&self) -> impl Iterator<Item = (&Mark<K>, f32)> {
        let leaving = self.leaving.iter().map(|(mark, age)| (mark, 1.0 - (age - LAST_TIME).max(0.0) / FADE_TIME));
        self.lasting.iter().chain(&self.marks).map(|(_, mark)| (mark, 1.0)).chain(leaving)
    }

    /// Takes a decal away. One that already gives way to others fades as it would have.
    pub fn remove(&mut self, id: MarkId) {
        self.marks.retain(|(other, _)| *other != id);
        self.lasting.retain(|(other, _)| *other != id);
    }

    /// Takes away the decals of a cell.
    pub fn remove_from_cell(&mut self, cell: FormId) {
        self.remove_where(|mark| mark.cell == Some(cell));
        self.lasting.retain(|(_, mark)| mark.cell != Some(cell));
    }

    /// Takes away what may be on something that is not there any more: all that touches a sphere. What lasts stays, and
    /// so does what is on things that move.
    pub fn remove_near(&mut self, sphere: &Sphere) {
        self.remove_where(|mark| mark.on.is_none() && touches(&mark.decal, sphere));
    }

    fn remove_where(&mut self, goes: impl Fn(&Mark<K>) -> bool) {
        self.marks.retain(|(_, mark)| !goes(mark));
        self.leaving.retain(|(mark, _)| !goes(mark));
    }
}

/// Whether a new decal is too close to another on the same thing, or on what does not move. Large ones need more room.
fn is_too_close<K: PartialEq>(new: &Mark<K>, other: &Mark<K>, room: f32) -> bool {
    let sizes = new.decal.size.truncate().max_element() + other.decal.size.truncate().max_element();
    new.on == other.on && new.decal.place.distance_squared(other.decal.place) <= sizes * sizes / room
}

/// Whether the box of a decal touches a sphere. Beside its corners, some that only come close count too.
fn touches(decal: &Decal, sphere: &Sphere) -> bool {
    let middle = decal.rotation.transpose() * (sphere.center - decal.place);
    middle.abs().cmple(decal.size / 2.0 + sphere.radius).all()
}

#[cfg(test)]
mod tests {
    use glam::Mat3;

    use super::*;

    #[test]
    fn decals_on_things_that_move_keep_their_distance() {
        let mark = |x: f32, on| {
            let decal = Decal { place: Vec3::X * x, rotation: Mat3::IDENTITY, size: Vec3::splat(4.0), quarter: None };
            Mark { decal, impact: Link::new(FormId(1)), cell: None, on }
        };
        let mut marks = Marks::default();
        let mut add = |x, on, world: Vec3| {
            marks.add(mark(x, on), world, 16.0, Vec3::ZERO, Need::Optional, &Limits::default()).is_some()
        };
        // The same place on a thing that has moved in between. The original compares that place with one in the world,
        // and has two decals on top of each other.
        assert!(add(1.0, Some('a'), Vec3::X * 100.0));
        assert!(!add(1.0, Some('a'), Vec3::X * 200.0));
        assert!(!add(3.0, Some('a'), Vec3::X * 200.0) && add(3.1, Some('a'), Vec3::X * 200.0));
        // On another thing, and on the ground.
        assert!(add(1.0, Some('b'), Vec3::X * 100.0) && add(1.0, None, Vec3::X));
    }
}
