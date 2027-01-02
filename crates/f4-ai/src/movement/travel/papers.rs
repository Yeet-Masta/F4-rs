//! Requests and paths in saves.
//!
//! [`Paperwork`] is what [`Controller::save`](crate::movement::controller::Controller::save) and `load` ask for. A save
//! has more about a request and a path than an [`Errand`] and a [`Course`], and not all of it is understood. So
//! [`Originals`] keeps what a save had, and as long as nothing about an errand or a course has changed, it is written in
//! the same way again.

mod records;

use f4_core::maths::Sphere;
use f4_forms::{FormId, Link, navmesh::Place};
use f4_navigation::{
    Action, Allowance, ClosedDoors, Destination, Facing, Footing, Hazard, HazardKind, Map, Meshes, Moves, Outcome,
    Path, PathPoint, PathSettings, Preference, Start, Stop, Walker,
    avoid::others::{self, Courtesy},
    follow::{Course, Manner, Task},
    walk::steering::Usual,
};
use f4_save::Text;
use glam::Vec3;

use self::records::{Beginning, Deed, Detour, Point, Request, Route, Speeds, Spot};
use crate::movement::{
    agents::{
        saved::{Stream, kind},
        warp::Search,
    },
    controller::{Errand, Papers, Terms, messages::Jump},
};

/// The kinds of requests that say nothing beyond what all requests do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RequestKind {
    /// To go somewhere.
    Way,
    /// To [halt](super::goer::Goer::halt).
    Halt,
    /// To turn where one stands.
    Turn,
    /// To go somewhere in a straight line that leads only over dry ground.
    StraightLine,
    /// To show the player the way to the goal of a quest.
    Quest,
    /// A request that nobody has made more of.
    Plain,
}

impl RequestKind {
    const ALL: [Self; 6] = [Self::Way, Self::Halt, Self::Turn, Self::StraightLine, Self::Quest, Self::Plain];

    /// The name that it has in the original. Saves have a number that is made from it.
    fn name(self) -> &'static str {
        match self {
            Self::Way => "PathingRequest",
            Self::Halt => "PathingRequestStopMoving",
            Self::Turn => "PathingRequestRotate",
            Self::StraightLine => "PathingRequestSafeStraightLine",
            Self::Quest => "QuestPathingRequest",
            Self::Plain => "BSPathingRequest",
        }
    }

    /// The number that it has in saves.
    pub fn number(self) -> u32 {
        kind(self.name())
    }

    fn from_number(number: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.number() == number)
    }
}

/// The only kind of path.
const COURSE: &str = "BSPathingSolution";

/// Requests and paths as the saves had them that were read.
#[derive(Clone, Debug, Default)]
pub struct Originals {
    requests: Vec<(Errand, RequestKind, Request)>,
    routes: Vec<(Course, Route)>,
}

impl Originals {
    /// Forgets all that nobody has any more, as the two functions say.
    pub fn retain(&mut self, mut has_errand: impl FnMut(&Errand) -> bool, mut has_course: impl FnMut(&Course) -> bool) {
        self.requests.retain(|(errand, ..)| has_errand(errand));
        self.routes.retain(|(course, _)| has_course(course));
    }
}

/// Who knows the animations that saves name. `A` tells one from another.
pub trait Idles<A> {
    /// The name of an animation, and its number beside that.
    fn name(&self, animation: A) -> (Text, u32);

    /// The animation with a name and a number.
    fn find(&self, name: &Text, number: u32) -> Option<A>;

    /// The form that names an animation.
    fn form(&self, animation: A) -> FormId;

    /// The animation that a form names.
    fn find_form(&self, form: FormId) -> Option<A>;
}

/// What writes the requests and paths of somebody, and reads them.
#[derive(Debug)]
pub struct Paperwork<'a, I> {
    /// What saves said that were read before.
    pub originals: &'a mut Originals,
    /// All meshes.
    pub map: &'a Map,
    /// Those that are loaded. Only these have triangles that somebody can stand on.
    pub meshes: &'a Meshes,
    /// What ways cost.
    pub settings: &'a PathSettings,
    /// Whom the keys belong to that open doors on the way, and whether doors that are only a last resort cost more for
    /// them.
    pub keys: Option<(FormId, bool)>,
    /// The animations.
    pub idles: &'a I,
}

/// Bits of a [`Spot`] at which somebody starts or wants to go, and on a path.
mod notes {
    /// The heading at the start counts.
    pub const HAS_HEADING: u8 = 1;
    /// The path goes on inside of the goal's radius.
    pub const IS_SOFT: u8 = 1;
    /// The radius of the goal does not matter.
    pub const IS_ANYWHERE: u8 = 1 << 1;
    /// How somebody looks at the goal: not at all, in a heading, or to a point.
    pub const FACING: u8 = 2;
    pub const HEADING: u8 = 1;
    pub const POINT: u8 = 3;
    /// This is the point behind the part of a path that is loaded.
    pub const IS_NOT_LOADED: u8 = 1 << 2;
    /// A point of a path is in water.
    pub const IN_WATER: u8 = 1 << 4;
}

/// Bits of a [`Spot`] about what is known of it.
mod flags {
    /// One can get from any mesh of the cell to all others.
    pub const IS_CERTAIN: u8 = 1;
    /// The goal is only a direction.
    pub const IS_OPEN: u8 = 1 << 1;
}

/// Bits for the search.
mod search {
    /// The path likes roads. All requests have this.
    pub const SEEKS_ROADS: u16 = 1 << 3;
    pub const AVOIDS_ROADS: u16 = 1 << 5;
    pub const CUTS_CORNERS: u16 = 1 << 7;
}

const ALLOWANCES: [(Allowance, u16); 5] = [
    (Allowance::INCOMPLETE, 1),
    (Allowance::GAPS, 1 << 1),
    (Allowance::MIDDLES, 1 << 2),
    (Allowance::LOADED, 1 << 8),
    (Allowance::MOVE_GOAL, 1 << 10),
];

const TERMS: [(Terms, u32); 4] = [
    (Terms::GIVES_UP_AT_ONCE, 1 << 8),
    (Terms::STAYS_AS_IT_IS, 1 << 9),
    (Terms::MAY_WARP, 1 << 10),
    (Terms::IS_GIVEN, 1 << 11),
];

/// The bit that all requests have about who walks, and where the two bits about doors begin.
const IS_ACTOR: u32 = 1;
const DOORS: u32 = 2;
/// The two lowest bits about others say for whom somebody makes way. All requests have the next two.
const COURTESY: u32 = 3;
const USUAL_COURTESY: u32 = 12;

/// A cell that is not known is that of no cell.
fn known_place(place: Option<Place>) -> Place {
    place.unwrap_or(Place::Cell(None))
}

fn saved_place(place: Place) -> Option<Place> {
    Some(place).filter(|place| *place != Place::Cell(None))
}

/// Errands and the requests of saves.
impl<I> Paperwork<'_, I> {
    /// A place of which only the mesh of the cell is known, if that has one.
    fn spot(&self, position: Vec3, place: Place) -> Spot {
        let only = if let &[only] = self.map.meshes_in(place) { Some(only.id) } else { None };
        Spot {
            position,
            place: saved_place(place),
            mesh: only.unwrap_or(FormId(0)),
            triangle: Spot::NO_TRIANGLE,
            flags: if only.is_some() { flags::IS_CERTAIN } else { 0 },
            notes: 0,
        }
    }

    fn beginning(&self, start: &Start) -> Beginning {
        let notes = if start.heading.is_some() { notes::HAS_HEADING } else { 0 };
        let spot = Spot { notes, ..self.spot(start.position, start.place) };
        Beginning { spot, heading: start.heading.unwrap_or(f32::MAX) }
    }

    /// What a save says of a request that no save had before.
    fn request(&self, errand: &Errand) -> Request {
        let Errand { search: Search { request, walker }, task, others, turn, turn_acceleration, terms } = errand;
        let goal = &request.goal;
        let (target, facing) = match goal.facing {
            None => (Vec3::ZERO, 0),
            Some(Facing::Heading(heading)) => (Vec3::new(heading, 0.0, 0.0), notes::HEADING),
            Some(Facing::Toward(point)) => (point, notes::POINT),
        };
        let is_anywhere = terms.contains(Terms::IS_HALT);
        let mut spot = self.spot(goal.position, goal.place);
        spot.notes = facing << notes::FACING
            | if is_anywhere { notes::IS_ANYWHERE } else { u8::from(task.is_soft) * notes::IS_SOFT };
        spot.flags |= if task.is_open { flags::IS_OPEN } else { 0 };
        let (road_factor, roads) = match request.preference {
            Preference::Seek => (self.settings.preferred_in_line, search::SEEKS_ROADS),
            Preference::Avoid => (self.settings.avoided, search::AVOIDS_ROADS),
        };
        let allowed = ALLOWANCES.iter().filter(|(allowance, _)| request.allowance.contains(*allowance));
        let cuts = if task.cuts_corners { search::CUTS_CORNERS } else { 0 };
        let doors: u32 = match walker.closed_doors {
            ClosedDoors::Open => 1,
            ClosedDoors::Avoid => 2,
            ClosedDoors::IfAllowed => 3,
        };
        let agreed = TERMS.iter().filter(|(term, _)| terms.contains(*term)).map(|(_, bit)| bit);
        let (courtesy, others) = match &others.courtesy {
            Courtesy::Usual => (0, Vec::new()),
            Courtesy::None => (1, Vec::new()),
            Courtesy::Also(others) => (2, others.clone()),
            Courtesy::Except(others) => (3, others.clone()),
        };
        let Manner { corrects_start, needs_start, skips_end } = task.manner;
        Request {
            start: self.beginning(&request.start),
            goal: spot,
            radius: goal.radius,
            height_difference: goal.height_difference,
            target,
            tolerance: task.facing_tolerance,
            end_pace: task.end_pace,
            detours: request.hazards.iter().map(detour).collect(),
            area: request.area.unwrap_or(Sphere { center: Vec3::MAX, radius: f32::MAX }),
            factors: [road_factor, 1.0],
            tries: request.tries,
            search_flags: allowed.map(|(_, bit)| bit).sum::<u16>() | roads | cuts,
            body: [walker.radius, walker.height, task.float_height.unwrap_or(0.0)],
            flags: agreed.sum::<u32>() | IS_ACTOR | doors << DOORS,
            moves: walker.moves.bits(),
            locks: self.keys.map(Some),
            speeds: Some(Speeds {
                are_fixed: false,
                pace: task.usual.pace,
                acceleration: task.usual.acceleration,
                deceleration: task.deceleration,
                turn: *turn,
                turn_acceleration: *turn_acceleration,
            }),
            others,
            courtesy: courtesy | USUAL_COURTESY,
            other_starts: request.other_starts.iter().map(|start| self.beginning(start)).collect(),
            manner: [corrects_start, needs_start, skips_end],
        }
    }
}

fn detour(hazard: &Hazard) -> Detour {
    let (end, kind) = match hazard.kind {
        HazardKind::Sphere => (Vec3::ZERO, 0),
        HazardKind::Line(end) => (end, 1),
        HazardKind::Blocked => (Vec3::ZERO, 2),
    };
    Detour { ends: [hazard.position, end], radius: hazard.radius, cost: hazard.cost, kind }
}

impl Detour {
    fn hazard(&self) -> Hazard {
        let [position, end] = self.ends;
        let kind = match self.kind {
            1 => HazardKind::Line(end),
            2 => HazardKind::Blocked,
            _ => HazardKind::Sphere,
        };
        Hazard { position, radius: self.radius, cost: self.cost, kind }
    }
}

impl Beginning {
    fn start(&self) -> Start {
        let heading = (self.spot.notes & notes::HAS_HEADING != 0).then_some(self.heading);
        Start { position: self.spot.position, place: known_place(self.spot.place), heading }
    }
}

impl Request {
    /// What somebody asks for with it.
    fn errand(&self, kind: RequestKind) -> Errand {
        let facing = match self.goal.notes >> notes::FACING & notes::POINT {
            notes::HEADING => Some(Facing::Heading(self.target.x)),
            notes::POINT => Some(Facing::Toward(self.target)),
            _ => None,
        };
        let goal = Destination {
            position: self.goal.position,
            place: known_place(self.goal.place),
            radius: self.radius,
            height_difference: self.height_difference,
            facing,
            is_halt: self.end_pace == 0.0,
        };
        let start = self.start.start();
        let allowance =
            ALLOWANCES.iter().filter(|(_, bit)| self.search_flags & bit != 0).map(|(allowance, _)| *allowance);
        let avoids_roads = self.search_flags & search::AVOIDS_ROADS != 0;
        let request = f4_navigation::Request {
            other_starts: self.other_starts.iter().map(Beginning::start).collect(),
            preference: if avoids_roads { Preference::Avoid } else { Preference::Seek },
            area: (self.area.radius < f32::MAX).then_some(self.area),
            hazards: self.detours.iter().map(Detour::hazard).collect(),
            tries: self.tries,
            allowance: allowance.collect(),
            ..f4_navigation::Request::new(start, goal)
        };
        let [radius, height, float_height] = self.body;
        let moves = Moves::from_bits_truncate(self.moves);
        let closed_doors = match self.flags >> DOORS & 3 {
            2 => ClosedDoors::Avoid,
            3 if self.locks.is_some() => ClosedDoors::IfAllowed,
            _ => ClosedDoors::Open,
        };
        let mut terms: Terms = TERMS.iter().filter(|(_, bit)| self.flags & bit != 0).map(|(term, _)| *term).collect();
        terms.set(Terms::IS_HALT, kind == RequestKind::Halt);
        let speeds = self.speeds.map(Speeds::known);
        let Speeds { pace, acceleration, deceleration, turn, turn_acceleration, .. } = speeds.unwrap_or_default();
        let [corrects_start, needs_start, skips_end] = self.manner;
        let task = Task {
            start: start.position,
            goal,
            is_open: self.goal.flags & flags::IS_OPEN != 0,
            is_soft: self.goal.notes & notes::IS_SOFT != 0,
            facing_tolerance: self.tolerance,
            end_pace: self.end_pace,
            usual: Usual { pace, acceleration },
            deceleration,
            radius,
            float_height: moves.contains(Moves::FLOAT).then_some(float_height),
            cuts_corners: self.search_flags & search::CUTS_CORNERS != 0,
            manner: Manner { needs_start, corrects_start, skips_end },
        };
        let courtesy = match self.courtesy & COURTESY {
            0 => Courtesy::Usual,
            1 => Courtesy::None,
            2 => Courtesy::Also(self.others.clone()),
            _ => Courtesy::Except(self.others.clone()),
        };
        Errand {
            search: Search { request, walker: Walker { radius, height, moves, closed_doors } },
            task,
            others: others::Errand { courtesy, pace: speeds.map(|speeds| speeds.pace) },
            turn,
            turn_acceleration,
            terms,
        }
    }
}

/// Paths and the routes of saves.
impl<I> Paperwork<'_, I> {
    fn point(&self, point: &PathPoint, space: Place) -> Point {
        let (mesh, triangle) = match point.footing {
            Footing::Triangle(at) if self.meshes.get(at.mesh()).is_some() => {
                (Some(self.meshes.id(at.mesh())), at.triangle())
            }
            Footing::Mesh(mesh) => (Some(mesh.id), Spot::NO_TRIANGLE),
            Footing::Triangle(_) | Footing::Unknown => (None, Spot::NO_TRIANGLE),
        };
        let info = mesh.and_then(|mesh| self.map.info(Link::new(mesh)));
        let around = || f4_navigation::place_around(point.position, space);
        let bit = |is_set, bit| if is_set { bit } else { 0 };
        let spot = Spot {
            position: point.position,
            place: saved_place(info.and_then(|info| info.place).unwrap_or_else(around)),
            mesh: mesh.unwrap_or(FormId(0)),
            triangle,
            flags: bit(mesh.is_some(), flags::IS_CERTAIN),
            notes: bit(point.is_in_water, notes::IN_WATER) | bit(point.is_not_loaded, notes::IS_NOT_LOADED),
        };
        Point { spot, tangent: point.tangent, deed: point.action.map(deed) }
    }

    /// What a save says of a path that no save had before.
    fn route(&self, course: &Course) -> Route {
        let Path { stops, loaded, points, outcome } = &course.path;
        let space = stops.first().map_or(Place::Cell(None), |stop| stop.place);
        let saved_stop = |stop: &Stop| {
            let spot = Spot {
                mesh: stop.mesh.map_or(FormId(0), |mesh| mesh.id),
                triangle: stop.triangle.unwrap_or(Spot::NO_TRIANGLE),
                flags: if stop.mesh.is_some() { flags::IS_CERTAIN } else { 0 },
                ..self.spot(stop.position, stop.place)
            };
            (spot, stop.door.map(|door| Deed::Door(Some(door))))
        };
        let number = |stop: usize| u32::try_from(stop).unwrap_or(Route::NO_STOP);
        Route {
            stops: stops.iter().map(saved_stop).collect(),
            loaded: loaded.as_ref().map_or([Route::NO_STOP; 2], |loaded| [*loaded.start(), *loaded.end()].map(number)),
            points: points.iter().map(|point| self.point(point, space)).collect(),
            radius: course.radius.unwrap_or(-1.0),
            is_incomplete: *outcome == Outcome::Incomplete,
            is_elsewhere: course.is_elsewhere,
        }
    }

    /// The mesh of a place, if there is one with this number, or if the cell has only one.
    fn mesh_of(&self, spot: &Spot) -> Option<Link<f4_forms::navigation::Navigation>> {
        let mesh = spot.mesh.link().filter(|&mesh| self.map.info(mesh).is_some());
        mesh.or_else(|| if let &[only] = self.map.meshes_in(spot.place?) { Some(only) } else { None })
    }

    fn course_of(&self, route: &Route) -> Course {
        let stop = |(spot, deed): &(Spot, Option<Deed>)| {
            let mesh = self.mesh_of(spot);
            Stop {
                mesh,
                triangle: mesh.and(Some(spot.triangle)).filter(|&triangle| triangle != Spot::NO_TRIANGLE),
                door: deed.and_then(|deed| if let Deed::Door(door) = deed { door } else { None }),
                ..Stop::at(spot.position, known_place(spot.place))
            }
        };
        let point = |point: &Point| {
            let mesh = self.mesh_of(&point.spot);
            let key = mesh.and_then(|mesh| self.meshes.key(mesh));
            let triangle = key.and_then(|key| self.meshes.triangle_at(key, point.spot.triangle));
            PathPoint {
                footing: triangle.map(Footing::Triangle).or(mesh.map(Footing::Mesh)).unwrap_or(Footing::Unknown),
                position: point.spot.position,
                tangent: point.tangent,
                is_in_water: point.spot.notes & notes::IN_WATER != 0,
                action: point.deed.and_then(Deed::action),
                is_not_loaded: point.spot.notes & notes::IS_NOT_LOADED != 0,
            }
        };
        let [first, last] = route.loaded;
        // Whoever wants to know these looks them up in the stops.
        let is_loaded = first <= last && (last as usize) < route.stops.len();
        let path = Path {
            stops: route.stops.iter().map(stop).collect(),
            loaded: is_loaded.then_some(first as usize..=last as usize),
            points: route.points.iter().map(point).collect(),
            outcome: if route.is_incomplete { Outcome::Incomplete } else { Outcome::Complete },
        };
        let radius = Some(route.radius).filter(|radius| *radius >= 0.0);
        Course { path, radius, is_elsewhere: route.is_elsewhere }
    }
}

/// How somebody jumps down a ledge.
const LEDGE: Jump = Jump { height: 16.0, is_limited: true };

fn deed(action: Action) -> Deed {
    match action {
        Action::Jump => Deed::Jump(LEDGE),
        Action::Door(door) => Deed::Door(Some(door)),
    }
}

impl Deed {
    /// What it is on a path. Nobody goes through a door that is gone.
    fn action(self) -> Option<Action> {
        match self {
            Self::Jump(_) => Some(Action::Jump),
            Self::Door(door) => door.map(Action::Door),
        }
    }
}

impl<A, I: Idles<A>> Papers<A> for Paperwork<'_, I> {
    fn errand_kind(&self, errand: &Errand) -> u32 {
        let known = self.originals.requests.iter().find(|(other, ..)| other == errand).map(|(_, kind, _)| *kind);
        let is_halt = errand.terms.contains(Terms::IS_HALT);
        known.unwrap_or(if is_halt { RequestKind::Halt } else { RequestKind::Way }).number()
    }

    fn errand(&mut self, kind: u32, errand: &mut Option<Errand>, stream: &mut impl Stream) {
        if let Some(errand) = errand {
            let known = self.originals.requests.iter().find(|(other, ..)| other == errand);
            let mut request = known.map_or_else(|| self.request(errand), |(.., request)| request.clone());
            request.visit(stream);
            return;
        }
        let Some(kind) = RequestKind::from_number(kind) else { return };
        let mut request = Request::empty();
        if request.visit(stream) {
            let read = request.errand(kind);
            self.originals.requests.push((read.clone(), kind, request));
            *errand = Some(read);
        }
    }

    fn course_kind(&self, _: &Course) -> u32 {
        kind(COURSE)
    }

    fn course(&mut self, number: u32, course: &mut Option<Course>, stream: &mut impl Stream) {
        if let Some(course) = course {
            let known = self.originals.routes.iter().find(|(other, _)| other == course);
            let mut route = known.map_or_else(|| self.route(course), |(_, route)| route.clone());
            route.visit(stream);
            return;
        }
        let mut route = Route::default();
        if number == kind(COURSE) && route.visit(stream) {
            let read = self.course_of(&route);
            self.originals.routes.push((read.clone(), route));
            *course = Some(read);
        }
    }

    fn animation(&self, animation: A) -> (Text, u32) {
        self.idles.name(animation)
    }

    fn find_animation(&self, name: &Text, number: u32) -> Option<A> {
        self.idles.find(name, number)
    }

    fn idle(&self, animation: A) -> FormId {
        self.idles.form(animation)
    }

    fn find_idle(&self, idle: FormId) -> Option<A> {
        self.idles.find_form(idle)
    }
}
