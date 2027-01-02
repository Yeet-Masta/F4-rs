//! The frame of a fighter: which part has its turn when, and what comes of a new target.

use bitflags::bitflags;
use f4_core::{name::Name, settings::settings};
use f4_forms::{Link, combat::CombatStyle};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp, Timer},
};
use glam::Vec3;

use super::{
    AimKey, AreaKey, FarSettings, Fighter, Line, LineSettings, SelectorKey, StanceStep, ViewKey, choice::highest,
};
use crate::{
    combat::{
        board::{FleeDoor, keys},
        events::{Event, Listener, tell},
        state::{
            CourageSettings, DamageSettings, Danger, DangerSettings, Place, ReachChange, Report, VisibilitySettings,
            Weighing,
        },
    },
    detection::Awareness,
};

/// The time in which a frame happens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    /// Now.
    pub clock: Clock,
    /// How long the last frame took, in seconds.
    pub seconds: f32,
}

/// All settings that the frame of a fight needs.
#[derive(Clone, Copy, Debug, Default)]
pub struct FightSettings {
    /// How well targets are seen.
    pub visibility: VisibilitySettings,
    /// How bold people are.
    pub courage: CourageSettings,
    /// How often they look for dangers.
    pub dangers: DangerSettings,
    /// Which attacks count as one that goes on.
    pub damage: DamageSettings,
    /// What they say.
    pub lines: LineSettings,
    /// What happens far from the player.
    pub far: FarSettings,
    /// How precisely their bodies turn to where they aim.
    pub turning: Turning,
    /// What they do about a weapon that they lost.
    pub disarming: Disarming,
}

settings! {
    /// How the body of a fighter turns to where they aim.
    pub struct Turning {
        /// The smallest angle that does not matter, in degrees.
        tolerance: f32 = Game("fCombatAngleTolerance", 1.0),
        /// How fast they turn.
        speed: f32 = Game("fCombatPathingNormalizedRotationSpeed", 2.25),
        /// How many times as fast as usual they begin to turn.
        acceleration: f32 = Game("fCombatPathingRotationAccelerationMult", 2.0),
        /// Who comes near the player turns to a target at once, if it is not farther away than this.
        near_target: f32 = Game("fCombatChangeProcessFaceTargetDistance", 256.0),
    }

    /// What a fighter does who lost their weapon.
    pub struct Disarming {
        /// Seconds until they look for another one.
        pause: f32 = Game("fCombatAcquireObjectDisarmedAcquireTime", 0.5),
    }
}

/// Whether a fighter can do anything at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is asked for by itself")]
pub struct Readiness {
    /// Whether the AI moves them.
    pub is_processed: bool,
    /// Whether they are in the world, or near enough to be looked at without that.
    pub is_present: bool,
    /// Whether they sit or sleep in something that is not for fights.
    pub is_seated: bool,
    /// Whether they are knocked out.
    pub is_knocked_out: bool,
    /// Whether they are paralyzed.
    pub is_paralyzed: bool,
    /// Whether they appear or disappear slowly at this moment.
    pub is_fading: bool,
    /// Whether they are in a scene that does not let them fight.
    pub is_held_by_scene: bool,
}

/// What the state of a fight has to know about the body of a fighter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Condition {
    /// Whether they are behind cover and do not look through their sights.
    pub is_behind_cover: bool,
    /// Whether they cannot do anything, as somebody who staggers.
    pub is_helpless: bool,
    /// Whether they have something better to do than to taunt: they talk, strike or cast a spell, or a package makes
    /// them ignore the fight.
    pub is_busy: bool,
}

/// What somebody found who looked for dangers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DangerReport {
    /// The dangers that come near soon.
    pub dangers: Vec<Danger>,
    /// How bad they are together.
    pub score: f32,
    /// Who shot or threw something that only just misses the fighter.
    pub near_misses: Vec<ActorKey>,
}

/// Where the body of a fighter has to turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookAt {
    /// What says where that is.
    pub aim: AimKey,
    /// The angles that do not matter, to the left and to the right, in radians.
    pub tolerance: [f32; 2],
    /// How fast they turn.
    pub speed: f32,
    /// How many times as fast as usual they begin to turn.
    pub acceleration: f32,
}

/// How precisely the body of a fighter turns to where they aim.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AimManner {
    /// It does not turn.
    Free,
    /// The arms reach so far to the left and to the right without it, in radians.
    Reach([f32; 2]),
    /// So many degrees do not matter for the race of the fighter.
    Race(f32),
}

/// Everything else that has a part in the fight of one fighter.
///
/// The methods stand in the order of the topics, and each topic belongs to a module of its own.
pub trait Parts {
    /// Whether the fighter can do anything at all.
    fn readiness(&self, fighter: &Fighter) -> Readiness;
    /// How the body of the fighter is.
    fn condition(&self, fighter: &Fighter) -> Condition;
    /// What the fighter has as the value of their confidence.
    fn confidence(&self, fighter: &Fighter) -> f32;
    /// Whether the fighter is on a way.
    fn is_pathing(&self, fighter: &Fighter) -> bool;
    /// Whether somebody is dead.
    fn is_dead(&self, actor: ActorKey) -> bool;
    /// Whether the fighter began a blow or a shot that has to be finished.
    fn is_attacking(&self, fighter: &Fighter) -> bool;
    /// Whether the fighter strikes with anything at this moment, and is in a loaded cell.
    fn is_striking(&self, fighter: &Fighter) -> bool;
    /// Whether the fighter is in a fight for others, and not only for themselves.
    fn is_in_active_combat(&self, fighter: &Fighter) -> bool;
    /// Whether the body of the fighter crouches.
    fn is_crouching(&self, fighter: &Fighter) -> bool;
    /// Lets the fighter stand still.
    fn stop_moving(&mut self, fighter: &mut Fighter);
    /// Lets the fighter begin with the way that was found for them.
    fn follow_path(&mut self, fighter: &mut Fighter);
    /// Does something to stand otherwise. Says whether the fighter can do it. Who leaves cover [stands](super::Stances::force)
    /// as they did behind it.
    fn change_stance(&mut self, fighter: &mut Fighter, step: StanceStep) -> bool;
    /// Turns the fighter to somewhere, or nowhere in particular.
    fn turn_to(&mut self, fighter: &Fighter, look_at: Option<LookAt>);
    /// Tells others that the fighter now fights, searches, or does neither.
    fn announce(&mut self, fighter: &Fighter, mood: Mood);
    /// Tells others that the fighter knows of the fight now, or forgot about it.
    fn announce_active(&mut self, fighter: &Fighter, is_active: bool);

    /// Lets the fighter say something, if it is time for it, and says whether they did. `interrupts` lets them say it
    /// also if they are talking.
    fn say(&mut self, fighter: &mut Fighter, line: Line, interrupts: bool, quiet_for: Option<f32>) -> bool;
    /// Whether the fighter should not say something yet, as they or their group did so just now. See
    /// [`Line::is_due`].
    fn is_quiet(&self, fighter: &Fighter, line: Line) -> bool;
    /// Lets the fighter be quiet for some seconds before they try again to say something.
    fn postpone(&mut self, fighter: &mut Fighter, line: Line, range: [f32; 2]);

    /// What the group knows of a target.
    fn report(&self, fighter: &Fighter, target: ActorKey) -> Report;
    /// What the fighter noticed of a target themselves. Nothing if they never looked.
    fn look(&mut self, fighter: &Fighter, target: ActorKey) -> Option<Awareness>;
    /// Whether the group ever noticed a target, or was attacked by it.
    fn was_observed(&self, fighter: &Fighter, target: ActorKey) -> bool;
    /// Whether the group searches for its targets.
    fn is_searching(&self, fighter: &Fighter) -> bool;
    /// How strong both sides are, and how aggressive the fighter is.
    fn weigh(&mut self, fighter: &Fighter) -> Weighing;
    /// Tells the group that the fighter attacks somebody now, or no longer.
    fn count_attacker(&mut self, fighter: &Fighter, target: ActorKey, attacks: bool);
    /// Tells the group that somebody attacked the fighter.
    fn tell_group_of_attack(&mut self, fighter: &Fighter, attacker: ActorKey);

    /// Whether there are any dangers in the world.
    fn has_dangers(&self) -> bool;
    /// When something about the dangers of the world changed last.
    fn dangers_changed_at(&self) -> TimeStamp;
    /// Looks for dangers near the fighter.
    fn find_dangers(&mut self, fighter: &Fighter) -> DangerReport;

    /// Prepares the choice of weapons at the beginning of a fight.
    fn prepare_weapons(&mut self, fighter: &mut Fighter);
    /// Chooses weapons, if it is time for it.
    fn update_weapons(&mut self, fighter: &mut Fighter);
    /// Lets weapons be chosen anew as soon as possible. With `has_new_style` everything about them is worked out again.
    fn renew_weapons(&mut self, fighter: &mut Fighter, has_new_style: bool);

    /// Walks through the trees.
    fn update_tree(&mut self, fighter: &mut Fighter);
    /// Breaks off everything in the trees, and begins anew unless the fighter [is paused](Fighter::is_paused).
    fn restart_tree(&mut self, fighter: &mut Fighter);
    /// Breaks off what goes on in one tree.
    fn abort_tree(&mut self, fighter: &mut Fighter, tree: Name);
    /// Breaks off everything that the fighter does, for good.
    fn end_tree(&mut self, fighter: &mut Fighter);

    /// Brings an area up to date, if it is time for it. Gives its rank, unless it does not count now.
    fn update_area(&mut self, fighter: &mut Fighter, area: AreaKey) -> Option<u32>;
    /// Lets a selector think about the targets, unless it does not count now. Gives its rank.
    fn update_selector(&mut self, fighter: &mut Fighter, selector: SelectorKey) -> u32;
    /// Whom a selector wants the fighter to fight.
    fn select(&mut self, fighter: &Fighter, selector: SelectorKey) -> Option<ActorKey>;
    /// Whether somebody still can be fought.
    fn is_valid_target(&self, fighter: &Fighter, target: ActorKey) -> bool;

    /// Brings where the fighter aims up to date, if it is time for it.
    fn update_aim(&mut self, fighter: &mut Fighter, aim: AimKey);
    /// The ranks of an aim: the one that it has in general, and the one at this moment. Nothing if it does not count.
    fn rank_aim(&self, aim: AimKey) -> Option<[u32; 2]>;
    /// Lets an aim know that there is another target.
    fn renew_aim(&mut self, fighter: &Fighter, aim: AimKey);
    /// Whether an aim was brought up to date in this frame.
    fn is_aim_new(&self, aim: AimKey, clock: Clock) -> bool;
    /// How precisely the body has to turn for an aim.
    fn aim_manner(&self, fighter: &Fighter, aim: AimKey) -> AimManner;
    /// Brings where the fighter looks up to date, unless it does not count now. Gives its rank.
    fn update_view(&mut self, fighter: &mut Fighter, view: ViewKey) -> Option<u32>;
    /// Lets the head of the fighter turn to where they have to look.
    fn hold_view(&mut self, fighter: &Fighter);

    /// Lets go of something that says where the fighter aims, as the fight is over.
    fn end_aim(&mut self, fighter: &Fighter, aim: AimKey);
    /// Lets go of something that says where they look.
    fn end_view(&mut self, fighter: &Fighter, view: ViewKey);
    /// Lets go of an area.
    fn end_area(&mut self, fighter: &Fighter, area: AreaKey);
    /// Lets go of something that chooses the target.
    fn end_selector(&mut self, fighter: &Fighter, selector: SelectorKey);

    /// Tells a part of the fighter what happened.
    fn hear(&mut self, fighter: &mut Fighter, listener: Listener, event: &Event);
}

/// What others see of a fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    /// Nobody fights.
    Calm,
    /// The fighter fights.
    Fighting,
    /// The fighter looks for somebody.
    Searching,
}

impl Readiness {
    /// Whether the fighter can do something.
    pub fn can_act(&self) -> bool {
        let Self { is_processed, is_present, is_seated, is_knocked_out, is_paralyzed, is_fading, is_held_by_scene } =
            *self;
        is_processed && is_present && !(is_seated || is_knocked_out || is_paralyzed || is_fading || is_held_by_scene)
    }
}

impl Fighter {
    /// Lets everything about a fight happen that belongs in one frame, for somebody near the player.
    ///
    /// The first time only prepares the fight.
    pub fn update(&mut self, parts: &mut impl Parts, settings: &FightSettings, tick: Tick) {
        if !self.can_update(parts) {
            return;
        }
        let was_begun = self.has_begun;
        self.begin(parts, settings, tick);
        self.update_state(parts, settings, tick);
        if self.must_stop || self.is_paused || !was_begun || self.state.is_initializing {
            return;
        }
        self.update_areas(parts, tick.clock);
        parts.update_weapons(self);
        parts.update_tree(self);
        for aim in self.aims.all().to_vec() {
            parts.update_aim(self, aim);
        }
        self.update_body_aim(parts, &settings.turning, tick.clock);
        self.update_views(parts);
        if self.stances.has_wish() {
            self.update_stance(parts);
        }
        self.last_target = self.target;
    }

    /// Does the same for somebody who is far from the player: less, and only once in a while.
    pub fn update_far(&mut self, parts: &mut impl Parts, settings: &FightSettings, tick: Tick) {
        if !self.can_update(parts) {
            return;
        }
        self.begin(parts, settings, tick);
        let Tick { clock, .. } = tick;
        let interval = settings.far.interval;
        if self.walk_seconds < 0.0 {
            self.far_timer = Timer::start(interval, clock);
            self.walk_seconds = 0.0;
        }
        if !self.far_timer.is_over(clock) {
            return;
        }
        if self.state.courage.is_due(clock) {
            self.compare_sides(parts, settings, clock);
        }
        self.update_areas(parts, clock);
        parts.update_tree(self);
        if parts.is_pathing(self) {
            let [start, length] = self.far_timer.saved(clock);
            self.walk_seconds = interval - (start + length);
        }
        self.far_timer = Timer::start(interval, clock);
    }

    fn can_update(&self, parts: &impl Parts) -> bool {
        !self.is_stopping && !self.is_inactive && parts.readiness(self).can_act()
    }

    /// Prepares the fight, if that was not done yet.
    fn begin(&mut self, parts: &mut impl Parts, settings: &FightSettings, tick: Tick) {
        if std::mem::replace(&mut self.has_begun, true) {
            return;
        }
        parts.prepare_weapons(self);
        self.update_state(parts, settings, tick);
        self.state.courage.begin(parts.confidence(self));
        self.state.is_initializing = false;
        parts.stop_moving(self);
        let Some(target) = self.target else { return };
        let report = parts.report(self, target);
        if parts.is_in_active_combat(self) {
            let line = if report.is_detected {
                Line::NormalToCombat
            } else if parts.was_observed(self, target) {
                Line::NormalToLost
            } else {
                Line::NormalToAlert
            };
            parts.say(self, line, true, None);
        }
        parts.announce(self, if report.is_detected { Mood::Fighting } else { Mood::Searching });
    }

    fn update_state(&mut self, parts: &mut impl Parts, settings: &FightSettings, tick: Tick) {
        let Tick { clock, seconds } = tick;
        let condition = parts.condition(self);
        if !condition.is_behind_cover {
            self.state.target.update_visibility(seconds, &settings.visibility);
        }
        if condition.is_helpless {
            self.state.past.was_helpless_at = TimeStamp::now(clock);
        }
        if self.state.courage.is_due(clock) {
            self.compare_sides(parts, settings, clock);
        }
        self.look_for_dangers(parts, settings, clock);

        let lines = &settings.lines;
        if !parts.is_quiet(self, Line::Taunt) {
            if parts.is_searching(self) || self.is_fleeing() || condition.is_helpless || condition.is_busy {
                parts.postpone(self, Line::Taunt, [lines.taunt_retry_min, lines.taunt_retry_max]);
            } else {
                parts.say(self, Line::Taunt, false, None);
            }
        }
    }

    fn compare_sides(&mut self, parts: &mut impl Parts, settings: &FightSettings, clock: Clock) {
        // Who runs away does not look back.
        let weighing = (!self.is_fleeing() || !parts.is_pathing(self)).then(|| parts.weigh(self));
        self.state.courage.weigh(weighing, &self.state.past, &settings.courage, clock);
    }

    fn look_for_dangers(&mut self, parts: &mut impl Parts, settings: &FightSettings, clock: Clock) {
        if !self.state.dangers.are_due(parts.dangers_changed_at(), &settings.dangers, clock) {
            return;
        }
        if parts.has_dangers() {
            let report = parts.find_dangers(self);
            if self.state.dangers.take_in(&report.dangers, report.score) {
                self.tell(&Event::NewThreat, parts, clock);
            }
            for attacker in report.near_misses {
                self.be_attacked(attacker, parts, settings, clock);
            }
        } else {
            self.state.dangers.near.clear();
        }
        self.state.dangers.finish(&settings.dangers, clock);
    }

    fn update_areas(&mut self, parts: &mut impl Parts, clock: Clock) {
        let ranks: Vec<_> =
            self.areas.all().to_vec().into_iter().map(|area| (area, parts.update_area(self, area))).collect();
        if self.areas.choose(|area| rank_in(&ranks, area)) {
            self.tell(&Event::AreaChanged(self.actor), parts, clock);
        }
    }

    fn update_views(&mut self, parts: &mut impl Parts) {
        /// Who looks at something with this rank or a higher one does not look elsewhere.
        const HIGH: u32 = 3;

        // The last one has its turn first here.
        let views = self.views.all().to_vec();
        let ranks: Vec<_> = views.into_iter().rev().map(|view| (view, parts.update_view(self, view))).collect();
        self.views.choose(|view| rank_in(&ranks, view));
        if self.views.best().and_then(|view| rank_in(&ranks, view)).is_some_and(|rank| rank >= HIGH) {
            parts.hold_view(self);
        }
    }

    /// Turns the body to where it has to aim.
    pub fn update_body_aim(&mut self, parts: &mut impl Parts, settings: &Turning, clock: Clock) {
        let previous = self.current_aim;
        self.choose_aim(parts);
        let has_news = self.current_aim.is_some_and(|aim| parts.is_aim_new(aim, clock));
        if previous == self.current_aim && !has_news {
            return;
        }
        let look_at = self.current_aim.and_then(|aim| {
            let tolerance = match parts.aim_manner(self, aim) {
                AimManner::Free => return None,
                AimManner::Reach(angles) => angles,
                AimManner::Race(degrees) => [degrees.max(settings.tolerance).to_radians(); 2],
            };
            Some(LookAt { aim, tolerance, speed: settings.speed, acceleration: settings.acceleration })
        });
        parts.turn_to(self, look_at);
    }

    fn choose_aim(&mut self, parts: &impl Parts) {
        self.aims.choose(|aim| parts.rank_aim(aim).map(|[rank, _]| rank));
        self.current_aim = highest(self.aims.all(), |aim| parts.rank_aim(aim).map(|[_, current]| current));
    }

    /// Takes one of their aims away.
    pub fn remove_aim(&mut self, aim: AimKey, parts: &mut impl Parts, settings: &Turning, clock: Clock) {
        if self.aims.remove(aim) || self.current_aim == Some(aim) {
            self.update_body_aim(parts, settings, clock);
        }
    }

    /// Chooses whom the fighter fights.
    pub fn update_target(&mut self, parts: &mut impl Parts, settings: &FightSettings, clock: Clock) {
        let keys = self.selectors.all().to_vec();
        let ranks: Vec<_> =
            keys.into_iter().map(|selector| (selector, Some(parts.update_selector(self, selector)))).collect();
        // What selectors are asked does not concern the others.
        let mut selectors = std::mem::take(&mut self.selectors);
        let target = selectors.first_with(|key| rank_in(&ranks, key).unwrap_or(0), |key| parts.select(self, key));
        self.selectors = selectors;
        if target != self.target && self.can_change_target(parts) {
            self.set_target(target, parts, settings, clock);
        }
    }

    /// Whether the fighter can turn to somebody else: not in the middle of an attack, unless that has lost its target.
    fn can_change_target(&self, parts: &impl Parts) -> bool {
        !parts.is_attacking(self) || !self.target.is_some_and(|target| parts.is_valid_target(self, target))
    }

    /// Turns to somebody else, or to nobody.
    pub fn set_target(
        &mut self,
        target: Option<ActorKey>,
        parts: &mut impl Parts,
        settings: &FightSettings,
        clock: Clock,
    ) {
        let previous = self.target;
        if target == previous {
            return;
        }
        if let Some(previous) = previous {
            parts.count_attacker(self, previous, false);
        }
        self.target = target;
        match (previous, target) {
            (Some(previous), None) if !parts.is_dead(self.actor) => {
                if parts.is_dead(previous) && !parts.is_searching(self) {
                    if parts.is_in_active_combat(self) {
                        parts.say(self, Line::CombatToNormal, false, None);
                    }
                    parts.announce(self, Mood::Calm);
                }
            }
            (_, Some(target)) => parts.count_attacker(self, target, true),
            (_, None) => {}
        }
        self.start_over(parts, settings, clock);
    }

    /// Forgets what they knew of the target, as it is another one.
    fn start_over(&mut self, parts: &mut impl Parts, settings: &FightSettings, clock: Clock) {
        self.state.target.forget();
        if let Some(target) = self.target
            && let Some(awareness) = parts.look(self, target)
        {
            self.notice(parts.report(self, target), &awareness, parts, clock);
        }
        parts.renew_weapons(self, false);
        for &aim in self.aims.all() {
            parts.renew_aim(self, aim);
        }
        self.update_body_aim(parts, &settings.turning, clock);
    }

    /// Takes in what the group and the fighter noticed of the target. If the group knows where it is, the fighter
    /// knows that there is a fight.
    pub fn notice(&mut self, report: Report, awareness: &Awareness, parts: &mut impl Parts, clock: Clock) {
        self.state.target.notice(report, awareness, clock);
        if report.is_known {
            self.set_inactive(false, parts);
        }
    }

    /// Lets the fighter forget that there is a fight, or remember it.
    pub fn set_inactive(&mut self, is_inactive: bool, parts: &mut impl Parts) {
        if self.is_inactive != is_inactive {
            self.is_inactive = is_inactive;
            parts.announce_active(self, !is_inactive);
        }
    }

    /// Ends the fight for now: the fighter does nothing until [`resume`](Self::resume).
    pub fn pause(&mut self, parts: &mut impl Parts) {
        self.is_paused = true;
        parts.restart_tree(self);
        self.update_stance(parts);
    }

    /// Goes on after [`pause`](Self::pause).
    pub fn resume(&mut self, parts: &mut impl Parts) {
        self.is_paused = false;
        parts.restart_tree(self);
    }

    /// Whether the fight has to end for the fighter: nobody is left to fight. A blow is finished first.
    pub fn should_stop(&mut self, parts: &impl Parts) -> bool {
        if self.must_stop {
            return true;
        }
        if self.target.is_some() {
            self.is_stopping = false;
            return false;
        }
        let is_striking = parts.is_striking(self);
        self.is_stopping |= is_striking;
        !is_striking
    }

    /// Notes that somebody came near to the player, or went away: `is_near` is how it is now. Their group has to know
    /// it too.
    ///
    /// Who comes near turns to a target at once that is not far away. Then this gives where the target is, as seen
    /// from the fighter.
    pub fn change_distance(
        &mut self,
        was_near: bool,
        is_near: bool,
        target: Option<Vec3>,
        parts: &mut impl Parts,
        settings: &Turning,
    ) -> Option<Vec3> {
        if !is_near {
            self.state.reach.forget_targets();
        }
        if !was_near && !is_near {
            return None;
        }
        parts.restart_tree(self);
        self.walk_seconds = -1.0;
        target.filter(|offset| {
            let has_direction = offset.x != 0.0 || offset.y != 0.0;
            is_near && has_direction && offset.length_squared() < settings.near_target * settings.near_target
        })
    }

    /// Notes that somebody attacked the fighter, and did no damage so far.
    pub fn be_attacked(&mut self, attacker: ActorKey, parts: &mut impl Parts, settings: &FightSettings, clock: Clock) {
        self.set_inactive(false, parts);
        self.state.past.be_attacked(0.0, &settings.damage, clock);
        parts.tell_group_of_attack(self, attacker);
    }

    /// Notes that somebody hit the fighter.
    pub fn be_hit(&mut self, attacker: ActorKey, parts: &mut impl Parts, settings: &FightSettings, clock: Clock) {
        self.be_attacked(attacker, parts, settings, clock);
        self.tell(&Event::Hit { attacker: Some(attacker), target: self.actor }, parts, clock);
    }

    /// Notes that the fighter began to shoot. Who searches for somebody says so, if they were quiet for a while.
    pub fn begin_shooting(&mut self, parts: &mut impl Parts, settings: &FightSettings, clock: Clock) {
        self.state.past.attacked_at = TimeStamp::now(clock);
        if parts.is_searching(self) {
            parts.say(self, Line::LostIdle, false, Some(settings.lines.lost_attack));
        }
    }

    /// Notes that the fighter shot, threw something or struck.
    pub fn attack(&mut self, event: &Event, parts: &mut impl Parts, clock: Clock) {
        self.state.past.attacked_at = TimeStamp::now(clock);
        self.tell(event, parts, clock);
    }

    /// Notes that the fighter went through a door that leads to another place. Who flees remembers it.
    pub fn use_door(&mut self, door: ReferenceKey, clock: Clock) {
        if self.is_fleeing() {
            self.board.set(keys::FLEE_DOOR, FleeDoor { door: Some(door), used_at: TimeStamp::now(clock) });
        }
    }

    /// Notes that the fighter lost their weapon.
    pub fn lose_weapon(&mut self, settings: &Disarming, clock: Clock) {
        self.board.set(keys::DISARMED, TimeStamp::now(clock));
        self.board.set(keys::ACQUIRE_OBJECT, Timer::start(settings.pause, clock));
    }

    /// Notes that the fighter cannot come so near to somebody, or to their target if nobody is named. With `grows` a
    /// larger distance that is known stays.
    pub fn cannot_reach(
        &mut self,
        actor: Option<ActorKey>,
        place: Place,
        distance: f32,
        grows: bool,
        parts: &mut impl Parts,
        clock: Clock,
    ) {
        let Some(actor) = actor.or(self.target) else { return };
        let reach = &mut self.state.reach;
        let change =
            if grows { reach.add(actor, place, distance, clock) } else { reach.set(actor, place, distance, clock) };
        if change == ReachChange::Added {
            self.tell(&Event::UnreachableTarget { attacker: self.actor, target: actor }, parts, clock);
        }
        if change != ReachChange::None && self.target == Some(actor) {
            parts.renew_weapons(self, false);
        }
    }

    /// Takes in the way in which the fighter fights now. Flanking and charging people move in their own way when they
    /// are close to a target.
    pub fn change_style(&mut self, style: Link<CombatStyle>, traits: StyleTraits, parts: &mut impl Parts) {
        let previous = self.style.replace((style, traits));
        if previous.is_some_and(|(known, _)| known == style) {
            return;
        }
        parts.renew_weapons(self, true);
        let before = previous.map_or(StyleTraits::empty(), |(_, traits)| traits);
        let begins = |it| traits.contains(it) && !before.contains(it);
        let close = Name::new("CloseMovement");
        let replaced = if begins(StyleTraits::FLANKS) {
            self.set_own_tree(close, Name::new("FlankingMovement"))
        } else if begins(StyleTraits::CHARGES) {
            self.set_own_tree(close, Name::new("ChargingMovement"))
        } else if begins(StyleTraits::DUELS) && previous.is_some() {
            self.forget_own_tree(close)
        } else {
            None
        };
        if let Some(tree) = replaced {
            parts.abort_tree(self, tree);
        }
    }

    /// Ends the fight for good. The caller takes the fighter out of their group.
    pub fn end(mut self, parts: &mut impl Parts) {
        if let Some(target) = self.target {
            parts.count_attacker(&self, target, false);
        }
        parts.end_tree(&mut self);
        self.update_stance(parts);
        self.aims.all().iter().for_each(|&aim| parts.end_aim(&self, aim));
        self.views.all().iter().for_each(|&view| parts.end_view(&self, view));
        self.areas.all().iter().for_each(|&area| parts.end_area(&self, area));
        self.selectors.all().iter().for_each(|&selector| parts.end_selector(&self, selector));
        parts.turn_to(&self, None);
    }

    /// Tries to stand in another way. Says whether that worked. If it does not, each frame tries again.
    pub fn stand(&mut self, stance: super::Stance, parts: &mut impl Parts) -> bool {
        self.stances.wanted = stance;
        self.update_stance(parts)
    }

    /// Does whatever is needed to stand as they want. Says whether it worked.
    pub(super) fn update_stance(&mut self, parts: &mut impl Parts) -> bool {
        if !self.stances.begin() {
            return true;
        }
        if self.stances.wanted == super::Stance::Any {
            self.stances.wanted = super::Stance::Normal;
        }
        let mut has_worked = true;
        if self.stances.has_wish() {
            if self.stances.is_idle() {
                has_worked = parts.change_stance(self, StanceStep::StopIdle);
            }
            if self.stances.is_in_cover() {
                // Coming out of cover may want to stand in some way, but this wish was first.
                let wanted = self.stances.wanted;
                parts.change_stance(self, StanceStep::LeaveCover);
                self.stances.wanted = wanted;
            }
            if self.stances.needs_toggle(parts.is_crouching(self)) {
                has_worked = parts.change_stance(self, StanceStep::ToggleCrouch);
            }
        }
        self.stances.finish(has_worked);
        has_worked
    }

    /// Tells everybody who listens that something happened. Says whether anybody did.
    pub fn tell(&mut self, event: &Event, parts: &mut impl Parts, clock: Clock) -> bool {
        tell(
            self,
            event.kind(),
            |fighter| &fighter.listeners,
            |fighter, listener| match listener {
                Listener::Fighter => fighter.hear(event, parts, clock),
                _ => parts.hear(fighter, listener, event),
            },
        )
    }
}

bitflags! {
    /// What about a [`CombatStyle`] decides how somebody moves close to a target. These are some of its
    /// [`flags`](CombatStyle::flags).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct StyleTraits: u32 {
        /// They circle around it.
        const DUELS = 1;
        /// They come from the side.
        const FLANKS = 1 << 1;
        /// They run at it.
        const CHARGES = 1 << 3;
    }
}

impl From<&CombatStyle> for StyleTraits {
    fn from(style: &CombatStyle) -> Self {
        Self::from_bits_truncate(style.flags)
    }
}

fn rank_in<K: PartialEq, R: Copy>(ranks: &[(K, Option<R>)], key: K) -> Option<R> {
    ranks.iter().find(|(known, _)| *known == key).and_then(|&(_, rank)| rank)
}
