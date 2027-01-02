//! Covering fire: who asks for it, who gives it, and what is said about it.
//!
//! Somebody who leaves their cover, or has to get to some, makes a [`Request`] to their group. Everybody who could help
//! has a [score](CoveringSettings::score), and the best of them who can begin gets a [`CoveringFire`], which both hold
//! on to. Somebody who finds nobody can also cover themselves with their own shots.

use std::fmt;

use bitflags::bitflags;
use f4_core::{maths, random::Random, settings::settings};
use f4_formats::{Error, Result};
use f4_forms::FormId;
use f4_save::{Reader, Writer};
use f4_world::{
    ActorKey,
    time::{Clock, Timer},
};
use glam::Vec3;

use super::directions::gained_distance;
use crate::{
    combat::{
        board::{load_timer, save_timer},
        controller::{Class, Line, Things},
    },
    detection::cones,
};

/// What somebody does while others cover them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Maneuver {
    /// Nothing that one could say in a word.
    #[default]
    Any,
    /// They go nearer to the enemy.
    Advance,
    /// They go around the enemy.
    Flank,
    /// They go back.
    FallBack,
    /// They look for cover.
    TakeCover,
}

impl Maneuver {
    const ALL: [Self; 5] = [Self::Any, Self::Advance, Self::Flank, Self::FallBack, Self::TakeCover];

    /// What the one who covers them tells them to do.
    fn order(self) -> Option<Line> {
        match self {
            Self::Any => None,
            Self::Advance => Some(Line::OrderAdvance),
            Self::Flank => Some(Line::OrderFlank),
            Self::FallBack => Some(Line::OrderFallback),
            Self::TakeCover => Some(Line::OrderTakeCover),
        }
    }
}

bitflags! {
    /// More about covering fire. Saves have these numbers.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct CoverFlags: u32 {
        /// It has to begin at once, so whoever has to reload soon is of little use.
        const AT_ONCE = 1;
        /// The one who shoots has told the other one what to do.
        const WAS_ORDERED = 1 << 1;
        /// The one who wants it has asked for it aloud.
        const WAS_ASKED_ALOUD = 1 << 2;
        /// The one who wants it has asked for it, and not the one who shoots offered it.
        const WAS_ASKED = 1 << 3;
        /// The one who shoots has had the chance to say something.
        const IS_ANNOUNCED = 1 << 4;
        /// The one who asks does not say what they do meanwhile.
        const IS_SECRET = 1 << 30;
    }
}

settings! {
    /// Who can cover somebody, and how well.
    pub struct CoveringSettings {
        /// Who is farther away than this does not help.
        farthest: f32 = Game("fCombatCoverSuppressiveFireSuppressorDistance", 2560.0),
        /// Nor does somebody who sees the enemy from a side that differs by so many degrees.
        widest_angle: f32 = Game("fCombatCoverSuppressiveFireSuppressorAngle", 30.0),
        /// Their target has to be so near to the enemy whom one is afraid of.
        threat_distance: f32 = Game("fCombatSuppressiveFireThreatDistance", 256.0),
        /// Who is so far away has a score of 1 for that, and nearer ones have a higher score.
        distance: f32 = Game("fCombatSuppressiveFireScoreDistance", 1024.0),
        /// The highest score for the distance.
        best_distance: f32 = Game("fCombatSuppressiveFireScoreDistanceMax", 16.0),
        /// Who stands at so many degrees has a score of 1 for that, and a smaller angle has a higher one.
        angle: f32 = Game("fCombatSuppressiveFireScoreAngle", 30.0),
        /// The highest score for the angle.
        best_angle: f32 = Game("fCombatSuppressiveFireScoreAngleMax", 4.0),
        /// Who has to reload within so many seconds is not as good.
        reload_time: f32 = Game("fCombatSuppressiveFireReloadCheckTime", 1.5),
        /// Who shoots from behind cover and has to reload within so many seconds does not help.
        cover_reload_time: f32 = Game("fCombatSuppressiveFireReloadCheckCoverTime", 1.0),
        /// The factor for those who have to reload soon.
        reloading: f32 = Game("fCombatSuppressiveFireReloadScoreMult", 0.5),
        /// The same if it has to begin at once.
        reloading_at_once: f32 = Game("fCombatSuppressiveFireReloadImmediateScoreMult", 0.1),
        /// The factor for covering oneself.
        oneself: f32 = Game("fCombatSuppressiveFireScoreSelf", 0.05),
        /// Seconds between the first shot and the moment when the other one goes.
        wait_time: f32 = Game("fCombatSuppressiveFirePathingWaitTime", 0.5),
        /// How likely the one who shoots says what the other one should do.
        order_chance: f32 = Game("fCombatSuppressiveFireOrderChance", 0.5),
        /// The same for falling back.
        fall_back_chance: f32 = Game("fCombatSuppressiveFireOrderChanceFallback", 1.0),
        /// Who gets so much nearer to the enemy advances.
        advance_distance: f32 = Game("fCombatSuppressiveFireAdvanceDistance", 128.0),
        /// Who gets so much farther away falls back.
        fall_back_distance: f32 = Game("fCombatSuppressiveFireFallbackDistance", 384.0),
        /// The cone in degrees in which an enemy aims at somebody who can go around them.
        flank_cone: f32 = Game("fCombatCoverFlankTargetAimCone", 30.0),
        /// By how many degrees the enemy has to turn for the place where such a person goes.
        flank_angle: f32 = Game("fCombatCoverFlankTargetAimAngle", 30.0),
    }
}

/// Somebody who wants covering fire.
#[derive(Clone, Copy, Debug)]
pub struct Requester<'a> {
    /// Who it is.
    pub actor: ActorKey,
    /// Where they are.
    pub place: Vec3,
    /// The compass heading in which they aim.
    pub aim: f32,
    /// Whether they use cover.
    pub uses_cover: bool,
    /// Their target, if they have an idea where that is.
    pub target: Option<Suspected<'a>>,
}

/// An enemy, as somebody knows them.
#[derive(Clone, Copy)]
pub struct Suspected<'a> {
    /// Where the enemy is thought to be.
    pub place: Vec3,
    /// How far the enemy has to turn to aim at a place.
    pub turn_to: &'a dyn Fn(Vec3) -> f32,
}

impl fmt::Debug for Suspected<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Suspected").field("place", &self.place).finish_non_exhaustive()
    }
}

/// What somebody asks their group for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    /// Who asks.
    pub actor: ActorKey,
    /// Where they are.
    pub place: Vec3,
    /// What they are afraid of.
    pub threat: Vec3,
    /// The compass heading from there to them.
    pub heading: f32,
    /// What they will do.
    pub maneuver: Maneuver,
    /// More about it.
    pub flags: CoverFlags,
}

/// Somebody who could cover others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Supporter {
    /// Who it is.
    pub actor: ActorKey,
    /// Where they are.
    pub place: Vec3,
    /// Where their own target is.
    pub target: Vec3,
    /// In how many seconds they have to reload. 0 if they do it now.
    pub seconds_to_reload: f32,
    /// Whether they shoot from behind cover.
    pub attacks_from_cover: bool,
}

impl CoveringSettings {
    /// What somebody asks for who is afraid of a threat and wants to go somewhere.
    pub fn request(
        &self,
        requester: &Requester<'_>,
        threat: Vec3,
        destination: Option<Vec3>,
        flags: CoverFlags,
    ) -> Request {
        let Requester { actor, place, aim, .. } = *requester;
        // Who stands on the threat is taken to look at it.
        let behind = (aim - std::f32::consts::PI).rem_euclid(std::f32::consts::TAU);
        let heading = maths::heading(place - threat).unwrap_or(behind);
        let destination = destination.filter(|_| !flags.contains(CoverFlags::IS_SECRET));
        let maneuver = destination.map_or(Maneuver::Any, |destination| self.maneuver(requester, destination));
        Request { actor, place, threat, heading, maneuver, flags }
    }

    /// What somebody does who goes somewhere.
    fn maneuver(&self, requester: &Requester<'_>, destination: Vec3) -> Maneuver {
        let in_place = if requester.uses_cover { Maneuver::Any } else { Maneuver::TakeCover };
        let Some(target) = &requester.target else {
            return if requester.uses_cover { Maneuver::Advance } else { in_place };
        };
        let aims_at = |place: Vec3, cone: f32| cones::is_within((target.turn_to)(place), cone.to_radians());
        if aims_at(requester.place, self.flank_cone) && !aims_at(destination, self.flank_angle * 2.0) {
            return Maneuver::Flank;
        }
        let gained = gained_distance([requester.place, destination], target.place);
        if gained > self.fall_back_distance {
            Maneuver::FallBack
        } else if gained < -self.advance_distance {
            Maneuver::Advance
        } else {
            in_place
        }
    }

    /// How well somebody can cover the one who asks. 0 if they cannot.
    pub fn score(&self, request: &Request, supporter: &Supporter) -> f32 {
        let square = |number: f32| number * number;
        let distance_squared = (supporter.place - request.place).length_squared();
        let fights_threat = (supporter.target - request.threat).length_squared() < square(self.threat_distance);
        if distance_squared >= square(self.farthest) || !fights_threat {
            return 0.0;
        }
        // Who is in the very place of the threat sees it from no side.
        let Some(heading) = maths::heading(supporter.place - request.threat) else { return 0.0 };
        let angle = cones::turn(request.heading, heading).abs();
        let has_to_hide = supporter.attacks_from_cover && supporter.seconds_to_reload <= self.cover_reload_time;
        if angle >= self.widest_angle.to_radians() || has_to_hide {
            return 0.0;
        }
        let for_distance = (square(self.distance) / distance_squared).min(self.best_distance);
        let for_angle = (self.angle.to_radians() / angle).min(self.best_angle);
        let for_reloading = if supporter.seconds_to_reload >= self.reload_time {
            1.0
        } else if request.flags.contains(CoverFlags::AT_ONCE) {
            self.reloading_at_once
        } else {
            self.reloading
        };
        let for_others = if supporter.actor == request.actor { self.oneself } else { 1.0 };
        for_distance * for_angle * for_reloading * for_others
    }
}

/// Whether anybody could answer to a request: others in the group, or somebody themselves who listens to requests.
pub fn can_ask(group_size: usize, listens: bool) -> bool {
    group_size > 1 || listens
}

/// Lets those who offered to help begin, the one with the highest score first, until one of them does. An empty list
/// means that nobody can help.
pub fn find_supporter<K>(mut offers: Vec<(f32, ActorKey)>, begin: impl FnMut(ActorKey) -> Option<K>) -> Option<K> {
    sort_offers(&mut offers);
    offers.into_iter().map(|(_, actor)| actor).find_map(begin)
}

/// Sorts offers from the highest score to the lowest one.
///
/// Equal ones, such as two who are both near enough for the highest score there is, come in the order of the original,
/// whose way to sort mixes them up.
pub fn sort_offers(offers: &mut [(f32, ActorKey)]) {
    let Some(last) = offers.len().checked_sub(1).filter(|last| *last > 0) else { return };
    let pivot = offers[0].0;
    let (mut low, mut high) = (0, last);
    while low < high {
        while low < high && offers[high].0 < pivot {
            high -= 1;
        }
        while low < high && offers[low].0 >= pivot {
            low += 1;
        }
        offers.swap(low, high);
    }
    offers.swap(0, high);
    let (before, after) = offers.split_at_mut(high);
    sort_offers(before);
    sort_offers(&mut after[1..]);
}

/// Somebody shoots so that somebody else can move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoveringFire {
    /// Whom they shoot at, or where that one was.
    pub threat: Vec3,
    /// Who shoots, as long as they do.
    pub supporter: Option<ActorKey>,
    /// Who asked for it.
    pub requester: Option<ActorKey>,
    /// What that one does meanwhile.
    pub maneuver: Maneuver,
    /// More about it.
    pub flags: CoverFlags,
    /// How long that one still has to wait.
    pub wait: Timer,
}

impl CoveringFire {
    /// What saves have for it.
    pub fn class() -> Class {
        Class::named("CombatSuppressiveFireBehavior")
    }

    /// Covering fire that somebody gives to the one who asked for it. The [board](crate::combat::board) of the
    /// supporter has to know of it from now on. Until the first shot, the other one waits without an end.
    pub fn new(supporter: ActorKey, request: &Request, clock: Clock) -> Self {
        let mut flags = request.flags;
        flags.set(CoverFlags::AT_ONCE, flags.contains(CoverFlags::AT_ONCE) && supporter != request.actor);
        Self {
            threat: request.threat,
            supporter: Some(supporter),
            requester: Some(request.actor),
            maneuver: request.maneuver,
            flags,
            wait: Timer::start(f32::MAX, clock),
        }
    }

    /// Whether everybody still takes part. `holders` is how many hold on to it: one if somebody covers themselves, and
    /// two otherwise.
    pub fn is_going_on(&self, holders: usize) -> bool {
        let needed = if self.supporter == self.requester { 1 } else { 2 };
        self.supporter.is_some() && holders >= needed
    }

    /// Whether the one who asked for it does not have to wait any longer, which is also so if nobody covers them any
    /// more.
    ///
    /// `is_free_to_go` is asked about somebody who covers themselves. They are not while they begin to attack, or when
    /// they are gone.
    pub fn is_ready(&self, holders: usize, clock: Clock, is_free_to_go: impl FnOnce(ActorKey) -> bool) -> bool {
        let Some(supporter) = self.supporter.filter(|_| self.is_going_on(holders)) else { return true };
        self.wait.is_over(clock) && (self.requester != Some(supporter) || is_free_to_go(supporter))
    }

    /// Begins with the first shot. The other one waits a little, and can hear what they should do.
    ///
    /// `can_speak` says whether the supporter is still there and can say something now. `say` lets them say something to
    /// the other one, and gives whether they did.
    pub fn begin(
        &mut self,
        settings: &CoveringSettings,
        clock: Clock,
        can_speak: impl FnOnce(ActorKey) -> bool,
        random: &mut Random,
        say: impl FnOnce(ActorKey, Option<ActorKey>, Line) -> bool,
    ) {
        self.wait = Timer::start(settings.wait_time, clock);
        let Some(supporter) = self.supporter.filter(|supporter| can_speak(*supporter)) else { return };
        let Some(order) = self.maneuver.order() else { return };
        if self.supporter == self.requester || self.flags.contains(CoverFlags::IS_ANNOUNCED) {
            return;
        }
        if self.flags.contains(CoverFlags::WAS_ASKED) {
            say(supporter, self.requester, Line::ProvideSupport);
        } else {
            let chance = match self.maneuver {
                Maneuver::FallBack => settings.fall_back_chance,
                Maneuver::Any | Maneuver::Advance | Maneuver::Flank | Maneuver::TakeCover => settings.order_chance,
            };
            if random.unit() <= chance {
                self.flags.set(CoverFlags::WAS_ORDERED, say(supporter, self.requester, order));
            }
        }
        self.flags |= CoverFlags::IS_ANNOUNCED;
    }

    /// Lets the one who wants it ask for it. `can_speak` says whether they can say something now, and `say` lets them
    /// say something to the one who will shoot, and gives whether they did.
    pub fn ask(&mut self, can_speak: bool, say: impl FnOnce(Option<ActorKey>, Line) -> bool) {
        self.flags |= CoverFlags::WAS_ASKED;
        if self.supporter == self.requester || self.flags.contains(CoverFlags::WAS_ORDERED) || !can_speak {
            return;
        }
        let line = match self.maneuver {
            Maneuver::FallBack => Line::Fallback,
            Maneuver::Any | Maneuver::Advance | Maneuver::Flank | Maneuver::TakeCover => Line::RequestSupport,
        };
        self.flags.set(CoverFlags::WAS_ASKED_ALOUD, say(self.supporter, line));
    }

    /// Writes it in the way of the original.
    pub fn save(&self, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        self.threat.to_array().iter().for_each(|number| writer.bytes(number.to_le_bytes()));
        for actor in [self.supporter, self.requester] {
            writer.form(actor.map_or(FormId(0), |actor| things.id(actor.into())));
        }
        writer.bytes((self.maneuver as u32).to_le_bytes());
        writer.bytes(self.flags.bits().to_le_bytes());
        save_timer(self.wait, clock, writer);
    }

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(things: &dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<Self> {
        let threat = Vec3::from_array(reader.read()?);
        let [supporter, requester] = [reader.form()?, reader.form()?].map(|id| things.actor(id));
        let number: u32 = reader.read()?;
        let maneuver = Maneuver::ALL.into_iter().find(|it| *it as u32 == number).ok_or_else(|| Error::Invalid {
            // The reader of saves does not say where it is.
            position: 0,
            problem: format!("nobody does {number} under covering fire"),
        })?;
        let flags = CoverFlags::from_bits_retain(reader.read()?);
        Ok(Self { threat, supporter, requester, maneuver, flags, wait: load_timer(clock, reader)? })
    }
}

#[cfg(test)]
mod tests {
    use f4_world::time::Clock;
    use slotmap::KeyData;

    use super::*;

    fn actor(number: u64) -> ActorKey {
        KeyData::from_ffi(1 << 32 | number).into()
    }

    fn request(destination: Vec3, aims_at: Vec3) -> Request {
        let turn_to = |place: Vec3| (place - Vec3::Y * 1000.0).angle_between(aims_at - Vec3::Y * 1000.0);
        let target = Some(Suspected { place: Vec3::Y * 1000.0, turn_to: &turn_to });
        let requester = Requester { actor: actor(1), place: Vec3::ZERO, aim: 0.0, uses_cover: false, target };
        CoveringSettings::default().request(&requester, Vec3::Y * 1000.0, Some(destination), CoverFlags::empty())
    }

    #[test]
    fn where_somebody_goes_says_what_they_do() {
        let elsewhere = Vec3::new(1000.0, 1000.0, 0.0);
        assert_eq!(request(Vec3::Y * 200.0, elsewhere).maneuver, Maneuver::Advance);
        assert_eq!(request(Vec3::Y * -400.0, elsewhere).maneuver, Maneuver::FallBack);
        assert_eq!(request(Vec3::Y * 100.0, elsewhere).maneuver, Maneuver::TakeCover);
        // The enemy aims at them, and would have to turn by 45 degrees.
        assert_eq!(request(Vec3::X * 1000.0, Vec3::ZERO).maneuver, Maneuver::Flank);
    }

    #[test]
    fn others_help_better_than_oneself() {
        let request = request(Vec3::X, Vec3::ZERO);
        // As far from the one who asks as they are from the enemy, and right behind them.
        let supporter = Supporter {
            actor: actor(2),
            place: Vec3::Y * -1024.0,
            target: request.threat,
            seconds_to_reload: 5.0,
            attacks_from_cover: true,
        };
        let score = |supporter| CoveringSettings::default().score(&request, &supporter);
        assert_eq!(score(supporter), 4.0);
        assert_eq!(score(Supporter { seconds_to_reload: 1.2, ..supporter }), 2.0);
        assert_eq!(score(Supporter { seconds_to_reload: 0.9, ..supporter }), 0.0);
        assert_eq!(score(Supporter { actor: actor(1), ..supporter }), 0.2);
        assert_eq!(score(Supporter { target: Vec3::ZERO, ..supporter }), 0.0);
    }

    #[test]
    fn the_best_who_can_helps() {
        let offers = vec![(1.0, actor(1)), (5.0, actor(2)), (3.0, actor(3))];
        let mut asked = Vec::new();
        let found = find_supporter(offers, |who| {
            asked.push(who);
            (who != actor(2)).then_some(who)
        });
        assert_eq!((found, asked), (Some(actor(3)), vec![actor(2), actor(3)]));
    }

    #[test]
    fn one_waits_as_long_as_somebody_shoots() {
        let (settings, mut clock) = (CoveringSettings::default(), Clock::default());
        clock.advance(100.0);
        let mut fire = CoveringFire::new(actor(2), &request(Vec3::Y * 200.0, Vec3::X), clock);
        assert!(!fire.is_ready(2, clock, |_| true));
        let mut said = Vec::new();
        fire.ask(true, |_, line| {
            said.push(line);
            true
        });
        fire.begin(
            &settings,
            clock,
            |_| true,
            &mut Random::new(1),
            |_, _, line| {
                said.push(line);
                true
            },
        );
        assert_eq!(said, [Line::RequestSupport, Line::ProvideSupport]);
        assert!(!fire.is_ready(2, clock, |_| false));
        // The other one has stopped.
        assert!(fire.is_ready(1, clock, |_| false));
        clock.advance(0.5);
        assert!(fire.is_ready(2, clock, |_| false));
    }
}
