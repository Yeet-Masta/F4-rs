//! V.A.T.S.: the player chooses parts of targets while the world nearly stands still, and then sees all shots done.
//!
//! | Module | About |
//! |---|---|
//! | [`targets`] | Who and what can be chosen, and in which order |
//! | [`chance`] | The chance to hit it |
//! | [`plan`] | What the player plans, what it costs, and taking it back |
//! | [`critical`] | The meter for critical hits |
//! | [`command`] | The queue of what is still to be shown |
//! | [`playback`] | Showing one command after the other |
//! | [`warp`] | Going to somebody for a blow |
//! | [`aiming`] | Where the bullets go that are shown |
//! | [`news`] | What is heard of shots, hits and deaths |
//! | [`director`], [`light`] | The camera, and the light on the target |
//! | [`time`] | How fast time goes by |
//! | [`kill`] | The same camera for somebody who is killed without V.A.T.S. |
//!
//! The menu keeps a [`Plan`](plan::Plan). When the player accepts it, its [commands](plan::Plan::commands) go into
//! [`Vats::queue`], and [`Vats::start`] begins. From then on [`Vats::update`] is called for each frame. All that it
//! needs from the world, and all that it wants to happen there, goes through a [`Stage`](stage::Stage).

pub mod aiming;
pub mod chance;
pub mod command;
pub mod critical;
pub mod director;
pub mod kill;
pub mod light;
pub mod news;
pub mod plan;
pub mod playback;
pub mod stage;
pub mod targets;
pub mod time;
pub mod warp;

use f4_core::settings::{Settings, Source, Value};
use f4_world::ReferenceKey;
use glam::Vec3;

use crate::projectile::ProjectileKey;

/// All settings of V.A.T.S.
#[derive(Clone, Copy, Debug, Default)]
pub struct VatsSettings {
    /// See there.
    pub accuracy: chance::WeaponAccuracy,
    /// See there.
    pub aim: aiming::AimSettings,
    /// See there.
    pub chance: chance::ChanceSettings,
    /// See there.
    pub command: command::CommandSettings,
    /// See there.
    pub director: director::DirectorSettings,
    /// See there.
    pub kill: kill::KillSettings,
    /// See there.
    pub light: light::LightSettings,
    /// See there.
    pub meter: critical::MeterSettings,
    /// See there.
    pub plan: plan::PlanSettings,
    /// See there.
    pub playback: playback::PlaybackSettings,
    /// See there.
    pub targets: targets::TargetSettings,
    /// See there.
    pub time: time::TimeSettings,
    /// See there.
    pub warp: warp::WarpSettings,
}

impl Settings for VatsSettings {
    fn visit(&mut self, visit: &mut dyn FnMut(Source, &'static str, Value<'_>)) {
        let Self { accuracy, aim, chance, command, director, kill, light, meter, plan, playback, targets, time, warp } =
            self;
        accuracy.visit(visit);
        aim.visit(visit);
        chance.visit(visit);
        command.visit(visit);
        director.visit(visit);
        kill.visit(visit);
        light.visit(visit);
        meter.visit(visit);
        plan.visit(visit);
        playback.visit(visit);
        targets.visit(visit);
        time.visit(visit);
        warp.visit(visit);
    }
}

/// V.A.T.S. while it shows what was planned.
#[derive(Clone, Debug, Default)]
pub struct Vats {
    /// What is to be shown.
    pub queue: command::Queue,
    /// The camera.
    pub director: director::Director,
    /// Going to somebody for a blow.
    pub warp: warp::Warp,
    /// The Mysterious Stranger, once they have a body.
    pub stranger: Option<ReferenceKey>,
    /// Time that magic slows down. This is kept in saved games.
    pub slow: time::SlowTime,
    is_on: bool,
    /// Who acts now: the player, or the Mysterious Stranger.
    attacker: Option<ReferenceKey>,
    /// Whom they act against.
    target: Option<ReferenceKey>,
    /// The first and the last projectile of the command that is shown.
    flying: [Option<ProjectileKey>; 2],
    /// For how long V.A.T.S. has been shown.
    seconds: f32,
    /// For how long the command has been shown.
    command_seconds: f32,
    /// How many shots for show are due. They add up, as a burst can have half of one for each real shot.
    fake_shots: f32,
    /// Whether the player is as near to the target as a blow needs.
    is_near_target: bool,
    /// Whether the player has asked for a critical hit.
    uses_critical: bool,
    /// Whether the command has begun.
    has_begun: bool,
    /// Whether anything was hit at all.
    has_hit: bool,
    /// Whether V.A.T.S. ends in the next frame.
    is_ending: bool,
    /// Whether the Mysterious Stranger waits for a chance to help.
    wants_stranger: bool,
}

impl Vats {
    /// Somebody is there whose record is that of the Mysterious Stranger. The first one counts.
    pub fn meet_stranger(&mut self, who: ReferenceKey) {
        self.stranger.get_or_insert(who);
    }

    /// Forgets all who take part, as everybody is about to be gone.
    pub fn forget_people(&mut self) {
        (self.stranger, self.attacker, self.target) = (None, None, None);
    }

    /// Whether it shows something now.
    pub fn is_on(&self) -> bool {
        self.is_on
    }

    /// Who acts now.
    pub fn attacker(&self) -> Option<ReferenceKey> {
        self.attacker
    }

    /// Whom they act against.
    pub fn target(&self) -> Option<ReferenceKey> {
        self.target
    }

    /// The first and the last projectile of the command that is shown.
    pub fn flying(&self) -> [Option<ProjectileKey>; 2] {
        self.flying
    }
}

/// The place around which the world has to be drawn in detail: what the camera looks at, or else the eyes of the one who
/// acts, given as where they stand and how high their eyes are.
pub fn center_of_detail(looked_at: Option<Vec3>, attacker: Option<(Vec3, f32)>) -> Option<Vec3> {
    looked_at.or_else(|| attacker.map(|(place, eyes)| place + Vec3::Z * eyes))
}

#[cfg(test)]
mod tests {
    use glam::Vec3;
    use slotmap::KeyData;

    use super::{Vats, center_of_detail};

    #[test]
    fn the_first_stranger_counts() {
        let [first, second] = [1, 2].map(|number| KeyData::from_ffi(1 << 32 | number).into());
        let mut vats = Vats::default();
        vats.meet_stranger(first);
        vats.meet_stranger(second);
        assert_eq!(vats.stranger, Some(first));
    }

    #[test]
    fn detail_is_where_one_looks_or_at_the_eyes() {
        let attacker = Some((Vec3::X, 120.0));
        assert_eq!(center_of_detail(Some(Vec3::Y), attacker), Some(Vec3::Y));
        assert_eq!(center_of_detail(None, attacker), Some(Vec3::new(1.0, 0.0, 120.0)));
        assert_eq!(center_of_detail(None, None), None);
    }
}
