//! Paths of a fighter: from the wish to get somewhere to the end of the way.
//!
//! A [`CombatPath`] is one enterprise, such as getting behind cover. It has three parts, which together are its
//! [`Kind`]:
//!
//! - **How it is walked.** From cover to cover or not, and alone or with a partner who comes along.
//! - **What is asked for**, an [`Ask`]: over the ground, through the air, straight ahead, or a search.
//! - **Where it leads**, a [`Destination`]. If that is somebody who moves, the path is asked for again now and then.
//!
//! [`CombatPath::ask`] makes an [`Order`] of that. [`CombatPath::start`] gives it to whoever moves the actor, who then also
//! looks for the way. [`CombatPath::queue`] only has the way searched, so that one can think about it before anybody goes.
//! [`CombatPath::update`] looks in each frame how far it is, and [tries again](CombatPath::set_patience) for a while if
//! there is no way.
//!
//! Who goes [with a partner](Sharing) first has both ways searched, and chooses where to meet.

mod destination;
mod drive;
mod kind;
mod order;
mod save;
mod scene;
mod share;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use bitflags::bitflags;
use f4_core::settings::settings;
use f4_forms::navmesh;
use f4_navigation::{
    Path,
    follow::track::{Nearness, Track},
};
use f4_world::{
    ActorKey,
    time::{TimeStamp, Timer},
};
use glam::Vec3;

use self::{
    destination::{Change, Glance},
    order::NOWHERE,
    share::length,
};
pub use self::{
    destination::{Destination, Near, Target},
    drive::{Heading, Pace, PaceSettings},
    kind::{AskKind, DestinationKind, Kind, Search, Walk},
    order::{Ask, Body, Drive, Landing, Order, Searched},
    save::SavedPaths,
    scene::{
        ComeAlong, Company, GuideKey, Moment, Mover, Paths, Progress, RequestState, Scene, SearchId, Ticket,
        remove_path, with_path,
    },
    share::{ShareSettings, Sharing},
};
use super::{
    controller::Class,
    events::{Event, PathState},
    formulas::threats::TargetUpdate,
};

settings! {
    /// How fighters take their paths.
    pub struct CourseSettings {
        /// How tall whoever is at a goal is taken for.
        target_height: f32 = Game("fCombatPathingDefaultTargetHeight", 32.0),
        /// Who is faster than this begins a new way in the direction in which they move.
        heading_speed: f32 = Game("fCombatPathingInitialHeadingSpeedThreshold", 96.0),
        /// Factor for how quickly fighters get faster.
        acceleration: f32 = Game("fCombatPathingAccelerationMult", 2.0),
        /// Factor for how quickly they get slower.
        deceleration: f32 = Game("fCombatPathingDecelerationMult", 2.0),
        /// Factor for how quickly they begin to turn.
        turning: f32 = Game("fCombatPathingRotationAccelerationMult", 2.0),
        /// How quickly somebody stops, in parts of their running speed per second.
        stop: f32 = Game("fCombatPathingStopDecelerationMult", 4.0),
        /// The same for who pauses.
        pause: f32 = Game("fCombatPathingStopImmediateDecelerationMult", 100_000.0),
        /// The seconds between two tries to find a way.
        retry_wait: f32 = Game("fCombatPathingRetryWaitTime", 0.25),
        /// Who is farther from their way than this does not know how long it still is.
        on_way: f32 = Game("fCombatPathingGetPathDistanceThreshold", 128.0),
        /// How many seconds ahead somebody guesses where the target will be.
        anticipated: f32 = Game("fCombatAnticipateTime", 0.5),
        /// A target has to move so far that the path is asked for again.
        moved_distance: f32 = Game("fCombatPathingRefLocationUpdateDistance", 32.0),
        /// How far below somebody who floats others go to.
        float_drop: f32 = Game("fCombatPathingFloatHeightOffset", 64.0),
    }
}

/// All settings for paths.
#[derive(Clone, Copy, Debug, Default)]
pub struct PathSettings {
    /// How fighters take their paths.
    pub course: CourseSettings,
    /// How often a target is looked at.
    pub look: TargetUpdate,
    /// How fast people go in a fight.
    pub paces: PaceSettings,
    /// What those do who take a partner along.
    pub share: ShareSettings,
}

bitflags! {
    /// What applies to a path. Some of the bits are not known yet.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Rules: u64 {
        /// At the end, the path goes on, for whoever follows somebody.
        const GOES_ON = 1 << 3;
        /// Nobody hears what happens with it.
        const IS_SILENT = 1 << 4;
        /// Its guides know already that the fighter set out.
        const HAS_SET_OUT = 1 << 5;
        /// The fighter does not go from cover to cover.
        const NO_COVER = 1 << 10;
        /// The fighter goes from cover to cover if they can, also if the target is close.
        const COVER = 1 << 11;
        /// A partner can come along.
        const SHARED = 1 << 15;

        /// The search does not care for where the group is, and the fighter does not go from cover to cover.
        const ALONE = 1 << 16;
        /// The search does not check first whether one can go straight.
        const NEVER_STRAIGHT = 1 << 17;
        /// The way goes from triangle to triangle.
        const KEEPS_TO_TRIANGLES = 1 << 18;
        /// The fighter turns to the goal at the end.
        const LOOKS_AT_GOAL = 1 << 20;
        /// The goal can be outside of the area that the fighter should not leave.
        const LEAVES_AREA = 1 << 21;
        /// The way begins only where the fighter is, and not at other places that they could get to.
        const ONLY_FROM_HERE = 1 << 22;
        /// The rules that concern the search.
        const FOR_SEARCH = 0xffff_0000;

        /// The partner has to fight from a distance.
        const PARTNER_SHOOTS = 1 << 32;
        /// Something has to be between the partner and their target.
        const PARTNER_IS_HIDDEN = 1 << 33;
        /// Without a partner, the path fails.
        const NEEDS_PARTNER = 1 << 34;
        /// The fighter goes on if the partner does not come along any more, also if the path needed one.
        const CAN_LOSE_PARTNER = 1 << 35;
        /// How far away a partner can be, see [`Rules::partners_within`].
        const PARTNER_DISTANCE = 0xffff << Self::DISTANCE_SHIFT;
    }
}

impl Rules {
    const DISTANCE_SHIFT: u32 = 48;

    /// The rule that a partner can be so far away.
    pub const fn partners_within(distance: u16) -> Self {
        Self::from_bits_retain((distance as u64) << Self::DISTANCE_SHIFT)
    }

    fn partner_distance(self) -> f32 {
        ((self & Self::PARTNER_DISTANCE).bits() >> Self::DISTANCE_SHIFT) as f32
    }
}

/// A search for a way, and what it found.
#[derive(Clone, Debug, Default, PartialEq)]
enum Queued {
    /// There is none, or it found nothing.
    #[default]
    Nothing,
    /// It is not over.
    Searching(SearchId),
    /// It found this.
    Found(Arc<Path>),
}

/// A path that a fighter takes, see the [module](self).
#[derive(Clone, Debug)]
pub struct CombatPath {
    actor: ActorKey,
    state: PathState,
    /// The state at the begin of the frame.
    last_state: PathState,
    pace: Pace,
    /// For how many seconds somebody goes on trying if there is no way.
    patience: Option<f32>,
    /// Since when they try.
    trying_since: TimeStamp,
    /// When they try the next time.
    wait: Timer,
    guides: Vec<GuideKey>,
    rules: Rules,
    /// Whether the fighter goes from cover to cover.
    is_covered: bool,
    course: Course,
    order: Option<Order>,
    /// What whoever moves the actor knows the order by. Each change makes another order of it.
    ticket: Option<Ticket>,
    queued: Queued,
    sharing: Option<Sharing>,
}

/// What a path is for.
#[derive(Clone, Debug, PartialEq)]
enum Course {
    /// It is asked for, and whoever moves the actor follows it.
    Asked(Ask, Destination),
    /// An animation goes it by itself, to this place.
    Animated(Vec3),
}

impl CombatPath {
    /// A path that nobody has asked for yet.
    pub fn new(actor: ActorKey, ask: Ask, destination: Destination, walk: Walk, rules: Rules) -> Self {
        Self {
            actor,
            state: PathState::None,
            last_state: PathState::None,
            pace: Pace::None,
            patience: None,
            trying_since: TimeStamp::NEVER,
            wait: Timer::STOPPED,
            guides: Vec::new(),
            rules,
            is_covered: walk.is_covered,
            course: Course::Asked(ask, destination),
            order: None,
            ticket: None,
            queued: Queued::Nothing,
            sharing: walk.is_shared.then(Sharing::default),
        }
    }

    /// The path of an animation that moves the fighter to a place. It is over when the animation is.
    pub fn animated(actor: ActorKey, destination: Vec3, rules: Rules) -> Self {
        let path = Self::new(actor, Ask::Walk, Destination::Nowhere, Walk::default(), rules);
        Self { course: Course::Animated(destination), ..path }
    }

    /// Who goes.
    pub fn actor(&self) -> ActorKey {
        self.actor
    }

    /// What is done with it.
    pub fn state(&self) -> PathState {
        self.state
    }

    /// What was done with it at the begin of the frame.
    pub fn last_state(&self) -> PathState {
        self.last_state
    }

    /// Who guides it, in the order in which they are told.
    pub fn guides(&self) -> &[GuideKey] {
        &self.guides
    }

    /// What kind it is. One of an animation has none.
    pub fn kind(&self) -> Option<Kind> {
        let Course::Asked(ask, destination) = &self.course else { return None };
        let walk = Walk { is_covered: self.is_covered, is_shared: self.sharing.is_some() };
        Some(Kind { walk, ask: ask.kind(), destination: destination.kind() })
    }

    /// What is asked for, unless an animation goes the path.
    pub fn asked(&self) -> Option<(&Ask, &Destination)> {
        match &self.course {
            Course::Asked(ask, destination) => Some((ask, destination)),
            Course::Animated(_) => None,
        }
    }

    /// Changes what is asked for. It counts from the next order on.
    pub fn asked_mut(&mut self) -> Option<(&mut Ask, &mut Destination)> {
        match &mut self.course {
            Course::Asked(ask, destination) => Some((ask, destination)),
            Course::Animated(_) => None,
        }
    }

    /// What was asked of whoever moves the actor.
    pub fn order(&self) -> Option<&Order> {
        self.order.as_ref()
    }

    /// Changes the order. Who has it already does not notice until the path [starts again](Self::restart).
    pub fn order_mut(&mut self) -> Option<&mut Order> {
        self.order.as_mut()
    }

    /// The rules for it.
    pub fn rules(&self) -> Rules {
        self.rules
    }

    /// Sets whether anybody hears what happens with it.
    pub fn set_silent(&mut self, is_silent: bool) {
        self.rules.set(Rules::IS_SILENT, is_silent);
    }

    /// For how many seconds a way is searched for again and again. Without this, the path fails at once.
    pub fn set_patience(&mut self, seconds: f32) {
        (self.patience, self.trying_since) = (Some(seconds), TimeStamp::NEVER);
    }

    /// The partner who comes along, and how far that is, if this is such a path.
    pub fn sharing(&self) -> Option<&Sharing> {
        self.sharing.as_ref()
    }

    /// Whether the fighter is on the way, or about to be: a way is searched for, followed, searched for again, or they
    /// pause.
    pub fn is_under_way(&self) -> bool {
        is_under_way(self.state)
    }

    /// Whether the last search was in vain.
    pub fn is_impossible(&self) -> bool {
        self.state == PathState::Failed
            && !self.order.as_ref().is_some_and(|order| order.searched.contains(Searched::FOUND))
    }

    /// Makes the order. Without it, the path cannot start. Nothing happens if the actor is gone, and the path fails if
    /// they may not go there.
    ///
    /// `pace` is how fast they go.
    pub fn ask(&mut self, pace: Pace, scene: &mut impl Scene, settings: &PathSettings) {
        if let Some(body) = scene.body(self.actor) {
            self.order = Some(Order::new(self.actor, &body, self.rules, settings));
            self.ticket = None;
            self.set_pace(pace, scene, settings);
            self.complete_order(true, scene, settings);
            if scene.is_fighting(self.actor) {
                let actor = self.actor;
                let may_go = scene.prepare_path(actor, self)
                    && self.order.as_mut().is_some_and(|order| scene.prepare_order(actor, order));
                if !may_go {
                    self.change_state(PathState::Failed, scene);
                }
            }
        }
        self.find_partners(scene);
    }

    /// Writes the destination into the order, and what else is asked for if it is a new one.
    fn complete_order(&mut self, is_new: bool, scene: &impl Scene, settings: &PathSettings) {
        if let (Course::Asked(ask, destination), Some(order)) = (&mut self.course, &mut self.order) {
            destination.complete(order, (self.actor, self.state), settings, scene);
            if is_new {
                ask.complete(order);
            }
        }
    }

    /// Changes the state, and tells everybody.
    fn change_state(&mut self, new: PathState, scene: &mut impl Scene) {
        let old = self.state;
        if old == new {
            return;
        }
        self.state = new;
        match new {
            PathState::Following => self.trying_since = TimeStamp::NEVER,
            PathState::Completed => self.tell_guides(Moment::Ends, scene),
            PathState::Failed => self.tell_guides(Moment::Fails, scene),
            PathState::None
            | PathState::Building
            | PathState::Retrying
            | PathState::Paused
            | PathState::Queued
            | PathState::Built
            | PathState::Requeuing => {}
        }
        if !self.rules.contains(Rules::IS_SILENT) && scene.is_fighting(self.actor) {
            // A guide can have changed it meanwhile.
            scene.tell(self.actor, Event::PathChanged { actor: self.actor, from: old, to: self.state });
        }
    }

    /// Has the way searched, without going. [`Self::start`] goes then.
    pub fn queue(&mut self, scene: &mut impl Scene) {
        if self.sharing.is_some() {
            if !matches!(self.state, PathState::Completed | PathState::Failed) {
                self.search(scene);
            }
            self.change_state(PathState::Queued, scene);
            self.set_stage(PathState::Queued);
            return;
        }
        let needs_none =
            matches!(self.state, PathState::Completed | PathState::Failed | PathState::Queued | PathState::Built);
        if !needs_none {
            self.search(scene);
        }
        self.change_state(PathState::Queued, scene);
    }

    /// Searches for the way beside the frame. Who only goes straight ahead has it at once.
    fn search(&mut self, scene: &mut impl Scene) {
        let (Course::Asked(ask, _), Some(order)) = (&self.course, &mut self.order) else { return };
        if ask.is_straight() {
            let way = order.straight_way();
            order.accept(&way);
            self.queued = Queued::Found(way);
        } else if scene.is_there(self.actor) {
            order.request.path.hazards.retain(|hazard| hazard.kind != f4_navigation::HazardKind::Blocked);
            // If nobody searches, the original would go on with what the last search found, for another order.
            self.queued = scene.search(self.actor, order).map_or(Queued::Nothing, Queued::Searching);
        }
    }

    /// How far the fighter's own way is, which for somebody with a partner is not the state of the whole path.
    fn own_stage(&self) -> PathState {
        self.sharing.as_ref().map_or(self.state, Sharing::stage)
    }

    /// Begins again with a search that was not over when the game was saved. To be called for each path that was loaded,
    /// as soon as its actor is there.
    pub fn resume_search(&mut self, scene: &mut impl Scene) {
        if self.own_stage() == PathState::Queued
            && let Some(order) = &self.order
        {
            self.queued = scene.search(self.actor, order).map_or(Queued::Nothing, Queued::Searching);
        }
    }

    /// Searches for the way at once, instead of beside the frame. Says whether there is one.
    pub fn search_now(&mut self, scene: &mut impl Scene) -> bool {
        let (Course::Asked(ask, _), Some(order)) = (&self.course, &mut self.order) else { return false };
        let way = if ask.is_straight() {
            let way = order.straight_way();
            order.accept(&way);
            Some(way)
        } else {
            scene.search_now(order)
        };
        let is_there = way.is_some();
        if let Some(way) = way {
            self.queued = Queued::Found(way);
        }
        is_there
    }

    /// Sets out. If the way is not known yet, whoever moves the actor searches for it.
    pub fn start(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        if self.sharing.is_some() { self.start_shared(scene, settings) } else { self.start_alone(scene) }
    }

    fn start_alone(&mut self, scene: &mut impl Scene) {
        if self.state == PathState::Built {
            self.last_state = PathState::Built;
            let has_begun = self.follow_found(scene);
            self.change_state(if has_begun { PathState::Following } else { PathState::Failed }, scene);
            return;
        }
        if !matches!(self.state, PathState::Completed | PathState::Failed) && self.give_order(scene) {
            self.set_out(scene);
        }
        self.change_state(PathState::Building, scene);
    }

    /// Gives the order to whoever moves the actor. Says whether they take it.
    fn give_order(&mut self, scene: &mut impl Scene) -> bool {
        let (Course::Asked(ask, _), Some(order)) = (&self.course, &mut self.order) else { return false };
        let ticket = if ask.is_straight() && !order.searched.is_all() {
            let way = order.straight_way();
            order.accept(&way);
            scene.follow(self.actor, order, &way)
        } else {
            scene.set_out(self.actor, order)
        };
        self.ticket = ticket.or(self.ticket);
        ticket.is_some()
    }

    /// Goes the way that was found. Says whether that is possible.
    fn follow_found(&mut self, scene: &mut impl Scene) -> bool {
        let (Queued::Found(way), Some(order)) = (&self.queued, &self.order) else { return false };
        if !scene.is_there(self.actor) {
            return false;
        }
        self.ticket = scene.follow(self.actor, order, way).or(self.ticket);
        self.set_out(scene);
        self.state != PathState::Failed
    }

    /// Tells the guides that the fighter goes, if that is new.
    fn set_out(&mut self, scene: &mut impl Scene) {
        if scene.is_there(self.actor) && !self.rules.contains(Rules::HAS_SET_OUT) {
            scene.sprint(self.actor, self.pace == Pace::Sprint);
            self.tell_guides(Moment::SetsOut, scene);
            self.rules.insert(Rules::HAS_SET_OUT);
        }
    }

    /// Gives the path a way that is known already.
    pub fn set_way(&mut self, way: Arc<Path>, scene: &mut impl Scene) {
        if let Some(order) = &mut self.order {
            order.accept(&way);
        }
        self.queued = Queued::Found(way);
        self.change_state(PathState::Built, scene);
    }

    /// Asks for the path anew, as the destination or the order has changed.
    pub fn restart(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        self.renew_order(scene);
        if let Some(order) = &mut self.order {
            order.searched.remove(Searched::IS_OVER);
        }
        if matches!(self.state, PathState::Completed | PathState::Failed | PathState::Built) {
            self.change_state(PathState::None, scene);
        }
        self.complete_order(false, scene, settings);
        self.go_on(scene, settings);
    }

    /// Tries again with the same destination.
    fn repeat(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        self.renew_order(scene);
        if self.state == PathState::Built {
            self.change_state(PathState::None, scene);
        }
        self.go_on(scene, settings);
    }

    fn go_on(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        if self.state == PathState::Requeuing { self.queue(scene) } else { self.start(scene, settings) }
    }

    /// Makes another order of the old one, from where the actor is now. The path fails if they cannot go any more.
    fn renew_order(&mut self, scene: &mut impl Scene) {
        if !matches!(&self.course, Course::Asked(ask, _) if ask.is_in_air()) {
            self.ticket = None;
        }
        if let Some(order) = &mut self.order {
            order.chosen = None;
            // The original forgets to copy both. Who goes to somebody learns how tall they are when they restart.
            order.request.target_height = 0.0;
            order.request.longest = f32::MAX;
        }
        self.refresh_order(scene);
    }

    /// Brings the order up to date with where the actor is now. Says whether the path goes on.
    fn refresh_order(&mut self, scene: &mut impl Scene) -> bool {
        let actor = self.actor;
        let can_go = scene.is_there(actor) && self.order.as_mut().is_some_and(|order| scene.renew(actor, order));
        if !can_go {
            self.change_state(PathState::Failed, scene);
        }
        self.state != PathState::Failed
    }

    /// Goes on with the path. This has to be called in each frame.
    pub fn update(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        if let Course::Animated(_) = self.course {
            self.update_animated(scene, settings);
        } else if self.sharing.is_some() {
            self.update_shared(scene, settings);
        } else {
            self.update_alone(scene, settings);
        }
    }

    fn update_animated(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        if self.state == PathState::None {
            self.halt(None, scene, settings);
            self.change_state(PathState::Following, scene);
        } else if scene.is_there(self.actor) && !scene.is_animated(self.actor) {
            self.change_state(PathState::Completed, scene);
        }
    }

    fn update_alone(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        self.last_state = self.state;
        match self.state {
            PathState::Building | PathState::Following | PathState::Retrying => {
                self.look_at_progress(scene, settings);
                if self.is_under_way() {
                    self.look_at_destination(scene, settings);
                    self.tell_guides(Moment::Frame, scene);
                } else {
                    self.halt(None, scene, settings);
                }
            }
            PathState::Paused => self.tell_guides(Moment::Frame, scene),
            PathState::Queued => match self.look_at_search(scene) {
                PathState::Failed => self.retry(scene, settings),
                state => self.change_state(state, scene),
            },
            PathState::Requeuing => self.retry(scene, settings),
            PathState::None | PathState::Completed | PathState::Failed | PathState::Built => {}
        }
    }

    /// Looks how far whoever moves the actor is.
    fn look_at_progress(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        match self.progress(scene) {
            Progress::Unknown => self.retry(scene, settings),
            Progress::Interrupted => self.resume_interrupted(scene, settings),
            Progress::Searching => self.change_state(PathState::Building, scene),
            Progress::Following if self.state == PathState::Building => {
                self.change_state(PathState::Following, scene);
            }
            Progress::Following => {}
            Progress::Arrived if self.rules.contains(Rules::GOES_ON) => self.change_state(PathState::Following, scene),
            Progress::Arrived => self.change_state(PathState::Completed, scene),
        }
    }

    fn progress(&self, scene: &impl Scene) -> Progress {
        let ticket = self.ticket.filter(|_| scene.is_there(self.actor));
        ticket.map_or(Progress::Unknown, |ticket| scene.progress(self.actor, ticket))
    }

    /// Looks whether a search is over. Gives the state that follows.
    fn look_at_search(&mut self, scene: &mut impl Scene) -> PathState {
        let Queued::Searching(search) = self.queued else {
            return if matches!(self.queued, Queued::Found(_)) { PathState::Built } else { PathState::Failed };
        };
        match scene.take_result(search) {
            None => PathState::Queued,
            Some(None) => {
                self.queued = Queued::Nothing;
                PathState::Failed
            }
            Some(Some(way)) => {
                self.queued = Queued::Found(way);
                PathState::Built
            }
        }
    }

    /// Asks for the path again if the destination has moved.
    fn look_at_destination(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let glance = Glance::of(self);
        let Course::Asked(_, destination) = &mut self.course else { return };
        match destination.look(&glance, settings, scene) {
            Change::None => {}
            Change::Gone => self.change_state(PathState::Failed, scene),
            Change::Moved => self.restart(scene, settings),
        }
    }

    /// There is no way, or nobody takes it. Waits a little and tries again, as long as the patience lasts.
    fn retry(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let is_waiting = matches!(self.state, PathState::Retrying | PathState::Requeuing);
        if !is_waiting && !self.can_retry(scene) {
            return self.change_state(PathState::Failed, scene);
        }
        let next = match self.state {
            PathState::Building => PathState::Retrying,
            PathState::Queued => PathState::Requeuing,
            _ if self.wait.is_over(scene.clock()) => return self.repeat(scene, settings),
            _ => return,
        };
        let goes_on = self.begin_to_wait(scene, settings);
        self.change_state(if goes_on { next } else { PathState::Failed }, scene);
    }

    /// Whether another try makes sense: the fighter stands on a mesh, and the goal is no place to stay away from.
    fn can_retry(&self, scene: &impl Scene) -> bool {
        self.order.as_ref().is_some_and(|order| scene.is_worth_retry(order))
    }

    /// Waits until the next try. Says whether there is one.
    fn begin_to_wait(&mut self, scene: &impl Scene, settings: &PathSettings) -> bool {
        let Some(patience) = self.patience else { return false };
        let clock = scene.clock();
        if self.trying_since == TimeStamp::NEVER {
            self.trying_since = TimeStamp::now(clock);
        } else if self.trying_since.elapsed(clock) >= patience {
            return false;
        }
        self.wait = Timer::start(settings.course.retry_wait, clock);
        true
    }

    /// Something came between the actor and the path. If only the place where it begins was none, it starts where the
    /// actor is now. Otherwise it fails.
    fn resume_interrupted(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let Some(start) = self.order.as_ref().and_then(|order| scene.unused_start(self.actor, order)) else {
            return self.change_state(PathState::Failed, scene);
        };
        self.renew_order(scene);
        if let Some(order) = &mut self.order {
            order.request.path.start.position = start;
        }
        self.start(scene, settings);
    }

    /// The path is done, wherever the fighter is.
    pub fn stop(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        if self.is_under_way() {
            self.halt(None, scene, settings);
        }
        self.change_state(PathState::Completed, scene);
    }

    /// The path leads nowhere.
    pub fn fail(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        if self.is_under_way() {
            self.halt(None, scene, settings);
        }
        self.change_state(PathState::Failed, scene);
    }

    /// The fighter stops at once, until they [resume](Self::resume).
    pub fn pause(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        if self.is_under_way() {
            self.halt(Some(settings.course.pause), scene, settings);
        }
        self.change_state(PathState::Paused, scene);
    }

    /// Like [`Self::pause`], but whoever asks for it stops the fighter.
    pub fn suspend(&mut self, scene: &mut impl Scene) {
        self.change_state(PathState::Paused, scene);
    }

    /// The fighter goes on.
    pub fn resume(&mut self, scene: &mut impl Scene) {
        self.change_state(PathState::Following, scene);
    }

    /// Stops whoever goes, this quickly or as they usually do.
    fn halt(&self, deceleration: Option<f32>, scene: &mut impl Scene, settings: &PathSettings) {
        if scene.is_there(self.actor) {
            let deceleration = deceleration.filter(|deceleration| *deceleration > 0.0).unwrap_or(settings.course.stop);
            scene.halt(self.actor, deceleration);
            scene.sprint(self.actor, false);
        }
    }

    /// Nobody needs the path any more.
    pub(super) fn end(mut self, scene: &mut impl Scene, settings: &PathSettings) {
        if self.is_under_way() {
            self.fail(scene, settings);
        }
        self.leave_partner(scene, settings);
    }

    /// Lets somebody guide the path, after those who do so already.
    pub fn add_guide(&mut self, guide: GuideKey, scene: &mut impl Scene) {
        self.guides.push(guide);
        scene.guide(guide, Moment::Joined, self);
        if self.is_under_way() {
            scene.guide(guide, Moment::SetsOut, self);
        }
    }

    /// Takes away somebody who guides the path.
    pub fn remove_guide(&mut self, guide: GuideKey, scene: &mut impl Scene) {
        self.guides.retain(|other| *other != guide);
        scene.guide(guide, Moment::Leaves, self);
    }

    /// The first guide of a class.
    pub fn guide(&self, class: Class, scene: &impl Scene) -> Option<GuideKey> {
        self.guides.iter().copied().find(|guide| scene.guide_class(*guide) == class)
    }

    fn tell_guides(&mut self, moment: Moment, scene: &mut impl Scene) {
        for guide in self.guides.clone() {
            scene.guide(guide, moment, self);
        }
    }

    /// The way that was found and that nobody goes yet.
    pub fn found(&self) -> Option<&Arc<Path>> {
        match &self.queued {
            Queued::Found(way) => Some(way),
            Queued::Nothing | Queued::Searching(_) => None,
        }
    }

    /// Where the path ends: at the last point of the way, or as long as there is none, at the goal.
    pub fn end_of_way(&self, scene: &impl Scene) -> Option<(Vec3, Option<navmesh::Place>)> {
        if let Course::Animated(destination) = self.course {
            let body = scene.body(self.actor)?;
            return Some((destination, Some(body.place)));
        }
        if let Some(last) = self.sharing.as_ref().and_then(|sharing| sharing.way.as_ref()?.points.last()) {
            return Some((last.position, None));
        }
        if self.state == PathState::Built {
            return self.found()?.points.last().map(|last| (last.position, None));
        }
        let order = self.order.as_ref().filter(|_| scene.is_there(self.actor))?;
        let own = scene.current(self.actor).filter(|(ticket, _)| Some(*ticket) == self.ticket);
        let last = own.and_then(|(_, way)| way.points.last().map(|last| (last.position, None)));
        let goal = &order.request.path.goal;
        last.or_else(|| (goal.position != NOWHERE).then_some((goal.position, Some(goal.place))))
    }

    /// How long the way still is, if that is known.
    pub fn distance(&self, scene: &impl Scene, settings: &PathSettings) -> Option<f32> {
        if let Some(sharing) = self.sharing.as_ref().filter(|sharing| sharing.has_way()) {
            return Some(sharing.length);
        }
        if self.state == PathState::Built {
            return self.found().filter(|way| !way.points.is_empty()).map(|way| length(way));
        }
        if self.progress(scene) != Progress::Following {
            return None;
        }
        scene.distance_left(self.actor).or_else(|| {
            let (_, way) = scene.current(self.actor)?;
            let track = Track::new(&way.points);
            Some(track.length_between(self.mark_by_place(track, scene, settings)?, track.end()))
        })
    }

    /// Where the fighter will be when they have gone so far, if that is known.
    pub fn place_after(&self, distance: f32, scene: &impl Scene, settings: &PathSettings) -> Option<Vec3> {
        if self.state == PathState::Built {
            return Some(Track::new(&self.found()?.points).after_walking(0.0, distance)?.position);
        }
        if self.progress(scene) != Progress::Following {
            return None;
        }
        let (_, way) = scene.current(self.actor)?;
        let track = Track::new(&way.points);
        let mark = scene.mark(self.actor).or_else(|| self.mark_by_place(track, scene, settings))?;
        Some(track.after_walking(mark, distance)?.position)
    }

    /// The closest mark on a way, if the fighter is near it.
    fn mark_by_place(&self, track: Track<'_>, scene: &impl Scene, settings: &PathSettings) -> Option<f32> {
        let position = scene.body(self.actor)?.position;
        let closest = track.closest(position, 0.0, Nearness::Straight);
        let distance = (closest.position - position).length_squared();
        (distance < settings.course.on_way * settings.course.on_way).then_some(closest.mark)
    }

    /// Whether the fighter is on the last stretch of the way.
    pub fn is_almost_there(&self, scene: &impl Scene) -> bool {
        self.progress(scene) == Progress::Following && scene.points_left(self.actor).is_some_and(|points| points <= 1)
    }
}

fn is_under_way(state: PathState) -> bool {
    match state {
        PathState::Building | PathState::Following | PathState::Retrying | PathState::Paused => true,
        PathState::None
        | PathState::Completed
        | PathState::Failed
        | PathState::Queued
        | PathState::Built
        | PathState::Requeuing => false,
    }
}
