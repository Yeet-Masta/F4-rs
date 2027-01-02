//! A wire while the player lays it: first one end is fixed, then the other one follows the view until it is fixed too.
//!
//! In each picture, [`looking`](super::looking) finds what the wire could lead to, [`Laying::aim`] takes that over, and
//! [`Laying::frame`] says how the wire hangs then and what is wrong with it.

use f4_core::maths::{Transform, heading};
use f4_physics::{Near, Pose};
use glam::{Quat, Vec3};

use super::{
    Block, InTheWay, Kind, Neighbor, Surroundings, in_the_way, is_of_people,
    item::meters,
    layer::{ANIMATED, CLUTTER, LARGE_CLUTTER, PROPS, STATIC, TREES},
    looking::Seen,
    sought,
    steps::end_that_stays,
};
use crate::settlement::{
    placement::{NewWire, Problem, WireLimits},
    snapping::{Side, closest_side},
    wires::{Hung, fixing_point},
};

/// What the power of the settlement says about things.
pub trait Connections<T> {
    /// Whether a thing has power.
    fn is_powered(&self, thing: T) -> bool;

    /// Whether a wire leads from one thing to the other, as [`are_wired`](crate::settlement::wires::are_wired) finds it.
    fn are_wired(&self, from: T, to: T, side: Side) -> bool;

    /// Whether power goes from one thing to the other without a third one between them.
    fn are_connected(&self, first: T, second: T) -> bool;
}

/// Where an end of a wire is fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fixed<T> {
    /// The thing.
    pub thing: T,
    /// The side of it.
    pub side: Side,
}

/// A wire in the hands of the player, and what it leads to.
#[derive(Clone, Debug, PartialEq)]
pub struct Laying<T> {
    /// Where the first end is fixed.
    start: Option<Fixed<T>>,
    /// What the player looks at, if the wire can lead there.
    goal: Option<T>,
    /// The side of it. It stays as it was when the player looks away.
    side: Side,
    /// Where the other end was fixed before the player took it off.
    taken_from: Option<Fixed<T>>,
    /// Half of the way between both ends. The next wire has that of the last one until its first picture, which was short
    /// enough.
    half_extents: Vec3,
    /// Whether the wire goes through something.
    is_blocked: bool,
}

impl<T> Default for Laying<T> {
    fn default() -> Self {
        Self { start: None, goal: None, side: Side::Any, taken_from: None, half_extents: Vec3::ZERO, is_blocked: false }
    }
}

/// The sparks at the loose end of a wire that has power.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sparks {
    /// They stay as they were.
    Unchanged,
    /// There are none, as the end is at something.
    Off,
    /// They are there.
    On {
        /// Where they are, and how they are turned about the vertical axis. Nothing if the wire hangs straight down: then they
        /// stay where they are.
        pose: Option<(Vec3, f32)>,
    },
}

/// A wire in one picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    /// How it hangs, if one end is fixed. Otherwise it stays where it is.
    pub hung: Option<Hung>,
    /// What its loose end does.
    pub sparks: Sparks,
    /// Why it cannot be fixed now, if anything is wrong.
    pub problem: Option<Problem>,
}

/// What comes of it when the player wants to fix an end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixing<T> {
    /// The first end is fixed. A sound is heard there, everything to which the wire could lead is shown, and there are
    /// sparks if the thing has power.
    Begun(Fixed<T>),
    /// Both ends are fixed: the new one, and the first one. What has to be done then is
    /// [`build`](super::steps::build).
    Done([Fixed<T>; 2]),
    /// It does not work, which the player hears.
    Refused,
}

impl<T: Copy + PartialEq> Laying<T> {
    /// Takes one end off a wire that leads from one thing to another: the one that is nearer to the eyes.
    ///
    /// `ends` are where it is fixed, each with the place of the thing.
    pub fn take_up(&mut self, eyes: Vec3, ends: [(Fixed<T>, Vec3); 2]) {
        let stays = end_that_stays(eyes, ends.map(|(_, place)| place));
        self.start = Some(ends[stays].0);
        self.taken_from = Some(ends[1 - stays].0);
    }

    /// Where the first end is fixed.
    pub fn start(&self) -> Option<Fixed<T>> {
        self.start
    }

    /// Where the other end would be fixed now.
    pub fn goal(&self) -> Option<Fixed<T>> {
        self.goal.map(|thing| Fixed { thing, side: self.side })
    }

    /// Whether the wire can lead to a thing that the player looks at. `takes_wires` says so of the thing itself.
    pub fn can_lead_to(&self, thing: T, takes_wires: bool, power: &impl Connections<T>) -> bool {
        let is_connected = |start: Fixed<T>| start.thing != thing && power.are_connected(thing, start.thing);
        takes_wires && !self.start.is_some_and(is_connected)
    }

    /// Notes what the player looks at while they hold the wire. It says whether the side is another one now, as the menu
    /// shows that.
    ///
    /// If all sides of a gate are taken, the wire goes on leading to what it led to before.
    pub fn aim(&mut self, seen: Option<(Seen<T>, &Neighbor<'_>)>) -> bool {
        let Some((seen, neighbor)) = seen else {
            self.goal = None;
            return false;
        };
        let taken = self.start.map_or(Side::Any, |start| start.side);
        let side = closest_side(neighbor.points, &neighbor.place, seen.place, taken);
        if side.is_some() || neighbor.points.iter().all(|point| point.wire_side().is_none()) {
            self.goal = Some(seen.thing);
        }
        self.turn_to(side)
    }

    /// Notes at which side of a thing the player looks before there is a wire. It says whether that is another one now.
    pub fn glance(&mut self, place: Vec3, neighbor: &Neighbor<'_>) -> bool {
        self.turn_to(closest_side(neighbor.points, &neighbor.place, place, Side::Any))
    }

    fn turn_to(&mut self, side: Option<Side>) -> bool {
        side.is_some_and(|side| std::mem::replace(&mut self.side, side) != side)
    }

    /// Lets the next wire begin at a thing, at the side that the player [looked at](Self::glance).
    pub fn begin_at(&mut self, thing: T) {
        self.goal = Some(thing);
    }

    /// Lets the wire hang for the next picture.
    ///
    /// `held` is where the player holds its loose end, `shown` what it was made of in the last picture, and `at` where
    /// that was.
    pub fn frame<S: Surroundings<Thing = T>>(
        &mut self,
        around: &S,
        power: &impl Connections<T>,
        held: Vec3,
        shown: &[Block],
        at: &Transform,
        limits: &WireLimits,
    ) -> Picture {
        let goal = self.goal().filter(|goal| Some(goal.thing) != self.start.map(|start| start.thing));
        let (mut end, mut sparks) = (held, Sparks::Unchanged);
        if let Some(goal) = goal.filter(|_| !self.is_double(power)) {
            end = point_of(around, goal).unwrap_or(held);
            sparks = Sparks::Off;
        } else if let Some(start) = self.start.filter(|start| power.is_powered(start.thing)) {
            let from = around.neighbor(start.thing).map(|thing| thing.place.translation);
            sparks = Sparks::On { pose: from.and_then(|from| heading(held - from)).map(|heading| (held, heading)) };
        }
        let hung = self.start.and_then(|start| Some(Hung::between(point_of(around, start)?, end, limits)));
        if let Some(hung) = hung {
            self.half_extents = hung.half_extents;
        }
        let ends = [self.start.map(|start| start.thing), self.goal];
        self.is_blocked = goes_through_things(around, shown, at, ends);
        Picture { hung, sparks, problem: self.problem(power, limits) }
    }

    /// Whether there is a wire between both ends already.
    fn is_double(&self, power: &impl Connections<T>) -> bool {
        self.goal.zip(self.start).is_some_and(|(goal, start)| power.are_wired(goal, start.thing, self.side))
    }

    /// Why the wire cannot be fixed now, if anything is wrong.
    fn problem(&self, power: &impl Connections<T>, limits: &WireLimits) -> Option<Problem> {
        let has_ends = self.goal.is_some_and(|goal| Some(goal) != self.start.map(|start| start.thing));
        let new = NewWire { is_double: self.is_double(power), has_ends };
        limits.problem(self.half_extents, self.is_blocked, Some(new))
    }

    /// Fixes an end where the player looks: the first one, or the other one if nothing is wrong with the wire.
    pub fn fix(&mut self, power: &impl Connections<T>, limits: &WireLimits) -> Fixing<T> {
        let Some(goal) = self.goal() else { return Fixing::Refused };
        let Some(start) = self.start else {
            self.start = Some(goal);
            return Fixing::Begun(goal);
        };
        if self.problem(power, limits).is_some() {
            return Fixing::Refused;
        }
        self.start = None;
        Fixing::Done([goal, start])
    }

    /// Fixes the loose end where the player took it off, as they do not want to move the wire any more.
    pub fn put_back(&mut self, power: &impl Connections<T>, limits: &WireLimits) -> Fixing<T> {
        if let Some(before) = self.taken_from {
            self.goal = Some(before.thing);
            self.side = before.side;
        }
        self.is_blocked = false;
        self.fix(power, limits)
    }
}

/// Whether a wire goes through something, besides other wires and the things at its `ends`. This goes for the wires of
/// something that is moved too.
///
/// `shown` is what it is made of, and `at` where it is.
pub fn goes_through_things<S: Surroundings>(
    around: &S,
    shown: &[Block],
    at: &Transform,
    ends: [Option<S::Thing>; 2],
) -> bool {
    /// How deep it may be in soft ground, in meters.
    const DEPTH: f32 = 0.02;
    let layers = sought(&[STATIC, ANIMATED, CLUTTER, TREES, PROPS, LARGE_CLUTTER]);
    shown.iter().filter(|block| !is_of_people(block.filter.layer)).any(|block| {
        let at = *at * block.place;
        let pose = Pose { position: at.translation, rotation: Quat::from_mat3(&at.rotation) };
        let mut hits = Vec::new();
        around.physics().closest(&Near { shape: &block.shape, pose, distance: 0.0, sought: layers }, &mut hits);
        hits.iter().any(|hit| match in_the_way(around, hit) {
            InTheWay::Never | InTheWay::Thing(_, Kind::Wire) => false,
            InTheWay::Thing(thing, _) => !ends.contains(&Some(thing)),
            InTheWay::Part => {
                let soil = around.soil(hit.surface);
                hit.distance <= -meters(DEPTH) || !soil.is_dirt && !soil.is_soft
            }
        })
    })
}

/// Where a wire is fixed to a thing, if that is still there.
fn point_of<S: Surroundings>(around: &S, end: Fixed<S::Thing>) -> Option<Vec3> {
    around.neighbor(end.thing).map(|thing| fixing_point(thing.points, &thing.place, end.side))
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{Connections, Fixed, Fixing, Laying};
    use crate::settlement::{
        placement::{Problem, WireLimits},
        snapping::Side,
    };

    /// There is a wire from the first thing to the second one.
    struct OneWire;

    impl Connections<u32> for OneWire {
        fn is_powered(&self, _: u32) -> bool {
            true
        }

        fn are_wired(&self, from: u32, to: u32, _: Side) -> bool {
            (from, to) == (1, 2)
        }

        fn are_connected(&self, first: u32, second: u32) -> bool {
            [(1, 2), (2, 1)].contains(&(first, second))
        }
    }

    fn end(thing: u32) -> Fixed<u32> {
        Fixed { thing, side: Side::Any }
    }

    #[test]
    fn a_wire_needs_two_things_that_have_none() {
        let limits = WireLimits::default();
        let mut wire = Laying::default();
        assert_eq!(wire.fix(&OneWire, &limits), Fixing::Refused);
        wire.begin_at(2);
        assert_eq!(wire.fix(&OneWire, &limits), Fixing::Begun(end(2)));
        assert_eq!(wire.problem(&OneWire, &limits), Some(Problem::NoSecondEnd));
        wire.begin_at(1);
        assert_eq!(wire.problem(&OneWire, &limits), Some(Problem::AlreadyWired));
        assert!(!wire.can_lead_to(1, true, &OneWire) && wire.can_lead_to(3, true, &OneWire));
        wire.begin_at(3);
        assert_eq!(wire.fix(&OneWire, &limits), Fixing::Done([end(3), end(2)]));
        assert_eq!(wire.start(), None);
    }

    #[test]
    fn a_wire_goes_back_to_where_it_was() {
        let mut wire = Laying::default();
        wire.take_up(Vec3::ZERO, [(end(4), Vec3::X), (end(5), Vec3::X * 2.0)]);
        assert_eq!(wire.start(), Some(end(5)));
        wire.begin_at(6);
        assert_eq!(wire.put_back(&OneWire, &WireLimits::default()), Fixing::Done([end(4), end(5)]));
    }
}
