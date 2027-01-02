//! Where somebody turns, and where their shot goes.
//!
//! Dice have decided before whether a shot hits. One that does flies right at the limb and hits nobody else. One that
//! does not flies past the nearest side of the target.

use std::f32::consts::PI;

use f4_ai::{combat::aim::angle_to_hit, perks::Place};
use f4_core::settings::settings;
use f4_forms::{camera::CameraShot, projectile::Projectile as Record};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::command::{Command, State};
use crate::projectile::{State as Flying, flight::GRAVITY};

/// More than 0 if perks let shots go through somebody.
pub const PENETRATION: Place = Place(0x69);

settings! {
    /// How shots fly.
    pub struct AimSettings {
        /// By how many degrees a shot misses at most that should.
        most_miss: f32 = Ini("fVATSProjectileMissLimitDeg:VATS", 5.0),
        /// A beam is hidden if it leaves the weapon at a greater angle than this, in degrees.
        hide_angle: f32 = Ini("fVATSProjectileHide3DAngleDeg:VATS", 20.0),
        /// Factor for how wide shots spread.
        spread: f32 = Game("fVATSConeOfFireMult", 0.2),
        /// The same for weapons that fire several at once.
        pellet_spread: f32 = Game("fVATSConeOfFireMultShotgun", 0.8),
    }
}

/// What is at the end of a shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// A body that physics moves: its center of mass, and its speed in units for each second.
    Moving(Vec3, Vec3),
    /// A body that stands still, by two corners of the box around it.
    Still([Vec3; 2]),
    /// Something without a body, by the middle of its model.
    Bounds(Vec3),
    /// Something without any size.
    Node,
}

/// A weapon that somebody fires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Firing {
    /// How many things leave it at once.
    pub pellets: u8,
    /// Whether it fires on and on.
    pub is_automatic: bool,
}

/// Somebody who fires now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gunner {
    /// Where the shot begins.
    pub origin: Vec3,
    /// Where the player's own eyes are, for the player. Their beams begin there.
    pub eyes: Option<Vec3>,
    /// Where the muzzle points, if the weapon has one.
    pub muzzle: Option<Vec3>,
    /// The weapon.
    pub weapon: Option<Firing>,
    /// Where they look: heading and pitch, in radians.
    pub look: [f32; 2],
    /// Whether their perks let shots go through people: see [`PENETRATION`].
    pub penetrates: bool,
}

/// Whom they fire at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// Where the node is at which the command aims.
    pub node: Vec3,
    /// What physics knows of it.
    pub goal: Goal,
    /// Two corners of the box around all of their body, for an actor.
    pub body: Option<[Vec3; 2]>,
}

/// What is shot.
#[derive(Clone, Copy, Debug)]
pub struct Bullet<'a> {
    /// Its record.
    pub record: &'a Record,
    /// Whether it takes the place of another one for the camera: see [`uses_other_projectile`].
    pub is_for_camera: bool,
}

/// How a shot leaves the weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launch {
    /// Where it begins.
    pub origin: Vec3,
    /// Its heading, in radians.
    pub heading: f32,
    /// How far down it goes, in radians.
    pub pitch: f32,
    /// What else is true of it: whether it flies past what is near, goes through people, or misses on purpose.
    pub state: Flying,
    /// Whether it leaves a trace, whichever shot in a row it is. Nothing says that this is as always.
    pub tracer: Option<bool>,
    /// Whether one sees it at all.
    pub is_visible: bool,
    /// How the cone of the weapon counts, for shots that hit.
    pub spread: Option<Spread>,
    /// What it hits.
    pub target: Option<ReferenceKey>,
    /// The limb, for shots that hit.
    pub limb: Option<u8>,
}

/// How shots spread that hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    /// Whether the cone counts even if it would not otherwise.
    pub is_forced: bool,
    /// Factor for its width.
    pub factor: f32,
}

/// Whether another projectile takes the place of the usual one, for shots of the camera that hide traces.
pub fn uses_other_projectile(shot: Option<&CameraShot>, record: &Record) -> bool {
    record.vats.is_some() && shot.is_some_and(|shot| shot.flags & CameraShot::NO_TRACER != 0)
}

/// How much something falls in each second. What is thrown falls as anything does.
fn fall(record: &Record) -> Option<f32> {
    if record.flags & Record::GRENADE != 0 { Some(1.0) } else { Some(record.gravity).filter(|&gravity| gravity > 0.0) }
}

/// The pitch with which something falls on its goal. Up is negative.
fn falling_pitch(way: Vec3, record: &Record) -> Option<f32> {
    fall(record).map(|fall| -angle_to_hit(way.truncate().length(), way.z, record.speed, fall * GRAVITY))
}

/// Where somebody turns, as heading and pitch. `height` is that of their head for blows, and that of the weapon for
/// shots. `record` is what the player shoots.
pub fn turn_to(position: Vec3, height: f32, goal: Vec3, record: Option<&Record>) -> [f32; 2] {
    let way = goal - position.with_z(height);
    let pitch = record.and_then(|record| falling_pitch(way, record));
    [way.x.atan2(way.y), pitch.unwrap_or_else(|| -way.z.atan2(way.truncate().length()))]
}

impl AimSettings {
    /// How a shot of a command flies. `seconds` is how long a frame is.
    pub fn launch(&self, command: &Command, bullet: Bullet<'_>, gunner: &Gunner, mark: &Mark, seconds: f32) -> Launch {
        let Bullet { record, is_for_camera } = bullet;
        let hits = command.is(State::HITS);
        let is_beam = record.flags & Record::BEAM != 0;
        let origin = gunner.eyes.filter(|_| is_beam).unwrap_or(gunner.origin);
        let goal = match mark.goal {
            Goal::Moving(center, velocity) => center + velocity * seconds,
            Goal::Still([low, high]) => (low + high) * 0.5,
            Goal::Bounds(middle) => middle,
            Goal::Node => mark.node,
        };
        let way = goal - origin;
        let is_visible = !is_beam
            || gunner.muzzle.is_none_or(|muzzle| {
                let angle = (muzzle.dot(way) / way.length()).clamp(-1.0, 1.0).acos();
                angle <= self.hide_angle.to_radians()
            });

        let leaves_trace = hits && !is_for_camera && record.tracer_interval > 0;
        let mut state = Flying::empty();
        state.set(Flying::IGNORES_NEAR, hits && record.flags & (Record::MISSILE | Record::ARROW) != 0);
        state.set(Flying::PENETRATES, record.flags & Record::PENETRATES != 0 && gunner.penetrates);
        state.set(Flying::MISSES_ON_PURPOSE, !hits);
        let flown = if hits { Some(way) } else { mark.body.map(|body| way + self.miss(way, mark.node, body)) };
        let angles = flown.map(|way| [raw_heading(way), -(way.z / way.length()).clamp(-1.0, 1.0).asin()]);
        let [heading, pitch] = angles.unwrap_or(gunner.look);
        Launch {
            origin,
            heading: within_half_turn(heading),
            pitch: falling_pitch(way, record).unwrap_or(pitch),
            state,
            tracer: if is_visible { leaves_trace.then_some(true) } else { Some(false) },
            is_visible,
            spread: gunner.weapon.filter(|_| hits).map(|weapon| Spread {
                is_forced: weapon.is_automatic || weapon.pellets > 1,
                factor: if weapon.pellets > 1 { self.pellet_spread } else { self.spread },
            }),
            target: command.target,
            limb: command.limb.filter(|_| hits),
        }
    }

    /// How far aside a shot flies to miss: to the nearer edge of the body, seen from the shooter, but not too far.
    fn miss(&self, way: Vec3, node: Vec3, [low, high]: [Vec3; 2]) -> Vec3 {
        let side = match way.cross(Vec3::Z).normalize_or_zero() {
            Vec3::ZERO => Vec3::X,
            side => side,
        };
        let axes = [side, side.cross(way).normalize_or_zero()];
        let from_middle = node - (low + high) * 0.5;
        let [(own, aside), (own_up, up)] = axes.map(|axis| {
            let half = ((high - low) * axis.abs()).element_sum() * 0.5;
            let own = from_middle.dot(axis);
            (own, half - own.abs())
        });
        let (axis, own, distance) = if aside < up { (axes[0], own, aside) } else { (axes[1], own_up, up) };
        let miss = axis * if own < 0.0 { -distance } else { distance };
        let most = self.most_miss.to_radians();
        let (far, length) = (miss.length(), way.length());
        if length > 0.0 && far > 0.0 && (far / length).atan() > most {
            miss * (most.tan() * length / far)
        } else {
            miss
        }
    }
}

fn raw_heading(way: Vec3) -> f32 {
    if way.x == 0.0 && way.y == 0.0 { 0.0 } else { way.x.atan2(way.y) }
}

fn within_half_turn(angle: f32) -> f32 {
    if angle.abs() > PI { (angle + PI).rem_euclid(2.0 * PI) - PI } else { angle }
}

#[cfg(test)]
mod tests {
    use f4_ai::values::Action;
    use f4_forms::projectile::Projectile as Record;
    use glam::Vec3;

    use super::{AimSettings, Bullet, Goal, Gunner, Launch, Mark, turn_to};
    use crate::{
        projectile::State as Flying,
        vats::command::{Command, Deed, State},
    };

    fn launch(hits: bool, record: &Record) -> Launch {
        let mut command = Command::new(Deed::Act(Action::Shot), None);
        command.state.set(State::HITS, hits);
        let gunner =
            Gunner { origin: Vec3::ZERO, eyes: None, muzzle: None, weapon: None, look: [1.0, 2.0], penetrates: false };
        let node = Vec3::new(0.0, 1000.0, 0.0);
        let body = [Vec3::new(-20.0, 990.0, -60.0), Vec3::new(30.0, 1010.0, 60.0)];
        AimSettings::default().launch(
            &command,
            Bullet { record, is_for_camera: false },
            &gunner,
            &Mark { node, goal: Goal::Node, body: Some(body) },
            0.1,
        )
    }

    #[test]
    fn a_miss_goes_past_the_nearer_side() {
        let record = Record { flags: Record::MISSILE, gravity: 0.0, ..Record::default() };
        let hit = launch(true, &record);
        assert_eq!((hit.heading, hit.pitch, hit.state), (0.0, 0.0, Flying::IGNORES_NEAR));
        // The body reaches 20 units to the left and 30 to the right of the node. The box is 50 wide, its middle is at 5.
        let miss = launch(false, &record);
        assert!((miss.heading - (-20.0_f32).atan2(1000.0)).abs() < 1e-6, "{}", miss.heading);
        assert_eq!(miss.state, Flying::MISSES_ON_PURPOSE);
    }

    #[test]
    fn what_falls_is_aimed_higher() {
        let record = Record { flags: Record::MISSILE, gravity: 1.0, speed: 2000.0, ..Record::default() };
        assert!(launch(true, &record).pitch < -0.05);
        let [heading, pitch] = turn_to(Vec3::ZERO, 50.0, Vec3::new(100.0, 0.0, 150.0), None);
        assert!((heading - 90.0_f32.to_radians()).abs() < 1e-6 && (pitch + 45.0_f32.to_radians()).abs() < 1e-6);
    }
}
