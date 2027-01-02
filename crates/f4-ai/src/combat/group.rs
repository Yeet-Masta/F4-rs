//! People who fight together.
//!
//! A [`Squad`] has members and targets. What one member notices of a target, all of them know: where it is, where it was
//! last, and how well it is hidden. If all targets are lost, the squad begins a [`Hunt`] for them. Members who are near
//! each other are in one [`Cluster`], and the squad compares its strength with that of its targets.
//!
//! What the squad needs of people, places and ways comes through its [`Scene`]. Whatever changes who is in which squad
//! is done by [`Fights`](super::controller::Fights) of squads, as a squad can fall apart when it gets a new target.

mod cluster;
mod hunt;
mod notice;
mod save;
mod scene;
mod stealth;
mod strength;
mod target;
mod together;

use f4_core::{random::Random, settings::settings};
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp, Timer},
};

pub use self::{
    cluster::{Cluster, ClusterSettings, Clusters},
    hunt::{Clue, ClueKind, ClueState, DoorToSearch, Hunt, HuntSettings, Importance},
    notice::NoticeSettings,
    save::SavedSeen,
    scene::{Aim, Condition, Lookout, Scene, SeenKey},
    stealth::StealthSettings,
    strength::{Balance, Side, Strength, StrengthSettings},
    target::{KnowledgeSettings, Sighting, Target},
    together::Engaged,
};
use super::{
    board::Board,
    controller::{ClusterKey, Group, GroupId, Line, LineSettings},
    state::Place,
};
use crate::detection::{Awareness, Levels, Pair};

settings! {
    /// What a group does from time to time.
    pub struct SquadTimes {
        /// Seconds between two times to look who is still there, and who is near whom.
        interval: f32 = Game("fCombatGroupUpdateTime", 1.0),
        /// Seconds until the first time.
        first: f32 = Game("fCombatGroupUpdateInitialTime", 0.5),
        /// Members who are far from the player notice targets that are nearer than this.
        low_distance: f32 = Game("fCombatDetectionLowDetectionDistance", 4096.0),
        /// After so many seconds it is clear whether a fight deserves music.
        music_time: f32 = Game("fCombatMusicGroupThreatRatioTimer", 1.0),
        /// It does not if the group is so much weaker than its targets.
        music_min_ratio: f32 = Game("fCombatMusicGroupThreatRatioMin", 0.5),
        /// Nor if it is so much stronger.
        music_max_ratio: f32 = Game("fCombatMusicGroupThreatRatioMax", 2.0),
    }
}

/// All settings that groups need.
#[derive(Clone, Copy, Debug, Default)]
pub struct SquadSettings {
    /// What they do from time to time.
    pub times: SquadTimes,
    /// What they know of targets.
    pub knowledge: KnowledgeSettings,
    /// How they notice targets.
    pub notice: NoticeSettings,
    /// How well targets are hidden.
    pub stealth: StealthSettings,
    /// How they search.
    pub hunt: HuntSettings,
    /// Who is near whom.
    pub clusters: ClusterSettings,
    /// How strong they are.
    pub strength: StrengthSettings,
    /// What they say.
    pub lines: LineSettings,
}

/// What a group works with at one moment.
#[derive(Debug)]
pub struct Moment<'a, S> {
    /// Everybody in the world.
    pub scene: &'a mut S,
    /// Who is near whom, in all groups.
    pub clusters: &'a mut Clusters,
    /// The settings.
    pub settings: &'a SquadSettings,
    /// Chance.
    pub random: &'a mut Random,
    /// Now.
    pub clock: Clock,
}

/// Somebody of a group.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// Who it is.
    pub actor: ActorKey,
    /// How strong they are against the targets.
    pub strength: Strength,
    /// Those of the group who are near them.
    pub cluster: Option<ClusterKey>,
    /// Whether they really belong to that cluster, and are not only nearer to it than to the others.
    pub is_in_cluster: bool,
}

/// People who fight together, and whom they fight.
#[derive(Clone, Debug)]
pub struct Squad {
    id: GroupId,
    targets: Vec<Target>,
    members: Vec<Member>,
    clusters: Vec<ClusterKey>,
    /// What everybody in the group keeps in mind.
    pub board: Board,
    hunt: Option<Hunt>,
    /// Who is on the way to a place where a target could be. Only one goes at a time.
    searcher: Option<ActorKey>,
    balance: Balance,
    /// It starts when the group does, and gets longer each time that it is over.
    update_timer: Timer,
    stealth_timer: Timer,
    /// Runs until it is clear whether the fight deserves music.
    music_timer: Timer,
    /// Whether the fight deserves music, if that is clear.
    deserves_music: Option<bool>,
    counts: Counts,
}

/// How many members do what.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Counts {
    /// Those whose fight has begun.
    ready: usize,
    fleeing: usize,
    others: usize,
}

impl Group for Squad {
    fn new(id: GroupId) -> Self {
        Self {
            id,
            targets: Vec::new(),
            members: Vec::new(),
            clusters: Vec::new(),
            board: Board::default(),
            hunt: None,
            searcher: None,
            balance: Balance::new(),
            update_timer: Timer::STOPPED,
            stealth_timer: Timer::STOPPED,
            music_timer: Timer::STOPPED,
            deserves_music: None,
            counts: Counts::default(),
        }
    }

    fn members(&self) -> impl Iterator<Item = ActorKey> {
        self.members.iter().map(|member| member.actor)
    }

    fn targets(&self) -> impl Iterator<Item = ActorKey> {
        self.targets.iter().map(|target| target.actor)
    }

    /// Does not ask whether the new one may attack all targets. [`Fights::enlist`](super::controller::Fights::enlist)
    /// does.
    fn add_member(&mut self, actor: ActorKey) -> bool {
        if self.is_member(actor) {
            return true;
        }
        if self.is_target(actor) {
            return false;
        }
        self.members.push(Member { actor, strength: Strength::UNKNOWN, cluster: None, is_in_cluster: false });
        self.balance.timer = due_at_once(self.balance.timer);
        true
    }

    fn remove_member(&mut self, actor: ActorKey) {
        if let Some(index) = self.members.iter().position(|member| member.actor == actor) {
            self.remove_member_at(index);
        }
    }

    /// Does not ask whether all members may attack the new one. [`Fights::target`](super::controller::Fights::target)
    /// does.
    fn add_target(&mut self, actor: ActorKey) -> bool {
        if self.is_target(actor) {
            return true;
        }
        if self.is_member(actor) {
            return false;
        }
        // The group does not know the setting here, which only matters if all points are gone at the beginning.
        self.targets.push(Target::new(actor, StealthSettings::default().most_points));
        self.balance.timer = due_at_once(self.balance.timer);
        true
    }

    fn remove_target(&mut self, actor: ActorKey) {
        if let Some(index) = self.targets.iter().position(|target| target.actor == actor) {
            self.targets.swap_remove(index);
        }
    }
}

impl Squad {
    /// Its number.
    pub fn id(&self) -> GroupId {
        self.id
    }

    /// What it knows of somebody, if they are a target.
    pub fn target(&self, actor: ActorKey) -> Option<&Target> {
        self.targets.iter().find(|target| target.actor == actor)
    }

    /// What it knows of all targets.
    pub fn known_targets(&self) -> &[Target] {
        &self.targets
    }

    fn target_mut(&mut self, actor: ActorKey) -> Option<&mut Target> {
        self.targets.iter_mut().find(|target| target.actor == actor)
    }

    /// What is known of somebody, if they are a member.
    pub fn member(&self, actor: ActorKey) -> Option<&Member> {
        self.members.iter().find(|member| member.actor == actor)
    }

    /// The search for the targets, if there is one.
    pub fn hunt(&self) -> Option<&Hunt> {
        self.hunt.as_ref()
    }

    /// How strong both sides are.
    pub fn balance(&self) -> &Balance {
        &self.balance
    }

    /// Those who are near each other.
    pub fn clusters(&self) -> &[ClusterKey] {
        &self.clusters
    }

    /// Whether the fight deserves music, also if the player is not in it.
    pub fn deserves_music(&self) -> bool {
        self.deserves_music == Some(true)
    }

    /// Whether nobody is in it.
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// Whether it flees: somebody does, and nobody does not.
    pub fn is_fleeing(&self) -> bool {
        self.counts.others == 0 && self.counts.fleeing != 0
    }

    /// Whether the group began the fight. Its first member knows it.
    pub fn is_aggressor(&self, scene: &impl Scene) -> bool {
        self.members.first().is_some_and(|member| scene.is_there(member.actor) && scene.is_aggressor(member.actor))
    }

    /// Notes that one more member fights a target.
    pub fn add_attacker(&mut self, target: ActorKey) {
        if let Some(target) = self.target_mut(target) {
            target.attackers = target.attackers.wrapping_add(1);
        }
    }

    /// Notes that one member less fights a target.
    pub fn remove_attacker(&mut self, target: ActorKey) {
        if let Some(target) = self.target_mut(target) {
            target.attackers = target.attackers.wrapping_sub(1);
        }
    }

    /// Whether somebody is a target whom one can still fight.
    pub fn is_valid_target(&self, actor: ActorKey, scene: &impl Scene) -> bool {
        !scene.is_out(actor) && self.is_target(actor)
    }

    /// The first guard among the targets.
    pub fn guard(&self, scene: &impl Scene) -> Option<ActorKey> {
        self.targets().find(|&target| scene.is_there(target) && scene.is_guard(target))
    }

    /// Who has to watch whom from now on for somebody who became a member, or who came near the player. The group
    /// [hears](Self::hear) of each look.
    pub fn watched_by(&self, member: ActorKey, scene: &impl Scene) -> Vec<Pair> {
        if !scene.is_near(member) {
            return Vec::new();
        }
        let targets = self.targets().filter(|&target| scene.is_there(target));
        targets.map(|target| Pair { observer: member, target }).collect()
    }

    /// Who has to watch a new target.
    pub fn watchers_of(&self, target: ActorKey, scene: &impl Scene) -> Vec<Pair> {
        let members = self.members().filter(|&member| scene.is_there(member) && scene.is_near(member));
        members.map(|observer| Pair { observer, target }).collect()
    }

    /// Tells all members who fight for themselves what happened, apart from one. The player is not told.
    pub fn tell(&self, event: &super::events::Event, except: Option<ActorKey>, scene: &mut impl Scene) {
        for member in self.members().filter(|&member| Some(member) != except) {
            if scene.is_there(member) && scene.condition(member).is_some() {
                scene.tell(member, event);
            }
        }
    }

    fn remove_member_at(&mut self, index: usize) {
        let Member { actor, .. } = self.members[index];
        if self.searcher == Some(actor) {
            self.searcher = None;
        }
        if self.members.len() > 1 {
            for target in self.targets.iter_mut().filter(|target| target.observer == Some(actor)) {
                target.observer = None;
            }
        }
        self.members.swap_remove(index);
    }

    /// Starts to count the time that the group exists.
    fn begin(&mut self, settings: &SquadTimes, clock: Clock) {
        self.update_timer = Timer::start(settings.first, clock);
    }

    /// Lets time pass. This is for groups that have members.
    ///
    /// `milliseconds` is a clock that runs while this does, from any beginning. The group needs it to stop in time when
    /// it compares its strength with that of its targets.
    pub fn update(&mut self, moment: &mut Moment<'_, impl Scene>, mut milliseconds: impl FnMut() -> f32) {
        let clock = moment.clock;
        self.update_counts(moment.scene);
        if self.update_timer.is_over(clock) {
            self.update_attackers(moment.scene);
            self.forget_targets(moment);
            self.notice_from_afar(moment);
            self.update_clusters(moment);
            self.update_timer = prolonged(self.update_timer, moment.settings.times.interval, clock);
        }
        self.update_stealth(moment.scene, &moment.settings.stealth, &moment.settings.hunt, clock);
        self.update_hunt(moment);
        // Some people were left the last time.
        if !self.balance.timer.is_started() {
            self.update_strength(moment.scene, &moment.settings.strength, clock, &mut milliseconds);
        }
        self.update_music(moment, &mut milliseconds);
    }

    /// Finds out once whether the fight deserves music, a while after it began.
    fn update_music(&mut self, moment: &mut Moment<'_, impl Scene>, milliseconds: &mut impl FnMut() -> f32) {
        let &mut Moment { ref scene, settings: SquadSettings { times, strength, .. }, clock, .. } = moment;
        if self.deserves_music.is_some() {
            return;
        }
        if !self.music_timer.is_started() {
            if self.hunt.is_none() {
                self.music_timer = Timer::start(times.music_time, clock);
            }
        } else if self.music_timer.is_over(clock) {
            self.update_strength(*scene, strength, clock, milliseconds);
            let Balance { members, targets, .. } = self.balance;
            let ratio = members.strength / targets.strength;
            self.deserves_music =
                Some(targets.strength > 0.0 && ratio > times.music_min_ratio && ratio < times.music_max_ratio);
        }
    }

    fn update_counts(&mut self, scene: &impl Scene) {
        self.counts = Counts::default();
        let mut index = 0;
        while let Some(&Member { actor, .. }) = self.members.get(index) {
            if !scene.is_there(actor) {
                self.remove_member_at(index);
                continue;
            }
            if let Some(condition) = scene.condition(actor) {
                self.counts.ready += usize::from(!condition.is_initializing);
                self.counts.fleeing += usize::from(condition.is_fleeing);
                self.counts.others += usize::from(!condition.is_fleeing);
            }
            index += 1;
        }
    }

    /// Counts for each target who fights it. The player does not count.
    fn update_attackers(&mut self, scene: &impl Scene) {
        let fought: Vec<_> = self
            .members()
            .filter(|&member| scene.is_there(member) && member != scene.player())
            .filter_map(|member| scene.target(member))
            .collect();
        for target in &mut self.targets {
            target.attackers = fought.iter().filter(|&&actor| actor == target.actor).count() as u16;
        }
    }

    /// Forgets targets that are out, or that left no trace for a long time.
    fn forget_targets(&mut self, moment: &mut Moment<'_, impl Scene>) {
        /// However far away somebody is, they can speak for the group.
        const ANYWHERE: f32 = 1_000_000.0;

        let mut index = 0;
        while let Some(target) = self.targets.get(index) {
            if !self.should_forget(target, moment.scene, moment.settings, moment.clock) {
                index += 1;
                continue;
            }
            let Target { actor, .. } = *target;
            let line = if target.is_observed() { Line::LostToNormal } else { Line::AlertToNormal };
            let target = Some(actor).filter(|&actor| moment.scene.is_there(actor));
            if self.targets.len() == 1 {
                let nearest_to = |actor| self.nearest_member(&moment.scene.place(actor), ANYWHERE, moment.scene);
                let speaker = target.and_then(nearest_to).or_else(|| nearest_to(moment.scene.player()));
                if let Some(speaker) = speaker {
                    moment.scene.say(line, speaker, target, &mut self.board);
                }
            }
            self.targets.swap_remove(index);
        }
    }

    fn should_forget(&self, target: &Target, scene: &impl Scene, settings: &SquadSettings, clock: Clock) -> bool {
        let &SquadSettings { ref knowledge, ref stealth, .. } = settings;
        let Target { actor, .. } = *target;
        if !scene.is_there(actor) {
            return true;
        }
        if target.is_lost() {
            let seconds = [target.lost_at, target.known.at, target.attacked.at, target.heard.at]
                .map(|at| at.elapsed(clock))
                .into_iter()
                .fold(f32::INFINITY, f32::min);
            let is_far = || {
                let place = scene.place(actor);
                self.member_near(&place, knowledge.far_forget_distance, Some(actor), scene).is_none()
            };
            if self.is_fleeing() && seconds > knowledge.fleeing_forget_time
                || seconds > knowledge.forget_time
                    && (target.attackers == 0 || seconds > knowledge.far_forget_time && is_far())
            {
                return true;
            }
        }
        let is_hidden = self.hunt.is_some() && target.stealth_points >= stealth.most_points;
        let got_away = || {
            scene.is_fleeing(actor)
                && scene.is_invulnerable(actor)
                && !self.members().any(|member| scene.is_there(member) && scene.is_loaded(member))
        };
        is_hidden || scene.is_out(actor) || got_away()
    }

    /// Lets members notice targets who are far from the player, and so do not look around.
    fn notice_from_afar(&mut self, moment: &mut Moment<'_, impl Scene>) {
        let is_far = |member: &ActorKey| moment.scene.is_there(*member) && !moment.scene.is_near(*member);
        let members: Vec<_> = self.members().filter(is_far).collect();
        for member in members {
            for target in self.targets().collect::<Vec<_>>() {
                if !moment.scene.is_there(target) {
                    continue;
                }
                let place = moment.scene.place(target).position;
                let awareness = if self.is_noticed_from_afar(member, target, moment) {
                    Awareness {
                        levels: OBVIOUS,
                        in_sight: true,
                        unobstructed: true,
                        visible_part: Some(crate::detection::BodyPart::Head),
                        unobstructed_place: place,
                        visible_place: place,
                        noticed_place: place,
                        ..Awareness::default()
                    }
                } else {
                    Awareness::default()
                };
                self.hear(member, target, &awareness, moment);
            }
        }
    }

    fn is_noticed_from_afar(&self, member: ActorKey, target: ActorKey, moment: &Moment<'_, impl Scene>) -> bool {
        let distance = moment.settings.times.low_distance;
        squared_distance(member, target, moment.scene) < distance * distance
    }

    /// The first active member who is nearer to a place than `radius`, apart from one.
    pub fn member_near(
        &self,
        place: &Place,
        radius: f32,
        except: Option<ActorKey>,
        scene: &impl Scene,
    ) -> Option<ActorKey> {
        self.members().find(|&member| {
            scene.is_there(member)
                && Some(member) != except
                && scene.is_active(member)
                && is_within(place, &scene.place(member), radius)
        })
    }

    /// The active member who is nearest to a place, if anybody is nearer than `radius`. The player does not count.
    pub fn nearest_member(&self, place: &Place, radius: f32, scene: &impl Scene) -> Option<ActorKey> {
        let members = self
            .members()
            .filter(|&member| scene.is_there(member) && member != scene.player() && scene.is_active(member));
        nearest(members, place, radius * radius, scene)
    }

    /// All active members who are nearer to a place than `radius`, apart from one and the dead. The nearest comes
    /// first. Each has the square of the distance beside them.
    pub fn members_near(
        &self,
        place: &Place,
        radius: f32,
        except: Option<ActorKey>,
        scene: &impl Scene,
    ) -> Vec<(ActorKey, f32)> {
        let mut near: Vec<_> = self
            .living_members(except, scene)
            .filter_map(|member| Some((member, place.distance_squared(&scene.place(member))?)))
            .filter(|&(_, distance)| distance < radius * radius)
            .collect();
        near.sort_by(|(_, one), (_, other)| one.total_cmp(other));
        near
    }

    /// The first target that is nearer to a place than `radius`.
    pub fn target_near(&self, place: &Place, radius: f32, only_known: bool, scene: &impl Scene) -> Option<ActorKey> {
        let targets = self.targets.iter().filter(|target| !only_known || target.is_known()).map(|target| target.actor);
        targets.filter(|&target| scene.is_there(target)).find(|&target| is_within(place, &scene.place(target), radius))
    }

    /// The target that is nearest to a place, apart from one. With `only_attacked` only those count whom a member
    /// fights.
    pub fn nearest_target(
        &self,
        place: &Place,
        except: Option<ActorKey>,
        only_attacked: bool,
        scene: &impl Scene,
    ) -> Option<ActorKey> {
        let targets = (self.targets.iter().filter(|target| !only_attacked || target.attackers != 0))
            .map(|target| target.actor)
            .filter(|&target| scene.is_there(target) && Some(target) != except);
        nearest(targets, place, f32::MAX, scene)
    }

    /// Any active member, apart from one.
    pub fn random_member(&self, except: Option<ActorKey>, scene: &impl Scene, random: &mut Random) -> Option<ActorKey> {
        let members: Vec<_> = self
            .members()
            .filter(|&member| scene.is_there(member) && Some(member) != except && scene.is_active(member))
            .collect();
        members.get(random.below(members.len() as u32) as usize).copied()
    }

    /// The first member who [is engaging](Scene::is_engaging) a target, apart from one.
    pub fn member_engaging(&self, target: ActorKey, except: Option<ActorKey>, scene: &impl Scene) -> Option<ActorKey> {
        self.living_members(except, scene).find(|&member| scene.is_engaging(member, target))
    }

    /// Whether a member aims at a position, within an angle in radians.
    pub fn is_aimed_at(&self, position: glam::Vec3, angle: f32, scene: &impl Scene) -> bool {
        self.living_members(None, scene).any(|member| scene.is_aiming_at(member, position, angle))
    }

    fn living_members<'a>(
        &'a self,
        except: Option<ActorKey>,
        scene: &'a impl Scene,
    ) -> impl Iterator<Item = ActorKey> + 'a {
        self.members().filter(move |&member| {
            scene.is_there(member) && scene.is_active(member) && !scene.is_dead(member) && Some(member) != except
        })
    }

    /// Where the group saw its targets last, if that was less than so many seconds ago, apart from one.
    pub fn seen_places(&self, seconds: f32, except: Option<ActorKey>, clock: Clock) -> Vec<glam::Vec3> {
        let targets = self.targets.iter().filter(|target| Some(target.actor) != except);
        targets.filter_map(|target| target.seen.place_within(seconds, clock)).map(|place| place.position).collect()
    }

    /// The highest [level](Target::level) of all targets.
    pub fn highest_level(&self) -> i16 {
        self.targets.iter().map(Target::level).fold(Levels::NONE, i16::max)
    }
}

/// The levels of somebody whom nobody could overlook.
const OBVIOUS: Levels = Levels { sight: 100, sound: 100 };

fn nearest(
    actors: impl Iterator<Item = ActorKey>,
    place: &Place,
    mut least: f32,
    scene: &impl Scene,
) -> Option<ActorKey> {
    let mut nearest = None;
    for actor in actors {
        if let Some(distance) = place.distance_squared(&scene.place(actor)).filter(|&distance| distance < least) {
            (nearest, least) = (Some(actor), distance);
        }
    }
    nearest
}

fn is_within(place: &Place, other: &Place, radius: f32) -> bool {
    place.distance_squared(other).is_some_and(|distance| distance < radius * radius)
}

/// The square of the distance between two people. It is as large as can be if they are not in the same space.
fn squared_distance(one: ActorKey, other: ActorKey, scene: &impl Scene) -> f32 {
    scene.place(one).distance_squared(&scene.place(other)).unwrap_or(f32::MAX)
}

fn is_later(time: TimeStamp, other: TimeStamp) -> bool {
    time != other && time.later(other) == time
}

/// The start of a timer, and its length. They are what a save has if the clock has not begun to run.
fn parts(timer: Timer) -> [f32; 2] {
    timer.saved(Clock::default())
}

/// The same timer, but over. It still says when it was started, as that is in saves.
fn due_at_once(timer: Timer) -> Timer {
    let [start, _] = parts(timer);
    Timer::from_saved([start, -1.0], Clock::default())
}

/// The same timer, but so long that it is over in so many seconds.
fn prolonged(timer: Timer, seconds: f32, clock: Clock) -> Timer {
    let [start, _] = parts(timer);
    let now = TimeStamp::now(clock).saved(Clock::default());
    Timer::from_saved([start, seconds + now - start], Clock::default())
}

/// How long ago a timer was started.
fn age(timer: Timer, clock: Clock) -> f32 {
    let [start, _] = timer.saved(clock);
    -start
}

/// How many seconds after a moment another one was.
fn seconds_between(one: TimeStamp, other: TimeStamp) -> f32 {
    let [one, other] = [one, other].map(|time| time.saved(Clock::default()));
    other - one
}
