//! What the player sees when they are badly hurt: the picture beats with little health, and blurs with a hurt head.

use std::cmp::Ordering;

use f4_core::settings::settings;

settings! {
    /// How the picture beats while the player has little health.
    pub struct HeartbeatSettings {
        /// Whether it does.
        is_on: bool = Ini("bLowHealthIModEnabled:Display", true),
        /// Seconds from one beat to the next.
        interval: f32 = Ini("fLowHealthIModInterval:Display", 2.0),
        /// How strong it is when it begins.
        weakest: f32 = Ini("fLowHealthIModStrengthMin:Display", 0.8),
        /// How strong it becomes.
        strongest: f32 = Ini("fLowHealthIModStrengthMax:Display", 1.5),
        /// The share of health with which it begins.
        begins_at: f32 = Game("fPlayerHealthHeartbeatSlow", 0.2),
        /// The share of health with which it is strongest.
        strongest_at: f32 = Game("fPlayerHealthHeartbeatFast", 0.1),
    }

    /// How the picture blurs while the player's head is hurt.
    pub struct ConcussionSettings {
        /// Seconds from one time to the next.
        interval: f32 = Game("fConcussionIModInterval", 40.0),
    }
}

impl HeartbeatSettings {
    /// How strong a beat is for who has this share of their health.
    pub fn strength(&self, health: f32) -> f32 {
        // Without a range there is nothing in between.
        if self.begins_at == self.strongest_at || self.strongest == self.weakest {
            return self.strongest;
        }
        let growth = (self.strongest - self.weakest) / (self.strongest_at - self.begins_at);
        // Not `clamp`, as the settings can be the other way round.
        let health = if health > self.begins_at {
            self.begins_at
        } else if health >= self.strongest_at {
            health
        } else {
            self.strongest_at
        };
        (health - self.begins_at) * growth + self.weakest
    }
}

/// How strongly the picture blurs with a hurt head.
pub const CONCUSSION_STRENGTH: f32 = 1.5;

/// Counts the time until the picture changes again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Senses {
    /// Seconds until the next beat, while health is low.
    heartbeat: Option<f32>,
    /// Seconds until the next blur, while the head is hurt.
    concussion: Option<f32>,
}

/// What happens to the picture now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picture {
    /// It beats, as strongly as this.
    Beats(f32),
    /// It blurs, with [`CONCUSSION_STRENGTH`].
    Blurs,
}

impl Senses {
    /// How long a picture waits that is to come at once.
    const AT_ONCE: f32 = -1.0;

    /// Takes over that the share of health changed. Says whether it is low.
    pub fn health_changed(&mut self, health: f32, settings: &HeartbeatSettings) -> bool {
        // Who can have no health at all has a share that is no number, which counts as low.
        let is_low = settings.is_on && health.partial_cmp(&settings.begins_at) != Some(Ordering::Greater);
        self.heartbeat = is_low.then(|| self.heartbeat.unwrap_or(Self::AT_ONCE));
        is_low
    }

    /// Takes over whether the head is hurt. If it is no longer, the blur has to end at once.
    pub fn head_changed(&mut self, is_hurt: bool) {
        self.concussion = is_hurt.then(|| self.concussion.unwrap_or(Self::AT_ONCE));
    }

    /// Lets the picture beat no more. What is seen of it has to end at once.
    pub fn stop_heartbeat(&mut self) {
        self.heartbeat = None;
    }

    /// Lets time go by, and says what happens to the picture, which is at most one of each.
    pub fn go_on(
        &mut self,
        seconds: f32,
        health: f32,
        heartbeat: &HeartbeatSettings,
        concussion: &ConcussionSettings,
    ) -> impl Iterator<Item = Picture> + use<> {
        let beats = advance(&mut self.heartbeat, seconds, heartbeat.interval, |left| left > 0.0);
        let blurs = advance(&mut self.concussion, seconds, concussion.interval, |left| left >= 0.0);
        let beat = beats.then(|| Picture::Beats(heartbeat.strength(health)));
        [beat, blurs.then_some(Picture::Blurs)].into_iter().flatten()
    }
}

/// Lets a time go by. Says whether it is over, and begins it again then.
fn advance(left: &mut Option<f32>, seconds: f32, interval: f32, goes_on: impl Fn(f32) -> bool) -> bool {
    let Some(left) = left else { return false };
    *left -= seconds;
    let is_over = !goes_on(*left);
    if is_over {
        *left = interval;
    }
    is_over
}
