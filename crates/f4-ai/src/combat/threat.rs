//! What a fighter should keep away from: explosions, shots, lines of fire, and blows.
//!
//! [`Threats`] knows all of them in the world. Each comes from one thing, such as a grenade or somebody who shoots, and
//! that thing has one threat at most. A [`Threat`] begins and ends at some time, and covers a [shape](Threat::shape)
//! that can move. So one can ask who or what it reaches, and when.

mod near;
mod origin;
mod save;
mod shape;

use bitflags::bitflags;
use f4_core::{maths, settings::settings};
use f4_world::{
    ReferenceKey,
    time::{Clock, TimeStamp, Timer},
};
use glam::{Vec2, Vec3};

pub use self::{
    near::{Mover, Watcher, score},
    origin::{Blow, Cause, Shooter, Shot, Trigger},
};
use super::{controller::Class, state::ThreatId};
use crate::detection::cones;

/// The kinds of threats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Something that will explode, or has just done so.
    Explosion,
    /// Where somebody shoots who uses fast projectiles. It starts at the weapon and turns with it.
    LineOfFire,
    /// What somebody is about to strike.
    Melee,
    /// Something slow that flies.
    Projectile,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Explosion, Self::LineOfFire, Self::Melee, Self::Projectile];

    /// What saves have for it.
    pub fn class(self) -> Class {
        Class::named(match self {
            Self::Explosion => "CombatThreatExplosion",
            Self::LineOfFire => "CombatThreatLOF",
            Self::Melee => "CombatThreatMelee",
            Self::Projectile => "CombatThreatProjectile",
        })
    }
}

bitflags! {
    /// What else there is to know about a [`Threat`].
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ThreatFlags: u32 {
        /// It goes on as long as somebody keeps shooting, as a line of fire or flames do. Who dodges it has to leave it,
        /// and not only to wait until it is over.
        const CONTINUOUS = 1;
        /// The explosion has happened.
        const EXPLODED = 1 << 1;
        /// It is a shot, or something that was thrown.
        const SHOT = 1 << 2;
        /// Others that a save may have are kept.
        const _ = !0;
    }
}

/// Something that a fighter should keep away from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Threat {
    /// Its number, which is that of the thing that it comes from.
    pub id: ThreatId,
    /// What it is.
    pub kind: Kind,
    /// The thing that it comes from: a projectile, something that burns, or somebody who shoots or strikes.
    pub source: Option<ReferenceKey>,
    /// Who or what does not have to fear it: the source, or who shot it.
    pub owner: Option<ReferenceKey>,
    /// If given, it threatens nobody but this one.
    pub target: Option<ReferenceKey>,
    /// Where it was when it was last looked at.
    pub place: Vec3,
    /// How it was turned then, about each axis.
    pub rotation: Vec3,
    /// How fast it moved then.
    pub velocity: Vec3,
    /// How far it reaches to the side.
    pub radius: f32,
    /// How far it reaches to the front.
    pub length: f32,
    /// How far it reaches up.
    pub height: f32,
    /// How much wider it gets on its way, as an angle in radians. Blows have degrees here, as in the original.
    pub spread: f32,
    /// How fast it falls, as a factor for the gravity of the world.
    pub gravity: f32,
    /// How much it would hurt.
    pub damage: f32,
    /// When it begins.
    pub begins_at: TimeStamp,
    /// When it is over.
    pub ends_at: TimeStamp,
    /// What else there is to know.
    pub flags: ThreatFlags,
    /// Runs until its speed is looked at again.
    velocity_timer: Timer,
}

settings! {
    /// Which threats there are, how long they last, and how far they reach.
    pub struct ThreatSettings {
        /// Somebody notices what is within so many degrees in front of them, of a full turn.
        view_angle: f32 = Game("fCombatThreatViewCone", 120.0),
        /// Seconds until the speed of most threats is looked at again.
        velocity_time: f32 = Game("fCombatThreatCacheVelocityTime", 0.33),
        /// The same for projectiles.
        projectile_velocity_time: f32 = Game("fCombatThreatProjectileCacheVelocityTime", 0.1),
        /// At most so many seconds of its way do not count while something moves as far as it is wide.
        max_move_time: f32 = Game("fCombatThreatCollisionMaximumMoveTime", 0.5),
        /// Everybody notices an explosion that is this close.
        explosion_notice_distance: f32 = Game("fCombatThreatExplosionDetectionDistance", 384.0),
        /// Seconds for which one still keeps away from something that has exploded.
        explosion_time: f32 = Game("fCombatThreatExplosionExpireTime", 1.0),
        /// Only the part of an explosion counts that does more damage than this.
        explosion_min_damage: f32 = Game("fCombatThreatExplosionMinimumDamage", 20.0),
        /// Smaller explosions do not count.
        explosion_min_radius: f32 = Game("fCombatThreatExplosionMinimumRadius", 32.0),
        /// What is faster than this is a line of fire, and not something that flies.
        line_speed: f32 = Game("fCombatThreatLOFSpeedThreshold", 2500.0),
        /// A line of fire is not longer than this.
        line_max_length: f32 = Game("fCombatThreatLOFMaxLength", 4096.0),
        /// Seconds after a shot for which there is a line of fire.
        line_time: f32 = Game("fCombatThreatLOFExpireTime", 0.25),
        /// Seconds after the beginning of a blow until it hits.
        melee_time: f32 = Game("fCombatThreatMeleeExpireTime", 0.5),
        /// Seconds for which one keeps away from a mine.
        mine_time: f32 = Game("fCombatThreatMineEndTime", 3.0),
        /// How much farther than indoors a mine notices somebody outside.
        mine_outside: f32 = Game("fMineExteriorRadiusMult", 1.0),
        /// So many seconds before a grenade explodes, it becomes dangerous.
        grenade_time: f32 = Game("fCombatThreatGrenadeStartTime", 0.5),
        /// A projectile counts until it could have flown so far.
        projectile_distance: f32 = Game("fCombatThreatProjectileMaxDistance", 8192.0),
        /// One keeps so much more distance from projectiles than one would have to.
        margin: f32 = Game("fCombatThreatBufferRadius", 16.0),
        /// Seconds for which a place has to be safe if somebody wants to go there.
        place_time: f32 = Game("fCombatThreatCheckLocationTime", 3.0),
        /// Ways avoid explosions that are over after so many seconds at the earliest.
        way_start: f32 = Game("fCombatThreatSetupPathStartTime", 0.25),
        /// Ways avoid explosions that begin within so many seconds.
        way_end: f32 = Game("fCombatThreatSetupPathEndTime", 10.0),
        /// Ways avoid an explosion where it will be after so many seconds.
        way_look_ahead: f32 = Game("fCombatThreatSetupPathAnticipateTime", 0.5),
        /// How much longer than it is a way through an explosion counts.
        way_cost: f32 = Game("fCombatThreatSetupPathAvoidNodeCost", 1.5),
        /// How many seconds fighters look ahead for threats.
        look_ahead: f32 = Game("fCombatThreatAnticipateTime", 1.0),
        /// Seconds within which a shot that only just misses counts as an attack.
        miss_time: f32 = Game("fCombatThreatMissedThreatAnticipateTime", 0.25),
        /// How near that has to be.
        miss_radius: f32 = Game("fCombatThreatMissedThreatRadius", 64.0),
    }
}

impl ThreatSettings {
    /// How many seconds fighters look ahead for threats.
    pub fn look_ahead(&self) -> f32 {
        self.look_ahead
    }
}

/// What threats need to know about the things that they come from.
pub trait Sources {
    /// Whether something is still there, in a place that is loaded.
    fn is_there(&self, source: ReferenceKey) -> bool;
    /// Whether it is a projectile.
    fn is_projectile(&self, source: ReferenceKey) -> bool;
    /// Where it is.
    fn place(&self, source: ReferenceKey) -> Vec3;
    /// How it is turned about each axis.
    fn rotation(&self, source: ReferenceKey) -> Vec3;
    /// How fast it moves.
    fn velocity(&self, source: ReferenceKey) -> Vec3;
    /// Who shot a projectile, if they are still there.
    fn shooter(&self, projectile: ReferenceKey) -> Option<ReferenceKey>;
    /// Where the shots of somebody come from, if their weapon is out.
    fn muzzle(&self, shooter: ReferenceKey) -> Option<Vec3>;
    /// Where somebody aims: their compass heading and how far down, in radians.
    fn aim(&self, shooter: ReferenceKey) -> Vec2;
    /// Whether somebody is still about to strike.
    fn is_striking(&self, fighter: ReferenceKey) -> bool;
}

impl Threat {
    /// Seconds from now until it begins. Negative if it has begun.
    pub fn begins_in(&self, clock: Clock) -> f32 {
        -self.begins_at.elapsed(clock)
    }

    /// Seconds from now until it is over. Negative if it is.
    pub fn ends_in(&self, clock: Clock) -> f32 {
        -self.ends_at.elapsed(clock)
    }

    /// Whether somebody has to fear it at all.
    pub fn concerns(&self, person: ReferenceKey) -> bool {
        self.owner != Some(person) && self.target.is_none_or(|target| target == person)
    }

    /// Whether it is there at some time between so many seconds from now.
    pub fn is_within(&self, [from, to]: [f32; 2], clock: Clock) -> bool {
        self.begins_in(clock) <= to && self.ends_in(clock) >= from
    }

    /// The direction in which it goes, as seen from above: a unit vector, or 0 if it goes nowhere.
    pub fn direction(&self) -> Vec3 {
        if self.length > 0.0 {
            let heading = self.rotation.z;
            Vec3::new(heading.sin(), heading.cos(), 0.0)
        } else {
            maths::direction(self.velocity.with_z(0.0))
        }
    }

    /// Whether somebody who stands at a place and looks in a direction notices it.
    pub fn is_noticed(&self, place: Vec3, heading: f32, settings: &ThreatSettings, clock: Clock) -> bool {
        let is_in_view = || {
            let to = maths::raw_heading(self.place - place).unwrap_or(heading);
            cones::is_within(cones::turn(to, heading), settings.view_angle.to_radians())
        };
        match self.kind {
            Kind::Explosion => {
                let notice = settings.explosion_notice_distance;
                // Nobody knows of a grenade before it gets dangerous.
                self.begins_at.elapsed(clock) >= 0.0
                    && ((self.place - place).length_squared() <= notice * notice || is_in_view())
            }
            Kind::LineOfFire | Kind::Melee | Kind::Projectile => is_in_view(),
        }
    }

    /// Looks where it is now. Says whether it is over.
    fn update(&mut self, sources: &impl Sources, settings: &ThreatSettings, clock: Clock) -> bool {
        match self.source.filter(|&source| self.is_valid(source, sources, clock)) {
            Some(source) => {
                self.follow(source, sources);
                self.update_velocity(source, sources, settings, clock);
                false
            }
            None => self.expire(settings, clock),
        }
    }

    fn is_valid(&self, source: ReferenceKey, sources: &impl Sources, clock: Clock) -> bool {
        sources.is_there(source)
            && self.ends_at.elapsed(clock) < 0.0
            && (self.kind != Kind::Melee || sources.is_striking(source))
    }

    /// Says whether it is over, now that its source is gone or its time has come.
    fn expire(&mut self, settings: &ThreatSettings, clock: Clock) -> bool {
        if self.kind != Kind::Explosion {
            return true;
        }
        if !self.flags.contains(ThreatFlags::EXPLODED) {
            self.ends_at = TimeStamp::from_now(settings.explosion_time, clock);
            self.velocity = Vec3::ZERO;
            self.flags |= ThreatFlags::EXPLODED;
        }
        self.ends_at.elapsed(clock) > 0.0
    }

    fn follow(&mut self, source: ReferenceKey, sources: &impl Sources) {
        (self.place, self.rotation) = match self.kind {
            Kind::LineOfFire => {
                let Vec2 { x: heading, y: down } = sources.aim(source);
                let place = sources.muzzle(source).unwrap_or_else(|| sources.place(source));
                (place, Vec3::new(down, 0.0, heading))
            }
            Kind::Explosion | Kind::Melee | Kind::Projectile => (sources.place(source), sources.rotation(source)),
        };
    }

    fn update_velocity(
        &mut self,
        source: ReferenceKey,
        sources: &impl Sources,
        settings: &ThreatSettings,
        clock: Clock,
    ) {
        if self.velocity_timer.is_over(clock) {
            // Flames move with who shoots them.
            let is_flames = self.kind == Kind::Projectile && self.flags.contains(ThreatFlags::CONTINUOUS);
            let mover = if is_flames { sources.shooter(source) } else { Some(source) };
            self.velocity = mover.map_or(Vec3::ZERO, |mover| sources.velocity(mover));
            let seconds =
                if sources.is_projectile(source) { settings.projectile_velocity_time } else { settings.velocity_time };
            self.velocity_timer = Timer::start(seconds, clock);
        }
    }
}

/// All threats in the world.
///
/// They stand in the order in which they came. In the original, chance decides which of two that are equally bad comes
/// first.
#[derive(Clone, Debug, PartialEq)]
pub struct Threats {
    all: Vec<Threat>,
    added_at: TimeStamp,
}

impl Default for Threats {
    fn default() -> Self {
        Self { all: Vec::new(), added_at: TimeStamp::NEVER }
    }
}

impl Threats {
    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// All of them.
    pub fn iter(&self) -> impl Iterator<Item = &Threat> {
        self.all.iter()
    }

    /// The threat with a number.
    pub fn get(&self, id: ThreatId) -> Option<&Threat> {
        self.all.iter().find(|threat| threat.id == id)
    }

    /// When one was added last.
    pub fn added_at(&self) -> TimeStamp {
        self.added_at
    }

    /// Looks where all of them are now, and takes away those that are over. This is for each frame.
    pub fn update(&mut self, sources: &impl Sources, settings: &ThreatSettings, clock: Clock) {
        self.all.retain_mut(|threat| !threat.update(sources, settings, clock));
    }

    /// Takes the threat of something away, as when a projectile is gone.
    pub fn remove(&mut self, id: ThreatId) {
        self.all.retain(|threat| threat.id != id);
    }

    /// Takes all of them away.
    pub fn clear(&mut self) {
        self.all.clear();
    }

    /// Adds a threat in the place of the one that its source had.
    fn insert(&mut self, threat: Threat, clock: Clock) {
        match self.all.iter_mut().find(|known| known.id == threat.id) {
            Some(known) => *known = threat,
            None => self.all.push(threat),
        }
        self.added_at = TimeStamp::now(clock);
    }
}

#[cfg(test)]
mod tests {
    use f4_core::maths;
    use f4_forms::{explosion::Explosion, projectile::Projectile};
    use f4_world::{ReferenceKey, time::Clock};
    use glam::{Vec2, Vec3};
    use slotmap::KeyData;

    use super::{Cause, Kind, Shooter, Shot, Sources, Threat, ThreatFlags, ThreatSettings, Threats, TimeStamp, Timer};
    use crate::combat::state::ThreatId;

    pub(super) fn threat(kind: Kind) -> Threat {
        Threat {
            id: ThreatId(1),
            kind,
            source: None,
            owner: None,
            target: None,
            place: Vec3::ZERO,
            rotation: Vec3::ZERO,
            velocity: Vec3::ZERO,
            radius: 0.0,
            length: 0.0,
            height: 0.0,
            spread: 0.0,
            gravity: 1.0,
            damage: 10.0,
            begins_at: TimeStamp::now(Clock::default()),
            ends_at: TimeStamp::from_now(60.0, Clock::default()),
            flags: ThreatFlags::empty(),
            velocity_timer: Timer::STOPPED,
        }
    }

    fn cause(number: u32) -> Cause {
        let reference = ReferenceKey::from(KeyData::from_ffi(1 << 32 | u64::from(number)));
        Cause { reference, id: ThreatId(number) }
    }

    fn at(seconds: f32) -> Clock {
        let mut clock = Clock::default();
        clock.advance(seconds);
        clock
    }

    /// Everything stands at the same place and looks east, until it is gone.
    struct Things {
        are_there: bool,
    }

    impl Sources for Things {
        fn is_there(&self, _: ReferenceKey) -> bool {
            self.are_there
        }
        fn is_projectile(&self, _: ReferenceKey) -> bool {
            true
        }
        fn place(&self, _: ReferenceKey) -> Vec3 {
            Vec3::X * 10.0
        }
        fn rotation(&self, _: ReferenceKey) -> Vec3 {
            Vec3::ZERO
        }
        fn velocity(&self, _: ReferenceKey) -> Vec3 {
            Vec3::Y * 50.0
        }
        fn shooter(&self, _: ReferenceKey) -> Option<ReferenceKey> {
            None
        }
        fn muzzle(&self, _: ReferenceKey) -> Option<Vec3> {
            Some(Vec3::Z * 100.0)
        }
        fn aim(&self, _: ReferenceKey) -> Vec2 {
            Vec2::new(std::f32::consts::FRAC_PI_2, 0.0)
        }
        fn is_striking(&self, _: ReferenceKey) -> bool {
            true
        }
    }

    fn shot(record: &Projectile) -> Shot<'_> {
        Shot {
            cause: cause(7),
            record,
            explosion: None,
            owner: Some(cause(8).reference),
            shooter: Some(Shooter { cause: cause(8), aim_help_distance: None }),
            speed: Some(1000.0),
            range: 3000.0,
            damage: 20.0,
            spell_damage: 0.0,
            gravity: 1.0,
            explodes_in: record.explosion_time,
            flame_spread: None,
            is_cone: false,
            is_indoors: false,
        }
    }

    #[test]
    fn fast_shots_are_lines_and_slow_ones_fly() {
        let (settings, sources) = (ThreatSettings::default(), Things { are_there: true });
        let (record, mut threats) = (Projectile::default(), Threats::default());
        threats.add_shot(&shot(&record), &sources, &settings, at(1.0));
        threats.add_shot(&Shot { speed: Some(9000.0), ..shot(&record) }, &sources, &settings, at(1.0));

        let arrow = threats.get(ThreatId(7)).unwrap();
        assert_eq!((arrow.kind, arrow.place, arrow.radius), (Kind::Projectile, Vec3::X * 10.0, 26.0));
        assert!((arrow.ends_in(at(1.0)) - 8.192).abs() < 1e-5);
        assert!(!arrow.concerns(cause(8).reference) && arrow.concerns(cause(7).reference));
        // The line belongs to who shoots, starts at the weapon and ends soon.
        let line = threats.get(ThreatId(8)).unwrap();
        assert_eq!((line.kind, line.place, line.length), (Kind::LineOfFire, Vec3::Z * 100.0, 3000.0));
        assert!(line.direction().abs_diff_eq(Vec3::X, 1e-6) && line.ends_in(at(1.0)) == 0.25);
    }

    #[test]
    fn grenades_are_dangerous_just_before_and_after_they_explode() {
        let settings = ThreatSettings::default();
        let flags = Projectile::GRENADE | Projectile::EXPLODES | Projectile::HAS_OTHER_TRIGGER;
        let record = Projectile { flags, explosion_time: 3.0, ..Projectile::default() };
        let explosion = Explosion { damage: 80.0, inner_radius: 100.0, outer_radius: 300.0, ..Explosion::default() };
        let mut threats = Threats::default();
        let grenade = Shot { explosion: Some(&explosion), ..shot(&record) };
        threats.add_shot(&grenade, &Things { are_there: true }, &settings, at(0.0));
        let threat = threats.get(ThreatId(7)).unwrap();
        assert_eq!((threat.kind, threat.damage, threat.begins_in(at(0.0))), (Kind::Explosion, 100.0, 0.5));
        // Beyond this, it does less than 20 points of damage.
        assert!((threat.radius - 16.0 - (100.0 + 200.0 * 0.75_f32.sqrt())).abs() < 1e-3);

        // It is gone, but one second has to pass.
        for (now, count) in [(3.0, 1), (3.9, 1), (4.1, 0)] {
            threats.update(&Things { are_there: false }, &settings, at(now));
            assert_eq!(threats.iter().count(), count, "{now}");
        }
    }

    #[test]
    fn only_explosions_behind_one_are_noticed() {
        let settings = ThreatSettings::default();
        let notices = |kind, place| {
            let threat = Threat { place, ..threat(kind) };
            threat.is_noticed(Vec3::ZERO, maths::heading(Vec3::Y).unwrap(), &settings, at(0.0))
        };
        let (front, behind) = (Vec3::new(100.0, 100.0, 0.0), Vec3::Y * -100.0);
        assert!(notices(Kind::Projectile, front) && !notices(Kind::Projectile, behind));
        assert!(notices(Kind::Explosion, behind) && !notices(Kind::Explosion, behind * 10.0));
    }

    #[test]
    fn weak_explosions_do_not_matter() {
        let radius = |damage| {
            let explosion = Explosion { damage, outer_radius: 200.0, ..Explosion::default() };
            ThreatSettings::default().explosion_radius(&explosion)
        };
        assert_eq!([radius(5.0), radius(20.0), radius(20.1)], [None; 3]);
        assert!(radius(200.0).is_some_and(|radius| radius < 200.0));
    }
}
