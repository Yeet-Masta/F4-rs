//! What is kept about the wounds of one actor.

use f4_ai::life::Posture;
use f4_core::settings::settings;
use f4_forms::{Link, actor_value::ActorValue};

use super::{Bump, Change, push::DeathPush};

settings! {
    /// How long things last that an animation may forget to end.
    pub struct TimerRules {
        /// After how many seconds somebody no longer staggers.
        stagger_seconds: f32 = Game("fStaggerMaxDuration", 3.0),
        /// After how many seconds nobody else's deadly move holds them any more.
        kill_move_seconds: f32 = Game("fKillMoveMaxDuration", 10.0),
    }
}

/// What is kept about the wounds of one actor, beside their [`Posture`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wounds {
    /// Whether the body turns to something else.
    pub change: Change,
    /// What only those near the player have.
    pub near: Option<Near>,
    /// What only those have at whom the game looks most closely.
    pub close: Option<Close>,
}

/// What is kept for those near the player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Near {
    /// For how many seconds they stay down after they were knocked over. It may fall below 0 while they cannot get up.
    pub down_seconds: f32,
    /// For how many seconds they stagger at most. 0 if nobody waits for it.
    pub stagger_seconds: f32,
    /// For how many seconds somebody else's deadly move holds them at most. 0 if nobody waits for it.
    pub kill_move_seconds: f32,
    /// Whether they turn limp at once when they die, without an animation.
    pub falls_limp: bool,
    /// Whether they aim at somebody.
    pub is_aiming: bool,
    /// Whether they flee. The help with aiming that controllers get looks at it.
    pub is_fleeing: bool,
}

/// What is kept for those at whom the game looks most closely.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Close {
    /// How they staggered last, from 0 to 4.
    pub stagger_strength: f32,
    /// From where the blow came that made them stagger.
    pub stagger_direction: f32,
    /// For how many seconds no other hit makes them twitch. Below 0 if nothing holds it back.
    pub reaction_seconds: f32,
    /// The condition of the limb that was crippled last.
    pub last_crippled: Option<Link<ActorValue>>,
    /// How a deadly blow pushes their body.
    pub push: DeathPush,
    /// How somebody has bumped into them.
    pub bump: Option<Bump>,
    /// From where that came.
    pub bump_direction: f32,
    /// Since when somebody pushes gently, in seconds of the AI's clock.
    pub pushed_since: Option<f32>,
    /// Since when they wait before they go on after a bump. It may lie ahead.
    pub waits_since: Option<f32>,
    /// Until when they make no other noise, in seconds of their own clock.
    pub voice_until: f32,
}

impl Default for Close {
    fn default() -> Self {
        Self {
            stagger_strength: 0.0,
            stagger_direction: 0.0,
            reaction_seconds: -1.0,
            last_crippled: None,
            push: DeathPush::default(),
            bump: None,
            bump_direction: 0.0,
            pushed_since: None,
            waits_since: None,
            voice_until: 0.0,
        }
    }
}

impl Wounds {
    /// Lets `seconds` go by. Returns whether the deadly move of somebody else ends now.
    pub fn pass(&mut self, seconds: f32, posture: &mut Posture) -> bool {
        let mut ends_kill_move = false;
        if let Some(near) = &mut self.near {
            ends_kill_move = runs_out(&mut near.kill_move_seconds, seconds);
            if runs_out(&mut near.stagger_seconds, seconds) {
                posture.is_staggered = false;
            }
        }
        if let Some(close) = &mut self.close
            && close.reaction_seconds >= 0.0
        {
            close.reaction_seconds -= seconds;
        }
        ends_kill_move
    }

    /// Somebody else's deadly move holds them from now on.
    pub fn begin_kill_move(&mut self, rules: &TimerRules) {
        if let Some(near) = &mut self.near {
            near.kill_move_seconds = rules.kill_move_seconds;
        }
    }

    /// Whether they turn limp at once when they die. Nobody far away does.
    pub fn falls_limp(&self) -> bool {
        self.near.is_some_and(|near| near.falls_limp)
    }

    /// How a deadly blow pushes their body.
    pub fn push(&self) -> DeathPush {
        self.close.map_or_else(DeathPush::default, |close| close.push)
    }
}

/// Counts down a timer that stands still at 0. Returns whether it ends now.
fn runs_out(left: &mut f32, seconds: f32) -> bool {
    if *left <= 0.0 {
        return false;
    }
    *left -= seconds;
    let is_over = *left <= 0.0;
    if is_over {
        *left = 0.0;
    }
    is_over
}
