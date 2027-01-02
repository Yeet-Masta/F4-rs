//! The points of a patrol, and which one comes next.
//!
//! A patrol begins at a marker, which is linked to the next one. If the last is linked to one from before, they form a
//! ring. Otherwise people who go on forever turn around at both ends.

use f4_formats::Result;
use f4_forms::FormId;
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;

use crate::packages::places::{
    Space,
    saves::{load_count, save_count},
};

/// What the points of a patrol have to know of the world, and who stands at them.
pub trait Posts {
    /// Whether a point is still in the world.
    fn is_there(&self, point: ReferenceKey) -> bool;

    /// The point that a point is linked to, without a keyword, if that is there.
    fn next(&self, point: ReferenceKey) -> Option<ReferenceKey>;

    /// The room or world that a point is in.
    fn space(&self, point: ReferenceKey) -> Option<Space>;

    /// Notes that somebody goes to a point, so that it stays in the world.
    fn keep(&mut self, point: ReferenceKey);

    /// Whether the person can use a point.
    ///
    /// Nobody else can have taken it. Those who are dead, tied up, unconscious, disabled or far away lose theirs.
    fn is_free(&mut self, point: ReferenceKey) -> bool;

    /// Takes a point for the person, and says whether nobody else has it.
    fn take(&mut self, point: ReferenceKey) -> bool;

    /// Gives a point back, whoever has it.
    fn give_back(&mut self, point: ReferenceKey);
}

/// What somebody does on their patrol.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Stage {
    /// They have not begun.
    #[default]
    Begins = 0,
    /// They are about to set out for a point.
    SetsOut = 1,
    /// They are on the way to it.
    Travels = 2,
    /// They are there.
    Stays = 3,
}

/// The points of somebody's patrol, and how far they are.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    /// What they do.
    pub stage: Stage,
    /// How many seconds they have been at the point.
    pub seconds_there: f32,
    /// All points, in the order of their links.
    points: Vec<ReferenceKey>,
    /// Which one they go to, or are at.
    current: u32,
    /// Where a ring begins, if the last point leads back to one of them. Saves have it in any case.
    ring_start: u32,
    is_ring: bool,
    is_forward: bool,
}

impl Default for Route {
    fn default() -> Self {
        Self {
            stage: Stage::default(),
            seconds_there: 0.0,
            points: Vec::new(),
            current: 0,
            ring_start: 0,
            is_ring: false,
            is_forward: false,
        }
    }
}

impl Route {
    /// Finds the points, from the first one, and begins there.
    ///
    /// `repeats` says whether the patrol goes on forever. Without it, a ring ends where it began. If `near` is given, it is
    /// the space of the person, who wants to [start near](Self::start_in) where they are. If the first point is not there,
    /// those from before stay.
    pub fn begin(&mut self, first: ReferenceKey, repeats: bool, near: Option<Option<Space>>, posts: &mut impl Posts) {
        (self.is_forward, self.current, self.ring_start) = (true, 0, 0);
        let has_points = posts.is_there(first);
        if has_points {
            self.find_points(first, repeats, posts);
        }
        self.set_current(0, false, posts);
        if let Some(space) = near.filter(|_| has_points) {
            self.start_in(space, repeats, posts);
        }
    }

    fn find_points(&mut self, first: ReferenceKey, repeats: bool, posts: &mut impl Posts) {
        self.is_ring = false;
        self.points.clear();
        let mut next = Some(first);
        while let Some(point) = next {
            posts.keep(point);
            self.points.push(point);
            next = posts.next(point);
            if let Some(again) = next.and_then(|next| self.points.iter().position(|&point| point == next)) {
                if repeats {
                    (self.is_ring, self.ring_start) = (true, again as u32);
                } else {
                    self.points.push(self.points[again]);
                }
                break;
            }
        }
    }

    /// Whether there are any points.
    pub fn has_points(&self) -> bool {
        !self.points.is_empty()
    }

    /// All points, in the order of their links.
    pub fn points(&self) -> &[ReferenceKey] {
        &self.points
    }

    /// The point that somebody goes to, or is at.
    pub fn current(&self) -> Option<ReferenceKey> {
        self.points.get(self.current as usize).copied()
    }

    /// The point that comes so many after the current one.
    pub fn ahead(&self, steps: u32, repeats: bool) -> Option<ReferenceKey> {
        let count = self.points.len() as u32;
        let index = if self.is_ring {
            let index = self.current.wrapping_add(steps);
            if index >= count && repeats {
                let ring = count.checked_sub(self.ring_start).filter(|&ring| ring > 0)?;
                self.ring_start + (index - count) % ring
            } else {
                index
            }
        } else {
            self.ahead_on_line(steps, repeats)?
        };
        self.points.get(index as usize).copied()
    }

    /// The same for points that form no ring, on which people turn around at both ends.
    ///
    /// Only those are found that come after somebody has turned around. For all others there is no answer, though they are
    /// there. This is so in the original, so people stop at each point of such a patrol.
    fn ahead_on_line(&self, steps: u32, repeats: bool) -> Option<u32> {
        if !repeats {
            return None;
        }
        // Between both ends are so many steps.
        let steps_between = (self.points.len() as u32).checked_sub(1)?;
        if steps_between == 0 {
            return Some(0);
        }
        let (current, steps) = (i64::from(self.current), i64::from(steps));
        let index = if self.is_forward { current + steps } else { current - steps };
        let steps_beyond = if index < 0 { -1 - index } else { index - i64::from(steps_between) - 1 };
        let steps_beyond = u32::try_from(steps_beyond).ok()?;
        let turns_once = (steps_beyond / steps_between).is_multiple_of(2);
        let from_end = steps_beyond % steps_between + 1;
        Some(if self.is_forward == turns_once { steps_between - from_end } else { from_end })
    }

    /// Goes on to the next point, and says whether there is one.
    ///
    /// With `waits`, people on a ring do not go to a point that somebody else has taken. They stay where they are then,
    /// unless all others are taken: in that case they go there nevertheless.
    pub fn advance(&mut self, repeats: bool, waits: bool, posts: &mut impl Posts) -> bool {
        let (next, goes_on) = self.step(repeats);
        if !waits {
            self.current = next;
        } else if next != self.current && !self.set_current(next, true, posts) && !self.has_free_point(posts) {
            return self.advance(repeats, false, posts);
        }
        goes_on
    }

    /// Whether anybody could use a point besides the current one. Points that are gone count as if one could.
    fn has_free_point(&self, posts: &mut impl Posts) -> bool {
        let others = self.points.iter().enumerate().filter(|&(index, _)| index != self.current as usize);
        let mut is_any_free = false;
        for (_, &point) in others {
            is_any_free |= !posts.is_there(point) || posts.is_free(point);
        }
        is_any_free
    }

    /// The number of the next point, and whether there is one. People turn around here if they have to.
    fn step(&mut self, repeats: bool) -> (u32, bool) {
        let count = self.points.len() as u32;
        if self.is_forward {
            let next = self.current.wrapping_add(1);
            return if next != count {
                (next, true)
            } else if !repeats {
                (self.current, false)
            } else if self.is_ring {
                (self.ring_start, true)
            } else {
                self.is_forward = false;
                (count.saturating_sub(2), true)
            };
        }
        match self.current.checked_sub(1) {
            Some(next) => (next, true),
            None if !repeats => (0, false),
            // Nobody goes backward on a ring, unless a save says so. The original reads beyond the points then.
            None if self.is_ring => (0, false),
            None => {
                self.is_forward = true;
                (count.saturating_sub(1).min(1), true)
            }
        }
    }

    /// Goes to a point, and says whether that is possible. Points of a ring are given back, and with `waits` also taken.
    fn set_current(&mut self, index: u32, waits: bool, posts: &mut impl Posts) -> bool {
        let index = index.min((self.points.len() as u32).saturating_sub(1));
        if self.is_ring
            && let Some(&point) = self.points.get(index as usize)
        {
            if waits && !(posts.is_there(point) && posts.take(point)) {
                return false;
            }
            if self.current != index {
                self.give_back(posts);
            }
        }
        self.current = index;
        true
    }

    /// Gives back the current point.
    pub fn give_back(&self, posts: &mut impl Posts) {
        if let Some(point) = self.current().filter(|&point| posts.is_there(point)) {
            posts.give_back(point);
        }
    }

    /// Starts at the first point in the space of the person from which they can go on.
    ///
    /// The package says that they start at the nearest one. But the original always measures how far the very first point
    /// is, so no other is ever nearer.
    fn start_in(&mut self, space: Option<Space>, repeats: bool, posts: &mut impl Posts) {
        let Some(mut point) = self.current().filter(|&point| posts.is_there(point)) else { return };
        let mut start = None;
        for _ in 0..self.points.len() {
            let from = self.current;
            self.current = self.step(repeats).0;
            let Some(next) = self.current().filter(|&next| posts.is_there(next)) else { break };
            if posts.is_free(next) {
                if start.is_none() && posts.space(point) == space {
                    start = Some(from);
                }
                point = next;
            }
        }
        if let Some(index) = start {
            self.set_current(index, false, posts);
        }
        self.is_forward = true;
    }

    /// Writes the route into a save.
    pub fn save(&self, number: impl Fn(ReferenceKey) -> Option<FormId>, writer: &mut Writer<'_>) {
        writer.bytes((self.stage as u32).to_le_bytes());
        writer.bytes(self.seconds_there.to_le_bytes());
        writer.bytes(self.current.to_le_bytes());
        writer.bytes([self.is_forward.into(), self.is_ring.into()]);
        writer.bytes(self.ring_start.to_le_bytes());
        save_count(self.points.len(), writer);
        for &point in &self.points {
            writer.form(number(point).unwrap_or(FormId(0)));
        }
    }

    /// Reads a route from a save. `find` gives the point with a number, if it is there. [`Self::after_loading`] has to
    /// follow once everything is loaded.
    ///
    /// # Errors
    ///
    /// If the data ends too early.
    pub fn load(find: impl Fn(FormId) -> Option<ReferenceKey>, reader: &mut Reader<'_>) -> Result<Self> {
        let stage = match reader.read::<u32>()? {
            1 => Stage::SetsOut,
            2 => Stage::Travels,
            3 => Stage::Stays,
            _ => Stage::Begins,
        };
        let (seconds_there, mut current) = (reader.read()?, reader.read::<u32>()?);
        let [is_forward, is_ring] = reader.read::<[u8; 2]>()?.map(|flag| flag != 0);
        let ring_start = reader.read()?;
        let mut points = Vec::new();
        for _ in 0..load_count(reader)? {
            match find(reader.form()?) {
                Some(point) => points.push(point),
                // Also if it comes after the current one, as in the original.
                None => current = current.saturating_sub(1),
            }
        }
        Ok(Self { stage, seconds_there, points, current, ring_start, is_ring, is_forward })
    }

    /// Goes on with a route from a save.
    pub fn after_loading(&mut self, posts: &mut impl Posts) {
        for &point in &self.points {
            posts.keep(point);
        }
        self.set_current(self.current, false, posts);
        if self.is_ring
            && let Some(point) = self.current()
        {
            posts.take(point);
        }
    }
}
