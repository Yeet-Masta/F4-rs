//! Who lives, who dies, and who comes back.
//!
//! [`Life`] is what is kept for one actor: a [`LifeState`], what protects them, and how long falling and dying still
//! takes. [`ActorLife`] puts it together with what one has to know about the actor for a moment, and changes it: they
//! [fall down](ActorLife::fall_down) and [get up](ActorLife::get_up), are [killed](ActorLife::kill) and
//! [resurrected](ActorLife::resurrect).
//!
//! Each of these is mostly a list of things that others have to do: say last words, drop a weapon, turn into a ragdoll,
//! tell quests. Those go to [`Others`] as [`Deed`]s, in the order of the original, as some depend on others.
//!
//! **A death takes three steps.** Somebody without health is not dead: whoever notices it [asks](ActorLife::ask_to_kill)
//! for them to be killed, which happens in a [queue](Deed::QueueKill) at a safe moment. [`kill`](ActorLife::kill) makes
//! them [`Dying`](LifeState::Dying): they fall, and others hear of it. After some seconds they are
//! [`Dead`](LifeState::Dead), by [`finish_death`](ActorLife::finish_death). Far away from the player, the last two
//! happen at once.
//!
//! [`Posture`] is what else an actor does with their body, and saves have it together with the state of life.
//!
//! Beside that, this module has who [commands](Commands) whom, how long somebody can [hold their breath](Wetness), which
//! dead bodies are [removed](BodyRemover), and how they [vanish](Visibility).

mod actor;
mod command;
mod deeds;
mod deferral;
mod dying;
mod fading;
mod harm;
mod killing;
mod posture;
mod protection;
mod returning;
mod state;
mod water;

pub use self::{
    actor::{ActorLife, Mortality, Rules, Subject},
    command::{CommandLimit, Commands, Effects, Follower},
    deeds::{Animation, Deed, News, Others, Person, Push, Saved},
    deferral::{Blow, Deferral, Patience},
    dying::{Body, BodyLimits, BodyRemover, BodyTraits, Living, hours_between},
    fading::{FadeTimes, Faded, Fader, Fading, Visibility},
    harm::{Harm, full_recovery},
    killing::{Interaction, Kill, Knock, Scene},
    posture::{Flight, Gun, Interacting, KnockedDown, Movement, Posture, Recoil, Stance, Weapon},
    protection::{Immunity, PlayerImmunity, Protection, Sources, note_ghost},
    returning::{BodyUse, Reset, ResetGuard, Return},
    state::LifeState,
    water::{Depths, Splash, SwimTraits, Swimmer, Wetness},
};

use f4_world::ActorKey;

/// What is kept about the life of one actor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Life {
    /// How much they live.
    pub state: LifeState,
    /// What keeps them from being killed.
    pub protection: Protection,
    /// Who killed them, or is about to.
    pub killer: Option<ActorKey>,
    /// Whether their death is murder.
    pub is_murder: bool,
    /// Whether all that follows from their death has happened.
    pub is_settled: bool,
    /// Whether they died while the player was too far away to see it, so that their body has never fallen.
    pub died_unseen: bool,
    /// Whether the animation of their death still moves their ragdoll.
    pub dies_in_animation: bool,
    /// Whether an animation shows how they are down.
    pub is_in_bleedout_animation: bool,
    /// Whether they stay down until somebody helps them.
    pub needs_help: bool,
    /// For how many seconds they stay down.
    pub down_seconds: f32,
    /// When they died, in hours since the calendar began. 0 if they did not.
    pub death_hour: f32,
    /// How much damage the player has done to them.
    pub damage_by_player: f32,
    /// What only those near the player have.
    pub near: Option<Near>,
    /// What only those have at whom the game looks most closely.
    pub close: Option<Close>,
}

impl Life {
    /// Begins anew with what comes and goes with thinking, for somebody at whom the game looks most closely.
    fn forget_thoughts(&mut self) {
        self.down_seconds = 0.0;
        self.death_hour = 0.0;
        self.damage_by_player = 0.0;
        self.near = Some(Near::default());
        self.close = Some(Close::default());
    }

    /// How many seconds of play ago they died, or nothing if they did not. `now` are the hours since the calendar
    /// began, and `time_scale` is how much faster the calendar goes than play.
    pub fn seconds_since_death(&self, now: f32, time_scale: f32) -> Option<f32> {
        const HOUR: f32 = 3600.0;
        (self.death_hour > 0.0).then_some((now - self.death_hour) * HOUR / time_scale)
    }
}

/// What only those near the player have: [high and middle high](f4_save::actor::Attention).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Near {
    /// Whether somebody has asked to kill them already.
    pub is_kill_queued: bool,
    /// Whether death is held back.
    pub deferral: Deferral,
    /// How much health they get back in each second while they are down.
    pub bleedout_rate: f32,
    /// The health at which they get up again.
    pub health_to_get_up: f32,
    /// Whether they die after having been down, for which there is another animation.
    pub dies_from_bleedout: bool,
}

/// What only those have at whom the game looks most closely.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Close {
    /// Seconds until somebody who is dying is dead. The largest number if they are already.
    pub dying_seconds: f32,
    /// For how many seconds they can still hold their breath.
    pub breath: f32,
    /// For how many seconds they have been dead.
    pub dead_seconds: f32,
}

impl Close {
    /// The seconds for which somebody can hold their breath before the game has looked how long they really can.
    const FIRST_BREATH: f32 = 20.0;
}

impl Default for Close {
    fn default() -> Self {
        Self { dying_seconds: 0.0, breath: Self::FIRST_BREATH, dead_seconds: 0.0 }
    }
}

#[cfg(test)]
mod tests;
