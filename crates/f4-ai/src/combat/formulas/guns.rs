//! How long those shoot who have a gun, how long they wait, and from how far away they hit.

use f4_core::{
    random::Random,
    settings::{Settings, Source, Value, settings},
};

use super::{Injuries, Temper, lean, mix, stretch, stretch_bent};

/// What counts of a gun, with all that is attached to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gun {
    /// How long a shot takes, in seconds.
    pub shot_seconds: f32,
    /// How long it takes until one can shoot again, in seconds.
    pub attack_delay: f32,
    /// How fast its animations are.
    pub speed: f32,
    /// How many shots it does in a second.
    pub shots_per_second: f32,
    /// How many bullets it holds.
    pub capacity: u16,
    /// How far it shoots without a loss.
    pub range: f32,
    /// Whether it goes on shooting.
    pub is_automatic: bool,
    /// Whether it has to charge before a shot.
    pub charges: bool,
    /// Whether each shot is loaded by itself.
    pub loads_each_shot: bool,
    /// How many projectiles a shot has.
    pub projectiles: u8,
    /// Whether the projectile is one that is moved in each frame. Nobody shoots bursts with it.
    pub is_continuous: bool,
    /// The inner radius of the explosion of the projectile, or 0.
    pub explosion_radius: f32,
    /// How precise it is, if that is known.
    pub aim: Option<Aim>,
}

/// How precise a gun is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    /// The least angle by which shots miss, in degrees.
    pub min_cone: f32,
    /// Factor for the angle while one looks through the sights.
    pub sights_cone_factor: f32,
    /// By how much a shot pulls the gun up at most, in degrees.
    pub recoil: f32,
    /// Factor for that from the hip.
    pub hip_recoil_factor: f32,
}

impl Gun {
    /// Whether somebody shoots in bursts because of this `recoil`, and does not just go on.
    pub fn needs_bursts(&self, recoil: f32) -> bool {
        recoil > 0.0 && !self.is_continuous
    }

    /// How many shots are left without loading, if there are `bullets`.
    fn shots_before_loading(&self, bullets: u32) -> u32 {
        if self.loads_each_shot { bullets.min(1) } else { bullets }
    }
}

/// How somebody holds a gun.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Sitting or lying, where recoil does not count.
    Rested,
    /// Aiming through the sights.
    Sighted,
    /// From the hip.
    Hip,
}

settings! {
    /// How strongly a gun kicks.
    pub struct Recoil {
        /// Factor for one crippled limb.
        one_injury_factor: f32 = Game("fAimModelRecoilMaxDegSingleCrippledLimbMult", 2.0),
        /// Factor for several crippled limbs.
        several_injuries_factor: f32 = Game("fAimModelRecoilMaxDegMultipleCrippledLimbMult", 3.0),
    }
}

impl Recoil {
    /// How strongly a gun kicks: in degrees for each shot, or for each second if it is automatic.
    pub fn of(&self, gun: &Gun, hold: Hold, injuries: Injuries) -> f32 {
        let Some(aim) = gun.aim else { return 0.0 };
        let hold = match hold {
            Hold::Rested => return 0.0,
            Hold::Sighted => 1.0,
            Hold::Hip => aim.hip_recoil_factor,
        };
        let injury = match injuries {
            Injuries::None => 1.0,
            Injuries::One => self.one_injury_factor,
            Injuries::Several => self.several_injuries_factor,
        };
        hold * (injury * aim.recoil) * if gun.is_automatic { gun.shots_per_second } else { 1.0 }
    }
}

/// How big a target is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// A person or creature.
    Actor {
        /// From side to side.
        width: f32,
        /// From the feet to the head.
        height: f32,
    },
    /// Anything else.
    Object {
        /// The size of its model seen from above.
        ground_size: f32,
        /// The height of its model.
        height: f32,
    },
}

impl Target {
    /// How far from its middle one may hit it.
    fn radius(self) -> f32 {
        match self {
            Self::Actor { width, height } => width.min(height) * 0.5,
            Self::Object { ground_size, height } => (height * 0.5).min(ground_size),
        }
    }
}

settings! {
    /// From how far away somebody hits with a gun.
    pub struct Accuracy {
        /// The distance is never less.
        min_range: f32 = Game("fCombatRangedGunAccuracyMinRange", 512.0),
        /// Part of the radius of an explosion that counts for the size of the target.
        explosion_factor: f32 = Game("fCombatRangedGunAccuracyExplosionRadiusMult", 0.5),
        /// Radius of a target that is not known.
        usual_radius: f32 = Game("fCombatRangedGunAccuracyTargetDefaultSize", 32.0),
        /// Least angle by which shots miss, in degrees.
        min_cone: f32 = Game("fCombatRangedGunAccuracyMinFireConeSize", 0.1),
        /// Part of the angle within which shots have to hit.
        needed_part: f32 = Game("fCombatRangedGunAccuracyMinAccuracy", 0.4),
        /// Automatic guns count as fast if they hold more bullets than this.
        fast_capacity: f32 = Game("fCombatRangedGunAccuracyRoFCapacityThreshold", 100.0),
        /// And if they do more shots in a second than this.
        fast_rate: f32 = Game("fCombatRangedGunAccuracyRoFThreshold", 20.0),
        /// Factor for the distance with fast guns.
        fast_factor: f32 = Game("fCombatRangedGunAccuracyRoFMult", 3.0),
        /// Factor for the distance with other guns whose shots have several projectiles.
        several_projectiles_factor: f32 = Game("fCombatRangedGunAccuracyMultipleProjectileMult", 1.33),
    }
}

impl Accuracy {
    /// From how far away they hit. There is no limit if nobody knows how precise the gun is.
    pub fn range(&self, gun: &Gun, target: Option<Target>) -> f32 {
        let Some(aim) = gun.aim else { return f32::MAX.max(self.min_range) };
        let radius = target.map_or(self.usual_radius, Target::radius) + self.explosion_factor * gun.explosion_radius;
        let cone = (aim.sights_cone_factor * aim.min_cone).max(self.min_cone).to_radians();
        let is_fast =
            gun.is_automatic && f32::from(gun.capacity) > self.fast_capacity && gun.shots_per_second > self.fast_rate;
        let factor = if is_fast {
            self.fast_factor
        } else if gun.projectiles > 1 {
            self.several_projectiles_factor
        } else {
            1.0
        };
        (radius / (cone * self.needed_part) * factor).max(self.min_range)
    }
}

/// Somebody who shoots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shooter {
    /// How boldly they attack, from [`CloseShooting::boldness`](super::ranged::CloseShooting::boldness).
    pub boldness: f32,
    /// How strongly the gun kicks, from [`Recoil::of`].
    pub recoil: f32,
    /// How badly they are hurt.
    pub injuries: Injuries,
    /// How fast they move.
    pub speed: f32,
}

/// What somebody shoots for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// To hit.
    Hit,
    /// To keep the enemy from coming out.
    Suppress,
}

settings! {
    /// Which recoil and which movement count as little or much.
    pub struct Steadiness {
        /// Little recoil of a gun that is not automatic.
        min_recoil: f32 = Game("fCombatRangedGunSemiAutoRecoilMin", 1.0),
        /// Much recoil of a gun that is not automatic.
        max_recoil: f32 = Game("fCombatRangedGunSemiAutoRecoilMax", 10.0),
        /// Little recoil of an automatic gun.
        min_automatic_recoil: f32 = Game("fCombatRangedGunAutomaticRecoilMin", 0.0),
        /// Ordinary recoil of an automatic gun.
        middle_automatic_recoil: f32 = Game("fCombatRangedGunAutomaticRecoilMid", 3.0),
        /// Much recoil of an automatic gun.
        max_automatic_recoil: f32 = Game("fCombatRangedGunAutomaticRecoilMax", 6.0),
        /// Speed from which on movement counts at all.
        least_speed: f32 = Game("fCombatRangedGunMovementSpeedThreshold", 32.0),
        /// Speed up to which movement counts least.
        min_speed: f32 = Game("fCombatRangedGunMovementSpeedMin", 100.0),
        /// Speed from which on movement counts most.
        max_speed: f32 = Game("fCombatRangedGunMovementSpeedMax", 250.0),
    }
}

impl Steadiness {
    /// What is between the two numbers of `onto` for the recoil of a gun that is not automatic.
    fn by_recoil(&self, recoil: f32, onto: [f32; 2]) -> f32 {
        stretch(recoil, [self.min_recoil, self.max_recoil], onto)
    }

    /// What is between the three numbers of `onto` for the recoil of an automatic gun.
    fn by_automatic_recoil(&self, recoil: f32, onto: [f32; 3]) -> f32 {
        let from = [self.min_automatic_recoil, self.middle_automatic_recoil, self.max_automatic_recoil];
        stretch_bent(recoil, from, onto)
    }

    /// The part by which movement makes a time longer: a random one from `min` up to one that grows with the speed.
    fn by_speed(&self, speed: f32, [min, max]: [f32; 2], random: &mut Random) -> f32 {
        if speed < self.least_speed {
            return 0.0;
        }
        random.between(min, stretch(speed, [self.min_speed, self.max_speed], [min, max]))
    }
}

/// A random number between two that depend on the injuries, or 0 without any.
fn by_injuries(injuries: Injuries, one: [f32; 2], several: [f32; 2], random: &mut Random) -> f32 {
    match injuries {
        Injuries::None => 0.0,
        Injuries::One => random.between(one[0], one[1]),
        Injuries::Several => random.between(several[0], several[1]),
    }
}

settings! {
    /// Shooting with guns that are not automatic.
    pub struct SingleShots {
        /// Chance to shoot at all for those who do not attack by nature.
        min_chance: f32 = Game("fCombatRangedGunAttackChanceMin", 0.1),
        /// Chance to shoot at all for those who attack most.
        max_chance: f32 = Game("fCombatRangedGunAttackChanceMax", 1.0),
        /// Greatest time between shots to hit for those who attack most.
        bold_wait: f32 = Game("fCombatRangedGunFireWaitTimeMin", 0.0),
        /// Greatest time between shots to hit for those who do not attack by nature.
        calm_wait: f32 = Game("fCombatRangedGunFireWaitTimeMax", 2.0),
        /// Time between shots to hit that little recoil adds.
        min_recoil_time: f32 = Game("fCombatRangedGunFireWaitRecoilTimeMin", 0.0),
        /// Time between shots to hit that much recoil adds.
        max_recoil_time: f32 = Game("fCombatRangedGunFireWaitRecoilTimeMax", 1.5),
        /// As `bold_wait`, for shots to suppress.
        bold_suppressing_wait: f32 = Game("fCombatRangedGunSuppressionFireWaitTimeMin", 0.0),
        /// As `calm_wait`, for shots to suppress.
        calm_suppressing_wait: f32 = Game("fCombatRangedGunSuppressionFireWaitTimeMax", 0.5),
        /// As `min_recoil_time`, for shots to suppress.
        min_suppressing_recoil_time: f32 = Game("fCombatRangedGunSuppressionFireWaitRecoilTimeMin", 0.0),
        /// As `max_recoil_time`, for shots to suppress.
        max_suppressing_recoil_time: f32 = Game("fCombatRangedGunSuppressionFireWaitRecoilTimeMax", 0.75),
        /// Least time that one crippled limb adds.
        min_one_injury_time: f32 = Game("fCombatRangedGunFireWaitCrippledSingleTimeMin", 0.5),
        /// Greatest time that one crippled limb adds.
        max_one_injury_time: f32 = Game("fCombatRangedGunFireWaitCrippledSingleTimeMax", 1.0),
        /// Least time that several crippled limbs add.
        min_several_injuries_time: f32 = Game("fCombatRangedGunFireWaitCrippledMultipleTimeMin", 1.0),
        /// Greatest time that several crippled limbs add.
        max_several_injuries_time: f32 = Game("fCombatRangedGunFireWaitCrippledMultipleTimeMax", 2.0),
        /// Least part by which movement makes the time longer.
        min_speed_part: f32 = Game("fCombatRangedGunFireWaitMovementSpeedMultMin", 0.5),
        /// Greatest part by which movement makes the time longer.
        max_speed_part: f32 = Game("fCombatRangedGunFireWaitMovementSpeedMultMax", 1.5),
        /// Least time for a shot, to work out how long the bullets last.
        min_shot_time: f32 = Game("fCombatRangedGunShotTime", 0.1),
    }
}

settings! {
    /// How long automatic guns shoot without a pause.
    pub struct Bursts {
        /// Time to shoot to hit with much recoil.
        much_recoil_time: f32 = Game("fCombatRangedGunBurstFireTimeMin", 0.67),
        /// Time to shoot to hit with ordinary recoil.
        middle_recoil_time: f32 = Game("fCombatRangedGunBurstFireTimeMid", 1.0),
        /// Time to shoot to hit with little recoil.
        little_recoil_time: f32 = Game("fCombatRangedGunBurstFireTimeMax", 10.0),
        /// Time to shoot to hit without recoil.
        continuous_time: f32 = Game("fCombatRangedGunBurstFireTimeContinuous", 1000.0),
        /// By which part the time to hit differs with the distance.
        distance_part: f32 = Game("fCombatRangedGunBurstFireTimeDistanceMult", 0.2),
        /// By which part the time to hit differs at random.
        variance: f32 = Game("fCombatRangedGunBurstFireTimeVarianceMult", 0.15),
        /// Time to suppress with much recoil.
        much_recoil_suppressing_time: f32 = Game("fCombatRangedGunSuppressionBurstFireTimeMin", 1.5),
        /// Time to suppress with ordinary recoil.
        middle_recoil_suppressing_time: f32 = Game("fCombatRangedGunSuppressionBurstFireTimeMid", 2.0),
        /// Time to suppress with little recoil.
        little_recoil_suppressing_time: f32 = Game("fCombatRangedGunSuppressionBurstFireTimeMax", 3.0),
        /// Least time to suppress without recoil.
        min_continuous_suppressing_time: f32 = Game("fCombatRangedGunSuppressionBurstFireTimeContinuousMin", 3.0),
        /// Greatest time to suppress without recoil.
        max_continuous_suppressing_time: f32 = Game("fCombatRangedGunSuppressionBurstFireTimeContinuousMax", 6.0),
        /// By which part the time to suppress differs with the distance.
        suppressing_distance_part: f32 = Game("fCombatRangedGunSuppressionBurstFireTimeDistanceMult", 0.25),
        /// By which part the time to suppress differs at random.
        suppressing_variance: f32 = Game("fCombatRangedGunSuppressionBurstFireTimeVarianceMult", 0.25),
        /// How many times the time of a shot is added for guns that charge.
        charge_factor: f32 = Game("fCombatRangedGunChargeFireTimeMult", 8.0),
        /// Part of the gun's range that is near.
        near_part: f32 = Game("fCombatRangedGunBurstFireTimeMinDistanceMult", 0.5),
        /// Distance that is near with any gun.
        near: f32 = Game("fCombatRangedGunBurstFireTimeMinDistance", 384.0),
        /// Part of the gun's range that is far.
        far_part: f32 = Game("fCombatRangedGunBurstFireTimeMaxDistanceMult", 1.5),
        /// Distance that is far with any gun.
        far: f32 = Game("fCombatRangedGunBurstFireTimeMaxDistance", 1536.0),
        /// One end of the part that one crippled limb adds to the time.
        one_injury_part: f32 = Game("fCombatRangedGunBurstFireCrippledSingleMultMin", -0.16),
        /// The other end of the part that one crippled limb adds to the time.
        one_injury_other_part: f32 = Game("fCombatRangedGunBurstFireCrippledSingleMultMax", -0.33),
        /// One end of the part that several crippled limbs add to the time.
        several_injuries_part: f32 = Game("fCombatRangedGunBurstFireCrippledMultipleMultMin", -0.25),
        /// The other end of the part that several crippled limbs add to the time.
        several_injuries_other_part: f32 = Game("fCombatRangedGunBurstFireCrippledMultipleMultMax", -0.67),
    }
}

impl Bursts {
    /// The part that is added to the time because of the distance: more for near targets, less for far ones.
    fn by_distance(&self, gun: &Gun, distance_squared: f32, part: f32) -> f32 {
        let near = (gun.range * self.near_part).max(self.near);
        let far = (gun.range * self.far_part).min(self.far);
        stretch(distance_squared, [near * near, far * far], [part, -part])
    }
}

settings! {
    /// How long those with automatic guns wait between bursts.
    pub struct Pauses {
        /// Greatest time for those who attack most.
        bold_time: f32 = Game("fCombatRangedGunCooldownTimeMin", 0.0),
        /// Greatest time for those who do not attack by nature.
        calm_time: f32 = Game("fCombatRangedGunCooldownTimeMax", 0.5),
        /// How many times the time of a shot is added for guns that charge.
        charge_factor: f32 = Game("fCombatRangedGunChargeCooldownTimeMult", 1.0),
        /// Time that is added for much recoil.
        much_recoil_time: f32 = Game("fCombatRangedGunCooldownRecoilTimeMin", 0.4),
        /// Time that is added for ordinary recoil.
        middle_recoil_time: f32 = Game("fCombatRangedGunCooldownRecoilTimeMid", 0.75),
        /// Time that is added for little recoil.
        little_recoil_time: f32 = Game("fCombatRangedGunCooldownRecoilTimeMax", 1.5),
        /// Least time that one crippled limb adds.
        min_one_injury_time: f32 = Game("fCombatRangedGunCooldownCrippledSingleTimeMin", 0.5),
        /// Greatest time that one crippled limb adds.
        max_one_injury_time: f32 = Game("fCombatRangedGunCooldownCrippledSingleTimeMax", 1.0),
        /// Least time that several crippled limbs add.
        min_several_injuries_time: f32 = Game("fCombatRangedGunCooldownCrippledMultipleTimeMin", 1.0),
        /// Greatest time that several crippled limbs add.
        max_several_injuries_time: f32 = Game("fCombatRangedGunCooldownCrippledMultipleTimeMax", 2.0),
        /// Least part by which movement makes the time longer.
        min_speed_part: f32 = Game("fCombatRangedGunCooldownMovementSpeedMultMin", 0.5),
        /// Greatest part by which movement makes the time longer.
        max_speed_part: f32 = Game("fCombatRangedGunCooldownMovementSpeedMultMax", 1.5),
        /// By which part the time differs at random.
        variance: f32 = Game("fCombatRangedGunCooldownTimeVarianceMult", 0.33),
    }
}

/// How somebody shoots with a gun. The groups share the steadiness, and all are needed to tell how long the bullets
/// last.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gunfire {
    /// Which recoil and which movement count as little or much.
    pub steadiness: Steadiness,
    /// Shooting with guns that are not automatic.
    pub single: SingleShots,
    /// How long automatic guns shoot without a pause.
    pub bursts: Bursts,
    /// How long those with automatic guns wait between bursts.
    pub pauses: Pauses,
}

impl Settings for Gunfire {
    fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        let Self { steadiness, single, bursts, pauses } = self;
        steadiness.visit(visit);
        single.visit(visit);
        bursts.visit(visit);
        pauses.visit(visit);
    }
}

/// Part of the greatest random time that counts for how long the bullets last: two random numbers from 0 to 1,
/// multiplied, are this much on average.
const AVERAGE_WAIT: f32 = 0.25;

impl Gunfire {
    /// How likely they shoot, with the boldness of a [`Shooter`].
    pub fn chance(&self, boldness: f32) -> f32 {
        mix(self.single.min_chance, self.single.max_chance, boldness)
    }

    /// How long they wait until the next shot with a gun that is not automatic.
    pub fn wait(&self, gun: &Gun, shooter: &Shooter, purpose: Purpose, random: &mut Random) -> f32 {
        let settings = &self.single;
        let (longest, recoil_times) = match purpose {
            Purpose::Hit => (
                mix(settings.calm_wait, settings.bold_wait, shooter.boldness),
                [settings.min_recoil_time, settings.max_recoil_time],
            ),
            Purpose::Suppress => (
                mix(settings.calm_suppressing_wait, settings.bold_suppressing_wait, shooter.boldness),
                [settings.min_suppressing_recoil_time, settings.max_suppressing_recoil_time],
            ),
        };
        let gun_time = (gun.attack_delay / gun.speed - gun.shot_seconds / gun.speed).max(0.0);
        let longest = random.between(0.0, longest);
        let hesitation = random.between(0.0, longest);
        let injury_time = by_injuries(
            shooter.injuries,
            [settings.min_one_injury_time, settings.max_one_injury_time],
            [settings.min_several_injuries_time, settings.max_several_injuries_time],
            random,
        );
        let time = gun_time + hesitation + self.steadiness.by_recoil(shooter.recoil, recoil_times) + injury_time;
        let speed_parts = [settings.min_speed_part, settings.max_speed_part];
        (self.steadiness.by_speed(shooter.speed, speed_parts, random) + 1.0) * time
    }

    /// How long they shoot without a pause.
    pub fn burst(
        &self,
        gun: &Gun,
        shooter: &Shooter,
        purpose: Purpose,
        distance_squared: f32,
        random: &mut Random,
    ) -> f32 {
        let settings = &self.bursts;
        let (time, distance_part, variance) = match purpose {
            Purpose::Hit if gun.needs_bursts(shooter.recoil) => {
                (self.burst_time(shooter.recoil), settings.distance_part, settings.variance)
            }
            Purpose::Hit => (settings.continuous_time, settings.distance_part, settings.variance),
            Purpose::Suppress => {
                let times = [
                    settings.little_recoil_suppressing_time,
                    settings.middle_recoil_suppressing_time,
                    settings.much_recoil_suppressing_time,
                ];
                let time = if gun.needs_bursts(shooter.recoil) {
                    self.steadiness.by_automatic_recoil(shooter.recoil, times)
                } else {
                    random.between(settings.min_continuous_suppressing_time, settings.max_continuous_suppressing_time)
                };
                (time, settings.suppressing_distance_part, settings.suppressing_variance)
            }
        };
        let charge_time = if gun.charges { settings.charge_factor * gun.shot_seconds } else { 0.0 };
        let by_distance = settings.by_distance(gun, distance_squared, distance_part);
        let by_injuries = by_injuries(
            shooter.injuries,
            [settings.one_injury_part, settings.one_injury_other_part],
            [settings.several_injuries_part, settings.several_injuries_other_part],
            random,
        );
        let by_chance = random.between(-variance, variance);
        (by_chance + (by_distance + 1.0) + by_injuries) * (time + charge_time)
    }

    /// How long they wait until the next burst.
    pub fn pause(&self, gun: &Gun, shooter: &Shooter, random: &mut Random) -> f32 {
        let settings = &self.pauses;
        let longest = random.between(0.0, mix(settings.calm_time, settings.bold_time, shooter.boldness));
        let hesitation = random.between(0.0, longest);
        let charge_time = if gun.charges { settings.charge_factor * gun.shot_seconds } else { 0.0 };
        let injury_time = by_injuries(
            shooter.injuries,
            [settings.min_one_injury_time, settings.max_one_injury_time],
            [settings.min_several_injuries_time, settings.max_several_injuries_time],
            random,
        );
        let time = self.recoil_pause(shooter.recoil) + (charge_time + hesitation) + injury_time;
        let speed_parts = [settings.min_speed_part, settings.max_speed_part];
        let by_speed = self.steadiness.by_speed(shooter.speed, speed_parts, random);
        (random.between(-settings.variance, settings.variance) + 1.0 + by_speed) * time
    }

    /// How long it takes until they have to load the gun, if there are `bullets` in it. A gun without room for bullets
    /// is never loaded.
    pub fn time_until_reload(&self, gun: &Gun, shooter: &Shooter, bullets: u32) -> f32 {
        if gun.capacity == 0 {
            return f32::MAX;
        }
        let shots = gun.shots_before_loading(bullets) as f32;
        if gun.is_automatic {
            let burst = self.burst_time(shooter.recoil);
            let pause = mix(self.pauses.calm_time, self.pauses.bold_time, shooter.boldness) * AVERAGE_WAIT;
            let bursts = shots / (gun.shots_per_second * burst);
            bursts * (self.recoil_pause(shooter.recoil) + pause + burst)
        } else {
            let settings = &self.single;
            let (delay, shot) = (gun.attack_delay / gun.speed, gun.shot_seconds / gun.speed);
            // With a speed of 0, `shot` may be undefined. Then the least time counts, and not an endless delay.
            let shot = if delay > shot { delay } else { shot }.max(settings.min_shot_time);
            let wait = mix(settings.calm_wait, settings.bold_wait, shooter.boldness) * AVERAGE_WAIT;
            let recoil_times = [settings.min_recoil_time, settings.max_recoil_time];
            (self.steadiness.by_recoil(shooter.recoil, recoil_times) + (wait + shot)) * shots
        }
    }

    /// How long a burst to hit takes with this `recoil`.
    fn burst_time(&self, recoil: f32) -> f32 {
        let Bursts { little_recoil_time, middle_recoil_time, much_recoil_time, .. } = self.bursts;
        self.steadiness.by_automatic_recoil(recoil, [little_recoil_time, middle_recoil_time, much_recoil_time])
    }

    /// How much longer a pause between bursts is because of this `recoil`.
    fn recoil_pause(&self, recoil: f32) -> f32 {
        let Pauses { little_recoil_time, middle_recoil_time, much_recoil_time, .. } = self.pauses;
        self.steadiness.by_automatic_recoil(recoil, [little_recoil_time, middle_recoil_time, much_recoil_time])
    }
}

/// The least of the `times` that somebody's guns have until they are loaded. Without a gun there is no limit.
pub fn first_reload(times: impl IntoIterator<Item = f32>) -> f32 {
    times.into_iter().fold(f32::MAX, f32::min)
}

settings! {
    /// Where somebody loads a gun.
    pub struct Reloading {
        /// Chance to go behind cover first for those who only attack.
        bold_cover_chance: f32 = Game("fCombatRangedGunReloadBehindCoverChanceMin", 0.0),
        /// Chance to go behind cover first for those between the two.
        even_cover_chance: f32 = Game("fCombatRangedGunReloadBehindCoverChanceMid", 0.75),
        /// Chance to go behind cover first for those who only protect themselves.
        careful_cover_chance: f32 = Game("fCombatRangedGunReloadBehindCoverChanceMax", 1.0),
    }
}

impl Reloading {
    /// How likely they go behind cover to load.
    pub fn cover_chance(&self, temper: &Temper) -> f32 {
        lean(temper.caution(), [self.bold_cover_chance, self.even_cover_chance, self.careful_cover_chance])
    }
}

#[cfg(test)]
mod tests {
    use super::{Accuracy, Aim, Gun, Gunfire, Hold, Injuries, Recoil, Shooter, Target, first_reload};

    const RIFLE: Gun = Gun {
        shot_seconds: 0.25,
        attack_delay: 0.5,
        speed: 1.0,
        shots_per_second: 4.0,
        capacity: 10,
        range: 1000.0,
        is_automatic: false,
        charges: false,
        loads_each_shot: false,
        projectiles: 1,
        is_continuous: false,
        explosion_radius: 0.0,
        aim: Some(Aim { min_cone: 2.0, sights_cone_factor: 0.5, recoil: 3.0, hip_recoil_factor: 2.0 }),
    };
    const SHOOTER: Shooter = Shooter { boldness: 1.0, recoil: 1.0, injuries: Injuries::None, speed: 0.0 };

    #[test]
    fn recoil_grows_with_injuries_and_rate() {
        let recoil = |gun: &Gun, hold, injuries| Recoil::default().of(gun, hold, injuries);
        assert_eq!(recoil(&RIFLE, Hold::Sighted, Injuries::None), 3.0);
        assert_eq!(recoil(&RIFLE, Hold::Hip, Injuries::Several), 18.0);
        assert_eq!(recoil(&Gun { is_automatic: true, ..RIFLE }, Hold::Sighted, Injuries::One), 24.0);
        assert_eq!(recoil(&RIFLE, Hold::Rested, Injuries::One), 0.0);
    }

    #[test]
    fn bullets_last_longer_with_fewer_shots() {
        let gunfire = Gunfire::default();
        let time = |gun: &Gun, bullets| gunfire.time_until_reload(gun, &SHOOTER, bullets);
        assert_eq!([time(&RIFLE, 10), time(&RIFLE, 0)], [5.0, 0.0]);
        assert_eq!(time(&Gun { loads_each_shot: true, ..RIFLE }, 10), 0.5);
        assert_eq!(time(&Gun { capacity: 0, ..RIFLE }, 10), f32::MAX);
        assert_eq!(first_reload([5.0, 0.5, 7.0]), 0.5);
        assert_eq!(first_reload([]), f32::MAX);
    }

    #[test]
    fn big_targets_are_hit_from_farther_away() {
        let range = |width| Accuracy::default().range(&RIFLE, Some(Target::Actor { width, height: 128.0 }));
        // A radius of 32 in two fifths of one degree.
        assert!((range(64.0) - 4_583.66).abs() < 0.01, "{}", range(64.0));
        assert_eq!(range(4.0), 512.0);
        assert!(range(500.0) > 9_000.0);
    }
}
