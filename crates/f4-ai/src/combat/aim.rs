//! Where a fighter aims and looks, how far their shots spread, and how they lead a target that moves.
//!
//! Several [`Aim`]s can belong to one fighter at the same time, such as one for each weapon and one of a tree that
//! wants them to face a door. Each has a [`Rank`], and the one that counts is chosen by the
//! [`Fighter`](super::controller::Fighter). What kind of aim it is stands in its [`Manner`].
//!
//! - [`Manner::Shoot`] leads the target, keeps to the part of the body that can be seen, misses a little on purpose,
//!   and knows whether something is in the way.
//! - [`Manner::Follow`] and [`Manner::Strike`] keep the body turned to the target.
//! - [`View`]s say where the eyes go: to the target, along the way, or to something that deserves a short look.
//! - A [`Spread`] belongs to a weapon in somebody's hands. It makes shots miss, and pulls the weapon up.
//! - [`motion`] is about animations that move a fighter, such as jumping aside.
//!
//! Nothing here knows the world. It asks its [`Surroundings`].

mod angles;
mod check;
mod follow;
mod knowledge;
mod lead;
mod list;
pub mod motion;
mod save;
mod shoot;
mod spread;
mod surroundings;
#[cfg(test)]
mod tests;
mod view;

use bitflags::bitflags;
use f4_core::settings::settings;
use f4_forms::FormId;
use f4_world::{
    ReferenceKey,
    time::{Clock, Timer},
};
use glam::Vec3;

pub use self::{
    check::Goal,
    knowledge::GroupTraces,
    lead::{angle_to_hit, flight_time},
    list::{Aims, is_line_clear},
    shoot::{Node, Shooting, Shot},
    spread::{Handling, Holder, Shooter, Spread},
    surroundings::{Aimer, Moment, Obstacle, Stand, Surroundings},
    view::{Gaze, View, ViewRank, ViewSettings},
};
use super::controller::AimManner;

settings! {
    /// How those aim who fight.
    pub struct AimSettings {
        /// For so many seconds it matters where a target was seen last.
        seen: f32 = Game("fCombatAimLastSeenLocationTimeLimit", 10.0),
        /// For so many seconds it matters from where a target attacked last.
        attacked: f32 = Game("fCombatAimLastAttackLocationTimeLimit", 10.0),
        /// For so many seconds it matters where somebody knew a target to be, or noticed anything of it.
        known: f32 = Game("fCombatAimLastKnownLocationTimeLimit", 10.0),

        /// Seconds between two updates of who only follows a target.
        follow_interval: f32 = Game("fCombatAimTrackTargetUpdateTime", 0.33),
        /// For so many seconds after the group lost a target its place still counts as known.
        follow_memory: f32 = Game("fCombatAimTrackTargetLastKnownThreshold", 1.0),

        /// Seconds between two updates of who wants to strike.
        strike_interval: f32 = Game("fCombatAimMeleeUpdateTime", 0.25),
        /// The same once the target is near.
        near_strike_interval: f32 = Game("fCombatAimMeleeHighPriorityUpdateTime", 0.1),
        /// The same if the target is the player.
        player_strike_interval: f32 = Game("fCombatAimMeleeHighPriorityPlayerUpdateTime", 0.0),

        /// Seconds between two looks at where somebody else aims.
        copy_interval: f32 = Game("fCombatAimMatchTargetUpdateTime", 0.25),
        /// How far away that is, if they aim at nothing in particular.
        copy_distance: f32 = Game("fCombatAimMatchTargetAimDistance", 2048.0),

        /// Weapons that reach farther than this are for a long range.
        long_range: f32 = Game("fCombatRangedDistance", 1024.0),
        /// How many units a foot has, in which areas of spells are.
        foot: f32 = Game("fMagicUnitsPerFoot", 22.0),
        /// How often a better guess is made of where a target will be when it is hit. Negative is as often as possible.
        guesses: i32 = Game("iCombatAimMaxIterations", 10),
        /// The guess is good enough if it changes by less than so many seconds.
        guess_tolerance: f32 = Game("fCombatAimDeltaThreshold", 0.033),
        /// Who has something in the way for so many seconds counts as blocked.
        blocked_time: f32 = Game("fCombatAimProjectileBlockedTime", 1.5),
        /// After so many seconds they try another part of the body.
        part_blocked_time: f32 = Game("fCombatAimProjectileBlockedPartialTime", 0.75),
        /// What explodes with a larger radius than this is aimed at the feet.
        ground_radius: f32 = Game("fCombatAimProjectileGroundMinRadius", 128.0),
        /// Seconds for which a target counts as in sight after something came between.
        sight_time: f32 = Game("fCombatAimProjectileLOSCheckTime", 0.5),
        /// Up to this distance the time between two updates is least.
        near: f32 = Game("fCombatAimProjectileUpdateDistanceMin", 256.0),
        /// From this distance on it is greatest.
        far: f32 = Game("fCombatAimProjectileUpdateDistanceMax", 512.0),
        /// The least time between two updates, in seconds.
        near_interval: f32 = Game("fCombatAimProjectileUpdateTimeMin", 0.0),
        /// The greatest time between two updates, in seconds.
        far_interval: f32 = Game("fCombatAimProjectileUpdateTimeMax", 0.25),

        /// How much shots at the head miss.
        head_miss: f32 = Game("fCombatAimProjectileVarianceHeadMult", 0.33),
        /// How much shots at the torso miss.
        torso_miss: f32 = Game("fCombatAimProjectileVarianceTorsoMult", 0.75),
        /// How much shots at the feet miss.
        feet_miss: f32 = Game("fCombatAimProjectileVarianceFeetMult", 0.5),
        /// How far shots go to the next part of the body instead.
        other_part: f32 = Game("fCombatAimProjectileVarianceLocationMult", 1.0),
        /// They only do so for a target that is farther away than this.
        other_part_distance: f32 = Game("fCombatAimProjectileAdjacentLocationDistance", 384.0),

        /// Covering fire may hit something if it has come this part of the way.
        covering_part: f32 = Game("fCombatAimProjectileSuppressiveFireHitFraction", 0.5),
        /// Covering fire goes to so many units before the place where a target vanished.
        covering_pullback: f32 = Game("fCombatAimProjectileSuppressiveFirePullbackDistance", 16.0),
        /// Covering fire is at least as high as this part of the shooter's height.
        covering_height: f32 = Game("fCombatAimProjectileSuppressiveFireLastVisibleHeightMult", 0.5),

        /// Who stands nearer to something that explodes does not shoot at it.
        breakable_distance: f32 = Game("fCombatAimProjectileDestructibleMinDistance", 512.0),
        /// What would do as much damage to the target as this or more is not shot at.
        breakable_damage: f32 = Game("fCombatAimProjectileDestructibleMaxDamage", 500.0),
        /// Explosions below this damage do not count.
        least_explosion: f32 = Game("fCombatAimProjectileDestructibleExplosionMinDamage", 30.0),
    }
}

/// How much an aim matters. Of several, the one with the highest rank counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// It does not count.
    #[default]
    None,
    /// The lowest one.
    VeryLow,
    /// Below most others.
    Low,
    /// As most are.
    Medium,
    /// Above most others.
    High,
    /// Such as for a target within reach.
    VeryHigh,
    /// The highest one.
    Critical,
}

bitflags! {
    /// How an aim is at the moment.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct AimFlags: u32 {
        /// There is a place to aim at.
        const ACTIVE = 1;
        /// It does not count and is not kept up to date.
        const DISABLED = 1 << 1;
        /// It is for an attack.
        const OFFENSIVE = 1 << 2;
        /// It reaches far.
        const LONG_RANGE = 1 << 3;
        /// The body does not turn, and nobody aims.
        const NO_AIMING = 1 << 4;
        /// Something has been in the way for a while.
        const BLOCKED = 1 << 5;
        /// The fighter shoots right now.
        const FIRING = 1 << 6;
        /// The arms can aim while the body faces another way.
        const ARMS_ONLY = 1 << 7;
        /// The weapon is ready.
        const READY = 1 << 8;
        /// It does not matter what is in the way.
        const ALWAYS_HITS = 1 << 9;
        /// It goes on while the fighter shoots.
        const CONTINUOUS = 1 << 10;
        /// It knows better than a plain line whether a target can be hit.
        const CHECKS = 1 << 11;
        /// It goes to where a target vanished.
        const COVERING_FIRE = 1 << 12;
        /// It goes there even if the target is in sight.
        const ONLY_COVERING_FIRE = 1 << 13;
        /// It does not count for now.
        const INACTIVE = 1 << 14;
        /// The target could not be hit at the last check.
        const FAILED = 1 << 15;
        /// Nobody is kept from attacking while they attack already. Only for [`Manner::Disable`].
        const NOT_WHILE_ATTACKING = 1 << 30;
        /// The fighter may not attack. Only for [`Manner::Disable`].
        const NO_ATTACKS = 1 << 31;
        // Saves may have others.
        const _ = !0;
    }
}

/// What an aim is for: the form of a weapon or a spell, and the slot in which it is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Purpose(u32);

impl Purpose {
    /// The purpose for what somebody has in a slot.
    pub fn new(item: FormId, slot: u8) -> Self {
        // Where the plugin stands in the load order does not fit in completely. Both sides leave it out.
        Self(item.0 << 8 | u32::from(slot))
    }

    /// The slot.
    pub fn slot(self) -> u8 {
        self.0.to_le_bytes()[0]
    }
}

/// Says where somebody aims.
#[derive(Clone, Debug, PartialEq)]
pub struct Aim {
    /// The place, if the aim is [active](AimFlags::ACTIVE).
    pub place: Vec3,
    /// Whom or what it is for, if that is not the target of the fighter.
    pub target: Option<ReferenceKey>,
    /// How much it matters in general.
    pub rank: Rank,
    /// How much it matters at the moment.
    pub current_rank: Rank,
    /// What it is for. Nothing in particular is 0.
    pub purpose: Purpose,
    /// How it is.
    pub flags: AimFlags,
    /// Runs until it is brought up to date.
    timer: Timer,
    /// How the place is found.
    pub manner: Manner,
}

/// How an aim finds its place.
#[derive(Clone, Debug, PartialEq)]
pub enum Manner {
    /// Somebody else [says](Aim::set_place) where it is.
    Fixed,
    /// It goes with the target.
    Follow(Following),
    /// It goes with the target, and matters more once the target can be struck from nearer than the distance.
    Strike(Following, f32),
    /// It leads the target for a shot.
    Shoot(Box<Shooting>),
    /// The fighter aims at nothing.
    Disable,
    /// It is where the target aims.
    Copy,
}

/// How an aim goes with its target.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Following {
    /// Targets that are farther away do not count. `f32::MAX` is for any distance.
    pub max_distance: f32,
    /// Whether the aim stays where the target was seen last.
    pub remembers: bool,
}

impl Aim {
    /// One that nobody has given a place yet.
    pub fn new(manner: Manner, rank: Rank) -> Self {
        Self {
            place: Vec3::ZERO,
            target: None,
            rank,
            current_rank: rank,
            purpose: Purpose::default(),
            flags: AimFlags::empty(),
            timer: Timer::STOPPED,
            manner,
        }
    }

    /// One for a place.
    pub fn at(place: Vec3, rank: Rank, clock: Clock) -> Self {
        let mut aim = Self::new(Manner::Fixed, rank);
        aim.set_place(place, clock);
        aim
    }

    /// One that follows a target.
    pub fn follow(max_distance: f32, remembers: bool, rank: Rank) -> Self {
        Self::new(Manner::Follow(Following { max_distance, remembers }), rank)
    }

    /// One for somebody who wants to strike. From nearer than `near` it matters more, and beyond `max_distance` it does
    /// not count. The size of both bodies is added to these distances.
    pub fn strike(near: f32, max_distance: f32, rank: Rank) -> Self {
        let following = Following { max_distance, remembers: false };
        let flags = AimFlags::OFFENSIVE | AimFlags::CHECKS;
        Self { flags, ..Self::new(Manner::Strike(following, near), rank) }
    }

    /// One for where somebody else aims.
    pub fn copy(whose: ReferenceKey, rank: Rank) -> Self {
        Self { target: Some(whose), ..Self::new(Manner::Copy, rank) }
    }

    /// One for a weapon or a spell that shoots.
    pub fn shoot(shot: Shot, rank: Rank, settings: &AimSettings) -> Self {
        let flags = AimFlags::OFFENSIVE | AimFlags::ARMS_ONLY | AimFlags::CHECKS;
        let flags = flags | if shot.range > settings.long_range { AimFlags::LONG_RANGE } else { AimFlags::empty() };
        Self { flags, ..Self::new(Manner::Shoot(Box::new(Shooting::new(shot))), rank) }
    }

    /// Lets somebody say where it is. While the fighter shoots, the shot misses that place by as much as before.
    pub fn set_place(&mut self, place: Vec3, clock: Clock) {
        self.place = match &self.manner {
            Manner::Shoot(shooting) if self.flags.contains(AimFlags::FIRING) => shooting.miss + place,
            _ => place,
        };
        self.timer = Timer::start(0.0, clock);
        self.flags.insert(AimFlags::ACTIVE);
    }

    /// Forgets where it is.
    pub fn clear(&mut self) {
        self.flags.remove(AimFlags::ACTIVE);
    }

    /// Notes that the fighter begins to shoot. The aim stays where it is, unless it is for something that
    /// [goes on](AimFlags::CONTINUOUS).
    pub fn begin_firing(&mut self, clock: Clock) {
        self.flags.remove(AimFlags::READY);
        self.flags.insert(AimFlags::FIRING);
        self.set_place(self.place, clock);
    }

    /// Notes that the fighter no longer shoots.
    pub fn end_firing(&mut self) {
        self.flags.remove(AimFlags::FIRING);
    }

    /// Whether it has a place and counts.
    pub fn is_active(&self) -> bool {
        self.flags.contains(AimFlags::ACTIVE) && !self.flags.intersects(AimFlags::DISABLED | AimFlags::INACTIVE)
    }

    /// Whether the fighter aims with it, and does not only keep from aiming.
    pub fn has_aim(&self) -> bool {
        self.is_active() && !self.flags.contains(AimFlags::NO_AIMING)
    }

    /// Whether it was brought up to date in this frame.
    pub fn is_new(&self, clock: Clock) -> bool {
        let [since_start, _] = self.timer.saved(clock);
        since_start >= 0.0
    }

    /// The ranks that it has among the aims of a fighter: in general, and at the moment. Nothing if it does not count.
    pub fn ranks(&self) -> Option<[u32; 2]> {
        self.is_active().then(|| [self.rank, self.current_rank].map(|rank| self.score(rank)))
    }

    /// A number that is higher for a shot that goes on, then for a higher rank, and then for attacks that reach far or
    /// are ready.
    fn score(&self, rank: Rank) -> u32 {
        if rank == Rank::None {
            return 0;
        }
        let has = |flags| u32::from(self.flags.contains(flags));
        let is_firing = self.flags.contains(AimFlags::FIRING) && !self.flags.contains(AimFlags::ONLY_COVERING_FIRE);
        u32::from(is_firing) << 24
            | (rank as u32) << 16
            | has(AimFlags::OFFENSIVE | AimFlags::LONG_RANGE) << 2
            | has(AimFlags::READY) << 1
            | has(AimFlags::OFFENSIVE)
    }

    /// How precisely the body has to turn to it. `arms` is how far the arms reach without the body, to the left and to
    /// the right, and `race` how many degrees do not matter for the fighter's race.
    pub fn body_manner(&self, arms: Option<[f32; 2]>, race: f32) -> AimManner {
        if self.flags.contains(AimFlags::NO_AIMING) {
            return AimManner::Free;
        }
        match arms {
            Some(angles) if self.flags.contains(AimFlags::ARMS_ONLY) => AimManner::Reach(angles),
            _ => AimManner::Race(race),
        }
    }

    /// Brings it up to date, if it is time for it.
    pub fn update_if_due(&mut self, moment: &mut Moment<'_, impl Surroundings>) {
        if self.timer.is_over(moment.clock) && !self.flags.contains(AimFlags::DISABLED) {
            self.update(moment);
        }
    }

    /// Notes that the fighter has another target now.
    pub fn renew(&mut self, moment: &mut Moment<'_, impl Surroundings>) {
        if self.target.is_none() && !self.flags.contains(AimFlags::DISABLED) {
            self.flags.remove(AimFlags::BLOCKED);
            self.update(moment);
        }
    }

    /// Brings it up to date.
    pub fn update(&mut self, moment: &mut Moment<'_, impl Surroundings>) {
        match &mut self.manner {
            Manner::Fixed => self.timer = Timer::start(0.0, moment.clock),
            &mut Manner::Follow(following) => self.follow_target(following, moment),
            &mut Manner::Strike(following, near) => self.follow_for_strike(following, near, moment),
            Manner::Shoot(_) => self.update_shot(moment),
            Manner::Disable => self.update_disabled(moment),
            Manner::Copy => self.copy_aim(moment),
        }
    }

    /// Brings it up to date, unless that was done in this frame.
    fn refresh(&mut self, moment: &mut Moment<'_, impl Surroundings>) {
        if !self.is_new(moment.clock) {
            self.update(moment);
        }
    }
}
