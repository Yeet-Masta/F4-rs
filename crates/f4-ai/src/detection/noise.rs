//! What somebody did that others may notice even if they do not notice them.

use f4_core::settings;
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;
use slotmap::SecondaryMap;

settings! {
    /// How long others can notice what somebody did.
    pub struct Lasting {
        /// Seconds after which a noise is forgotten.
        noise: f32 = Game("fDetectionEventExpireTime", 2.5),
        /// Seconds for which an action counts.
        action: f32 = Game("fDetectionActionTimer", 1.2),
    }
}

/// Something loud that somebody caused, such as an explosion or a bullet that hits a wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noise {
    /// How loud it was. See [`SoundLevels`](f4_core::formulas::perception::SoundLevels).
    pub loudness: i32,
    /// Where it was.
    pub place: Vec3,
    /// What it came from, if there is something.
    pub source: Option<ReferenceKey>,
    /// When it was.
    pub made_at: TimeStamp,
}

impl Noise {
    /// Whether nobody notices it any more.
    pub fn is_over(&self, lasting: &Lasting, clock: Clock) -> bool {
        self.made_at.elapsed(clock) > lasting.noise
    }
}

/// The last noise that each actor caused. There is never more than one for each.
#[derive(Clone, Debug, Default)]
pub struct Noises {
    of_actor: SecondaryMap<ActorKey, Noise>,
}

impl Noises {
    /// Lets an actor cause a noise now. It takes the place of an earlier one.
    pub fn make(&mut self, actor: ActorKey, loudness: i32, place: Vec3, source: Option<ReferenceKey>, clock: Clock) {
        self.of_actor.insert(actor, Noise { loudness, place, source, made_at: TimeStamp::now(clock) });
    }

    /// The last noise of an actor.
    pub fn of(&self, actor: ActorKey) -> Option<&Noise> {
        self.of_actor.get(actor)
    }

    /// Takes the noise of an actor away.
    pub fn remove(&mut self, actor: ActorKey) {
        self.of_actor.remove(actor);
    }

    /// Takes the noise of an actor away if it is over.
    pub fn expire(&mut self, actor: ActorKey, lasting: &Lasting, clock: Clock) {
        if self.of(actor).is_some_and(|noise| noise.is_over(lasting, clock)) {
            self.remove(actor);
        }
    }

    /// Takes all noises away.
    pub fn clear(&mut self) {
        self.of_actor.clear();
    }
}

/// How much an action of the player draws attention, for a short time.
///
/// Who reads the amount is not known yet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Conspicuousness {
    /// How much.
    pub amount: f32,
    /// How many seconds it still counts.
    pub seconds: f32,
}

impl Conspicuousness {
    /// Begins to count an action.
    pub fn of(amount: f32, lasting: &Lasting) -> Self {
        Self { amount, seconds: lasting.action }
    }

    /// Lets time pass for the player. At the end it starts again, with nothing. For others, it only loses its amount
    /// then.
    #[must_use]
    pub fn after(self, seconds: f32, lasting: &Lasting) -> Self {
        if self.seconds > 0.0 { Self { seconds: self.seconds - seconds, ..self } } else { Self::of(0.0, lasting) }
    }
}

#[cfg(test)]
mod tests {
    use f4_world::{ActorKey, time::Clock};
    use glam::Vec3;
    use slotmap::SlotMap;

    use super::{Conspicuousness, Lasting, Noises};

    #[test]
    fn a_noise_is_over_after_its_seconds() {
        let actor = SlotMap::<ActorKey, ()>::with_key().insert(());
        let (mut clock, lasting, mut noises) = (Clock::default(), Lasting::default(), Noises::default());
        noises.make(actor, 100, Vec3::X, None, clock);
        clock.advance(2.5);
        noises.expire(actor, &lasting, clock);
        assert_eq!(noises.of(actor).map(|noise| noise.loudness), Some(100));
        clock.advance(0.1);
        noises.expire(actor, &lasting, clock);
        assert!(noises.of(actor).is_none());
    }

    #[test]
    fn an_action_stops_to_count() {
        let lasting = Lasting::default();
        let mut action = Conspicuousness::of(30.0, &lasting);
        for left in [0.7, 0.2, -0.3] {
            action = action.after(0.5, &lasting);
            assert!((action.seconds - left).abs() < 1e-6 && action.amount == 30.0);
        }
        assert_eq!(action.after(0.5, &lasting), Conspicuousness { amount: 0.0, seconds: 1.2 });
    }
}
