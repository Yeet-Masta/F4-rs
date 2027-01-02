//! Positions that somebody has to hold in a fight.
//!
//! A package can name three: where the fighter stays whatever happens, where they would rather be, and where they stay
//! until the fight begins. The last one that is left counts. Whoever gives one up tells the rest of their group, who then
//! give up the same one.

use f4_core::{
    maths::{AngleOrder, Sphere, rotation},
    settings::settings,
};
use f4_forms::placed::ShapeKind;
use f4_world::{
    ReferenceKey,
    time::{Clock, TimeStamp, Timer},
};
use glam::Vec3;

use super::{Area, AreaNews, AreaSettings, Bounds, Follow, Grounds, Kind};
use crate::{
    combat::{
        board::keys,
        controller::Fighter,
        events::HoldArea,
        formulas::mix,
        group::Target,
        shapes::{OrientedBox, Solid},
        state::Place,
    },
    packages::places::{self, Surroundings},
};

settings! {
    /// How large positions are that somebody holds, and when they are given up.
    pub struct HoldSettings {
        /// Seconds between two updates.
        interval: f32 = Game("fCombatAreaHoldPositionUpdateTime", 0.5),
        /// They reach at least so far.
        least_radius: f32 = Game("fCombatAreaHoldPositionMinimumRadius", 256.0),
        /// A box reaches at least so far up and down.
        least_height: f32 = Game("fCombatAreaHoldPositionMinimumHeight", 128.0),
        /// Somebody without a gun gives a position up if a target outside can strike so much farther than they can.
        reach_buffer: f32 = Game("fCombatAreaHoldPositionAttackRangeBufferDistance", 128.0),
        /// With less than this part of their health, a fighter soon gives up where they would rather be.
        health: f32 = Game("fCombatAreaHoldPreferredPositionInvalidateHealthPercent", 0.75),
        /// After so many seconds.
        health_time: f32 = Game("fCombatAreaHoldPreferredPositionInvalidateHealthPercentTime", 5.0),
        /// After so many seconds if they see the target, but cannot harm them from there.
        unobstructed_time: f32 = Game("fCombatAreaHoldPreferredPositionInvalidateUnobstructedTime", 15.0),
        /// Who had a trace of the target less than so many seconds ago still suspects them.
        suspected_limit: f32 = Game("fCombatAreaHoldPreferredPositionInvalidateSuspectedThreshold", 15.0),
        /// After so many seconds if they suspect the target.
        suspected_time: f32 = Game("fCombatAreaHoldPreferredPositionInvalidateSuspectedTime", 60.0),
        /// After so many seconds if the target is much too far away.
        min_range_time: f32 = Game("fCombatAreaHoldPreferredPositionInvalidateAttackRangeMin", 5.0),
        /// After so many seconds if the target is only just too far away.
        max_range_time: f32 = Game("fCombatAreaHoldPreferredPositionInvalidateAttackRangeMax", 30.0),
        /// After so many seconds in all other cases.
        time: f32 = Game("fCombatAreaHoldPreferredPositionInvalidateTime", 120.0),
        /// If the time becomes shorter, there are still so many seconds left.
        buffer_time: f32 = Game("fCombatAreaHoldPreferredPositionInvalidateBufferTime", 3.0),
    }
}

/// Positions that somebody holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Hold {
    /// What the one that counts goes with.
    pub(super) follow: Follow,
    /// All of them, the narrowest last.
    pub(super) areas: Vec<HeldArea>,
    /// The place of the one that counts in the list. Nothing if there never was one.
    pub(super) active: Option<usize>,
    pub(super) patience: Patience,
}

/// A position that somebody holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldArea {
    /// What it is held for.
    pub purpose: HoldArea,
    /// Where it is.
    pub bounds: Bounds,
    /// What is in its middle, if that is not just a position.
    pub reference: Option<ReferenceKey>,
}

/// How long the fighter still stays where they would rather be. The time can change while it runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Patience {
    /// Since when.
    pub(super) since: TimeStamp,
    /// For how many seconds. It is below everything else while the fighter has no reason to leave.
    pub(super) seconds: f32,
}

/// What matters for the positions that somebody holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoldFacts {
    /// Where the target is, if there is one.
    pub target: Option<Place>,
    /// How far the target can strike, whoever it is.
    pub target_range: f32,
    /// How far the fighter can strike the target.
    pub own_range: f32,
    /// How far the weapons of the fighter reach that are for attacks.
    pub offensive_range: f32,
    /// How far all of their weapons reach.
    pub max_range: f32,
    /// How far away the fighter notices somebody.
    pub detection_range: f32,
    /// The part of their health that the fighter has left.
    pub health: f32,
    /// Whether the group searches for its targets.
    pub is_searching: bool,
}

impl HeldArea {
    /// The position that a package names, if it is anywhere. A trigger keeps its shape, and all others become a ball.
    pub fn new(
        purpose: HoldArea,
        area: &places::Area,
        world: &impl Surroundings,
        settings: &HoldSettings,
    ) -> Option<Self> {
        let reference = area.reference();
        let least = Vec3::new(settings.least_radius, settings.least_radius, settings.least_height);
        let trigger = reference.and_then(|it| world.presence(it)).and_then(|it| Some((it, it.shape?)));
        let bounds = if let Some((presence, shape)) = trigger {
            let center = presence.position;
            let solid = match shape.kind {
                ShapeKind::Box => Some(Solid::Box(OrientedBox {
                    axes: rotation::from_angles(AngleOrder::Xyz, presence.angle).to_cols_array_2d().map(Vec3::from),
                    center,
                    half_size: shape.size.max(least),
                })),
                ShapeKind::Sphere => Some(Solid::Ball(Sphere { center, radius: shape.size.x.max(least.x) })),
                ShapeKind::Plane | ShapeKind::Line | ShapeKind::Ellipsoid => None,
            };
            Bounds { shape: solid.map(Into::into), space: presence.space }
        } else {
            let spot = area.spot(world)?;
            let place = Place { position: spot.position, space: spot.space };
            Bounds::around(place, area.radius(world).max(least.x))
        };
        bounds.space.is_some().then_some(Self { purpose, bounds, reference })
    }
}

impl Patience {
    const ENDLESS: Self = Self { since: TimeStamp::NEVER, seconds: f32::MIN };

    fn is_endless(self) -> bool {
        self.seconds <= f32::MIN
    }

    /// Takes in how many seconds the fighter would wait now, and says whether they still do.
    fn go_on(&mut self, seconds: Option<f32>, settings: &HoldSettings, clock: Clock) -> bool {
        let Some(mut seconds) = seconds.filter(|&seconds| seconds >= 0.0) else {
            *self = Self::ENDLESS;
            return true;
        };
        if self.is_endless() {
            *self = Self { since: TimeStamp::now(clock), seconds };
            return true;
        }
        if seconds < self.seconds {
            let least = self.since.elapsed(clock) + settings.buffer_time;
            seconds = seconds.max(least).min(self.seconds);
        }
        self.seconds = seconds;
        self.since.elapsed(clock) < self.seconds
    }
}

impl Hold {
    pub(super) const fn nothing() -> Self {
        let follow = Follow { reference: None, timer: Timer::STOPPED };
        Self { follow, areas: Vec::new(), active: None, patience: Patience::ENDLESS }
    }

    /// The one that counts.
    pub fn current(&self) -> Option<&HeldArea> {
        self.areas.get(self.active?)
    }
}

impl Area {
    /// Positions to hold, or nothing if there are none. Around the player, one holds them because of a command.
    ///
    /// `lost` are the references of areas that the group held until the fight began.
    pub fn hold(
        areas: [Option<HeldArea>; 3],
        lost: &[ReferenceKey],
        player: ReferenceKey,
        clock: Clock,
    ) -> Option<Self> {
        let is_command = areas[0].is_some_and(|area| area.reference == Some(player));
        let areas: Vec<_> = areas.into_iter().flatten().collect();
        let is_lost = |area: &HeldArea| {
            area.purpose == HoldArea::UntilEngaged && area.reference.is_some_and(|it| lost.contains(&it))
        };
        let active = areas.iter().rposition(|area| !is_lost(area));
        if areas.is_empty() {
            return None;
        }
        let nowhere = Bounds { shape: None, space: None };
        let mut this = Self {
            rank: if is_command { Self::COMMAND } else { Self::HIGH },
            timer: Timer::start(Follow::INTERVAL, clock),
            ..Self::new(nowhere, Kind::Hold(Hold { areas, ..Hold::nothing() }))
        };
        this.change_held(active, &mut Vec::new());
        Some(this)
    }

    fn held(&self) -> Option<&HeldArea> {
        match &self.kind {
            Kind::Hold(hold) if self.is_enabled => hold.current(),
            Kind::Hold(_) | Kind::Fixed | Kind::Around(_) | Kind::Standard(_) => None,
        }
    }

    /// Lets another one of the positions count, or none.
    fn change_held(&mut self, index: Option<usize>, news: &mut Vec<AreaNews>) {
        let Kind::Hold(hold) = &mut self.kind else { return };
        let Some((index, held)) = index.and_then(|index| Some((index, *hold.areas.get(index)?))) else {
            self.is_enabled = false;
            return;
        };
        if hold.active == Some(index) {
            return;
        }
        hold.follow.reference = held.reference;
        hold.active = Some(index);
        hold.patience = Patience::ENDLESS;
        self.bounds = held.bounds;
        news.push(AreaNews::Moved);
    }

    /// Goes back to the next wider position.
    fn widen(&mut self, news: &mut Vec<AreaNews>) {
        let Kind::Hold(Hold { active, .. }) = self.kind else { return };
        self.change_held(active.and_then(|index| index.checked_sub(1)), news);
    }

    /// Gives up the position that counts, which the group has to hear of. A position that somebody holds whatever happens
    /// is only their own matter.
    fn give_up(&mut self, news: &mut Vec<AreaNews>) {
        let Some(&HeldArea { purpose, reference, .. }) = self.held() else { return };
        self.widen(news);
        if purpose != HoldArea::Hold {
            news.push(AreaNews::GivenUp { area: reference, purpose });
        }
    }

    pub(super) fn update_hold(
        &mut self,
        fighter: &Fighter,
        target: Option<&Target>,
        grounds: &impl Grounds,
        settings: &AreaSettings,
        news: &mut Vec<AreaNews>,
        clock: Clock,
    ) {
        let Kind::Hold(hold) = &mut self.kind else { return };
        let is_there = hold.follow.update(&mut self.bounds, fighter.actor, grounds, news, clock);
        self.is_enabled &= is_there;
        if self.rank < Self::COMMAND {
            if fighter.is_fleeing() {
                self.is_enabled = false;
            }
            let facts = grounds.hold_facts(fighter);
            while self.held().is_some() && !self.can_be_held(fighter, target, &facts, settings, clock) {
                self.give_up(news);
            }
        }
        self.timer = Timer::start(settings.hold.interval, clock);
    }

    /// Whether the fighter can still hold the position that counts.
    fn can_be_held(
        &mut self,
        fighter: &Fighter,
        target: Option<&Target>,
        facts: &HoldFacts,
        settings: &AreaSettings,
        clock: Clock,
    ) -> bool {
        let Some(purpose) = self.held().map(|held| held.purpose) else { return false };
        let is_outranged = purpose != HoldArea::UntilEngaged
            && settings.ranged.distance > facts.offensive_range
            && facts.target.is_some_and(|place| self.is_out_of_reach(fighter, &place))
            && facts.target_range > settings.hold.reach_buffer + facts.offensive_range;
        if is_outranged {
            return false;
        }
        match purpose {
            HoldArea::Hold => true,
            HoldArea::UntilEngaged => {
                fighter.state.past.was_attacked_at == TimeStamp::NEVER && !fighter.state.target.is_unobstructed
            }
            HoldArea::Preferred => {
                let seconds = self.seconds_to_wait(fighter, target, facts, &settings.hold, clock);
                let Kind::Hold(hold) = &mut self.kind else { return false };
                hold.patience.go_on(seconds, &settings.hold, clock)
            }
        }
    }

    /// Whether the target is outside of the area, or the fighter cannot come to them.
    fn is_out_of_reach(&self, fighter: &Fighter, place: &Place) -> bool {
        !self.bounds.contains(place, 0.0)
            || fighter.target().is_some_and(|target| fighter.state.reach.distance(target) > 0.0)
    }

    /// For how long the fighter stays where they would rather be, if there is a reason to leave at all: a target that
    /// attacked, and that they cannot do anything about from here.
    fn seconds_to_wait(
        &self,
        fighter: &Fighter,
        target: Option<&Target>,
        facts: &HoldFacts,
        settings: &HoldSettings,
        clock: Clock,
    ) -> Option<f32> {
        let target = target.filter(|target| target.attacked.is_any())?;
        let distance = self.bounds.distance(facts.target?.position);
        let reach = facts.max_range.min(facts.detection_range).min(facts.own_range);
        let sight = &fighter.state.target;
        let had_chance = sight.seen_at.later(fighter.board.value(keys::ATTACK_LOCATION_FAILED)) == sight.seen_at;
        if distance <= reach && !facts.is_searching && target.is_known() && had_chance {
            return None;
        }

        let is_suspected = target.seconds_since_suspected(clock) < settings.suspected_limit;
        let seconds = if facts.health < settings.health {
            settings.health_time
        } else if !sight.is_obstructed {
            settings.unobstructed_time
        } else if is_suspected {
            settings.suspected_time
        } else {
            settings.time
        };
        if distance > facts.own_range && is_suspected {
            let part = facts.own_range / distance;
            return Some(seconds.min(mix(settings.min_range_time, settings.max_range_time, part)));
        }
        Some(seconds)
    }

    /// Takes in that somebody of the group or a target died at a position. Who waited there for the fight to begin does
    /// so no longer.
    #[must_use]
    pub fn hear_death(&mut self, at: Vec3) -> Vec<AreaNews> {
        let mut news = Vec::new();
        let waits = self.held().is_some_and(|held| held.purpose == HoldArea::UntilEngaged);
        if waits && self.bounds.contains_position(at, 0.0) {
            self.give_up(&mut news);
        }
        news
    }

    /// Takes in that the group became one with another, which has lost areas.
    #[must_use]
    pub fn hear_merge(&mut self, lost: &[ReferenceKey]) -> Vec<AreaNews> {
        let mut news = Vec::new();
        let is_lost = self.held().is_some_and(|held| {
            held.purpose == HoldArea::UntilEngaged && held.reference.is_some_and(|area| lost.contains(&area))
        });
        if is_lost {
            self.widen(&mut news);
        }
        news
    }

    /// Takes in that somebody else of the group gave up an area. Where somebody would rather be, they only leave too if
    /// they have a reason of their own.
    #[must_use]
    pub fn hear_given_up(&mut self, area: Option<ReferenceKey>, purpose: HoldArea) -> Vec<AreaNews> {
        let mut news = Vec::new();
        let is_same = self.held().is_some_and(|held| held.purpose == purpose && held.reference == area);
        let is_patient =
            purpose == HoldArea::Preferred && matches!(&self.kind, Kind::Hold(hold) if hold.patience.is_endless());
        if is_same && !is_patient {
            self.widen(&mut news);
        }
        news
    }
}

#[cfg(test)]
mod tests {
    use slotmap::KeyData;

    use super::{Area, AreaNews, Bounds, Clock, HeldArea, HoldArea, HoldSettings, Patience, Place, ReferenceKey, Vec3};

    fn reference(number: u64) -> ReferenceKey {
        KeyData::from_ffi((1 << 32) | number).into()
    }

    fn held(purpose: HoldArea, number: u64) -> Option<HeldArea> {
        let place = Place { position: Vec3::X * number as f32 * 100.0, space: None };
        Some(HeldArea { purpose, bounds: Bounds::around(place, 10.0), reference: Some(reference(number)) })
    }

    fn all() -> [Option<HeldArea>; 3] {
        [held(HoldArea::Hold, 1), held(HoldArea::Preferred, 2), held(HoldArea::UntilEngaged, 3)]
    }

    fn current(area: &Area) -> Option<HoldArea> {
        area.held().map(|held| held.purpose)
    }

    #[test]
    fn the_narrowest_position_counts_until_somebody_dies_there() {
        let mut area = Area::hold(all(), &[], reference(9), Clock::default()).unwrap();
        assert_eq!((area.rank, current(&area)), (3, Some(HoldArea::UntilEngaged)));
        assert_eq!(area.hear_death(Vec3::X * 100.0), []);
        let news = area.hear_death(Vec3::X * 305.0);
        let given_up = AreaNews::GivenUp { area: Some(reference(3)), purpose: HoldArea::UntilEngaged };
        assert_eq!(news, [AreaNews::Moved, given_up]);
        assert_eq!(current(&area), Some(HoldArea::Preferred));
        assert_eq!(area.bounds.place().position, Vec3::X * 200.0);
    }

    #[test]
    fn what_the_group_lost_does_not_count() {
        let area = Area::hold(all(), &[reference(3)], reference(9), Clock::default()).unwrap();
        assert_eq!(current(&area), Some(HoldArea::Preferred));
        let only = [None, None, held(HoldArea::UntilEngaged, 3)];
        let area = Area::hold(only, &[reference(3)], reference(9), Clock::default()).unwrap();
        assert_eq!((area.is_enabled, current(&area)), (false, None));
        assert!(Area::hold([None; 3], &[], reference(9), Clock::default()).is_none());
    }

    #[test]
    fn a_command_of_the_player_ranks_higher() {
        let area = Area::hold(all(), &[], reference(1), Clock::default()).unwrap();
        assert_eq!(area.rank, 5);
    }

    #[test]
    fn others_give_up_the_same_position() {
        let mut area = Area::hold(all(), &[], reference(9), Clock::default()).unwrap();
        assert_eq!(area.hear_given_up(Some(reference(2)), HoldArea::UntilEngaged), []);
        assert_eq!(area.hear_given_up(Some(reference(3)), HoldArea::UntilEngaged), [AreaNews::Moved]);
        // Without a reason of their own, they stay where they would rather be.
        assert_eq!(area.hear_given_up(Some(reference(2)), HoldArea::Preferred), []);
        assert_eq!(current(&area), Some(HoldArea::Preferred));
    }

    #[test]
    fn patience_ends_but_never_at_once() {
        let settings = HoldSettings::default();
        let clock = |seconds| {
            let mut clock = Clock::default();
            clock.advance(seconds);
            clock
        };
        let mut patience = Patience::ENDLESS;
        assert!(patience.go_on(None, &settings, clock(0.0)));
        assert!(patience.go_on(Some(60.0), &settings, clock(1.0)));
        // Now it would be over, but three seconds are left.
        assert!(patience.go_on(Some(5.0), &settings, clock(11.0)));
        assert_eq!(patience.seconds, 13.0);
        assert!(!patience.go_on(Some(5.0), &settings, clock(14.5)));
        assert!(patience.go_on(None, &settings, clock(15.0)));
        assert!(patience.is_endless());
    }
}
