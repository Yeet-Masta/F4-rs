//! Paths on which a partner comes along.
//!
//! Before the fighter sets out, they look for a partner, one after the other:
//!
//! 1. Their own way is searched. It is known before anybody goes.
//! 2. Who stands right beside the way waits there, and the fighter picks them up. Otherwise a way is searched on which
//!    the partner comes to where the fighter is.
//! 3. If that is long, another one is searched from the partner straight to the end of the fighter's way, and one for
//!    the fighter to get to that. They meet there if it is shorter for both together.
//! 4. The partner gets a request. Who refuses is out, and the next one is asked.
//!
//! Then the fighter waits until the partner is close, and both go. Without any partner left, the fighter goes alone or not
//! at all, as the [`Rules`] say.

use std::sync::Arc;

use f4_core::settings::settings;
use f4_forms::navmesh;
use f4_navigation::{
    Path,
    follow::track::{Nearness, Track},
};
use f4_world::{ActorKey, time::Timer};
use glam::Vec3;

use super::{
    CombatPath, Pace, PathSettings, Queued, Rules,
    order::Searched,
    scene::{ComeAlong, RequestState, Scene, remove_path, with_path},
};
use crate::combat::{
    controller::{Class, PathKey, RequestKey},
    events::PathState,
    questions::partners::Needs,
};

settings! {
    /// How fighters take partners along.
    pub struct ShareSettings {
        /// How far partners stay behind, in addition to how wide both are.
        follow_distance: f32 = Game("fCombatSharedPathPartnerFollowDistance", 64.0),
        /// Factor for how long the partner's way can be to the end of the fighter's, as part of the length of this.
        longest_detour: f32 = Game("fCombatSharedPathPartnerSearchDistanceMult", 1.5),
        /// The fighter goes once the partner is so close to them, or to the start of the way.
        start_distance: f32 = Game("fCombatSharedPathStartPathPartnerDistance", 256.0),
        /// The same for how close the partner is to any place on the way.
        start_way_distance: f32 = Game("fCombatSharedPathStartPartnerPathDistance", 128.0),
        /// The seconds between two looks at where the partner is.
        look_time: f32 = Game("fCombatSharedPathUpdatePartnerTime", 0.25),
        /// Up to this length of the partner's way, nobody looks for a place to meet.
        short_way: f32 = Game("fCombatSharedPathMeetPartnerFollowPathMinimumLength", 256.0),
        /// The fighter is this close to where they meet when the partner sets out.
        meeting_distance: f32 = Game("fCombatSharedPathMeetPartnerStartPathDistance", 96.0),
    }
}

/// Who comes along on a path, and how far the preparations are.
#[derive(Clone, Debug, PartialEq)]
pub struct Sharing {
    /// The fighter's own way, as long as nobody goes yet.
    pub(super) way: Option<Arc<Path>>,
    /// The fighter's path to where they meet the partner.
    pub(super) meeting: Option<PathKey>,
    /// A path for the partner that is searched for.
    pub(super) partner_path: Option<PathKey>,
    /// The path on which the partner comes to the fighter.
    pub(super) follow_path: Option<PathKey>,
    pub(super) request: Option<RequestKey>,
    /// Who could come along. It is the turn of the first one.
    pub(super) partners: Vec<ActorKey>,
    /// How far the fighter is with this path as a whole. What others see is [`CombatPath::state`].
    pub(super) stage: PathState,
    pub(super) look: Timer,
    /// How long the fighter's way is.
    pub(super) length: f32,
    /// How long the one is on which the partner comes to the fighter.
    pub(super) follow_length: f32,
}

impl Default for Sharing {
    fn default() -> Self {
        Self {
            way: None,
            meeting: None,
            partner_path: None,
            follow_path: None,
            request: None,
            partners: Vec::new(),
            stage: PathState::None,
            look: Timer::STOPPED,
            length: 0.0,
            follow_length: 0.0,
        }
    }
}

impl Sharing {
    /// The partner, or who is asked at the moment.
    pub fn partner(&self) -> Option<ActorKey> {
        self.partners.first().copied()
    }

    /// All who could come along, and the partner first.
    pub fn partners(&self) -> &[ActorKey] {
        &self.partners
    }

    /// How far the fighter is with this path as a whole. [`CombatPath::state`] is what others see.
    pub fn stage(&self) -> PathState {
        self.stage
    }

    /// The fighter's own way, as long as nobody goes yet.
    pub fn way(&self) -> Option<&Arc<Path>> {
        self.way.as_ref()
    }

    /// How long the fighter's way is, and the one on which the partner comes to the fighter.
    pub fn lengths(&self) -> [f32; 2] {
        [self.length, self.follow_length]
    }

    /// The path to where they meet, the one of the partner that is searched for, and the one on which the partner comes.
    pub fn parts(&self) -> [Option<PathKey>; 3] {
        [self.meeting, self.partner_path, self.follow_path]
    }

    /// What the partner is asked to do.
    pub fn request(&self) -> Option<RequestKey> {
        self.request
    }

    pub(super) fn has_way(&self) -> bool {
        self.way.as_ref().is_some_and(|way| !way.points.is_empty())
    }
}

impl CombatPath {
    pub(super) fn set_stage(&mut self, stage: PathState) {
        if let Some(sharing) = &mut self.sharing {
            sharing.stage = stage;
        }
    }

    /// Changes both the state and the stage.
    fn change_both(&mut self, state: PathState, scene: &mut impl Scene) {
        self.change_state(state, scene);
        self.set_stage(state);
    }

    /// Looks who could come along. Without anybody, the path fails if it needs a partner.
    pub(super) fn find_partners(&mut self, scene: &mut impl Scene) {
        if self.sharing.is_none() || self.state == PathState::Failed || !scene.is_there(self.actor) {
            return;
        }
        let mut needs = Needs::MOVES;
        needs.set(Needs::SHOOTS, self.rules.contains(Rules::PARTNER_SHOOTS));
        needs.set(Needs::IS_HIDDEN, self.rules.contains(Rules::PARTNER_IS_HIDDEN));
        let partners = scene.partners(self.actor, self.rules.partner_distance(), needs);
        let is_alone = partners.is_empty();
        if let Some(sharing) = &mut self.sharing {
            sharing.partners = partners;
        }
        if is_alone && self.rules.contains(Rules::NEEDS_PARTNER) {
            self.change_both(PathState::Failed, scene);
        }
    }

    pub(super) fn start_shared(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        match self.sharing.as_ref().map(|sharing| sharing.stage) {
            Some(PathState::None) => {
                if !matches!(self.state, PathState::Completed | PathState::Failed) {
                    self.search(scene);
                }
                let has_way = self.order.as_ref().is_some_and(|order| order.searched == Searched::all());
                let goes_on = self.state == PathState::Following && has_way;
                self.change_state(if goes_on { PathState::Following } else { PathState::Building }, scene);
                self.set_stage(PathState::Queued);
            }
            Some(PathState::Following) | None => self.start_alone(scene),
            Some(_) => self.begin(scene, settings),
        }
    }

    pub(super) fn update_shared(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        match self.state {
            PathState::Paused => return self.update_alone(scene, settings),
            PathState::Completed | PathState::Failed => return,
            _ => self.last_state = self.state,
        }
        let Some(sharing) = &self.sharing else { return };
        match sharing.stage {
            PathState::Following => self.go_with_partner(scene, settings),
            PathState::Queued | PathState::Requeuing => self.look_for_own_way(scene, settings),
            _ if sharing.request.is_some() => self.wait_for_partner(scene, settings),
            _ if sharing.way.is_some() => self.look_for_partner_way(scene, settings),
            _ => self.change_both(PathState::Failed, scene),
        }
    }

    /// Waits until the fighter's own way is known.
    fn look_for_own_way(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let is_retrying = self.sharing.as_ref().is_some_and(|sharing| sharing.stage == PathState::Requeuing);
        if is_retrying {
            return self.retry_own_way(scene, settings);
        }
        match self.look_at_search(scene) {
            PathState::Built => {
                let way = self.found().cloned();
                if let Some(sharing) = &mut self.sharing {
                    sharing.length = way.as_deref().map_or(0.0, length);
                    sharing.way = way;
                    sharing.stage = PathState::Built;
                }
            }
            PathState::Failed => self.retry_own_way(scene, settings),
            _ => {}
        }
    }

    fn retry_own_way(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let stage = self.sharing.as_ref().map(|sharing| sharing.stage);
        if stage != Some(PathState::Requeuing) && !self.can_retry(scene) {
            return self.change_both(PathState::Failed, scene);
        }
        if stage == Some(PathState::Queued) {
            if self.begin_to_wait(scene, settings) {
                self.set_stage(PathState::Requeuing);
            } else {
                self.change_both(PathState::Failed, scene);
            }
        } else if self.wait.is_over(scene.clock()) {
            self.search_again(scene, settings);
        }
    }

    /// The preparations are over, with or without a partner. Nobody goes yet.
    fn begin(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let request = self.sharing.as_ref().and_then(|sharing| sharing.request);
        if request.is_none() && self.rules.contains(Rules::NEEDS_PARTNER) {
            return self.change_both(PathState::Failed, scene);
        }
        if self.state == PathState::Queued {
            return self.change_both(PathState::Built, scene);
        }
        if let Some(request) = request {
            self.change_state(PathState::Following, scene);
            self.set_stage(PathState::Built);
            self.call_partner(request, scene, settings);
        } else if !self.go(scene, settings) && self.state != PathState::Failed {
            self.search_again(scene, settings);
        }
    }

    /// Searches for the fighter's own way from the beginning.
    ///
    /// The original goes on as if it had one, and then tries to begin again and again until it crashes.
    fn search_again(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        if self.state == PathState::Queued {
            self.renew_order(scene);
            self.queue(scene);
        } else {
            self.set_stage(PathState::None);
            self.repeat(scene, settings);
        }
    }

    /// Sends the request to the partner. If they wait for the fighter, these go at once.
    fn call_partner(&mut self, request: RequestKey, scene: &mut impl Scene, settings: &PathSettings) {
        let partner = self.ready_partner(scene);
        if !partner.is_some_and(|partner| scene.send_request(partner, request)) {
            return self.pass_over_partner(scene, settings);
        }
        scene.take_requests(self.actor, false);
        if let Some(follow) = self.sharing.as_mut().and_then(|sharing| sharing.follow_path.take()) {
            drop_follow_path(follow, Some(request), scene, settings);
        }
        if scene.request_state(request) == Some(RequestState::Expecting) && !self.go(scene, settings) {
            self.pass_over_partner(scene, settings);
        }
    }

    /// The partner, if both can still do something together.
    fn ready_partner(&self, scene: &impl Scene) -> Option<ActorKey> {
        let can_act = |actor: &ActorKey| scene.is_there(*actor) && scene.is_fighting(*actor);
        self.sharing.as_ref()?.partner().filter(can_act).filter(|_| can_act(&self.actor))
    }

    /// The fighter goes: to where they meet the partner, or along the way with them behind. Says whether that is possible.
    fn go(&mut self, scene: &mut impl Scene, settings: &PathSettings) -> bool {
        let meeting = self.sharing.as_ref().and_then(|sharing| sharing.meeting);
        let has_begun = match meeting {
            Some(meeting) => {
                with_path(scene, meeting, |path, scene| path.start(scene, settings));
                self.queued = Queued::Nothing;
                true
            }
            None => self.refresh_order(scene) && self.follow_found(scene),
        };
        if !has_begun {
            return false;
        }
        self.change_both(PathState::Following, scene);
        if let Some(sharing) = &mut self.sharing {
            sharing.way = None;
        }
        let partner = self.sharing.as_ref().and_then(Sharing::partner);
        if let Some(partner) = partner.filter(|partner| scene.is_there(self.actor) && scene.is_there(*partner)) {
            let distance = self.distance_to_keep(partner, settings.share.follow_distance, scene);
            let guide = scene.guide_behind(partner, distance);
            self.add_guide(guide, scene);
        }
        true
    }

    /// How far apart the middles of both are if there is so much room between them.
    fn distance_to_keep(&self, partner: ActorKey, room: f32, scene: &impl Scene) -> f32 {
        let radius = |actor| scene.body(actor).map_or(0.0, |body| body.radius);
        radius(partner) + room + radius(self.actor)
    }

    /// Goes, first to where the partner waits.
    fn go_with_partner(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        match self.sharing.as_ref().and_then(|sharing| sharing.meeting) {
            Some(meeting) => self.go_to_meeting(meeting, scene, settings),
            None => self.update_alone(scene, settings),
        }
        let Some(sharing) = &mut self.sharing else { return };
        let Some(request) = sharing.request else { return };
        if !matches!(scene.request_state(request), None | Some(RequestState::Failed)) {
            return;
        }
        sharing.request = None;
        scene.forget_request(request);
        let needs_partner = self.rules.contains(Rules::NEEDS_PARTNER);
        if needs_partner && !self.rules.contains(Rules::CAN_LOSE_PARTNER) {
            self.change_both(PathState::Failed, scene);
        } else if let Some(guide) = self.guide(Class::named("CombatFollowTargetPathController"), scene) {
            self.remove_guide(guide, scene);
        }
    }

    fn go_to_meeting(&mut self, meeting: PathKey, scene: &mut impl Scene, settings: &PathSettings) {
        let request = self.sharing.as_ref().and_then(|sharing| sharing.request);
        let is_far = with_path(scene, meeting, |path, scene| {
            path.update(scene, settings);
            !matches!(path.state, PathState::Completed | PathState::Failed)
                && path.distance(scene, settings).unwrap_or(NO_LENGTH) >= settings.share.meeting_distance
        });
        if is_far == Some(true) && request.is_some() {
            return;
        }
        if let Some(sharing) = &mut self.sharing {
            sharing.meeting = None;
        }
        remove_path(scene, meeting, settings);
        self.repeat(scene, settings);
        let Some(request) = request else { return };
        let is_open = matches!(
            scene.request_state(request),
            Some(RequestState::Waiting | RequestState::Active | RequestState::Expecting)
        );
        if is_open && self.ready_partner(scene).is_some() {
            scene.start_request(request);
        } else {
            scene.set_request_state(request, RequestState::Failed);
        }
    }

    /// Waits until the partner who comes is close enough.
    fn wait_for_partner(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let Some(sharing) = &self.sharing else { return };
        let partner = sharing.partner().filter(|partner| scene.is_there(*partner) && scene.is_there(self.actor));
        let state = sharing.request.and_then(|request| scene.request_state(request));
        let (Some(partner), Some(state)) = (partner, state.filter(|state| *state != RequestState::Failed)) else {
            self.pass_over_partner(scene, settings);
            if let Some(sharing) = &mut self.sharing {
                sharing.partners.clear();
            }
            return self.begin(scene, settings);
        };
        if state != RequestState::Active || !sharing.look.is_over(scene.clock()) {
            return;
        }
        if self.is_close(partner, scene, settings) {
            self.take_partner_way(scene);
            if !self.go(scene, settings) {
                self.repeat(scene, settings);
            }
        }
        if let Some(sharing) = &mut self.sharing {
            sharing.look = Timer::start(settings.share.look_time, scene.clock());
        }
    }

    /// Whether the partner is close to the fighter, to where the way begins, or to any place on it.
    fn is_close(&self, partner: ActorKey, scene: &impl Scene, settings: &PathSettings) -> bool {
        let keep = self.distance_to_keep(partner, 0.0, scene);
        let Some(theirs) = scene.body(partner) else { return false };
        let near = settings.share.start_distance + keep;
        let is_near = |place: Vec3| (theirs.position - place).length_squared() < near * near;
        let way = self.sharing.as_ref().and_then(|sharing| sharing.way.as_ref());
        scene.distance_squared(partner, self.actor.into()) < near * near
            || way.and_then(|way| way.points.first()).is_some_and(|first| is_near(first.position))
            || way.is_some_and(|way| scene.place_near(partner, way, settings.share.start_way_distance + keep).is_some())
    }

    /// Goes the way that was found for the partner, if that is known: it leads to the same place, and both fit through.
    fn take_partner_way(&mut self, scene: &mut impl Scene) {
        let path = self.sharing.as_ref().and_then(|sharing| sharing.partner_path);
        let found = path.and_then(|path| {
            let path = scene.paths().get(path)?;
            Some((path.found()?.clone(), path.order.as_ref()?.walker.radius))
        });
        if let (Some((way, radius)), Some(order)) = (found, &mut self.order) {
            self.queued = Queued::Found(way);
            order.walker.radius = radius;
        }
    }

    /// Looks how the partner and the fighter come together, while nobody goes yet.
    fn look_for_partner_way(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let Some(sharing) = &self.sharing else { return };
        if let Some(meeting) = sharing.meeting
            && scene.paths().get(meeting).is_some_and(|path| path.state != PathState::Built)
        {
            return self.look_at_meeting(meeting, scene, settings);
        }
        if let Some(path) = sharing.partner_path {
            return self.look_at_partner_path(path, scene, settings);
        }
        self.ask_partners(scene, settings);
        if self.sharing.as_ref().is_some_and(|sharing| sharing.partner_path.is_none() && sharing.meeting.is_none()) {
            self.begin(scene, settings);
        }
    }

    /// Goes through those who could come along, until there is a way to search for.
    fn ask_partners(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let Some(way) = self.sharing.as_ref().and_then(|sharing| sharing.way.clone()) else { return };
        let Some(beside) = Track::new(&way.points).after_walking(0.0, settings.share.follow_distance) else { return };
        while let Some(sharing) = self.sharing.as_ref()
            && !sharing.partners.is_empty()
            && sharing.partner_path.is_none()
            && sharing.meeting.is_none()
        {
            match self.ready_partner(scene).filter(|partner| scene.may_go(*partner, &way)) {
                Some(partner) => self.ask_partner(partner, &way, beside.position, scene, settings),
                None => self.pass_over_partner(scene, settings),
            }
        }
    }

    /// Lets a partner wait who is right beside the way. Otherwise one is searched on which they come.
    fn ask_partner(
        &mut self,
        partner: ActorKey,
        way: &Arc<Path>,
        beside: Vec3,
        scene: &mut impl Scene,
        settings: &PathSettings,
    ) {
        let room = self.order.as_ref().map_or(0.0, |order| order.walker.radius);
        let fits = scene.body(partner).is_some_and(|body| body.walk_radius <= room);
        let distance = self.distance_to_keep(partner, settings.share.start_way_distance, scene);
        let place = if fits { scene.place_near(partner, way, distance) } else { None };
        if let Some(place) = place {
            self.make_request(partner, None, RequestState::Expecting, scene, settings);
            let meeting = scene.path_to(self.actor, place, self.pace, self.rules_for_part());
            with_path(scene, meeting, |path, scene| {
                if let Some(order) = &mut path.order {
                    order.ends_plainly = true;
                }
                path.set_way(Arc::new(cut_at(way, place)), scene);
            });
            if let Some(sharing) = &mut self.sharing {
                sharing.meeting = Some(meeting);
            }
            return self.begin(scene, settings);
        }
        let distance = settings.share.follow_distance;
        let path = scene.path_behind(partner, self.actor, distance, Pace::FastRun, Rules::IS_SILENT);
        let hazard = scene.hazard(partner);
        with_path(scene, path, |path, scene| {
            if let Some(order) = &mut path.order {
                order.request.path.hazards.push(hazard);
                // The original multiplies a setting with 0 here, so no way is short enough.
                order.request.longest = 0.0;
                order.request.path.goal.position = beside;
            }
            path.queue(scene);
        });
        if let Some(sharing) = &mut self.sharing {
            sharing.partner_path = Some(path);
        }
    }

    /// What goes for the whole path goes for a part of it too, but nobody else comes along on that.
    fn rules_for_part(&self) -> Rules {
        const FOR_PARTS: Rules = Rules::from_bits_retain(0x7ff8);
        self.rules & FOR_PARTS
    }

    fn look_at_partner_path(&mut self, key: PathKey, scene: &mut impl Scene, settings: &PathSettings) {
        with_path(scene, key, |path, scene| path.update(scene, settings));
        let Some(path) = scene.paths().get(key) else { return };
        let (state, start) = (path.state, path.order.as_ref().map(|order| order.request.path.start.position));
        let Some(sharing) = &self.sharing else { return };
        let follow_start = sharing.follow_path.and_then(|follow| {
            scene.paths().get(follow)?.order.as_ref().map(|order| order.request.path.start.position)
        });
        // The second way that is searched for begins where the first one does.
        let is_detour = follow_start.is_some() && follow_start == start;
        match state {
            PathState::Failed if is_detour => {
                self.drop_partner_path(scene, settings);
                self.request_partner(scene, settings);
            }
            PathState::Failed => self.pass_over_partner(scene, settings),
            PathState::Built => self.use_partner_path(key, is_detour, scene, settings),
            _ => {}
        }
    }

    /// A way of the partner is known. If it is long, looks whether there is a better place to meet.
    fn use_partner_path(&mut self, key: PathKey, is_detour: bool, scene: &mut impl Scene, settings: &PathSettings) {
        let is_first = self.sharing.as_ref().is_some_and(|sharing| sharing.follow_path.is_none());
        if is_first {
            let follow_length = scene.paths().get(key).and_then(CombatPath::found).map_or(NO_LENGTH, |way| length(way));
            if let Some(sharing) = &mut self.sharing {
                (sharing.follow_path, sharing.partner_path) = (Some(key), None);
                sharing.follow_length = follow_length;
            }
        }
        let Some(partner) = self.ready_partner(scene) else { return self.pass_over_partner(scene, settings) };
        if is_first && self.is_detour_worth_it(partner, scene, settings) {
            return self.search_detour(partner, scene);
        }
        let place = if is_first || !is_detour {
            None
        } else {
            let ahead = self.distance_to_keep(partner, settings.share.follow_distance, scene);
            with_path(scene, key, |path, scene| path.place_after(ahead, scene, settings)).flatten()
        };
        match place {
            Some(place) => self.search_meeting(partner, place, scene),
            None => self.request_partner(scene, settings),
        }
    }

    /// Searches for a way of the partner from where they are to the end of the fighter's way.
    fn search_detour(&mut self, partner: ActorKey, scene: &mut impl Scene) {
        let Some(sharing) = &self.sharing else { return };
        let (length, follow) = (sharing.length, sharing.follow_path);
        let start = follow.and_then(|follow| {
            let start = scene.paths().get(follow)?.order.as_ref()?.request.path.start;
            Some((start.position, start.place))
        });
        if let Some(start) = start {
            self.search_for_partner(partner, start, length, scene);
        }
    }

    /// Searches for a way of the partner to the end of the fighter's way.
    fn search_for_partner(&mut self, partner: ActorKey, start: Spot, longest: f32, scene: &mut impl Scene) {
        /// The partner looks for no cover, and nobody hears of this path.
        const RULES: Rules = Rules::IS_SILENT.union(Rules::NO_COVER).union(Rules::ONLY_FROM_HERE);
        let end = self.sharing.as_ref().and_then(|sharing| Some(ends(sharing.way.as_ref()?)?.1));
        let (Some(end), Some(own)) = (end, &self.order) else { return };
        let key = scene.path_to_goal(partner, end, Pace::Run, RULES);
        with_path(scene, key, |path, scene| {
            if let Some(order) = &mut path.order {
                (order.request.path.start.position, order.request.path.start.place) = start;
                order.walker.radius = order.walker.radius.max(own.walker.radius);
                order.ignores = Some(self.actor);
                // The partner opens the doors that the fighter can open.
                order.keys = own.keys;
                order.walker.closed_doors = own.walker.closed_doors;
                order.request.longest = longest;
                order.request.areas.add_from(&own.request.areas, area_id());
            }
            path.queue(scene);
        });
        if let Some(sharing) = &mut self.sharing {
            sharing.partner_path = Some(key);
        }
    }

    /// Searches for a way of the fighter to a place on the partner's way.
    fn search_meeting(&mut self, partner: ActorKey, place: Vec3, scene: &mut impl Scene) {
        let start = self.sharing.as_ref().and_then(|sharing| Some(ends(sharing.way.as_ref()?)?.0));
        let key = scene.path_to(self.actor, place, self.pace, self.rules_for_part() | Rules::ONLY_FROM_HERE);
        let hazard = scene.hazard(partner);
        with_path(scene, key, |path, scene| {
            if let Some(order) = &mut path.order {
                if let Some(start) = start {
                    (order.request.path.start.position, order.request.path.start.place) = start;
                }
                order.request.path.hazards.push(hazard);
                order.ends_plainly = true;
            }
            path.queue(scene);
        });
        if let Some(sharing) = &mut self.sharing {
            sharing.meeting = Some(key);
        }
    }

    /// Looks whether meeting somewhere else is shorter for both together than the partner coming to the fighter.
    fn look_at_meeting(&mut self, key: PathKey, scene: &mut impl Scene, settings: &PathSettings) {
        let left = |path: &mut CombatPath, scene: &mut _| path.distance(scene, settings).unwrap_or(NO_LENGTH);
        let (state, own) = with_path(scene, key, |path, scene| {
            path.update(scene, settings);
            (path.state, left(path, scene))
        })
        .unwrap_or((PathState::Failed, NO_LENGTH));
        if !matches!(state, PathState::Failed | PathState::Built) {
            return;
        }
        let Some(sharing) = &self.sharing else { return };
        let (alternative, partner) = (sharing.length + sharing.follow_length, sharing.partner());
        let theirs = sharing.partner_path.and_then(|path| with_path(scene, path, |path, scene| left(path, scene)));
        let both = if state == PathState::Failed { f32::MAX } else { theirs.unwrap_or(NO_LENGTH) + own };
        if let Some(partner) = partner.filter(|_| both < alternative) {
            self.make_request(partner, None, RequestState::Expecting, scene, settings);
            self.begin(scene, settings);
        } else {
            self.drop_partner_path(scene, settings);
            if let Some(meeting) = self.sharing.as_mut().and_then(|sharing| sharing.meeting.take()) {
                remove_path(scene, meeting, settings);
            }
            self.request_partner(scene, settings);
        }
    }

    /// Lets the partner come. If they are larger than the fighter, a way is searched first on which they fit through.
    fn request_partner(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let Some(sharing) = &self.sharing else { return };
        let (length, follow, partner) = (sharing.length, sharing.follow_path, sharing.partner());
        if sharing.partner_path.is_none() {
            let start = sharing.way.as_ref().and_then(|way| Some(ends(way)?.0));
            let radius = |path: &CombatPath| path.order.as_ref().map_or(0.0, |order| order.walker.radius);
            let theirs = follow.and_then(|follow| scene.paths().get(follow).map(radius)).unwrap_or(0.0);
            if theirs > radius(self) {
                let Some((partner, start)) = self.ready_partner(scene).zip(start) else {
                    return self.pass_over_partner(scene, settings);
                };
                return self.search_for_partner(partner, start, settings.share.longest_detour * length, scene);
            }
        }
        if let Some(partner) = partner {
            self.make_request(partner, follow, RequestState::Waiting, scene, settings);
        }
        self.begin(scene, settings);
    }

    fn make_request(
        &mut self,
        partner: ActorKey,
        way: Option<PathKey>,
        state: RequestState,
        scene: &mut impl Scene,
        settings: &PathSettings,
    ) {
        let distance = settings.share.follow_distance;
        let request = scene.add_request(ComeAlong { partner, leader: self.actor, distance, way }, state);
        if let Some(sharing) = &mut self.sharing {
            sharing.request = Some(request);
        }
    }

    fn drop_partner_path(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        if let Some(path) = self.sharing.as_mut().and_then(|sharing| sharing.partner_path.take()) {
            remove_path(scene, path, settings);
        }
    }

    /// Gives up the partner, and turns to the next one.
    fn pass_over_partner(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let Some(sharing) = &mut self.sharing else { return };
        if !sharing.partners.is_empty() {
            sharing.partners.remove(0);
        }
        self.drop_parts(scene, settings);
    }

    /// Lets go of everything that was made for the partner.
    fn drop_parts(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let Some(sharing) = &mut self.sharing else { return };
        let paths = [sharing.meeting.take(), sharing.partner_path.take()];
        let (follow, request) = (sharing.follow_path.take(), sharing.request.take());
        for path in paths.into_iter().flatten() {
            remove_path(scene, path, settings);
        }
        if let Some(follow) = follow {
            drop_follow_path(follow, request, scene, settings);
        }
        if let Some(request) = request {
            scene.forget_request(request);
        }
    }

    /// The path is over, and with it what the partner was asked to do.
    pub(super) fn leave_partner(&mut self, scene: &mut impl Scene, settings: &PathSettings) {
        let Some(sharing) = &self.sharing else { return };
        if scene.is_there(self.actor) && scene.is_fighting(self.actor) {
            scene.take_requests(self.actor, true);
        }
        if let Some(request) = sharing.request {
            let has_failed = self.state == PathState::Failed;
            scene.set_request_state(request, if has_failed { RequestState::Failed } else { RequestState::Done });
        }
        self.drop_parts(scene, settings);
    }

    /// Whether the partner is closer to the end of the way than the fighter, and has a long way to the fighter.
    fn is_detour_worth_it(&self, partner: ActorKey, scene: &impl Scene, settings: &PathSettings) -> bool {
        let Some(sharing) = &self.sharing else { return false };
        let end = sharing.way.as_ref().and_then(|way| way.points.last());
        sharing.follow_length > settings.share.short_way
            && end.zip(scene.body(partner)).is_some_and(|(end, body)| {
                (body.position - end.position).length_squared() < sharing.length * sharing.length
            })
    }
}

/// The number that the area in which a fighter has to stay has in an order, see
/// [`Bounds::search_limit`](crate::combat::area::Bounds::search_limit).
fn area_id() -> u16 {
    let Class(number) = Class::named("Combat Area Shape");
    number as u16
}

/// A place, and the cell around it.
type Spot = (Vec3, navmesh::Place);

/// Where a way begins and where it ends.
fn ends(way: &Path) -> Option<(Spot, Spot)> {
    let (first, last) = (way.points.first()?, way.points.last()?);
    Some(((first.position, way.stops.first()?.place), (last.position, way.stops.last()?.place)))
}

/// What a path counts as whose length nobody knows.
const NO_LENGTH: f32 = -1.0;

/// Lets go of the way to the fighter. The path still has it when it belongs to the request already.
fn drop_follow_path(path: PathKey, request: Option<RequestKey>, scene: &mut impl Scene, settings: &PathSettings) {
    if request.and_then(|request| scene.way_of_request(request)) != Some(path) {
        remove_path(scene, path, settings);
    }
}

/// How long a way is, over what is loaded and beyond.
pub(super) fn length(way: &Path) -> f32 {
    let between = |stops: &[f4_navigation::Stop]| -> f32 {
        let pairs = stops.windows(2).filter(|pair| pair[0].door.is_none());
        pairs.map(|pair| (pair[1].position - pair[0].position).truncate().length()).sum()
    };
    match way.loaded.clone().filter(|loaded| *loaded.end() < way.stops.len()) {
        Some(loaded) => {
            let points = way.points.windows(2).map(|pair| (pair[1].position - pair[0].position).length());
            between(&way.stops[..=*loaded.start()]) + points.sum::<f32>() + between(&way.stops[*loaded.end()..])
        }
        None => between(&way.stops),
    }
}

/// The part of a way up to the place that is closest to another one.
fn cut_at(way: &Path, place: Vec3) -> Path {
    let track = Track::new(&way.points);
    let mark = track.closest(place, 0.0, Nearness::Straight).mark;
    let mut cut = way.clone();
    // At a point, the way ends there, and the curve to the next one goes.
    let number = mark as usize;
    if let (Some(point), Some(position), Some(tangent)) =
        (way.points.get(number).filter(|_| number + 1 < way.points.len()), track.position(mark), track.tangent(mark))
    {
        cut.points.truncate(number + 1);
        cut.points.push(f4_navigation::PathPoint { position, tangent, action: None, ..*point });
    }
    cut
}
