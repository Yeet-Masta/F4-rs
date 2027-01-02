//! How somebody finds a place beside a target.

use std::f32::consts::{FRAC_PI_3, PI};

use f4_core::{
    maths::{direction, raw_heading},
    settings::settings,
};
use f4_world::ActorKey;
use glam::{Vec2, Vec3};

use super::ring::{Angle, Rings, RingsSettings, StandKey};
use crate::{combat::controller::Thing, detection::cones::turn};

const DEGREE: f32 = PI / 180.0;

settings! {
    /// Which places beside a target are good.
    pub struct ApproachSettings {
        /// From farther away than this, people first go towards the target itself.
        max_distance: f32 = Game("fCombatTargetLocationMaxDistance", 2048.0),
        /// How many directions are looked at, all around the target.
        directions: i32 = Game("iCombatTargetLocationCount", 24),
        /// Where there is not enough room, a place may be nearer to the target, but not below this part of the distance.
        least_part: f32 = Game("fCombatTargetLocationMinDistanceMult", 0.67),
        /// Who comes from a place that is turned by more degrees than this around the target does not count where it moved.
        moved_angle: f32 = Game("fCombatTargetLocationGoalDistanceOffsetAngle", 120.0),
        /// Places near the one that somebody has already count as so many times as far away.
        current_mult: f32 = Game("fCombatTargetLocationCurrentReservationDistanceMult", 0.75),
        /// Who comes from this part of the angle of their place goes straight to the target.
        straight_part: f32 = Game("fCombatTargetLocationRepositionAngleMult", 0.67),
        /// How much nearer to the target than their place people may pass.
        avoid_offset: f32 = Game("fCombatTargetLocationAvoidNodeRadiusOffset", -16.0),
        /// How many degrees somebody may look away from the target when they arrive.
        angle_tolerance: f32 = Game("fCombatAngleTolerance", 1.0),
    }
}

/// How a search goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ApproachState {
    /// There are goals, or nobody has looked yet.
    #[default]
    Searching,
    /// There is no ground around the target, or nobody needs the place any more.
    Failed,
    /// There is no room around the target.
    Full,
    /// The place was taken.
    Found,
}

/// A search for a place beside a target.
#[derive(Clone, Debug, PartialEq)]
pub struct Approach {
    /// Who looks for it.
    pub actor: Option<ActorKey>,
    /// Beside whom.
    pub target: Option<ActorKey>,
    /// How far from the target it should be.
    pub distance: f32,
    /// [How much room](RingsSettings::size) they need.
    pub size: f32,
    /// Whether somebody still waits for what comes of it.
    pub is_wanted: bool,
    pub(super) target_place: Vec3,
    pub(super) goals: Vec<Goal>,
    pub(super) state: ApproachState,
    /// The goal that was taken last.
    pub(super) chosen: Option<usize>,
    /// The place that was taken, until somebody asks for it.
    pub(super) stand: Option<StandKey>,
}

/// Whoever waits for what comes of an [`Approach`], in saves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Waiting {
    /// The search.
    pub search: Option<Thing>,
    /// The place that it found, until somebody asks for it.
    pub stand: Option<Thing>,
}

/// A place beside a target where somebody could go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Goal {
    /// The triangle of the navigation mesh.
    pub triangle: TriangleId,
    /// Where it is around the target.
    pub angle: Angle,
    /// Where it is in the world.
    pub position: Vec3,
}

/// A triangle of a navigation mesh: the number of the mesh in the upper half, of which only the lowest digits fit, and its
/// own in the lower one. Saves have it too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TriangleId(pub u32);

/// Where a straight way over the ground ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    /// Where that is.
    pub position: Vec3,
    /// The triangle there, if it can be told.
    pub triangle: Option<TriangleId>,
}

/// What came of a straight way over the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk {
    /// Whether it went as far as it should.
    pub is_complete: bool,
    /// Where it ended.
    pub end: Landing,
}

/// What a search asks about the ground around the target.
pub trait Ground {
    /// Whether one can walk from one position to another at all.
    fn is_connected(&self, from: Vec3, to: Vec3) -> bool;
    /// The ground below the target, if there is any on which one can walk.
    fn footing(&self, target: Vec3) -> Option<Vec3>;
    /// How far the searcher on the `footing` is above or below the target, beyond the height of both.
    fn height_gap(&self, footing: Vec3, target: Vec3) -> f32;
    /// Goes straight from the footing of the target to somewhere.
    fn walk(&self, footing: Vec3, to: Vec3) -> Walk;
    /// Whether the searcher can go straight to a place.
    fn can_go_straight(&self, to: &Landing) -> bool;
    /// The ground at a position near a place.
    fn settle(&self, position: Vec3, near: &Landing) -> Vec3;
}

/// The way for which a place is looked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Journey {
    /// Where it begins.
    pub start: Vec3,
    /// Where it should end: where the target is, as far as the searcher knows.
    pub goal: Vec3,
    /// Where the target really is.
    pub target: Vec3,
    /// The radius of the searcher on their way.
    pub radius: f32,
    /// Whether the way may be a straight one, and is searched for as usual.
    pub allows_straight: bool,
}

/// A ball around which the way goes, if it can.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AvoidedBall {
    /// Its middle.
    pub center: Vec3,
    /// Its radius.
    pub radius: f32,
}

/// What a search for a way should do.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// Go to one of the [goals](Approach::goals), and look at the target there.
    Goals {
        /// How many radians one may look past the target.
        tolerance: f32,
        /// What to go around: the target and those beside it. Nothing if the searcher is so near already that whatever
        /// they avoided before stays as it is.
        avoided: Option<Vec<AvoidedBall>>,
    },
    /// Go to the target itself, without a place beside it.
    Target,
    /// Nowhere, as there is no room.
    Nowhere,
}

impl Approach {
    /// A search for a place beside a target. Nobody has looked yet.
    pub fn new(actor: ActorKey, target: ActorKey, distance: f32, size: f32) -> Self {
        Self {
            actor: Some(actor),
            target: Some(target),
            distance,
            size,
            is_wanted: true,
            target_place: Vec3::ZERO,
            goals: Vec::new(),
            state: ApproachState::Searching,
            chosen: None,
            stand: None,
        }
    }

    /// How it goes.
    pub fn state(&self) -> ApproachState {
        self.state
    }

    /// Places where the searcher could go.
    pub fn goals(&self) -> &[Goal] {
        &self.goals
    }

    /// Where the way ends, once a goal was taken.
    pub fn end(&self) -> Option<Vec3> {
        self.goals.get(self.chosen?).map(|goal| goal.position)
    }

    /// The place that was taken, which from now on belongs to the caller.
    pub fn take_stand(&mut self) -> Option<StandKey> {
        self.stand.take()
    }

    /// Looks for goals at the beginning of the search for a way, and says what that should do.
    pub fn plan(
        &mut self,
        journey: &Journey,
        rings: &mut Rings,
        ground: &impl Ground,
        settings: &ApproachSettings,
        sizes: &RingsSettings,
    ) -> Plan {
        const LEAST_RADIUS: f32 = 10.0;

        self.goals.clear();
        self.state = ApproachState::Searching;
        let is_near = (journey.start - journey.goal).length_squared() < settings.max_distance * settings.max_distance;
        if !is_near || !ground.is_connected(journey.start, journey.goal) {
            return Plan::Target;
        }
        if !self.find_goals(journey, rings, ground, settings, sizes) {
            return if self.state == ApproachState::Full { Plan::Nowhere } else { Plan::Target };
        }

        let is_far = (journey.start - self.target_place).length_squared() > self.distance * self.distance;
        let avoided = is_far.then(|| {
            let radius = (self.distance - journey.radius + settings.avoid_offset).max(LEAST_RADIUS);
            let others =
                self.target.zip(self.actor).into_iter().flat_map(|(target, actor)| rings.others(target, actor));
            let others = others.map(|stand| AvoidedBall {
                center: self.target_place + stand.offset,
                radius: (stand.offset.length() * stand.angle.width * 0.5).max(LEAST_RADIUS),
            });
            std::iter::once(AvoidedBall { center: self.target_place, radius }).chain(others).collect()
        });
        Plan::Goals { tolerance: settings.angle_tolerance * DEGREE, avoided }
    }

    /// Looks for goals around the target, and says whether there are any. If the searcher can go straight to the best one,
    /// it is taken at once.
    pub fn find_goals(
        &mut self,
        journey: &Journey,
        rings: &mut Rings,
        ground: &impl Ground,
        settings: &ApproachSettings,
        sizes: &RingsSettings,
    ) -> bool {
        self.goals.clear();
        self.state = ApproachState::Failed;
        self.target_place = journey.goal;
        let (Some(actor), Some(target), true) = (self.actor, self.target, self.is_wanted) else { return false };
        let Some(footing) = ground.footing(journey.goal) else { return false };
        let gap = ground.height_gap(footing, self.target_place);
        if gap >= self.distance {
            return false;
        }

        let along_ground = self.distance * self.distance - gap * gap;
        let distance = if gap > 0.0 { along_ground.sqrt() } else { self.distance };
        let count = u32::try_from(settings.directions).unwrap_or(0);
        let directions = rings.directions(target, actor, count);
        let preferred = self.preferred_place(journey, directions.len() == count as usize, settings);
        let current = Current::of(rings, target, actor);

        let mut best: Option<(f32, Landing)> = None;
        let mut best_index = 0;
        for direction in directions {
            let Some((goal, landing)) = self.goal(&direction, footing, distance, ground, settings, sizes) else {
                continue;
            };
            let mut far = (preferred - goal.position).length_squared();
            if current.as_ref().is_some_and(|current| current.is_near(direction.middle)) {
                far *= settings.current_mult * settings.current_mult;
            }
            if best.is_none_or(|(nearest, _)| far < nearest) {
                best = Some((far, landing));
                best_index = self.goals.len();
            }
            self.goals.push(goal);
        }

        if let Some((_, landing)) = best.filter(|_| journey.allows_straight)
            && ground.can_go_straight(&landing)
            && self.take_goal(best_index, rings)
        {
            self.straighten(best_index, journey, distance, &landing, ground, settings);
        }
        // Also if one was taken: the search for a way goes on, and takes it again at its end.
        self.state = if self.goals.is_empty() { ApproachState::Full } else { ApproachState::Searching };
        !self.goals.is_empty()
    }

    /// Near which position the best goal is: where the searcher would begin if the target still were where they believe.
    fn preferred_place(&self, journey: &Journey, is_all_free: bool, settings: &ApproachSettings) -> Vec3 {
        let angle = if is_all_free { PI } else { angle_at(journey.target, self.target_place, journey.start) };
        if angle > settings.moved_angle * DEGREE {
            journey.start
        } else {
            self.target_place + journey.start - journey.target
        }
    }

    /// The goal in one direction from the target, if there is enough room.
    fn goal(
        &self,
        direction: &Angle,
        footing: Vec3,
        distance: f32,
        ground: &impl Ground,
        settings: &ApproachSettings,
        sizes: &RingsSettings,
    ) -> Option<(Goal, Landing)> {
        let mut width = sizes.width(self.size, distance);
        if width > direction.width {
            return None;
        }
        let outwards = Vec3::new(direction.middle.sin(), direction.middle.cos(), 0.0);
        // The whole body has to fit there.
        let walk = ground.walk(footing, footing + outwards * (self.size + distance));
        let mut reach = distance;
        if !walk.is_complete {
            let open_squared = (walk.end.position - footing).length_squared();
            let least = settings.least_part * distance;
            if open_squared <= least * least {
                return None;
            }
            reach = open_squared.sqrt() - self.size;
            width = sizes.width(self.size, reach);
            if width > direction.width || reach <= 0.0 {
                return None;
            }
        }
        let landing = ground.walk(footing, footing + outwards * reach).end;
        let angle = Angle::new(direction.middle, width);
        Some((Goal { triangle: landing.triangle?, angle, position: landing.position }, landing))
    }

    /// Lets the way end right between the searcher and the target, if they come from about there.
    fn straighten(
        &mut self,
        index: usize,
        journey: &Journey,
        distance: f32,
        landing: &Landing,
        ground: &impl Ground,
        settings: &ApproachSettings,
    ) {
        let to_start = journey.start - self.target_place;
        let (Some(heading), Some(goal)) = (raw_heading(to_start), self.goals.get_mut(index)) else { return };
        if turn(goal.angle.middle, heading).abs() < settings.straight_part * goal.angle.width * 0.5 {
            goal.position = ground.settle(direction(to_start) * distance + self.target_place, landing);
        }
    }

    /// Takes one of the goals on a triangle that the search for a way has come to, the nearest to `from` first. Says
    /// whether the search is over.
    pub fn arrive(&mut self, triangle: TriangleId, from: Vec3, rings: &mut Rings) -> bool {
        if self.state == ApproachState::Searching {
            let mut reached: Vec<(usize, f32)> = Vec::new();
            for (index, goal) in self.goals.iter().enumerate().filter(|(_, goal)| goal.triangle == triangle) {
                let far = (goal.position - from).length_squared();
                reached.insert(place_in_order(&reached, far), (index, far));
            }
            for (index, _) in reached {
                if self.take_goal(index, rings) {
                    break;
                }
            }
        }
        self.state != ApproachState::Searching
    }

    /// Takes the place of a goal, and says whether the searcher has one now.
    fn take_goal(&mut self, index: usize, rings: &mut Rings) -> bool {
        let (Some(actor), Some(target), true) = (self.actor, self.target, self.is_wanted) else { return false };
        let Some(goal) = self.goals.get(index) else { return false };
        if let Some(stand) = rings.take(target, actor, goal.angle, goal.position - self.target_place) {
            if let Some(previous) = self.stand.replace(stand) {
                rings.release(previous);
            }
            self.chosen = Some(index);
            self.state = ApproachState::Found;
        }
        self.state == ApproachState::Found
    }
}

/// Where a distance belongs in a list that is in order. Of several that are the same, it belongs before the one that
/// halving the list finds first, so that the same goal is tried first as in the original.
fn place_in_order(sorted: &[(usize, f32)], far: f32) -> usize {
    let (mut start, mut end) = (0, sorted.len());
    while start < end {
        let middle = start + (end - 1 - start) / 2;
        match sorted[middle].1 {
            other if far > other => start = middle + 1,
            other if other > far => end = middle,
            _ => return middle,
        }
    }
    start
}

/// The place that the searcher has already.
struct Current {
    angle: Angle,
    /// What is free around it.
    gap: Angle,
}

impl Current {
    fn of(rings: &Rings, target: ActorKey, actor: ActorKey) -> Option<Self> {
        let angle = rings.angle_of(target, actor)?;
        Some(Self { angle, gap: rings.gap_around(target, actor, angle.middle)? })
    }

    /// Whether an angle is near it, and nobody is between them.
    fn is_near(&self, angle: f32) -> bool {
        self.gap.width > 0.0 && self.gap.contains(angle) && turn(self.angle.middle, angle).abs() < FRAC_PI_3
    }
}

/// The angle between the directions to two places, as on a map.
fn angle_at(from: Vec3, one: Vec3, other: Vec3) -> f32 {
    let [one, other] = [one, other].map(|place| flat_direction((place - from).truncate()));
    one.dot(other).clamp(-1.0, 1.0).acos()
}

/// The unit vector in a direction, or zero if that is shorter than a millionth.
fn flat_direction(vector: Vec2) -> Vec2 {
    direction(vector.extend(0.0)).truncate()
}

#[cfg(test)]
mod tests {
    use slotmap::KeyData;

    use super::{
        ActorKey, Approach, ApproachSettings, ApproachState, Ground, Journey, Landing, Plan, Rings, RingsSettings,
        TriangleId, Vec3, Walk, place_in_order,
    };

    /// A plane with a wall at `x` 50, on which each quarter is a triangle.
    struct Plane {
        is_straight: bool,
    }

    const WALL: f32 = 50.0;

    impl Ground for Plane {
        fn is_connected(&self, _: Vec3, _: Vec3) -> bool {
            true
        }
        fn footing(&self, target: Vec3) -> Option<Vec3> {
            Some(target)
        }
        fn height_gap(&self, _: Vec3, _: Vec3) -> f32 {
            0.0
        }
        fn walk(&self, footing: Vec3, to: Vec3) -> Walk {
            let way = to - footing;
            let part = if to.x > WALL { (WALL - footing.x) / way.x } else { 1.0 };
            let position = footing + way * part;
            let triangle = TriangleId(u32::from(position.x > 0.0) | u32::from(position.y > 0.0) << 1);
            Walk { is_complete: part >= 1.0, end: Landing { position, triangle: Some(triangle) } }
        }
        fn can_go_straight(&self, _: &Landing) -> bool {
            self.is_straight
        }
        fn settle(&self, position: Vec3, _: &Landing) -> Vec3 {
            position
        }
    }

    fn actor(number: u64) -> ActorKey {
        KeyData::from_ffi((1 << 32) | number).into()
    }

    fn journey() -> Journey {
        let start = Vec3::new(-500.0, 1.0, 0.0);
        Journey { start, goal: Vec3::ZERO, target: Vec3::ZERO, radius: 20.0, allows_straight: true }
    }

    #[test]
    fn nobody_goes_into_a_wall() {
        let (settings, sizes, mut rings) = (ApproachSettings::default(), RingsSettings::default(), Rings::default());
        let mut search = Approach::new(actor(1), actor(9), 100.0, 50.0);
        let plan = search.plan(&journey(), &mut rings, &Plane { is_straight: false }, &settings, &sizes);
        assert!(matches!(plan, Plan::Goals { avoided: Some(avoided), .. } if avoided.len() == 1));
        assert_eq!(search.state(), ApproachState::Searching);
        assert!(!search.goals().is_empty() && search.goals().len() < 24);
        assert!(search.goals().iter().all(|goal| goal.position.x < WALL));
        // Nothing is on this triangle.
        assert!(!search.arrive(TriangleId(7), Vec3::ZERO, &mut rings));
        assert!(search.arrive(TriangleId(2), Vec3::new(-500.0, 1.0, 0.0), &mut rings));
        let end = search.end().unwrap();
        assert!(end.x < 0.0 && end.y > 0.0 && end.y < 30.0, "{end}");
        assert!(search.take_stand().is_some() && search.take_stand().is_none());
    }

    #[test]
    fn straight_ways_end_in_front_of_the_target() {
        let (settings, sizes, mut rings) = (ApproachSettings::default(), RingsSettings::default(), Rings::default());
        let mut search = Approach::new(actor(1), actor(9), 100.0, 50.0);
        assert!(search.find_goals(&journey(), &mut rings, &Plane { is_straight: true }, &settings, &sizes));
        let end = search.end().unwrap();
        assert!((end - Vec3::new(-100.0, 0.2, 0.0)).length() < 0.01, "{end}");
    }

    #[test]
    fn nobody_waits_for_a_place_any_more() {
        let (settings, sizes, mut rings) = (ApproachSettings::default(), RingsSettings::default(), Rings::default());
        let mut search = Approach::new(actor(1), actor(9), 100.0, 50.0);
        search.is_wanted = false;
        let plan = search.plan(&journey(), &mut rings, &Plane { is_straight: true }, &settings, &sizes);
        assert_eq!((plan, search.state()), (Plan::Target, ApproachState::Failed));
    }

    #[test]
    fn of_equal_distances_halving_finds_one() {
        let sorted = [(0, 1.0), (1, 2.0), (2, 2.0), (3, 4.0)];
        assert_eq!([0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 5.0].map(|far| place_in_order(&sorted, far)), [0, 0, 1, 1, 3, 3, 4]);
    }
}
