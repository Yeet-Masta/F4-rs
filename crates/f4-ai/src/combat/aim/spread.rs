//! How far shots go astray, and how a weapon kicks.
//!
//! Shots go anywhere within a cone around where somebody aims. Each shot makes it wider, and after a while it gets narrow
//! again. Who moves has a wide one. A shot also pulls the weapon up and to the side, and the more so the longer somebody
//! goes on. A spring brings it back.

use std::f32::consts::{PI, TAU};

use f4_core::{
    maths::{AngleOrder, rotation},
    random::Random,
    settings::settings,
};
use f4_forms::equipment::AimModel;
use glam::{Vec2, Vec3};

use super::angles;
use crate::combat::formulas::{Injuries, mix};

settings! {
    /// How shots spread and weapons kick.
    pub struct Handling {
        /// Milliseconds without a shot after which a row of shots is over.
        row_pause: u32 = Game("uAimModelContinuousShotBreakMs", 200),
        /// Milliseconds without a shot after which the weapon comes back.
        recoil_pause: u32 = Game("uAimModelRecoilDecreaseDelayMs", 200),
        /// How hard a shot pulls the weapon.
        recoil_force: f32 = Game("fAimModelRecoilSpringForce", 3000.0),
        /// How much more a weapon kicks with each shot of a row: above 1, the last ones make the difference.
        runaway: f32 = Game("fAimModelRecoilRunawayExp", 3.0),
        /// How far to the side it can be pulled, in degrees.
        most_sideways: f32 = Game("fAimModelRecoilMaxYawDeg", 5.0),
        /// How much the movement of the player counts while they look through the sights.
        sighted_movement: f32 = Game("fAimModelPlayerMovementIronSightsConeMult", 0.0),

        /// Factor for the sides to which a weapon kicks, with a crippled arm.
        arc_one_injury: f32 = Game("fAimModelRecoilArcDegSingleCrippledLimbMult", 2.0),
        /// The same with more than one.
        arc_several_injuries: f32 = Game("fAimModelRecoilArcDegMultipleCrippledLimbMult", 3.0),
        /// Factor for the least kick, with a crippled arm.
        least_kick_one_injury: f32 = Game("fAimModelRecoilMinDegSingleCrippledLimbMult", 2.0),
        /// The same with more than one.
        least_kick_several_injuries: f32 = Game("fAimModelRecoilMinDegMultipleCrippledLimbMult", 3.0),
        /// Factor for the greatest kick, with a crippled arm.
        greatest_kick_one_injury: f32 = Game("fAimModelRecoilMaxDegSingleCrippledLimbMult", 2.0),
        /// The same with more than one.
        greatest_kick_several_injuries: f32 = Game("fAimModelRecoilMaxDegMultipleCrippledLimbMult", 3.0),
        /// Factor for the cone through the sights, with a crippled arm.
        sights_one_injury: f32 = Game("fAimModelConeIronSightsSingleCrippledLimbMult", 2.0),
        /// The same with more than one.
        sights_several_injuries: f32 = Game("fAimModelConeIronsightsMultipleCrippledLimbMult", 3.0),
        /// Factor for the **widest** cone with a crippled arm. The name says the narrowest one, but the original has
        /// these and the next two the wrong way around.
        widest_one_injury: f32 = Game("fAimModelMinConeSingleCrippledLimbMult", 2.0),
        /// The same with more than one.
        widest_several_injuries: f32 = Game("fAimModelMinConeMultipleCrippledLimbMult", 3.0),
        /// Factor for the **narrowest** cone with a crippled arm.
        narrowest_one_injury: f32 = Game("fAimModelMaxConeSingleCrippledLimbMult", 2.0),
        /// The same with more than one.
        narrowest_several_injuries: f32 = Game("fAimModelMaxConeMultipleCrippledLimbMult", 3.0),
        /// Added to both of these factors for somebody with a crippled head.
        head_injury: f32 = Game("fAimModelConePerceptionCrippledLimbMult", 1.5),
        /// Whether injuries make the cone wider for the player too.
        player_has_injuries: bool = Game("bAimModelCrippledLimbsAffectPlayer", true),

        /// Factor for the cone of anybody but the player who looks through the sights.
        others_sights: f32 = Game("fAimModelAIIronSightsConeMult", 0.3),
        /// The least factor for the player who does so while one sees them from behind.
        player_sights_from_behind: f32 = Game("fAimModelPlayer3rdSightsConeMultMin", 0.2),
        /// Degrees that the narrowest cone of anybody but the player gets if they are not accurate at all.
        narrowest_inaccurate: f32 = Game("fAimModelAIAccuracyConeMinExtentOffsetMin", 5.0),
        /// The same if they are perfectly accurate.
        narrowest_accurate: f32 = Game("fAimModelAIAccuracyConeMinExtentOffsetMax", 0.0),
        /// Degrees that the widest cone of anybody but the player gets if they are not accurate at all.
        widest_inaccurate: f32 = Game("fAimModelAIAccuracyConeMaxExtentOffsetMin", 10.0),
        /// The same if they are perfectly accurate.
        widest_accurate: f32 = Game("fAimModelAIAccuracyConeMaxExtentOffsetMax", 0.0),
        /// The narrowest cone never has more degrees than this.
        narrowest_limit: f32 = Game("fAimModelFireConeAngleLimitMin", 20.0),
        /// The widest cone never has more degrees than this.
        widest_limit: f32 = Game("fAimModelFireConeAngleLimitMax", 30.0),
    }
}

/// Who holds a weapon, as far as it matters for their shots.
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each of them is asked for by itself")]
pub struct Holder {
    /// Whether they look through the sights.
    pub is_sighted: bool,
    /// Whether they sneak.
    pub is_sneaking: bool,
    /// Whether they sprint.
    pub is_sprinting: bool,
    /// How fast they move: 1 for walking and 2 for running.
    pub pace: f32,
    /// How badly their arms are hurt.
    pub injuries: Injuries,
    /// Whether their head is crippled.
    pub has_head_injury: bool,
    /// What their perks make of a cone of 1.
    pub perks: f32,
    /// What kind of person they are.
    pub shooter: Shooter,
}

/// What kind of person holds a weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shooter {
    /// The player.
    Player {
        /// Whether one sees them from behind, and no scope fills the picture.
        is_seen_from_behind: bool,
    },
    /// Anybody else.
    Other {
        /// How well they shoot, from 0 to 1.
        accuracy: f32,
    },
}

/// Something that follows a goal as if a spring pulled it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pulled {
    place: Vec2,
    velocity: Vec2,
}

impl Pulled {
    fn follow(&mut self, goal: Vec2, force: f32, seconds: f32) {
        let frequency = force.sqrt();
        let away = self.place - goal;
        let decay = (-(frequency * seconds)).exp();
        let offset = (away + (self.velocity + away * frequency) * seconds) * decay;
        self.velocity = (self.velocity - (self.velocity * frequency + away * force) * seconds) * decay;
        self.place = goal + offset;
    }
}

/// How far shots with a weapon go astray at the moment, and how it kicks.
///
/// Angles are in radians: to the right, and up for the kick but down for directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    /// How the weapon is made.
    pub model: AimModel,
    /// How wide the cone is, from 0 for the narrowest one to 1 for the widest.
    pub width: f32,
    /// Milliseconds since the last shot.
    since_shot: f32,
    /// How many shots there were without a pause.
    shots: u32,
    /// How far the weapon was pulled by shots. It sinks slowly.
    pull: Pulled,
    /// How far it is from where somebody wants it. It follows `pull` quickly.
    kick: Pulled,
    /// The kick that was already passed on.
    passed_on: Vec2,
    /// Where the player aimed before the shots.
    before: Vec2,
}

impl Spread {
    /// That of a weapon that nobody has shot with yet.
    pub fn new(model: AimModel) -> Self {
        let (pull, kick) = Default::default();
        Self { model, width: 0.0, since_shot: 0.0, shots: 0, pull, kick, passed_on: Vec2::ZERO, before: Vec2::ZERO }
    }

    /// Lets time pass.
    pub fn update(&mut self, holder: &Holder, settings: &Handling, seconds: f32) {
        const MILLISECONDS: f32 = 1000.0;
        const HALF: f32 = 0.5;

        self.since_shot += seconds * MILLISECONDS;
        let is_after = |milliseconds: u32, since_shot: f32| since_shot > milliseconds as f32;
        if is_after(self.model.recovery_delay, self.since_shot) {
            self.width = (self.width - seconds * self.model.recovery).max(0.0);
        }
        let movement = if holder.is_sprinting { 1.0 } else { (holder.pace * HALF).clamp(0.0, 1.0) };
        let movement = match holder.shooter {
            Shooter::Player { .. } if holder.is_sighted => movement * settings.sighted_movement,
            Shooter::Player { .. } | Shooter::Other { .. } => movement,
        };
        self.width = self.width.max(movement);
        if is_after(settings.row_pause, self.since_shot) {
            self.shots = 0;
        }
        if is_after(settings.recoil_pause, self.since_shot) {
            let sights = if holder.is_sighted { self.model.recoil_spring_aiming } else { 1.0 };
            self.pull.follow(Vec2::ZERO, self.model.recoil_spring * sights, seconds);
        }
        self.kick.follow(self.pull.place, settings.recoil_force, seconds);
    }

    /// Makes the cone wider and pulls the weapon, as somebody shot.
    pub fn shoot(&mut self, holder: &Holder, settings: &Handling, random: &mut Random) {
        const HALF: f32 = 0.5;

        self.since_shot = 0.0;
        let model = &self.model;
        let injuries = holder.injuries;
        let arc = by_injuries(injuries, settings.arc_one_injury, settings.arc_several_injuries) * model.recoil_arc;
        let least = by_injuries(injuries, settings.least_kick_one_injury, settings.least_kick_several_injuries)
            * model.least_recoil;
        let greatest =
            by_injuries(injuries, settings.greatest_kick_one_injury, settings.greatest_kick_several_injuries)
                * model.greatest_recoil;
        let side = HALF.to_radians() * arc;
        let direction = random.between(-side, side) + model.recoil_arc_turn.to_radians();

        let missing = 1.0 - if greatest > 0.0 { least / greatest } else { 1.0 };
        let row = match model.runaway_shots {
            0 => 1.0,
            most => self.shots as f32 / most as f32,
        };
        let growth = row.powf(settings.runaway).clamp(0.0, 1.0);
        let strength = missing * greatest * growth + least;
        let strength = if holder.is_sighted { strength } else { strength * model.recoil_from_hip };

        let pulled = self.pull.place + Vec2 { x: direction.sin(), y: direction.cos() } * strength.to_radians();
        let most_sideways = settings.most_sideways.to_radians();
        // A weapon only kicks to the right.
        let sideways = if pulled.x > most_sideways { most_sideways } else { pulled.x.max(0.0) };
        self.pull.place = Vec2 { x: sideways, ..pulled };
        self.width = (model.angle_per_shot + self.width).min(1.0);
        self.shots = self.shots.wrapping_add(1);
    }

    /// How far the kick turns somebody since the last time that this was asked. `aim` is where the player aims now,
    /// with a positive angle for up: what they pull back themselves does not come back a second time.
    pub fn take_kick(&mut self, aim: Option<Vec2>) -> Vec2 {
        /// What is shorter than this counts as no kick at all.
        const NOTHING: f32 = 0.0001;

        let turned = self.kick.place - self.passed_on;
        if let Some(aim) = aim {
            let [kick, pull] = [self.kick.place, self.pull.place].map(Vec2::length_squared);
            if kick < NOTHING && pull < NOTHING {
                self.before = aim;
            } else if pull < kick {
                let part = |now: f32, pull: f32| if pull > 0.0 { (now / pull).clamp(0.0, 1.0) } else { 0.0 };
                let since = aim - self.before;
                let left = Vec2 { x: part(since.x, self.pull.place.x), y: part(since.y, self.pull.place.y) };
                self.pull.place *= left;
                self.kick.place *= left;
            }
        }
        self.passed_on = self.kick.place;
        turned
    }

    /// The radius of the narrowest and that of the widest cone.
    pub fn radii(&self, holder: &Holder, settings: &Handling) -> [f32; 2] {
        /// The records have the whole angle.
        const HALF: f32 = 0.5;

        let model = &self.model;
        let injuries = holder.injuries;
        let stance = if holder.is_sneaking { model.sneaking } else { 1.0 };
        let sights = if holder.is_sighted {
            let sights = match holder.shooter {
                Shooter::Player { is_seen_from_behind: true } => model.aiming.max(settings.player_sights_from_behind),
                Shooter::Player { is_seen_from_behind: false } => model.aiming,
                Shooter::Other { .. } => settings.others_sights,
            };
            sights * by_injuries(injuries, settings.sights_one_injury, settings.sights_several_injuries)
        } else {
            1.0
        };
        let [mut narrowest, mut widest] = [1.0; 2];
        if matches!(holder.shooter, Shooter::Other { .. }) || settings.player_has_injuries {
            let head = if holder.has_head_injury { settings.head_injury } else { 0.0 };
            widest = by_injuries(injuries, settings.widest_one_injury, settings.widest_several_injuries) + head;
            narrowest =
                by_injuries(injuries, settings.narrowest_one_injury, settings.narrowest_several_injuries) + head;
        }
        let [more_narrowest, more_widest] = match holder.shooter {
            Shooter::Player { .. } => [0.0; 2],
            Shooter::Other { accuracy } => [
                mix(settings.narrowest_inaccurate, settings.narrowest_accurate, accuracy),
                mix(settings.widest_inaccurate, settings.widest_accurate, accuracy),
            ],
        };
        let scale = HALF * stance * sights * holder.perks;
        [
            (scale * narrowest * model.least_angle + more_narrowest).min(settings.narrowest_limit).to_radians(),
            (scale * widest * model.greatest_angle + more_widest).min(settings.widest_limit).to_radians(),
        ]
    }

    /// The radius of the cone at the moment, such as for the crosshair.
    pub fn radius(&self, holder: &Holder, settings: &Handling) -> f32 {
        let [narrowest, widest] = self.radii(holder, settings);
        (widest - narrowest) * self.width + narrowest
    }

    /// Where `count` projectiles of one shot go that somebody aims along `aim`: a compass heading, and how far down.
    /// `factor` is for the radius of the cone.
    ///
    /// They keep some distance from each other, as far as a few attempts allow it.
    pub fn directions(
        &self,
        aim: Vec2,
        factor: f32,
        count: usize,
        holder: &Holder,
        settings: &Handling,
        random: &mut Random,
    ) -> Vec<Vec2> {
        const ATTEMPTS: usize = 10;
        /// How much of the area that belongs to each projectile has to be free.
        const FREE: f32 = 0.25;

        if count == 0 {
            return Vec::new();
        }
        let radius = self.radius(holder, settings) * factor;
        let free = radius * PI * radius * FREE / count as f32;
        let mut astray = Vec::new();
        for _ in 0..ATTEMPTS {
            if astray.len() >= count {
                break;
            }
            let new = Astray::any(radius, random);
            if astray.iter().all(|other| new.distance_squared(other) >= free) {
                astray.push(new);
            }
        }
        while astray.len() < count {
            astray.push(Astray::any(radius, random));
        }
        let along = rotation::from_angles(AngleOrder::Zxy, Vec3 { x: aim.y, y: 0.0, z: aim.x });
        astray.into_iter().map(|astray| angles::aim_along(along * astray.forward())).collect()
    }
}

fn by_injuries(injuries: Injuries, one: f32, several: f32) -> f32 {
    match injuries {
        Injuries::None => 1.0,
        Injuries::One => one,
        Injuries::Several => several,
    }
}

/// How a projectile leaves the middle of the cone.
#[derive(Clone, Copy, Debug)]
struct Astray {
    /// To which side.
    side: f32,
    /// How far.
    angle: f32,
}

impl Astray {
    fn any(radius: f32, random: &mut Random) -> Self {
        Self { side: random.between(0.0, TAU), angle: random.between(0.0, radius) }
    }

    fn distance_squared(&self, other: &Self) -> f32 {
        let between = self.side - other.side;
        let between = if between > PI {
            (between + PI) % TAU - PI
        } else if between < -PI {
            (between + PI) % TAU + PI
        } else {
            between
        };
        other.angle * other.angle + self.angle * self.angle - self.angle * 2.0 * other.angle * between.abs().cos()
    }

    /// The direction, if the middle of the cone is to the front.
    fn forward(&self) -> Vec3 {
        rotation::from_angles(AngleOrder::Zyx, Vec3 { x: self.angle, y: self.side, z: 0.0 }) * Vec3::Y
    }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use f4_forms::equipment::AimModel;
    use glam::Vec2;

    use super::{Handling, Holder, Shooter, Spread};
    use crate::combat::formulas::Injuries;

    /// The player, who stands still and shoots from the hip.
    const PLAYER: Holder = Holder {
        is_sighted: false,
        is_sneaking: false,
        is_sprinting: false,
        pace: 0.0,
        injuries: Injuries::None,
        has_head_injury: false,
        perks: 1.0,
        shooter: Shooter::Player { is_seen_from_behind: false },
    };

    #[test]
    fn cones_grow_with_shots_and_shrink_after_them() {
        let (settings, mut random) = (Handling::default(), Random::new(1));
        let mut spread = Spread::new(AimModel::default());
        let narrowest = spread.radius(&PLAYER, &settings);
        // The record has 2 degrees from side to side.
        assert!((narrowest - 1_f32.to_radians()).abs() < 1e-6);
        (0..3).for_each(|_| spread.shoot(&PLAYER, &settings, &mut random));
        assert!((spread.width - 0.9).abs() < 1e-6);
        spread.update(&PLAYER, &settings, 0.05);
        assert!((spread.width - 0.9).abs() < 1e-6, "it takes longer until it shrinks");
        spread.update(&PLAYER, &settings, 0.1);
        assert!((spread.width - 0.7).abs() < 1e-6);
        spread.update(&Holder { pace: 2.0, ..PLAYER }, &settings, 0.1);
        assert_eq!(spread.width, 1.0, "who runs cannot aim");
    }

    #[test]
    fn a_kick_goes_up_and_comes_back() {
        let (settings, mut random) = (Handling::default(), Random::new(1));
        let mut spread = Spread::new(AimModel::default());
        spread.shoot(&PLAYER, &settings, &mut random);
        let mut height = 0.0;
        let mut highest = 0.0_f32;
        for _ in 0..200 {
            spread.update(&PLAYER, &settings, 0.02);
            height += spread.take_kick(None).y;
            highest = highest.max(height);
        }
        assert!(highest > 0.001 && height.abs() < highest * 0.01, "{highest} {height}");
    }

    #[test]
    fn projectiles_stay_in_the_cone_and_apart() {
        let (settings, mut random) = (Handling::default(), Random::new(1));
        let spread = Spread { width: 1.0, ..Spread::new(AimModel::default()) };
        let radius = spread.radius(&PLAYER, &settings);
        let all = spread.directions(Vec2::ZERO, 1.0, 3, &PLAYER, &settings, &mut random);
        assert!(all.iter().all(|it| it.length() <= radius * 1.001), "{all:?}");
        assert!(all[0].distance(all[1]) > radius * 0.2 && all[1].distance(all[2]) > radius * 0.2, "{all:?}");
        assert!(spread.directions(Vec2::ZERO, 1.0, 0, &PLAYER, &settings, &mut random).is_empty());
    }
}
