//! What paths ask the world, and what they want done there.

use std::sync::Arc;

use f4_forms::navmesh;
use f4_navigation::{Hazard, Path};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;
use slotmap::{SlotMap, new_key_type};

use super::{Body, CombatPath, Order, Pace, PathSettings, Rules};
use crate::combat::{
    controller::{Class, PathKey, RequestKey},
    events::Event,
    questions::partners::Needs,
    state::Place,
};

new_key_type! {
    /// Holds on to somebody who changes how a path is walked.
    pub struct GuideKey;
}

/// Names an [`Order`] that whoever moves an actor has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ticket(pub u64);

/// Names a search for a way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SearchId(pub u64);

/// How far whoever moves an actor is with an order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Progress {
    /// They do not have it, or cannot do it.
    #[default]
    Unknown,
    /// Something came between.
    Interrupted,
    /// They look for a way.
    Searching,
    /// They go.
    Following,
    /// They are there.
    Arrived,
}

/// Something that happens with a path, for those who guide it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// They begin to guide it.
    Joined,
    /// The fighter sets out.
    SetsOut,
    /// A frame on the way.
    Frame,
    /// The fighter is there.
    Ends,
    /// The path failed.
    Fails,
    /// They do not guide it any more.
    Leaves,
}

/// All paths of fights, by key.
///
/// A path is not in here while something is done [with it](CombatPath), so that it can ask about the others.
#[derive(Clone, Debug, Default)]
pub struct Paths(SlotMap<PathKey, Option<Box<CombatPath>>>);

impl Paths {
    /// Adds a path.
    pub fn add(&mut self, path: CombatPath) -> PathKey {
        self.0.insert(Some(Box::new(path)))
    }

    /// The path with a key.
    pub fn get(&self, key: PathKey) -> Option<&CombatPath> {
        self.0.get(key)?.as_deref()
    }

    /// The path with a key, to change it.
    pub fn get_mut(&mut self, key: PathKey) -> Option<&mut CombatPath> {
        self.0.get_mut(key)?.as_deref_mut()
    }
}

/// Does something with a path that needs the rest of the world as well. Nothing if the path is gone.
pub fn with_path<S: Scene, R>(
    scene: &mut S,
    key: PathKey,
    act: impl FnOnce(&mut CombatPath, &mut S) -> R,
) -> Option<R> {
    let mut path = scene.paths().0.get_mut(key)?.take()?;
    let result = act(&mut path, scene);
    if let Some(place) = scene.paths().0.get_mut(key) {
        *place = Some(path);
    }
    Some(result)
}

/// Gives up a path. Who is still on it stops.
pub fn remove_path(scene: &mut impl Scene, key: PathKey, settings: &PathSettings) {
    if let Some(Some(path)) = scene.paths().0.remove(key) {
        path.end(scene, settings);
    }
}

/// Knows where everybody is, searches for ways and lets actors walk.
pub trait Mover {
    /// The time.
    fn clock(&self) -> Clock;

    /// Whether somebody is still in the world.
    fn is_there(&self, actor: ActorKey) -> bool;

    /// What ways have to know of somebody. Nothing if they are gone.
    fn body(&self, actor: ActorKey) -> Option<Body>;

    /// The cell around a place, or of the world that it is in.
    fn cell(&self, place: Place) -> navmesh::Place;

    /// Where a thing is. Nothing if it is gone.
    fn place(&self, thing: ReferenceKey) -> Option<Place>;

    /// Where a thing will be after so many seconds, as far as anybody can tell. See
    /// [`Anticipation::place`](crate::combat::questions::motion::Anticipation::place).
    fn place_later(&self, thing: ReferenceKey, seconds: f32) -> Vec3;

    /// The square of the distance between somebody and a thing, or the greatest number if they are not in the same room or
    /// world.
    fn distance_squared(&self, actor: ActorKey, thing: ReferenceKey) -> f32;

    /// The person that a reference is, if it is one.
    fn person(&self, thing: ReferenceKey) -> Option<ActorKey>;

    /// Where a fighter's group believes the fighter's target to be. Nothing if it is not their target, if they see it, or
    /// if nobody knows.
    fn last_known_place(&self, fighter: ActorKey, target: ActorKey) -> Option<Place>;

    /// The compass direction in which somebody aims, in radians.
    fn aim_heading(&self, actor: ActorKey) -> f32;

    /// How far above the ground somebody floats, or 0.
    fn float_height(&self, actor: ActorKey) -> f32;

    /// Whether somebody hangs from the ceiling.
    fn is_on_ceiling(&self, actor: ActorKey) -> bool;

    /// Gives somebody an order, for which they search for a way themselves. Nothing if they cannot go.
    fn set_out(&mut self, actor: ActorKey, order: &Order) -> Option<Ticket>;

    /// Gives somebody an order together with the way. Nothing if they cannot go.
    fn follow(&mut self, actor: ActorKey, order: &Order, way: &Arc<Path>) -> Option<Ticket>;

    /// Brings an order up to date with where somebody is now, before it is given again. Says whether they can still go.
    fn renew(&mut self, actor: ActorKey, order: &mut Order) -> bool;

    /// Whether it makes sense to search for a way again that was not found: the order begins on a mesh, and the goal is no
    /// place that everybody stays away from.
    fn is_worth_retry(&self, order: &Order) -> bool;

    /// Where an order should have begun that was [interrupted](Progress::Interrupted), if whoever had it marked its start
    /// as not used. The original has such a mark. Who sets it is not known.
    fn unused_start(&self, actor: ActorKey, order: &Order) -> Option<Vec3>;

    /// How far somebody is with an order.
    fn progress(&self, actor: ActorKey, ticket: Ticket) -> Progress;

    /// The order that somebody goes by, and their way.
    fn current(&self, actor: ActorKey) -> Option<(Ticket, Arc<Path>)>;

    /// How long the way is that somebody still has to go, if they know.
    fn distance_left(&self, actor: ActorKey) -> Option<f32>;

    /// The [mark](f4_navigation::follow::track::Mark) on their way where somebody is, if they know.
    fn mark(&self, actor: ActorKey) -> Option<f32>;

    /// How many points somebody still has before them, if they follow a way.
    fn points_left(&self, actor: ActorKey) -> Option<usize>;

    /// Stops somebody. The deceleration is in parts of their running speed per second.
    fn halt(&mut self, actor: ActorKey, deceleration: f32);

    /// Whether somebody sprints, as long as their way allows it.
    fn sprint(&mut self, actor: ActorKey, is_sprinting: bool);

    /// Whether an animation moves somebody.
    fn is_animated(&self, actor: ActorKey) -> bool;

    /// Begins to search for a way beside the frame. Nothing if that is not possible.
    fn search(&mut self, actor: ActorKey, order: &Order) -> Option<SearchId>;

    /// What a search has found, if it is over. It says so once.
    fn take_result(&mut self, search: SearchId) -> Option<Option<Arc<Path>>>;

    /// Searches for a way at once.
    fn search_now(&mut self, order: &Order) -> Option<Arc<Path>>;
}

/// What a partner is to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ComeAlong {
    /// The partner.
    pub partner: ActorKey,
    /// Whom they follow.
    pub leader: ActorKey,
    /// How close they stay, in addition to how wide both are.
    pub distance: f32,
    /// The way to the leader, which belongs to the request. Without one, whoever carries it out makes it.
    pub way: Option<PathKey>,
}

/// What has become of a request to come along. Saves have these numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RequestState {
    /// Nobody has begun with it.
    #[default]
    Waiting,
    /// The partner comes.
    Active,
    /// It is done.
    Done,
    /// It was refused, or did not work.
    Failed,
    /// The partner stays where they are until the leader comes by.
    Expecting,
}

/// Knows the others of a group, and the parts of a fight that are none of a path.
pub trait Company {
    /// All paths.
    fn paths(&mut self) -> &mut Paths;

    /// Whether somebody fights.
    fn is_fighting(&self, actor: ActorKey) -> bool;

    /// Tells the parts of somebody who fights what has happened.
    fn tell(&mut self, actor: ActorKey, event: Event);

    /// Lets a fighter add what belongs to a path of theirs, such as whoever digs. Says whether they take the path.
    fn prepare_path(&mut self, actor: ActorKey, path: &mut CombatPath) -> bool;

    /// Lets a fighter add what belongs to an order of theirs, such as areas and what to avoid. Says whether they may go.
    fn prepare_order(&mut self, actor: ActorKey, order: &mut Order) -> bool;

    /// Lets somebody guide a path at a moment.
    fn guide(&mut self, guide: GuideKey, moment: Moment, path: &mut CombatPath);

    /// The class of a guide.
    fn guide_class(&self, guide: GuideKey) -> Class;

    /// Makes a guide who keeps somebody behind another one, but does not aim for them. When they
    /// [leave](Moment::Leaves), they let the fighter go [as fast as before](CombatPath::reset_speed).
    fn guide_behind(&mut self, leader: ActorKey, distance: f32) -> GuideKey;

    /// Who of the group could come along, the best one first.
    fn partners(&self, actor: ActorKey, distance: f32, needs: Needs) -> Vec<ActorKey>;

    /// Whether a fighter's area lets them go along a way.
    fn may_go(&self, actor: ActorKey, way: &Path) -> bool;

    /// The closest place on a way to which somebody can go straight, if it is at most so far away.
    fn place_near(&self, actor: ActorKey, way: &Path, distance: f32) -> Option<Vec3>;

    /// Makes a path to a place, in the same room or world.
    fn path_to(&mut self, actor: ActorKey, place: Vec3, pace: Pace, rules: Rules) -> PathKey;

    /// Makes a path for a partner to a place that they know exactly.
    fn path_to_goal(&mut self, actor: ActorKey, goal: (Vec3, navmesh::Place), pace: Pace, rules: Rules) -> PathKey;

    /// Makes a path for somebody who follows another one at a distance.
    fn path_behind(&mut self, actor: ActorKey, leader: ActorKey, distance: f32, pace: Pace, rules: Rules) -> PathKey;

    /// Somebody, as something that others have to go around at all costs.
    fn hazard(&self, actor: ActorKey) -> Hazard;

    /// Makes a request.
    fn add_request(&mut self, request: ComeAlong, state: RequestState) -> RequestKey;

    /// The [way](ComeAlong::way) that a request has.
    fn way_of_request(&self, request: RequestKey) -> Option<PathKey>;

    /// What has become of a request. Nothing if the partner has let go of it.
    fn request_state(&self, request: RequestKey) -> Option<RequestState>;

    /// Changes what has become of a request.
    fn set_request_state(&mut self, request: RequestKey, state: RequestState);

    /// Sends a request to a partner. Says whether they take it.
    fn send_request(&mut self, partner: ActorKey, request: RequestKey) -> bool;

    /// Lets the partner begin with a request.
    fn start_request(&mut self, request: RequestKey);

    /// Lets go of a request. The partner can still have it.
    fn forget_request(&mut self, request: RequestKey);

    /// Whether others can send a fighter requests. Who leads somebody takes none.
    fn take_requests(&mut self, actor: ActorKey, takes: bool);
}

/// All that paths need. Whoever is both a [`Mover`] and [`Company`] is one.
pub trait Scene: Mover + Company {}

impl<S: Mover + Company> Scene for S {}
