//! Whom a fighter fights, and from which side they attack.
//!
//! A [`Selector`] says whom a fighter should fight. Everybody has one that takes the best target by a [score](ScoreSettings),
//! and packages and effects can add others that count more. [`Selectors`] has those of everybody, by [`SelectorKey`].
//!
//! Several people who attack somebody hand to hand share the [`Ring`] around them, and [`Rings`] has those of all
//! targets. [`Approach`] looks for a place in a ring.

mod ring;
mod save;
mod score;
mod search;

use bitflags::bitflags;
use f4_core::{random::Random, settings::settings};
use f4_world::{
    ActorKey,
    time::{Clock, Timer},
};
use slotmap::SlotMap;

pub use self::{
    ring::{Angle, Here, Ring, Rings, RingsSettings, Stand, StandKey},
    score::{
        DistanceScore, DoubtSettings, FocusSettings, MeritSettings, Noticed, OwnFacts, ScoreSettings, SharingSettings,
        ThreatScore, TurningLimits,
    },
    search::{
        Approach, ApproachSettings, ApproachState, AvoidedBall, Goal, Ground, Journey, Landing, Plan, TriangleId,
        Waiting, Walk,
    },
};
use super::{
    area::{Areas, Places},
    controller::{Fighter, Group, SelectorKey},
    events::{EventKind, Listener},
    group::{Scene, Squad},
};

settings! {
    /// How often a fighter thinks about whom to fight.
    pub struct SelectorTimes {
        /// Seconds until the next time.
        interval: f32 = Game("fCombatTargetSelectorUpdateTime", 1.0),
        /// Seconds after they chose somebody else.
        switched_interval: f32 = Game("fCombatTargetSelectorSwitchedUpdateTime", 3.0),
    }

    /// Whom nobody follows to somewhere else.
    pub struct ZoneSettings {
        /// Whether people stay out of some encounter zones when they choose a target.
        is_restricted: bool = Ini("bEncounterZoneTargetRestrict:Combat", true),
    }
}

settings! {
    /// What packages can let somebody attack.
    pub struct QuarrySettings {
        /// A thing has to be farther away than this.
        least_distance: f32 = Game("fCombatTargetRefValidMinDistance", 256.0),
    }
}

/// What a package wants a fighter to attack.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quarry {
    /// Somebody.
    Somebody(ActorKey),
    /// Something that does not live.
    Thing {
        /// The square of the distance from the fighter to the box around it.
        distance_squared: f32,
    },
}

impl Quarry {
    /// Whether a fighter of a group can attack it.
    pub fn is_valid(self, squad: &Squad, settings: &QuarrySettings) -> bool {
        match self {
            Self::Somebody(target) => squad.is_target(target),
            Self::Thing { distance_squared } => distance_squared > settings.least_distance * settings.least_distance,
        }
    }
}

/// All settings that selectors need.
#[derive(Clone, Copy, Debug, Default)]
pub struct SelectorSettings {
    /// How often they choose.
    pub times: SelectorTimes,
    /// Where nobody follows.
    pub zones: ZoneSettings,
    /// How good a target is.
    pub score: ScoreSettings,
}

/// What selectors have to know of people, beyond what a group does.
pub trait Opponents: Scene {
    /// What matters about a fighter who looks for a target.
    fn own_facts(&self, fighter: &Fighter) -> OwnFacts;
    /// Whether somebody may go to the encounter zone in which another one is.
    fn may_enter_zone_of(&self, actor: ActorKey, target: ActorKey) -> bool;
    /// Whether somebody is a child.
    fn is_child(&self, actor: ActorKey) -> bool;
    /// Whether somebody fights hand to hand.
    fn uses_melee(&self, actor: ActorKey) -> bool;
    /// Whether somebody rides or sits in something that moves.
    fn is_mounted(&self, actor: ActorKey) -> bool;
    /// The level of somebody.
    fn experience_level(&self, actor: ActorKey) -> u16;
    /// Whether nothing is between two people, wherever they look. It is asked for with normal priority, and may be the
    /// answer of a moment ago.
    fn has_clear_view(&self, actor: ActorKey, target: ActorKey) -> bool;
    /// When somebody noticed another one last. Nothing if they never looked.
    fn noticed(&self, actor: ActorKey, target: ActorKey) -> Option<Noticed>;
    /// How far somebody can strike another one.
    fn attack_range(&self, actor: ActorKey, target: ActorKey) -> f32;
    /// How much room two people take up together between their middles.
    fn extents(&self, actor: ActorKey, target: ActorKey) -> f32;
    /// Whether somebody could be at all in the room or the world where another one is.
    fn can_follow_to(&self, actor: ActorKey, target: ActorKey) -> bool;
}

/// Everything that a selector looks at.
#[derive(Debug)]
pub struct Choosing<'a, O> {
    /// Who looks for a target.
    pub fighter: &'a Fighter,
    /// Their group. Its [balance](Squad::balance) has to be that of this frame.
    pub squad: &'a Squad,
    /// Where people may go.
    pub areas: &'a Areas,
    /// Where people go.
    pub places: &'a Places,
    /// Everybody in the world.
    pub scene: &'a O,
    /// The settings.
    pub settings: &'a SelectorSettings,
    /// Now.
    pub clock: Clock,
}

bitflags! {
    /// Whether a selector is asked. Saves have the same bits.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Marks: u32 {
        /// It is asked for a target.
        const ACTIVE = 1;
        /// It has nothing to say any more.
        const DISABLED = 1 << 1;
    }
}

/// Says whom a fighter should fight.
#[derive(Clone, Debug, PartialEq)]
pub struct Selector {
    /// Whom it chose last.
    target: Option<ActorKey>,
    rank: u32,
    marks: Marks,
    /// How it chooses.
    kind: SelectorKind,
}

/// How a [`Selector`] chooses.
#[derive(Clone, Debug, PartialEq)]
pub enum SelectorKind {
    /// The best target of the group.
    Best {
        /// Runs until it thinks again.
        timer: Timer,
    },
    /// The same, but one of them counts for much more.
    Preferred {
        /// Runs until it thinks again.
        timer: Timer,
        /// The one that does.
        preferred: Option<ActorKey>,
    },
    /// Always the same one, as long as the group fights them.
    Fixed,
    /// Anyone.
    Random {
        /// Runs until it thinks again.
        timer: Timer,
        /// How likely it then takes somebody else, from 0 to 1.
        chance: f32,
        /// Seconds between two times.
        interval: f32,
    },
}

impl Selector {
    fn new(target: Option<ActorKey>, rank: u32, kind: SelectorKind) -> Self {
        Self { target, rank, marks: Marks::ACTIVE, kind }
    }

    /// One that takes the best target.
    pub fn best(rank: u32) -> Self {
        Self::new(None, rank, SelectorKind::Best { timer: Timer::STOPPED })
    }

    /// One that takes the best target, and that is somebody in particular if they can be found.
    pub fn preferring(target: ActorKey, rank: u32) -> Self {
        Self::new(None, rank, SelectorKind::Preferred { timer: Timer::STOPPED, preferred: Some(target) })
    }

    /// One that always takes the same target.
    pub fn fixed(target: ActorKey, rank: u32) -> Self {
        Self::new(Some(target), rank, SelectorKind::Fixed)
    }

    /// One that now and then takes any target. `chance` is from 0 to 1, and `interval` in seconds.
    pub fn random(rank: u32, chance: f32, interval: f32) -> Self {
        const LEAST_CHANCE: f32 = 0.01;
        const LEAST_INTERVAL: f32 = 0.03;

        let (chance, interval) = (chance.clamp(LEAST_CHANCE, 1.0), interval.max(LEAST_INTERVAL));
        Self::new(None, rank, SelectorKind::Random { timer: Timer::STOPPED, chance, interval })
    }

    /// The one with the highest rank is asked first.
    pub fn rank(&self) -> u32 {
        self.rank
    }

    /// How it chooses.
    pub fn kind(&self) -> &SelectorKind {
        &self.kind
    }

    /// Looks whether it still has something to say. That has to be done before the selectors of a fighter are asked.
    pub fn update(&mut self, squad: &Squad, scene: &impl Scene) {
        if self.marks.contains(Marks::DISABLED) || self.kind != SelectorKind::Fixed {
            return;
        }
        if !self.target.is_some_and(|target| squad.is_valid_target(target, scene)) {
            self.marks |= Marks::DISABLED;
        }
    }

    /// Whom the fighter should fight, if it knows somebody.
    pub fn select(&mut self, choosing: &Choosing<'_, impl Opponents>, random: &mut Random) -> Option<ActorKey> {
        if self.marks != Marks::ACTIVE {
            return None;
        }
        let Choosing { settings: SelectorSettings { times, .. }, clock, .. } = *choosing;
        let (timer, preferred) = match &mut self.kind {
            SelectorKind::Best { timer } => (timer, None),
            SelectorKind::Preferred { timer, preferred } => (timer, *preferred),
            SelectorKind::Fixed => return self.target,
            SelectorKind::Random { timer, chance, interval } => {
                if self.target.is_none() || timer.is_over(clock) {
                    let is_valid = self.target.is_some_and(|target| choosing.is_valid(target));
                    if !is_valid || random.unit() < *chance {
                        self.target = choosing.any_target(random).or(self.target);
                    }
                    *timer = Timer::start(*interval, clock);
                }
                return self.target;
            }
        };
        self.target = self.target.filter(|&target| choosing.is_valid(target));
        if self.target.is_none() || timer.is_over(clock) {
            let best = choosing.best_target(preferred);
            let seconds = if best == self.target { times.interval } else { times.switched_interval };
            *timer = Timer::start(seconds, clock);
            self.target = best;
        }
        self.target
    }

    /// Takes in that the fighter cannot come to somebody. If it is the one that was chosen, it is time to think again.
    pub fn hear_unreachable(&mut self, target: ActorKey) {
        if self.target != Some(target) {
            return;
        }
        match &mut self.kind {
            SelectorKind::Best { timer } | SelectorKind::Preferred { timer, .. } => *timer = Timer::STOPPED,
            SelectorKind::Fixed | SelectorKind::Random { .. } => {}
        }
    }
}

impl<O: Opponents> Choosing<'_, O> {
    /// Whether the fighter can fight somebody: the group does, and they do not have to go where they may not for it.
    /// Companions of the player never fight children.
    pub fn is_valid(&self, target: ActorKey) -> bool {
        let (actor, scene) = (self.fighter.actor, self.scene);
        let is_elsewhere = || scene.place(actor).space != scene.place(target).space;
        scene.is_there(target)
            && self.squad.is_valid_target(target, scene)
            && !(self.settings.zones.is_restricted && is_elsewhere() && !scene.may_enter_zone_of(actor, target))
            && !(scene.is_companion(actor) && scene.is_child(target))
    }

    /// One of the targets, or nobody if several tries find none that can be fought.
    fn any_target(&self, random: &mut Random) -> Option<ActorKey> {
        const MOST_TRIES: usize = 4;

        let targets = self.squad.known_targets();
        (0..targets.len().min(MOST_TRIES))
            .map(|_| random.integer_between(0, targets.len() as i32))
            .filter_map(|index| targets.get(usize::try_from(index).ok()?))
            .map(|target| target.actor)
            .find(|&target| self.is_valid(target))
    }

    /// The target with the highest score. The only one is taken whatever its score is.
    fn best_target(&self, preferred: Option<ActorKey>) -> Option<ActorKey> {
        let targets = self.squad.known_targets();
        if let [only] = targets {
            return Some(only.actor).filter(|&target| self.is_valid(target));
        }
        let own = self.scene.own_facts(self.fighter);
        let mut best = None;
        for target in targets {
            let Some(mut score) = self.score(target, &own) else { continue };
            if preferred == Some(target.actor) {
                score += self.settings.score.merits.preferred;
            }
            if best.is_none_or(|(_, highest)| score > highest) {
                best = Some((target.actor, score));
            }
        }
        best.map(|(target, _)| target)
    }
}

/// The selectors of all fighters.
#[derive(Clone, Debug, Default)]
pub struct Selectors {
    all: SlotMap<SelectorKey, Selector>,
}

impl Selectors {
    /// Adds one for a fighter.
    pub fn add(&mut self, fighter: &mut Fighter, selector: Selector) -> SelectorKey {
        let key = self.all.insert(selector);
        fighter.selectors.add(key);
        self.listen(key, fighter);
        key
    }

    /// Lets one that takes the best target hear [whom](Selector::hear_unreachable) the fighter cannot come to.
    fn listen(&self, selector: SelectorKey, fighter: &mut Fighter) {
        match self.get(selector).map(Selector::kind) {
            Some(SelectorKind::Best { .. } | SelectorKind::Preferred { .. }) => {
                fighter.listeners.listen(EventKind::UnreachableTarget, Listener::Selector(selector));
            }
            Some(SelectorKind::Fixed | SelectorKind::Random { .. }) | None => {}
        }
    }

    /// Lets the selectors of a fighter who comes out of a save hear of what happens again.
    pub fn finish_load(&self, fighter: &mut Fighter) {
        for selector in fighter.selectors.all().to_vec() {
            self.listen(selector, fighter);
        }
    }

    /// Takes one away from a fighter.
    pub fn remove(&mut self, fighter: &mut Fighter, selector: SelectorKey) -> Option<Selector> {
        fighter.selectors.remove(selector);
        fighter.listeners.leave(EventKind::UnreachableTarget, Listener::Selector(selector));
        self.all.remove(selector)
    }

    /// One of them.
    pub fn get(&self, selector: SelectorKey) -> Option<&Selector> {
        self.all.get(selector)
    }

    /// One of them, to change or to ask it.
    pub fn get_mut(&mut self, selector: SelectorKey) -> Option<&mut Selector> {
        self.all.get_mut(selector)
    }
}
