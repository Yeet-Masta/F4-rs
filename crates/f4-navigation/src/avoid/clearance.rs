//! Looking whether there is room where somebody will stop, and opening doors on the way.
//!
//! Meshes do not know what has been moved there since they were made. So somebody asks the physics for a box at the place
//! where they could stop. If something is in there, they stop before it, and if that is a door, they open it.

use f4_core::{
    maths::{self, AngleOrder, rotation::from_angles},
    settings::settings,
};
use f4_forms::{Any, Link};
use glam::{Mat3, Vec3};

use super::{
    Mover, Trouble, Verdict,
    doors::{Ahead, DoorState, Doors, first_closed, goes_through, landing, leads_through},
};
use crate::{
    ClosedDoors, Footing, Passage,
    follow::track::{Nearness, Track, Way},
    walk::{
        choice::Path,
        speed::{self, Change, SLOWEST},
    },
};

settings! {
    /// What somebody does about things in their way.
    pub struct ClearanceSettings {
        /// Whether anybody looks at all.
        is_used: bool = Ini("bUseActorAvoidBox:Pathfinding", true),
        /// Whether somebody looks for another path if something is in the way, and does not just stop.
        gives_up: bool = Ini("bAvoidBoxTriggersFailure:Pathfinding", false),
        /// How far the place reaches where somebody gave up.
        trouble_radius: f32 = Ini("fDefaultAvoidBoxAvoidNodeRadius:Pathfinding", 32.0),
        /// From how far away somebody opens a door.
        door_distance: f32 = Ini("fMaxDistanceToOpenDoor:Pathfinding", 150.0),
    }
}

/// What a [`Clearance`] does. The numbers are those in saves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Stage {
    /// It will look in the next frame.
    #[default]
    Idle = 0,
    /// It waits for the answer to a [`Probe`].
    Looks = 1,
    /// Somebody waits for a door.
    Opens = 2,
}

/// A place at which to look for something in the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    /// The place on the ground.
    pub position: Vec3,
    /// How much room somebody needs there.
    pub radius: f32,
    /// How far above the ground to begin.
    pub height: f32,
    /// In which direction they go there.
    pub heading: f32,
}

/// A cube.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cube {
    /// Its middle.
    pub middle: Vec3,
    /// Half of its width.
    pub half: f32,
    /// How it is turned.
    pub rotation: Mat3,
}

impl Probe {
    /// Stands for none.
    const NOWHERE: Self = Self { position: Vec3::MAX, radius: f32::MAX, height: f32::MAX, heading: f32::MAX };

    /// The cube in which to look. It fits into a ball with the radius, and one of its edges points ahead.
    pub fn cube(&self) -> Cube {
        /// 1 over the root of 3.
        const PART_OF_RADIUS: f32 = 0.577_350_26;
        let angles = Vec3::new(std::f32::consts::FRAC_PI_4, 0.0, self.heading);
        Cube {
            middle: self.position + Vec3::Z * (self.height + self.radius),
            half: self.radius * PART_OF_RADIUS,
            rotation: from_angles(AngleOrder::Zxy, angles),
        }
    }
}

/// Something that touches the cube of a [`Probe`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touch {
    /// Whether it is made for walking up, by its material. Then it is not in the way.
    pub is_stairs: bool,
    /// The door that it belongs to, if any.
    pub door: Option<Link<Any>>,
}

/// What was found at a [`Probe`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Finding {
    /// Whether something is in the way.
    pub is_blocked: bool,
    /// The first door that is there.
    pub door: Option<Link<Any>>,
}

impl FromIterator<Touch> for Finding {
    /// Looks at what touches the cube until there is a door.
    fn from_iter<T: IntoIterator<Item = Touch>>(touches: T) -> Self {
        let mut finding = Self::default();
        for touch in touches {
            finding.is_blocked |= !touch.is_stairs;
            finding.door = touch.door;
            if finding.door.is_some() {
                break;
            }
        }
        finding
    }
}

/// The path of somebody who follows one.
#[derive(Clone, Copy)]
pub struct Route<'a> {
    /// The path itself.
    pub path: &'a dyn Path,
    /// Where they will stop, and how far it is there.
    pub stop: Option<(Vec3, f32)>,
    /// What comes on the way.
    pub ahead: &'a Ahead<'a>,
}

/// How somebody gets ahead.
#[derive(Clone, Copy)]
pub enum Journey<'a> {
    /// They follow a path.
    Follows(Route<'a>),
    /// They have a path, but something else moves them along. Then they only open doors.
    Carried(Option<Track<'a>>),
}

/// What comes out of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outcome {
    /// What is to become of the path.
    pub verdict: Verdict,
    /// A place at which to look. [`Clearance::answer`] takes what was found.
    pub probe: Option<Probe>,
    /// A door that somebody opens now.
    pub opens: Option<Link<Any>>,
}

/// Looks whether the way is free, and opens doors.
#[derive(Clone, Debug, PartialEq)]
pub struct Clearance {
    pub(super) stage: Stage,
    pub(super) probe: Probe,
    answer: Option<Finding>,
    /// The door that they wait for.
    pub(super) door: Option<Link<Any>>,
    /// How fast they get slower, in parts of their running speed per second.
    pub(super) deceleration: f32,
    /// What they do about closed doors.
    pub(super) closed_doors: ClosedDoors,
}

impl Default for Clearance {
    fn default() -> Self {
        let (stage, probe) = (Stage::Idle, Probe::NOWHERE);
        Self { stage, probe, answer: None, door: None, deceleration: 0.0, closed_doors: ClosedDoors::Avoid }
    }
}

impl Clearance {
    /// What it does now.
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// Goes along a path from now on. A question that has no answer yet has to be forgotten.
    pub fn set_path(&mut self, deceleration: Option<f32>, closed_doors: ClosedDoors, settings: &ClearanceSettings) {
        /// For requests that do not say how somebody moves.
        const USUAL: f32 = 2.0;
        if settings.is_used {
            self.clear_path(settings);
            (self.deceleration, self.closed_doors) = (deceleration.unwrap_or(USUAL), closed_doors);
        }
    }

    /// Forgets the path. A question that has no answer yet has to be forgotten too.
    pub fn clear_path(&mut self, settings: &ClearanceSettings) {
        if settings.is_used {
            (self.stage, self.answer, self.door) = (Stage::Idle, None, None);
        }
    }

    /// Looks anew in the next frame if an answer will never come, such as after a save was read.
    pub fn ask_again(&mut self) {
        if self.stage == Stage::Looks && self.answer.is_none() {
            self.stage = Stage::Idle;
        }
    }

    /// Takes the answer to the last [`Probe`].
    pub fn answer(&mut self, finding: Finding) {
        self.answer = Some(finding);
    }

    /// Looks after the path in a frame, for somebody who stands on `footing`.
    ///
    /// Nobody looks in cells that are not attached, as their things are not in the physics.
    pub fn next(
        &mut self,
        mover: &Mover<'_>,
        footing: Footing,
        is_attached: bool,
        journey: &Journey<'_>,
        doors: &dyn Doors,
        settings: &ClearanceSettings,
    ) -> Outcome {
        if !settings.is_used {
            return Outcome::default();
        }
        match (self.stage, journey) {
            (Stage::Idle, _) if !is_attached => Outcome::default(),
            (Stage::Idle, Journey::Follows(route)) => self.look(mover, route, doors, settings),
            (Stage::Idle, Journey::Carried(track)) => {
                let door = track.and_then(|track| door_beside(mover, footing, track, doors, settings));
                door.and_then(|door| self.open(door, None, doors)).unwrap_or_default()
            }
            (Stage::Looks, _) => self.judge(journey, doors, settings),
            (Stage::Opens, _) => self.wait(doors),
        }
    }

    /// Opens a door on the way, or asks for a look at the place where somebody will stop.
    fn look(
        &mut self,
        mover: &Mover<'_>,
        route: &Route<'_>,
        doors: &dyn Doors,
        settings: &ClearanceSettings,
    ) -> Outcome {
        /// How much room they need, as parts of half of their width and of their height.
        const PART_OF_WIDTH: f32 = 0.8;
        const PART_OF_HEIGHT: f32 = 0.25;
        let body = mover.body;
        let mut probe = Probe {
            position: body.position,
            radius: mover.size.width * 0.5 * PART_OF_WIDTH,
            height: mover.size.height * PART_OF_HEIGHT,
            heading: body.angles.z,
        };
        if let Some((stop, to_stop)) = route.stop {
            let wanted = self.braking_distance(mover) + mover.size.length * 0.5;
            let place = (to_stop >= wanted).then(|| route.path.after(wanted)).flatten();
            let distance = if place.is_some() { wanted } else { to_stop };
            let (mut position, mut tangent) =
                place.map_or((stop, Vec3::ZERO), |place| (place.position, place.direction));
            if let Some(landing) = landing(route.ahead, distance) {
                (position, tangent) = (landing.position, landing.tangent);
            }
            // Saves keep the place also if a door comes first.
            self.probe = Probe { position, ..probe };
            let within = if settings.door_distance >= distance { distance } else { settings.door_distance };
            let door = first_closed(doors, route.ahead, within);
            if let Some(outcome) = door.and_then(|door| self.open(door, Some(route.ahead), doors)) {
                return outcome;
            }
            probe.position = position.with_z(doors.ground(position).unwrap_or(position.z));
            probe.heading = maths::heading(tangent).unwrap_or(probe.heading);
        }
        (self.probe, self.stage) = (probe, Stage::Looks);
        Outcome { probe: Some(probe), ..Outcome::default() }
    }

    fn braking_distance(&self, mover: &Mover<'_>) -> f32 {
        let deceleration = speed::acceleration(&mover.body.speeds, self.deceleration);
        let stop = (deceleration >= SLOWEST).then(|| Change::to_stop(mover.body.motion.speed, deceleration));
        stop.flatten().map_or(0.0, |stop| stop.distance)
    }

    /// Opens a door, if somebody can. They do not open the same one twice in a row.
    fn open(&mut self, door: Link<Any>, ahead: Option<&Ahead<'_>>, doors: &dyn Doors) -> Option<Outcome> {
        let may_open = match self.closed_doors {
            ClosedDoors::Avoid => false,
            ClosedDoors::Open => true,
            ClosedDoors::IfAllowed => doors.passage(door) == Passage::Open,
        };
        let is_on_way = || doors.other_side(door).is_none() || ahead.is_some_and(|ahead| goes_through(ahead, door));
        let opens = doors.state(door) == DoorState::Closed && self.door != Some(door) && may_open && is_on_way();
        opens.then(|| self.wait_for(door))
    }

    fn wait_for(&mut self, door: Link<Any>) -> Outcome {
        (self.stage, self.door) = (Stage::Opens, Some(door));
        Outcome { verdict: Verdict::Wait, opens: Some(door), ..Outcome::default() }
    }

    /// Decides what an answer means, once it is there.
    fn judge(&mut self, journey: &Journey<'_>, doors: &dyn Doors, settings: &ClearanceSettings) -> Outcome {
        let Some(finding) = self.answer.take() else { return Outcome::default() };
        self.stage = Stage::Idle;
        if !finding.is_blocked {
            return Outcome::default();
        }
        let trouble = Trouble { position: self.probe.position, radius: settings.trouble_radius };
        let verdict = if settings.gives_up { Verdict::Fail(Some(trouble)) } else { Verdict::Stop };
        let blocked = Outcome { verdict, ..Outcome::default() };
        let Some(door) = finding.door else { return blocked };
        let can_open = match self.closed_doors {
            ClosedDoors::Avoid => false,
            ClosedDoors::Open => true,
            ClosedDoors::IfAllowed => doors.passage(door) != Passage::Locked,
        };
        match (doors.state(door), doors.other_side(door)) {
            (DoorState::Closed, None) if can_open => self.wait_for(door),
            // They go through the door themselves, and then it is no wall.
            (DoorState::Closed, Some(other)) if can_open => match journey {
                Journey::Follows(route) if goes_through(route.ahead, other) => Outcome::default(),
                Journey::Follows(_) | Journey::Carried(_) => blocked,
            },
            (DoorState::Open, _) => Outcome { verdict: Verdict::Repath, ..blocked },
            (DoorState::Closed | DoorState::Opening | DoorState::Closing, _) => blocked,
        }
    }

    /// Waits until a door is open.
    fn wait(&mut self, doors: &dyn Doors) -> Outcome {
        let Some(door) = self.door else { return Outcome::default() };
        if doors.state(door) == DoorState::Opening {
            return Outcome { verdict: Verdict::Wait, ..Outcome::default() };
        }
        (self.stage, self.door) = (Stage::Idle, None);
        Outcome::default()
    }
}

/// A closed door close to somebody who is carried along a path.
///
/// The original only looks for one while the path leads back from where they move, which hardly ever happens.
fn door_beside(
    mover: &Mover<'_>,
    footing: Footing,
    track: Track<'_>,
    doors: &dyn Doors,
    settings: &ClearanceSettings,
) -> Option<Link<Any>> {
    let position = mover.body.position;
    if footing == Footing::Unknown || mover.body.motion.speed < SLOWEST {
        return None;
    }
    let mark = track.closest(position, 0.0, Nearness::Straight).mark;
    let there = track.at_distance(mark, settings.door_distance, Way::Ahead, 1.0).map(|spot| spot.position);
    let there = there.or_else(|| track.position(track.end()))?;
    let leads_back = (position - there).dot(super::doors::unit(mover.direction)) > 0.0;
    let (door, _) = leads_back.then(|| doors.closest_closed(footing, position, settings.door_distance))??;
    leads_through(doors, door, [position, there]).then_some(door)
}

#[cfg(test)]
mod tests {
    use f4_forms::form::FormId;

    use super::*;
    use crate::{
        Action, PathPoint,
        avoid::Size,
        walk::{
            Body,
            choice::{PathPlace, TurnInPlace},
        },
    };

    fn door() -> Link<Any> {
        Link::new(FormId(1))
    }

    /// A path along the y axis.
    struct North;

    impl Path for North {
        fn direction(&self) -> Option<Vec3> {
            None
        }

        fn after(&self, distance: f32) -> Option<PathPlace> {
            Some(PathPlace { position: Vec3::Y * distance, direction: Vec3::Y })
        }

        fn closest(&self, _: Vec3) -> Option<(PathPlace, f32)> {
            None
        }

        fn turn_in_place(&self) -> Option<TurnInPlace> {
            None
        }

        fn direction_after(&self, _: f32) -> Option<Vec3> {
            None
        }
    }

    /// A door at 50 to the north.
    #[derive(Clone, Copy)]
    struct Gate {
        state: DoorState,
        heading: f32,
        passage: Passage,
        other_side: Option<Link<Any>>,
    }

    const CLOSED: Gate = Gate { state: DoorState::Closed, heading: 0.0, passage: Passage::Open, other_side: None };

    impl Doors for Gate {
        fn closest_closed(&self, _: Footing, point: Vec3, within: f32) -> Option<(Link<Any>, Vec3)> {
            let place = Vec3::Y * 50.0;
            (point.distance(place) < within).then_some((door(), place))
        }

        fn state(&self, _: Link<Any>) -> DoorState {
            self.state
        }

        fn angles(&self, _: Link<Any>) -> Option<Vec3> {
            Some(Vec3::Z * self.heading)
        }

        fn other_side(&self, _: Link<Any>) -> Option<Link<Any>> {
            self.other_side
        }

        fn passage(&self, _: Link<Any>) -> Passage {
            self.passage
        }

        fn ground(&self, _: Vec3) -> Option<f32> {
            Some(-3.0)
        }
    }

    fn point(y: f32, action: Option<Action>) -> PathPoint {
        let mesh = Footing::Mesh(Link::new(FormId(7)));
        PathPoint { action, ..PathPoint::new(mesh, Vec3::Y * y, Vec3::Y) }
    }

    /// Runs a frame for somebody who walks north at 200, and can stop within 50.
    fn next(clearance: &mut Clearance, gate: Gate, points: &[PathPoint]) -> Outcome {
        let mut body = Body::default();
        body.speeds[2] = [0.0, 100.0, 400.0, 400.0];
        body.motion.speed = 200.0;
        let size = Size { width: 50.0, length: 60.0, height: 120.0, ..Size::default() };
        let mover = Mover { body: &body, direction: Vec3::Y, size, seconds: 0.1 };
        let ahead: Vec<_> = points.iter().map(|point| (point, point.position.y)).collect();
        let route = Route { path: &North, stop: Some((Vec3::Y * 900.0, 900.0)), ahead: &ahead };
        let settings = ClearanceSettings::default();
        clearance.next(&mover, points[0].footing, true, &Journey::Follows(route), &gate, &settings)
    }

    fn walker(closed_doors: ClosedDoors) -> Clearance {
        let mut clearance = Clearance::default();
        clearance.set_path(Some(1.0), closed_doors, &ClearanceSettings::default());
        clearance
    }

    #[test]
    fn somebody_looks_where_they_could_stop() {
        let points = [point(200.0, None)];
        let mut clearance = walker(ClosedDoors::Open);
        let open = Gate { state: DoorState::Open, ..CLOSED };
        // 50 to stop, and 30 for half of their length. Their own height is not that of the ground.
        let probe = Probe { position: Vec3::new(0.0, 80.0, -3.0), radius: 20.0, height: 30.0, heading: 0.0 };
        let looks = Outcome { probe: Some(probe), ..Outcome::default() };
        assert_eq!(next(&mut clearance, open, &points), looks);
        // Without an answer, they go on.
        assert_eq!(next(&mut clearance, open, &points), Outcome::default());
        clearance.answer([Touch { is_stairs: true, door: None }].into_iter().collect());
        assert_eq!(next(&mut clearance, open, &points), Outcome::default());
        assert_eq!(next(&mut clearance, open, &points), looks);
        clearance.answer([Touch { is_stairs: false, door: None }].into_iter().collect());
        assert_eq!(next(&mut clearance, open, &points).verdict, Verdict::Stop);
    }

    #[test]
    fn nobody_looks_in_the_middle_of_a_jump() {
        let points = [point(60.0, Some(Action::Jump)), point(140.0, None)];
        let open = Gate { heading: std::f32::consts::FRAC_PI_2, ..CLOSED };
        let outcome = next(&mut walker(ClosedDoors::Avoid), open, &points);
        assert_eq!(outcome.probe.unwrap().position, Vec3::new(0.0, 140.0, -3.0));
    }

    #[test]
    fn doors_on_the_way_are_opened() {
        // The door is between these two.
        let points = [point(10.0, None), point(75.0, None)];
        let opens = Outcome { verdict: Verdict::Wait, opens: Some(door()), probe: None };
        let mut clearance = walker(ClosedDoors::IfAllowed);
        assert_eq!(next(&mut clearance, CLOSED, &points), opens);
        let opening = Gate { state: DoorState::Opening, ..CLOSED };
        assert_eq!(next(&mut clearance, opening, &points), Outcome { opens: None, ..opens });
        assert_eq!(next(&mut clearance, Gate { state: DoorState::Open, ..CLOSED }, &points), Outcome::default());
        assert_eq!(clearance.stage(), Stage::Idle);

        let is_opened = |closed_doors, gate| next(&mut walker(closed_doors), gate, &points).opens.is_some();
        assert!(!is_opened(ClosedDoors::Avoid, CLOSED));
        for passage in [Passage::LastResort, Passage::Locked] {
            assert!(!is_opened(ClosedDoors::IfAllowed, Gate { passage, ..CLOSED }));
            assert!(is_opened(ClosedDoors::Open, Gate { passage, ..CLOSED }));
        }
        // One that stands beside the way is not on it.
        assert!(!is_opened(ClosedDoors::Open, Gate { heading: std::f32::consts::FRAC_PI_2, ..CLOSED }));
        // Neither is one that leads to another place, unless the way goes there.
        assert!(!is_opened(ClosedDoors::Open, Gate { other_side: Some(Link::new(FormId(2))), ..CLOSED }));
    }

    #[test]
    fn a_door_in_the_way_is_opened_too() {
        let points = [point(200.0, None)];
        let mut clearance = walker(ClosedDoors::Open);
        let far = Gate { state: DoorState::Open, ..CLOSED };
        let found: Finding = [Touch { is_stairs: false, door: Some(door()) }].into_iter().collect();
        next(&mut clearance, far, &points);
        clearance.answer(found);
        // It is open by now, so another path may go through it.
        assert_eq!(next(&mut clearance, far, &points).verdict, Verdict::Repath);
        next(&mut clearance, far, &points);
        clearance.answer(found);
        assert_eq!(next(&mut clearance, CLOSED, &points).opens, Some(door()));
    }
}
