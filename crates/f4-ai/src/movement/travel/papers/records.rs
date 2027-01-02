//! Requests and paths as the bytes of a save have them, with everything that nobody knows the meaning of.

use f4_core::maths::Sphere;
use f4_forms::{Any, FormId, Link, navmesh::Place};
use f4_navigation::walk::saved::{Archive, Saved};
use glam::Vec3;

use crate::movement::{
    agents::saved::{SavedWithForms, Stream, kind},
    controller::messages::{Jump, MessageKind},
};

/// The number of the kind of something that is not there.
const NOTHING: u32 = 0;
/// The names of the only kinds that these things can have.
const LOCKS: &str = "PathingLockData";
const DOOR: &str = "PathingDoor";

/// Shows a list, which begins with its length. That is not trusted, so there is a limit. Says whether it holds.
fn visit_list<T: Clone, S: Stream>(
    list: &mut Vec<T>,
    empty: &T,
    stream: &mut S,
    mut visit: impl FnMut(&mut T, &mut S) -> bool,
) -> bool {
    /// No path has more of anything.
    const MOST: u32 = 1 << 14;
    // A longer one is never made, and would be refused when it is read.
    let mut count = u32::try_from(list.len()).unwrap_or(u32::MAX);
    stream.whole(&mut count);
    if count > MOST {
        return false;
    }
    list.resize(count as usize, empty.clone());
    list.iter_mut().all(|item| visit(item, stream))
}

/// A place, and what is known of the mesh there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    pub(super) position: Vec3,
    pub(super) place: Option<Place>,
    /// The mesh, or 0.
    pub(super) mesh: FormId,
    pub(super) triangle: u16,
    /// The lowest bit says that one can get from any mesh of the cell to all others.
    pub(super) flags: u8,
    /// What whoever uses the place wants to know of it.
    pub(super) notes: u8,
}

impl Spot {
    /// The triangle if none is known.
    pub(super) const NO_TRIANGLE: u16 = u16::MAX;
    /// Somewhere.
    const ANY: Self =
        Self { position: Vec3::MAX, place: None, mesh: FormId(0), triangle: Self::NO_TRIANGLE, flags: 0, notes: 0 };
}

impl SavedWithForms for Spot {
    fn visit(&mut self, stream: &mut impl Stream) {
        self.position.visit(stream);
        self.place.visit(stream);
        stream.form(&mut self.mesh);
        stream.short(&mut self.triangle);
        stream.byte(&mut self.flags);
        stream.byte(&mut self.notes);
    }
}

/// A place to begin at, and the heading there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Beginning {
    pub(super) spot: Spot,
    pub(super) heading: f32,
}

impl Beginning {
    const ANY: Self = Self { spot: Spot::ANY, heading: f32::MAX };
}

impl SavedWithForms for Beginning {
    fn visit(&mut self, stream: &mut impl Stream) {
        self.spot.visit(stream);
        stream.number(&mut self.heading);
    }
}

/// A place to go around.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Detour {
    pub(super) ends: [Vec3; 2],
    pub(super) radius: f32,
    pub(super) cost: f32,
    pub(super) kind: u32,
}

impl Saved for Detour {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.ends.iter_mut().for_each(|end| end.visit(archive));
        archive.number(&mut self.radius);
        archive.number(&mut self.cost);
        archive.whole(&mut self.kind);
    }
}

/// Who opens doors, and whether doors that are only a last resort cost more for them.
pub(super) type Opener = Option<(FormId, bool)>;

/// How fast somebody goes, and turns around each axis, and how quickly they get there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Speeds {
    /// Whether these are speeds in game units, as only early versions of the game had them.
    pub(super) are_fixed: bool,
    pub(super) pace: f32,
    pub(super) acceleration: f32,
    pub(super) deceleration: f32,
    pub(super) turn: Vec3,
    pub(super) turn_acceleration: f32,
}

impl Speeds {
    /// The names of the kinds, for those that are parts of somebody's own speeds, and for fixed ones.
    const KINDS: [&str; 2] = ["MovementParameters", "MovementParametersFixed"];

    /// What somebody goes by. The game forgets whose fixed speeds these are when it reads them. So they count as if
    /// nothing was known about them: walking.
    pub(super) fn known(self) -> Self {
        /// How quickly they get faster and slower then.
        const USUAL: f32 = 2.0;
        if self.are_fixed {
            Self { pace: 1.0, acceleration: USUAL, deceleration: USUAL, turn_acceleration: 1.0, ..self }
        } else {
            self
        }
    }

    fn visit(speeds: &mut Option<Self>, stream: &mut impl Stream) -> bool {
        let kinds = Self::KINDS.map(kind);
        let mut number = speeds.map_or(NOTHING, |speeds| kinds[usize::from(speeds.are_fixed)]);
        stream.whole(&mut number);
        if number == NOTHING {
            *speeds = None;
            return true;
        }
        let Some(place) = kinds.iter().position(|&known| known == number) else { return false };
        let speeds = speeds.get_or_insert_default();
        speeds.are_fixed = place == 1;
        let Self { pace, acceleration, deceleration, turn, turn_acceleration, .. } = speeds;
        [pace, acceleration, deceleration].into_iter().for_each(|number| stream.number(number));
        turn.visit(stream);
        // The game does not take any others from a save. NaN stays.
        *turn = Vec3::from_array(turn.to_array().map(|part| part.clamp(0.0, 1.0)));
        stream.number(turn_acceleration);
        true
    }
}

/// A request for a path.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Request {
    pub(super) start: Beginning,
    pub(super) goal: Spot,
    /// How close to the goal is close enough.
    pub(super) radius: f32,
    pub(super) height_difference: f32,
    /// A heading, or a point to look at.
    pub(super) target: Vec3,
    pub(super) tolerance: f32,
    pub(super) end_pace: f32,
    pub(super) detours: Vec<Detour>,
    pub(super) area: Sphere,
    /// What roads cost when the path is made straight, and how round it is.
    pub(super) factors: [f32; 2],
    pub(super) tries: u16,
    pub(super) search_flags: u16,
    /// The radius and the height of who walks, and how far above the ground they float.
    pub(super) body: [f32; 3],
    pub(super) flags: u32,
    pub(super) moves: u8,
    /// Without these, all doors count as open.
    pub(super) locks: Option<Opener>,
    pub(super) speeds: Option<Speeds>,
    /// For whom they make way, or not.
    pub(super) others: Vec<FormId>,
    pub(super) courtesy: u32,
    pub(super) other_starts: Vec<Beginning>,
    /// Whether an animation at the start is corrected, whether there has to be one, and whether there is none at the end.
    pub(super) manner: [bool; 3],
}

impl Request {
    /// One that asks for nothing, for a reader to fill.
    pub(super) fn empty() -> Self {
        Self {
            start: Beginning::ANY,
            goal: Spot::ANY,
            radius: 0.0,
            height_difference: 0.0,
            target: Vec3::ZERO,
            tolerance: 0.0,
            end_pace: 0.0,
            detours: Vec::new(),
            area: Sphere { center: Vec3::MAX, radius: f32::MAX },
            factors: [0.0; 2],
            tries: 0,
            search_flags: 0,
            body: [0.0; 3],
            flags: 0,
            moves: 0,
            locks: None,
            speeds: None,
            others: Vec::new(),
            courtesy: 0,
            other_starts: Vec::new(),
            manner: [false; 3],
        }
    }

    /// Shows all of it to a save. Says whether it is a request that the game could have.
    pub(super) fn visit(&mut self, stream: &mut impl Stream) -> bool {
        self.start.visit(stream);
        self.goal.visit(stream);
        stream.number(&mut self.radius);
        stream.number(&mut self.height_difference);
        self.target.visit(stream);
        stream.number(&mut self.tolerance);
        stream.number(&mut self.end_pace);
        let are_good = visit_list(&mut self.detours, &Detour::default(), stream, |detour, stream| {
            detour.visit(stream);
            true
        });
        if !are_good {
            return false;
        }
        self.area.center.visit(stream);
        stream.number(&mut self.area.radius);
        self.factors.iter_mut().for_each(|factor| stream.number(factor));
        stream.short(&mut self.tries);
        stream.short(&mut self.search_flags);
        self.body.iter_mut().for_each(|size| stream.number(size));
        stream.whole(&mut self.flags);
        stream.byte(&mut self.moves);
        if !visit_locks(&mut self.locks, stream) {
            return false;
        }
        // The original keeps a place for a form here that it does not have any more.
        stream.form(&mut FormId(0));
        if !Speeds::visit(&mut self.speeds, stream) {
            return false;
        }
        let are_good = visit_list(&mut self.others, &FormId(0), stream, |who, stream| {
            stream.form(who);
            true
        });
        stream.whole(&mut self.courtesy);
        let can_start = are_good
            && visit_list(&mut self.other_starts, &Beginning::ANY, stream, |start, stream| {
                start.visit(stream);
                true
            });
        self.manner.iter_mut().for_each(|flag| stream.flag(flag));
        can_start
    }
}

fn visit_locks(locks: &mut Option<Opener>, stream: &mut impl Stream) -> bool {
    let mut number = if locks.is_some() { kind(LOCKS) } else { NOTHING };
    stream.whole(&mut number);
    if number == NOTHING {
        *locks = None;
        return true;
    }
    let (mut who, mut keeps_rules) = locks.flatten().unwrap_or_default();
    let mut is_somebody = locks.flatten().is_some();
    stream.flag(&mut is_somebody);
    if is_somebody {
        stream.form(&mut who);
        stream.flag(&mut keeps_rules);
    }
    *locks = Some(is_somebody.then_some((who, keeps_rules)));
    number == kind(LOCKS)
}

/// What somebody does at a point of a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Deed {
    /// They jump.
    Jump(Jump),
    /// They go through a door, if that is still there.
    Door(Option<Link<Any>>),
}

impl Deed {
    fn visit(deed: &mut Option<Self>, stream: &mut impl Stream) -> bool {
        /// From this version on, saves know whether a jump is limited.
        const WITH_LIMIT: u32 = 0x13;
        let message = deed.map(|deed| match deed {
            Self::Jump(_) => MessageKind::Jump,
            Self::Door(_) => MessageKind::UsesDoor,
        });
        let mut number = message.map_or(NOTHING, MessageKind::number);
        stream.whole(&mut number);
        if number == NOTHING {
            *deed = None;
            return true;
        }
        if number == MessageKind::Jump.number() {
            let mut jump = Jump { height: 0.0, is_limited: false };
            if let Some(Self::Jump(known)) = *deed {
                jump = known;
            }
            stream.number(&mut jump.height);
            if stream.version() >= WITH_LIMIT {
                stream.flag(&mut jump.is_limited);
            }
            *deed = Some(Self::Jump(jump));
            return true;
        }
        let mut door = if let Some(Self::Door(door)) = *deed { door } else { None };
        let is_known = number == MessageKind::UsesDoor.number() && visit_door(&mut door, stream);
        *deed = Some(Self::Door(door));
        is_known
    }
}

fn visit_door(door: &mut Option<Link<Any>>, stream: &mut impl Stream) -> bool {
    let mut has_door = door.is_some();
    stream.flag(&mut has_door);
    if !has_door {
        *door = None;
        return true;
    }
    let mut number = kind(DOOR);
    stream.whole(&mut number);
    let mut form = door.map_or(FormId(0), |door| door.id);
    if number != NOTHING {
        stream.form(&mut form);
    }
    *door = form.link();
    number == NOTHING || number == kind(DOOR)
}

/// A point of the loaded part of a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point {
    pub(super) spot: Spot,
    pub(super) tangent: Vec3,
    pub(super) deed: Option<Deed>,
}

impl Point {
    const ANY: Self = Self { spot: Spot::ANY, tangent: Vec3::ZERO, deed: None };

    fn visit(&mut self, stream: &mut impl Stream) -> bool {
        self.spot.visit(stream);
        self.tangent.visit(stream);
        Deed::visit(&mut self.deed, stream)
    }
}

/// A path.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Route {
    /// The stops over whole meshes, and what somebody does there.
    pub(super) stops: Vec<(Spot, Option<Deed>)>,
    /// The first stop and the last one of the part that is loaded, or [`Self::NO_STOP`].
    pub(super) loaded: [u32; 2],
    pub(super) points: Vec<Point>,
    /// How close to the goal it has to get, or less than 0.
    pub(super) radius: f32,
    pub(super) is_incomplete: bool,
    pub(super) is_elsewhere: bool,
}

impl Route {
    /// The number of no stop.
    pub(super) const NO_STOP: u32 = u32::MAX;

    /// Shows all of it to a save. Says whether it is a path that the game could have.
    pub(super) fn visit(&mut self, stream: &mut impl Stream) -> bool {
        let are_good = visit_list(&mut self.stops, &(Spot::ANY, None), stream, |(spot, deed), stream| {
            spot.visit(stream);
            Deed::visit(deed, stream)
        });
        if !are_good {
            return false;
        }
        self.loaded.iter_mut().for_each(|stop| stream.whole(stop));
        if !visit_list(&mut self.points, &Point::ANY, stream, Point::visit) {
            return false;
        }
        stream.number(&mut self.radius);
        stream.flag(&mut self.is_incomplete);
        stream.flag(&mut self.is_elsewhere);
        // Saves have a second list of points, which the game reads over, and writes without any.
        visit_list(&mut Vec::new(), &Point::ANY, stream, Point::visit)
    }
}
