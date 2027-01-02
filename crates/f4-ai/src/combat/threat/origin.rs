//! How threats come into the world.

use f4_core::formulas::explosions::Falloff;
use f4_forms::{explosion::Explosion, projectile::Projectile};
use f4_world::{
    ReferenceKey,
    time::{Clock, TimeStamp, Timer},
};
use glam::Vec3;

use super::{Kind, Sources, Threat, ThreatFlags, ThreatSettings, Threats};
use crate::combat::state::ThreatId;

/// What a threat comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cause {
    /// The thing itself.
    pub reference: ReferenceKey,
    /// Its number.
    pub id: ThreatId,
}

/// Something that leaves a weapon or a hand.
#[derive(Clone, Copy, Debug)]
pub struct Shot<'a> {
    /// What flies.
    pub cause: Cause,
    /// Its record.
    pub record: &'a Projectile,
    /// How it explodes, if it does.
    pub explosion: Option<&'a Explosion>,
    /// Whom it belongs to, who does not have to fear it while it flies.
    pub owner: Option<ReferenceKey>,
    /// Who shot it, if that is a person.
    pub shooter: Option<Shooter>,
    /// How fast it is. Nothing if it hits at once.
    pub speed: Option<f32>,
    /// How far it flies.
    pub range: f32,
    /// How much it hurts by itself.
    pub damage: f32,
    /// How much health the spell takes that it carries.
    pub spell_damage: f32,
    /// How fast it falls, as a factor for the gravity of the world.
    pub gravity: f32,
    /// Seconds until it explodes.
    pub explodes_in: f32,
    /// How wide flames are, in radians. Only flames have that.
    pub flame_spread: Option<f32>,
    /// Whether it is a cone that flies.
    pub is_cone: bool,
    /// Whether it is inside of a building.
    pub is_indoors: bool,
}

/// Who shot something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shooter {
    /// Who it is.
    pub cause: Cause,
    /// For the player: how far away the game helps to aim. Nobody has to fear shots beyond that.
    pub aim_help_distance: Option<f32>,
}

/// What makes a projectile explode, other than a hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// Somebody comes near.
    Nearness,
    /// Its time is over.
    Time,
}

/// Somebody who begins to strike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    /// Who strikes.
    pub cause: Cause,
    /// Whom they want to hit. Nobody else has to fear it. Nothing for the player, whose blows are for everybody.
    pub target: Option<ReferenceKey>,
    /// How much it would hurt.
    pub damage: f32,
    /// How far it reaches, with the body of who strikes.
    pub reach: f32,
    /// How high they are.
    pub height: f32,
    /// The angle of the strike as the attack has it, in degrees.
    pub angle: f32,
}

impl Trigger {
    /// What sets off a projectile, if its explosion does not need a hit.
    pub fn of(record: &Projectile) -> Option<Self> {
        if record.flags & Projectile::HAS_OTHER_TRIGGER == 0 {
            None
        } else if record.explosion_distance > 0.0 {
            Some(Self::Nearness)
        } else if record.explosion_time > 0.0 {
            Some(Self::Time)
        } else {
            None
        }
    }
}

impl ThreatSettings {
    /// How far away from an explosion one should be. Nothing if it is too weak or too small to matter.
    pub fn explosion_radius(&self, explosion: &Explosion) -> Option<f32> {
        if explosion.damage <= self.explosion_min_damage {
            return None;
        }
        let falloff = Falloff { inner_radius: explosion.inner_radius, outer_radius: explosion.outer_radius };
        let radius = falloff.distance_of_damage(explosion.damage, self.explosion_min_damage);
        Some(radius).filter(|&radius| radius > self.explosion_min_radius)
    }
}

/// A threat before it is known where its source is.
fn unplaced(kind: Kind, cause: Cause, [begins_in, ends_in]: [f32; 2], clock: Clock) -> Threat {
    Threat {
        id: cause.id,
        kind,
        source: Some(cause.reference),
        owner: Some(cause.reference),
        target: None,
        place: Vec3::ZERO,
        rotation: Vec3::ZERO,
        velocity: Vec3::ZERO,
        radius: 0.0,
        length: 0.0,
        height: 0.0,
        spread: 0.0,
        gravity: 1.0,
        damage: 0.0,
        begins_at: TimeStamp::from_now(begins_in, clock),
        ends_at: TimeStamp::from_now(ends_in, clock),
        flags: ThreatFlags::empty(),
        velocity_timer: Timer::STOPPED,
    }
}

impl Threats {
    /// Adds what somebody shot or threw: something that flies, a line of fire if it is fast, or an explosion if it waits
    /// for somebody or some time.
    ///
    /// Shots of nobody are no line of fire, and what does no damage is no threat.
    pub fn add_shot(&mut self, shot: &Shot<'_>, sources: &impl Sources, settings: &ThreatSettings, clock: Clock) {
        let record = shot.record;
        let speed = shot.speed.unwrap_or(f32::MAX);
        let is_line = speed > settings.line_speed;
        let (mut kind, cause, mut length) = if is_line {
            let Some(Shooter { cause, aim_help_distance }) = shot.shooter else { return };
            (Kind::LineOfFire, cause, shot.range.min(aim_help_distance.unwrap_or(f32::MAX)))
        } else {
            (Kind::Projectile, shot.cause, 0.0)
        };

        let mut radius = record.radius;
        let mut damage = shot.damage;
        let mut seconds = None;
        if let Some(explosion) = shot.explosion.filter(|_| record.flags & Projectile::EXPLODES != 0) {
            damage += explosion.damage;
            match Trigger::of(record) {
                Some(Trigger::Nearness) => {
                    kind = Kind::Explosion;
                    seconds = Some([0.0, settings.mine_time]);
                    radius = record.explosion_distance * if shot.is_indoors { 1.0 } else { settings.mine_outside };
                }
                Some(Trigger::Time) => {
                    let Some(reach) = settings.explosion_radius(explosion) else { return };
                    kind = Kind::Explosion;
                    let begins_in = settings.grenade_time.min((shot.explodes_in - settings.grenade_time).max(0.0));
                    seconds = Some([begins_in, shot.explodes_in]);
                    radius = reach;
                }
                None => {}
            }
        }
        if radius < 0.0 {
            return;
        }

        let spread = match shot.flame_spread {
            Some(spread) => {
                length = record.range;
                spread
            }
            None if shot.is_cone => record.spread.to_radians(),
            None => 0.0,
        };
        let seconds = seconds.unwrap_or([0.0, settings.projectile_distance / speed]);
        let mut threat = Threat {
            damage: damage + shot.spell_damage,
            radius: settings.margin + radius,
            length,
            spread,
            gravity: shot.gravity,
            flags: ThreatFlags::SHOT,
            ..unplaced(kind, cause, seconds, clock)
        };
        match kind {
            Kind::LineOfFire => {
                threat.length = length.min(settings.line_max_length);
                threat.ends_at = TimeStamp::from_now(settings.line_time, clock);
                threat.flags |= ThreatFlags::CONTINUOUS;
            }
            Kind::Projectile => {
                threat.owner = shot.owner;
                threat.flags.set(ThreatFlags::CONTINUOUS, shot.flame_spread.is_some());
            }
            Kind::Explosion | Kind::Melee => {}
        }
        self.add(threat, sources, settings, clock);
    }

    /// Adds something that will explode in so many seconds, such as a car that burns.
    pub fn add_explosion(
        &mut self,
        cause: Cause,
        explosion: &Explosion,
        seconds: f32,
        sources: &impl Sources,
        settings: &ThreatSettings,
        clock: Clock,
    ) {
        if let Some(radius) = settings.explosion_radius(explosion) {
            let threat = unplaced(Kind::Explosion, cause, [0.0, seconds], clock);
            self.add(Threat { damage: explosion.damage, radius, ..threat }, sources, settings, clock);
        }
    }

    /// Adds the blow of somebody who begins to strike.
    pub fn add_blow(&mut self, blow: &Blow, sources: &impl Sources, settings: &ThreatSettings, clock: Clock) {
        let threat = Threat {
            target: blow.target,
            damage: blow.damage,
            length: blow.reach,
            height: blow.height,
            spread: blow.angle,
            ..unplaced(Kind::Melee, blow.cause, [settings.melee_time; 2], clock)
        };
        self.add(threat, sources, settings, clock);
    }

    fn add(&mut self, mut threat: Threat, sources: &impl Sources, settings: &ThreatSettings, clock: Clock) {
        if threat.damage <= 0.0 {
            return;
        }
        if let Some(source) = threat.source {
            threat.follow(source, sources);
            threat.update_velocity(source, sources, settings, clock);
        }
        self.insert(threat, clock);
    }
}
