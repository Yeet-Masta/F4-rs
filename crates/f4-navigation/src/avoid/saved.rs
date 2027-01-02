//! What saves keep of the helpers that look after a path.
//!
//! As in [`walk::saved`](crate::walk::saved), the same code writes and reads. Requests, paths, people and doors have
//! formats of their own in saves, so an [`AvoidArchive`] takes them as a whole.

use f4_forms::{Any, Link};
use glam::Vec3;

use super::{
    Hazard, HazardKind,
    bounds::{Bounds, Knowledge},
    clearance::{Clearance, Stage},
    others::{Courtesy, Errand, Others, Standing, Watched},
    outline::{Outline, Side},
    progress::{History, Mark, Progress, Totals},
};
use crate::{
    ClosedDoors,
    walk::saved::{Archive, Saved},
};

/// A save that also has what the helpers refer to. `K` tells one person from another.
pub trait AvoidArchive<K>: Archive {
    /// The request for the path. Only its errand matters here.
    fn errand(&mut self, errand: &mut Option<Errand<K>>);

    /// The request for the path. Only the radius of who walks matters here.
    fn radius(&mut self, radius: &mut Option<f32>);

    /// The path.
    fn path(&mut self);

    /// Somebody.
    fn person(&mut self, who: &mut K);

    /// A place with the cell and the mesh around it.
    fn place(&mut self, position: &mut Vec3);

    /// A door, if there is one.
    fn door(&mut self, door: &mut Option<Link<Any>>);

    /// What says which doors somebody can open, if there is that. Without it, they open all.
    fn locks(&mut self, has_locks: &mut bool);
}

/// Shows a list, which begins with its length. That is not trusted: a list that ends early stays short.
fn visit_list<T: Clone, A: Archive + ?Sized>(
    list: &mut Vec<T>,
    empty: impl Fn() -> T,
    archive: &mut A,
    mut visit: impl FnMut(&mut T, &mut A),
) {
    /// No list of these is ever longer.
    const MOST: u32 = 1 << 16;
    let mut count = u32::try_from(list.len()).unwrap_or(MOST).min(MOST);
    archive.whole(&mut count);
    list.resize_with(count.min(MOST) as usize, empty);
    list.iter_mut().for_each(|item| visit(item, archive));
}

/// Shows a value that is a number in the file. A number that stands for nothing leaves it as it is.
fn visit_number<T: Copy>(
    value: &mut T,
    number: impl Fn(T) -> u32,
    from: impl Fn(u32) -> Option<T>,
    archive: &mut impl Archive,
) {
    let mut whole = number(*value);
    archive.whole(&mut whole);
    *value = from(whole).unwrap_or(*value);
}

impl Saved for Outline {
    fn visit(&mut self, archive: &mut impl Archive) {
        // The bounds follow from the points.
        let (mut low, mut high) = self.bounds();
        low.visit(archive);
        high.visit(archive);
        visit_list(&mut self.points, || Vec3::ZERO, archive, |point, archive| point.visit(archive));
        let from = |number| match number {
            0 => Some(Side::Inside),
            1 => Some(Side::Right),
            _ => None,
        };
        let number = |side| match side {
            Side::Inside => 0,
            Side::Right => 1,
        };
        visit_number(&mut self.side, number, from, archive);
    }
}

impl Bounds {
    /// Shows all that a save keeps. After reading, [`Self::ask_again`] has to follow.
    pub fn visit<K>(&mut self, archive: &mut impl AvoidArchive<K>) {
        let from = |number| match number {
            u32::MAX => Some(Knowledge::None),
            0 => Some(Knowledge::Pending),
            1 => Some(Knowledge::Known),
            _ => None,
        };
        visit_number(&mut self.knowledge, |knowledge| knowledge as i32 as u32, from, archive);
        archive.number(&mut self.deceleration);
        archive.number(&mut self.age);
        visit_list(&mut self.outlines, Outline::default, archive, |outline, archive| outline.visit(archive));
        archive.path();
        archive.number(&mut self.pace);
    }
}

impl Saved for Standing {
    fn visit(&mut self, archive: &mut impl Archive) {
        archive.whole(&mut self.rank);
        archive.whole(&mut self.tie);
    }
}

impl<K: Copy + Default> Courtesy<K> {
    /// Shows it as a part of a request.
    pub fn visit(&mut self, archive: &mut impl AvoidArchive<K>) {
        /// The lowest two bits say which kind it is.
        const KIND: u32 = 3;
        /// Others that every request has. They say something about doors.
        const USUAL: u32 = 12;
        let (mut list, kind) = match std::mem::replace(self, Self::Usual) {
            Self::Usual => (Vec::new(), 0),
            Self::None => (Vec::new(), 1),
            Self::Also(list) => (list, 2),
            Self::Except(list) => (list, 3),
        };
        visit_list(&mut list, K::default, archive, |who, archive| archive.person(who));
        let mut flags = USUAL | kind;
        archive.whole(&mut flags);
        *self = match flags & KIND {
            0 => Self::Usual,
            1 => Self::None,
            2 => Self::Also(list),
            _ => Self::Except(list),
        };
    }
}

impl<K: Copy + Default> Watched<K> {
    fn visit(&mut self, archive: &mut impl AvoidArchive<K>) {
        let neighbor = &mut self.neighbor;
        archive.person(&mut neighbor.who);
        neighbor.position.visit(archive);
        let mut avoided_at = self.avoided_at.unwrap_or(Vec3::MAX);
        avoided_at.visit(archive);
        self.avoided_at = (avoided_at != Vec3::MAX).then_some(avoided_at);
        archive.number(&mut neighbor.radius);
        archive.number(&mut self.age);
        neighbor.direction.visit(archive);
        archive.number(&mut neighbor.speed);
        neighbor.standing.visit(archive);
        archive.flag(&mut self.needs_path);
    }
}

impl<K: Copy + Default> Others<K> {
    /// Shows all that a save keeps.
    pub fn visit(&mut self, archive: &mut impl AvoidArchive<K>) {
        archive.errand(&mut self.errand);
        visit_list(&mut self.watched, Watched::default, archive, |watched, archive| watched.visit(archive));
        self.standing.visit(archive);
        let mut state = u32::from(self.gives_hazards_only);
        archive.whole(&mut state);
        self.gives_hazards_only = state != 0;
    }
}

impl Saved for Mark {
    fn visit(&mut self, archive: &mut impl Archive) {
        for vector in [&mut self.wanted, &mut self.actual, &mut self.wanted_way, &mut self.actual_way] {
            vector.visit(archive);
        }
        archive.number(&mut self.seconds);
    }
}

impl Saved for Totals {
    fn visit(&mut self, archive: &mut impl Archive) {
        let Self { seconds, missed, missed_level, wanted, actual } = self;
        [seconds, missed, missed_level, wanted, actual].into_iter().for_each(|number| archive.number(number));
    }
}

impl Saved for History {
    fn visit(&mut self, archive: &mut impl Archive) {
        archive.number(&mut self.window);
        let written: Vec<_> = self.in_saved_order().copied().collect();
        let mut marks = written.clone();
        visit_list(&mut marks, Mark::default, archive, |mark, archive| mark.visit(archive));
        self.totals.visit(archive);
        // Somebody of whom a save is written goes on as before.
        if marks != written {
            self.is_full = marks.len() == Self::room(self.window);
            self.newest = if self.is_full { 0 } else { marks.len().saturating_sub(1) };
            self.marks = marks;
        }
    }
}

impl Saved for Hazard {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.position.visit(archive);
        let mut end = match self.kind {
            HazardKind::Line(end) => end,
            HazardKind::Sphere | HazardKind::Blocked => Vec3::ZERO,
        };
        end.visit(archive);
        archive.number(&mut self.radius);
        archive.number(&mut self.cost);
        let number = |kind| match kind {
            HazardKind::Sphere => 0,
            HazardKind::Line(_) => 1,
            HazardKind::Blocked => 2,
        };
        let from = |number| match number {
            // The original has more names for spheres, which all do the same.
            0 | 3..=5 => Some(HazardKind::Sphere),
            1 => Some(HazardKind::Line(end)),
            2 => Some(HazardKind::Blocked),
            _ => None,
        };
        visit_number(&mut self.kind, number, from, archive);
    }
}

impl Progress {
    /// Shows all that a save keeps.
    pub fn visit<K>(&mut self, archive: &mut impl AvoidArchive<K>) {
        self.history.visit(archive);
        let empty = || Hazard { position: Vec3::ZERO, radius: 0.0, cost: 0.0, kind: HazardKind::Sphere };
        visit_list(&mut self.hazards, empty, archive, |hazard, archive| hazard.visit(archive));
        archive.radius(&mut self.radius);
        archive.number(&mut self.least_distance);
        archive.number(&mut self.least_seconds);
        let mut state = u32::from(self.is_ignored);
        archive.whole(&mut state);
        self.is_ignored = state != 0;
    }
}

impl Clearance {
    /// Shows all that a save keeps. After reading, [`Self::ask_again`] has to follow.
    pub fn visit<K>(&mut self, archive: &mut impl AvoidArchive<K>) {
        let from = |number| match number {
            0 => Some(Stage::Idle),
            1 => Some(Stage::Looks),
            2 => Some(Stage::Opens),
            _ => None,
        };
        visit_number(&mut self.stage, |stage| stage as u32, from, archive);
        archive.number(&mut self.deceleration);
        archive.place(&mut self.probe.position);
        archive.number(&mut self.probe.radius);
        archive.number(&mut self.probe.height);
        archive.number(&mut self.probe.heading);
        let (mut opens, mut has_locks) =
            (self.closed_doors != ClosedDoors::Avoid, self.closed_doors == ClosedDoors::IfAllowed);
        archive.flag(&mut opens);
        archive.door(&mut self.door);
        archive.locks(&mut has_locks);
        self.closed_doors = match (opens, has_locks) {
            (false, _) => ClosedDoors::Avoid,
            (true, false) => ClosedDoors::Open,
            (true, true) => ClosedDoors::IfAllowed,
        };
    }
}
