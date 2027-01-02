//! Who stands where around a target.
//!
//! People who attack somebody hand to hand need room beside each other. The circle around a target is divided into arcs,
//! each of which is free or belongs to one of them.

use std::{
    collections::HashMap,
    f32::consts::{PI, TAU},
};

use f4_core::{maths::heading, settings::settings};
use f4_world::ActorKey;
use glam::Vec3;
use slotmap::SlotMap;

use crate::detection::cones::turn;

settings! {
    /// How much room somebody needs beside a target.
    pub struct RingsSettings {
        /// How many times as wide as their body.
        radius_mult: f32 = Game("fCombatTargetLocationRadiusSizeMult", 1.25),
        /// How many times as wide as their model, if that is more.
        width_mult: f32 = Game("fCombatTargetLocationWidthSizeMult", 2.0),
        /// At least so many degrees.
        least_angle: f32 = Game("fCombatTargetLocationWidthMin", 10.0),
        /// At most so many degrees.
        most_angle: f32 = Game("fCombatTargetLocationWidthMax", 180.0),
    }
}

slotmap::new_key_type! {
    /// Holds on to a place beside a target.
    pub struct StandKey;
}

/// A part of the circle around a target. All angles are headings in radians as seen from the target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Angle {
    /// Its middle.
    pub middle: f32,
    /// How wide it is.
    pub width: f32,
    pub(super) start: f32,
    pub(super) end: f32,
}

/// A place beside a target that somebody has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    /// Who has it.
    pub owner: Option<ActorKey>,
    /// Whom they attack.
    pub target: Option<ActorKey>,
    /// Where it is on the circle.
    pub angle: Angle,
    /// Where it is, as seen from the target.
    pub offset: Vec3,
}

/// The circle around a target. One without any arc is free all around.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ring {
    arcs: Vec<Arc>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Arc {
    angle: Angle,
    /// Nobody has a free one.
    taken: Option<Taken>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Taken {
    stand: StandKey,
    owner: Option<ActorKey>,
}

/// The circles around all targets.
#[derive(Clone, Debug, Default)]
pub struct Rings {
    stands: SlotMap<StandKey, Stand>,
    rings: HashMap<ActorKey, Ring>,
}

/// An angle from 0 to just below a full turn.
fn wrap(angle: f32) -> f32 {
    let angle = angle % TAU;
    if angle < 0.0 { angle + TAU } else { angle }
}

impl Angle {
    /// The part of the circle around an angle.
    pub fn new(middle: f32, width: f32) -> Self {
        let half = width * 0.5;
        Self { middle, width, start: wrap(middle - half), end: wrap(middle + half) }
    }

    /// Whether an angle is in it.
    pub fn contains(&self, angle: f32) -> bool {
        turn(self.middle, angle).abs() < self.width * 0.5
    }

    /// How wide something around an angle can be that is still in it.
    fn room_around(&self, angle: f32) -> f32 {
        self.width - turn(self.middle, angle).abs() * 2.0
    }

    /// Whether another one is in it, and is smaller.
    fn has_room_for(&self, other: &Self) -> bool {
        self.room_around(other.middle) > other.width
    }

    /// Whether a point is in this direction from a place, or in a part of this angle that is `mult` times as wide.
    pub fn points_to(&self, place: Vec3, point: Vec3, mult: f32) -> bool {
        let to_point = heading(point - place).unwrap_or(self.middle);
        self.width * 0.5 * mult > turn(self.middle, to_point).abs()
    }
}

impl RingsSettings {
    /// How much room somebody needs who has a body with this radius and a model with this width, in game units.
    pub fn size(&self, radius: f32, width: f32) -> f32 {
        (radius * 2.0 * self.radius_mult).max(width * self.width_mult)
    }

    /// The part of the circle that somebody of a [size](Self::size) needs at a distance from the target, in radians.
    pub fn width(&self, size: f32, distance: f32) -> f32 {
        const DEGREE: f32 = PI / 180.0;

        let (least, most) = (self.least_angle * DEGREE, self.most_angle * DEGREE);
        // Not `clamp`, as settings can turn the limits around.
        match size / distance {
            angle if angle > most => most,
            angle if angle < least => least,
            angle => angle,
        }
    }
}

impl Ring {
    /// The circle as it would be without somebody.
    fn without(&self, actor: ActorKey) -> Self {
        let mut ring = self.clone();
        if let Some(index) = self.place_of(actor) {
            ring.free(index);
        }
        ring
    }

    fn place_of(&self, actor: ActorKey) -> Option<usize> {
        self.arcs.iter().position(|arc| arc.taken.is_some_and(|taken| taken.owner == Some(actor)))
    }

    fn free_arcs(&self) -> impl Iterator<Item = (usize, &Angle)> {
        self.arcs.iter().enumerate().filter(|(_, arc)| arc.taken.is_none()).map(|(index, arc)| (index, &arc.angle))
    }

    /// Frees an arc, and joins it with the free ones beside it.
    fn free(&mut self, index: usize) {
        let count = self.arcs.len();
        // All that is left is free then.
        if count <= 2 {
            return self.arcs.clear();
        }
        let previous = index.checked_sub(1).unwrap_or(count - 1);
        let next = (index + 1) % count;
        let [joins_previous, joins_next] = [previous, next].map(|index| self.arcs[index].taken.is_none());
        let start = self.arcs[if joins_previous { previous } else { index }].angle.start;
        let end = self.arcs[if joins_next { next } else { index }].angle.end;
        let width = wrap(end - start);
        self.arcs[index] = Arc { angle: Angle::new(wrap(start + width * 0.5), width), taken: None };
        let mut position = 0;
        self.arcs.retain(|_| {
            let is_joined = position == previous && joins_previous || position == next && joins_next;
            position += 1;
            !is_joined
        });
    }

    /// The free arc in which there is room for an angle.
    fn room_for(&self, angle: &Angle) -> Option<usize> {
        self.free_arcs().find(|(_, free)| free.has_room_for(angle)).map(|(index, _)| index)
    }

    /// Divides a free arc into one that is taken and what is left on both sides of it.
    fn take(&mut self, index: usize, angle: Angle, taken: Taken) {
        /// So much is not worth an arc of its own.
        const LEAST_WIDTH: f32 = 0.01;

        let free = std::mem::replace(&mut self.arcs[index], Arc { angle, taken: Some(taken) }).angle;
        let mut before = wrap(angle.start - free.start);
        let after = wrap(free.end - angle.end);
        if self.arcs.len() == 1 {
            // What is left goes around the whole circle to the other side.
            before = TAU - angle.width;
        } else if after > LEAST_WIDTH {
            let left = Angle::new(wrap(angle.end + after * 0.5), after);
            self.arcs.insert(index + 1, Arc { angle: left, taken: None });
        }
        if before > LEAST_WIDTH {
            let left = Angle::new(wrap(angle.start - before * 0.5), before);
            self.arcs.insert(index, Arc { angle: left, taken: None });
        }
    }

    /// Directions in which there is room, out of `count` that are evenly spread, and how much room each has.
    fn directions(&self, count: u32) -> Vec<Angle> {
        if count == 0 {
            return Vec::new();
        }
        let step = TAU / count as f32;
        if self.arcs.is_empty() {
            return (0..count).map(|index| Angle::new(index as f32 * step, TAU)).collect();
        }
        // Not a division, which rounds another way just where an arc begins in one of the directions.
        let place = |angle: f32| angle * count as f32 * TAU.recip();
        let mut directions = Vec::new();
        for (_, free) in self.free_arcs() {
            let mut first = place(free.start).ceil() as i64;
            let last = place(free.end).floor() as i64;
            if free.start >= free.end {
                first -= i64::from(count);
            }
            directions.extend((first..=last).map(|index| {
                let angle = wrap(index as f32 * step);
                Angle::new(angle, free.room_around(angle))
            }));
        }
        directions
    }
}

impl Rings {
    /// A place that somebody has, as long as nobody [let go](Self::release) of it.
    pub fn stand(&self, stand: StandKey) -> Option<&Stand> {
        self.stands.get(stand)
    }

    fn without(&self, target: ActorKey, actor: ActorKey) -> Ring {
        self.rings.get(&target).map_or_else(Ring::default, |ring| ring.without(actor))
    }

    /// Directions from which somebody could attack a target, out of `count` that are evenly spread. Each has how much room
    /// there is around it. Where they are already counts as free.
    pub fn directions(&self, target: ActorKey, actor: ActorKey, count: u32) -> Vec<Angle> {
        self.without(target, actor).directions(count)
    }

    /// Whether there is room for somebody around a target.
    pub fn can_take(&self, target: ActorKey, actor: ActorKey, angle: &Angle) -> bool {
        let ring = self.without(target, actor);
        ring.arcs.is_empty() || ring.room_for(angle).is_some()
    }

    /// Takes a place beside a target, if there is room, instead of the one that somebody had. The caller has to
    /// [let go](Self::release) of it some time. The place from before is not in the circle any more, but whoever has its
    /// key still has to do so too.
    #[must_use]
    pub fn take(&mut self, target: ActorKey, actor: ActorKey, angle: Angle, offset: Vec3) -> Option<StandKey> {
        let mut ring = self.without(target, actor);
        if ring.arcs.is_empty() {
            ring.arcs.push(Arc { angle: Angle::new(angle.middle, TAU), taken: None });
        }
        let index = ring.room_for(&angle)?;
        let stand = self.stands.insert(Stand { owner: Some(actor), target: Some(target), angle, offset });
        ring.take(index, angle, Taken { stand, owner: Some(actor) });
        self.rings.insert(target, ring);
        Some(stand)
    }

    /// Puts a place from a save back. If there is no room for it, it is not in the circle, but still has a key.
    #[must_use]
    pub fn restore(&mut self, stand: Stand) -> StandKey {
        let key = self.stands.insert(stand);
        self.enter(key);
        key
    }

    pub(super) fn enter(&mut self, key: StandKey) {
        let Some(&Stand { owner, target: Some(target), angle, .. }) = self.stands.get(key) else { return };
        let ring = self.rings.entry(target).or_default();
        if ring.arcs.is_empty() {
            ring.arcs.push(Arc { angle: Angle::new(0.0, TAU), taken: None });
        }
        if let Some(index) = ring.room_for(&angle) {
            ring.take(index, angle, Taken { stand: key, owner });
        }
    }

    pub(super) fn stand_mut(&mut self, stand: StandKey) -> Option<&mut Stand> {
        self.stands.get_mut(stand)
    }

    /// Lets go of a place.
    pub fn release(&mut self, stand: StandKey) {
        let Some(Stand { target: Some(target), .. }) = self.stands.remove(stand) else { return };
        let Some(ring) = self.rings.get_mut(&target) else { return };
        if let Some(index) = ring.arcs.iter().position(|arc| arc.taken.is_some_and(|taken| taken.stand == stand)) {
            ring.free(index);
        }
        if ring.arcs.is_empty() {
            self.rings.remove(&target);
        }
    }

    /// The place that somebody has beside a target.
    pub fn stand_of(&self, target: ActorKey, actor: ActorKey) -> Option<StandKey> {
        let ring = self.rings.get(&target)?;
        ring.arcs[ring.place_of(actor)?].taken.map(|taken| taken.stand)
    }

    /// The part of the circle around a target that belongs to somebody.
    pub fn angle_of(&self, target: ActorKey, actor: ActorKey) -> Option<Angle> {
        let ring = self.rings.get(&target)?;
        Some(ring.arcs[ring.place_of(actor)?].angle)
    }

    /// The part of the circle around an angle that somebody could have: all that is free, and where they are already.
    pub fn gap_around(&self, target: ActorKey, actor: ActorKey, angle: f32) -> Option<Angle> {
        let ring = self.without(target, actor);
        if ring.arcs.is_empty() {
            return Some(Angle::new(angle, TAU));
        }
        ring.free_arcs().find(|(_, free)| free.contains(angle)).map(|(_, free)| *free)
    }

    /// The places of all others around a target.
    pub(super) fn others(&self, target: ActorKey, actor: ActorKey) -> impl Iterator<Item = &Stand> {
        self.rings
            .get(&target)
            .into_iter()
            .flat_map(|ring| &ring.arcs)
            .filter_map(|arc| self.stands.get(arc.taken?.stand))
            .filter(move |stand| stand.owner != Some(actor))
    }

    /// Takes the place where somebody stands already, if there is room. `size` is [how much](RingsSettings::size) they
    /// need, and `aim_heading` where they aim, which only matters right above or below the target.
    #[must_use]
    pub fn take_here(
        &mut self,
        [actor, target]: [ActorKey; 2],
        [here, target_place]: [Vec3; 2],
        size: f32,
        aim_heading: f32,
        settings: &RingsSettings,
        is_open: impl FnOnce() -> Option<bool>,
    ) -> Here {
        let offset = here - target_place;
        let width = settings.width(size, offset.length());
        let angle = Angle::new(heading(offset).unwrap_or_else(|| wrap(aim_heading - PI)), width);
        if !self.can_take(target, actor, &angle) {
            return Here::Full;
        }
        match is_open() {
            None => Here::Unknown,
            Some(false) => Here::Blocked,
            Some(true) => self.take(target, actor, angle, offset).map_or(Here::Full, Here::Taken),
        }
    }
}

/// What came of [`Rings::take_here`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Here {
    /// They have the place now.
    Taken(StandKey),
    /// Nobody knows the ground there, so they can stay without having a place.
    Unknown,
    /// One cannot walk from the target straight to them.
    Blocked,
    /// Somebody else is there.
    Full,
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};

    use slotmap::KeyData;

    use super::{ActorKey, Angle, Here, Rings, RingsSettings, Vec3};

    fn actor(number: u64) -> ActorKey {
        KeyData::from_ffi((1 << 32) | number).into()
    }

    #[test]
    fn people_stand_beside_each_other() {
        let mut rings = Rings::default();
        let target = actor(9);
        let quarter = |middle| Angle::new(middle, FRAC_PI_2);
        let first = rings.take(target, actor(1), quarter(0.0), Vec3::Y).unwrap();
        assert!(!rings.can_take(target, actor(2), &quarter(1.0)));
        assert!(rings.can_take(target, actor(1), &quarter(1.0)));
        assert!(rings.take(target, actor(2), quarter(PI), Vec3::NEG_Y).is_some());
        // Of the four directions, those of the other one and right beside them are left.
        let free: Vec<_> = rings.directions(target, actor(3), 4).iter().map(|it| it.middle).collect();
        assert_eq!(free, [FRAC_PI_2, 3.0 * FRAC_PI_2]);
        rings.release(first);
        let gap = rings.gap_around(target, actor(3), 0.0).unwrap();
        assert!((gap.width - 3.0 * FRAC_PI_2).abs() < 1.0e-5);
        assert_eq!(rings.angle_of(target, actor(1)), None);
    }

    #[test]
    fn nobody_looks_in_no_direction() {
        let mut rings = Rings::default();
        let stand = rings.take(actor(9), actor(1), Angle::new(1.0, 1.0), Vec3::Y);
        assert!(stand.is_some() && rings.directions(actor(9), actor(2), 0).is_empty());
    }

    #[test]
    fn the_last_one_leaves_a_free_circle() {
        let mut rings = Rings::default();
        let stand = rings.take(actor(9), actor(1), Angle::new(1.0, 1.0), Vec3::Y).unwrap();
        assert_eq!(rings.stand_of(actor(9), actor(1)), Some(stand));
        rings.release(stand);
        assert!(rings.rings.is_empty() && rings.stand(stand).is_none());
        assert_eq!(rings.gap_around(actor(9), actor(1), 2.0), Some(Angle::new(2.0, TAU)));
    }

    #[test]
    fn who_is_near_needs_more_of_the_circle() {
        let settings = RingsSettings::default();
        assert_eq!(settings.size(20.0, 20.0), 50.0);
        assert_eq!(settings.size(20.0, 30.0), 60.0);
        assert_eq!(settings.width(50.0, 100.0), 0.5);
        assert_eq!(settings.width(50.0, 1.0), PI);
        assert_eq!(settings.width(1.0, 1000.0), 10.0 * (PI / 180.0));
    }

    #[test]
    fn who_stands_somewhere_asks_before_they_look_at_the_ground() {
        let (settings, mut rings) = (RingsSettings::default(), Rings::default());
        let mut take = |who, is_open: Option<bool>| {
            rings.take_here([actor(who), actor(9)], [Vec3::Y * 100.0, Vec3::ZERO], 50.0, 0.0, &settings, || is_open)
        };
        assert_eq!(take(1, None), Here::Unknown);
        assert_eq!(take(1, Some(false)), Here::Blocked);
        assert!(matches!(take(1, Some(true)), Here::Taken(_)));
        assert_eq!(take(2, Some(true)), Here::Full);
    }
}
