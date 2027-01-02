//! Casting magic: who casts what, whether they can, what it costs, and whom it hits.
//!
//! - A [`Channel`] is one way by which somebody casts: a hand, the voice, or at once, as with a drug or the
//!   enchantment of a weapon. Objects such as traps have a single one.
//! - [`Channel::on`] gives it together with the [`Rules`] and the [`Scene`] around it, as [`AtWork`]. That begins to
//!   cast, lets time go by, pays the cost and finds out whom the magic hits.
//! - [`Powers`] are those that somebody used, which they cannot use again for a while.
//!
//! What then happens to whom it hits is in [`active`](super::active). Each hit goes there through [`Scene::hit`], as
//! whoever calls this has the lists of everybody.
//!
//! # From the wish to the hit
//!
//! What hands cast goes with an animation. It [begins](AtWork::cast) with [`Progress::Requested`], charges, is ready,
//! and is released. Animations call the steps between. Nearly everything in this game is cast
//! [at once](AtWork::cast_at_once) instead.

mod choice;
mod powers;
mod reach;
mod resource;
mod scene;
mod steps;

pub use choice::Choice;
pub use powers::Powers;
pub use reach::{Landing, Release};
pub use resource::{Obstacle, Payment};
pub use scene::{Action, Aim, Blast, Scene, Shot, Sign};
pub use steps::{QuickRelease, Start};

use f4_forms::FormId;
use f4_save::extra::Magic as SavedMagic;
use f4_world::{ActorKey, ReferenceKey};

use super::active::Rules;
use crate::conditions::people::magic::Hand;

/// Who casts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// Somebody, from a hand or otherwise.
    Person(ActorKey, Hand),
    /// An object, such as a trap.
    Object {
        /// The object.
        object: ReferenceKey,
        /// Who is to blame for it, if anybody is.
        blamed: Option<ActorKey>,
    },
}

impl Who {
    /// Who casts with their own body, and nobody for an object.
    pub fn caster(self) -> Option<ActorKey> {
        if let Self::Person(person, _) = self { Some(person) } else { None }
    }

    /// Who cast it, as far as anger goes.
    pub fn person(self) -> Option<ActorKey> {
        match self {
            Self::Person(person, _) => Some(person),
            Self::Object { blamed, .. } => blamed,
        }
    }

    /// Where it comes from.
    pub fn reference(self) -> ReferenceKey {
        match self {
            Self::Person(person, _) => person.into(),
            Self::Object { object, .. } => object,
        }
    }

    /// From what. The game gives the left hand for objects.
    pub fn hand(self) -> Hand {
        if let Self::Person(_, hand) = self { hand } else { Hand::Left }
    }
}

/// How far casting is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Progress {
    /// Nothing is cast.
    #[default]
    Idle,
    /// Somebody wants to cast, and their animation has to begin.
    Requested,
    /// It takes time before it can be released.
    Charging,
    /// It can be released.
    Ready,
    /// The animation that releases it has begun.
    Starting,
    /// It leaves the hand.
    Releasing,
    /// It hits. Held magic stays here until the caster lets go.
    Hitting,
    /// It could not be cast, as it is [disabled](super::MagicItem::is_disabled).
    Disabled,
    /// It could not be cast, as the hand casts something else.
    Busy,
    /// It was broken off.
    Interrupted,
}

impl Progress {
    const ALL: [Self; 10] = [
        Self::Idle,
        Self::Requested,
        Self::Charging,
        Self::Ready,
        Self::Starting,
        Self::Releasing,
        Self::Hitting,
        Self::Disabled,
        Self::Busy,
        Self::Interrupted,
    ];
}

/// One way by which somebody or something casts, with what it casts at the moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    who: Who,
    /// The magic.
    magic: Option<FormId>,
    progress: Progress,
    /// How long it still has to charge, or how long it is held already, in seconds.
    timer: f32,
    /// What it costs.
    cost: f32,
    /// What was paid of that while it charged.
    charged: f32,
    /// At whom it is cast, if the caster chose somebody.
    target: Option<ReferenceKey>,
    /// The magnitude of all effects, in place of those in the record.
    magnitude: Option<f32>,
    /// When held magic hits again, as the timer counts.
    next_hit: f32,
    /// How long until held magic that flies comes out again.
    next_shot: f32,
    with_both_hands: bool,
    /// Whether nothing is checked and paid.
    is_free: bool,
}

impl Channel {
    /// What something costs as long as nothing is cast. It stands for a cost that is not known.
    const NO_COST: f32 = 1.0;

    /// Casts nothing yet.
    pub fn new(who: Who) -> Self {
        Self {
            who,
            magic: None,
            progress: Progress::Idle,
            timer: 0.0,
            cost: Self::NO_COST,
            charged: 0.0,
            target: None,
            magnitude: None,
            next_hit: 0.0,
            next_shot: 0.0,
            with_both_hands: false,
            is_free: false,
        }
    }

    /// Who casts.
    pub fn who(&self) -> Who {
        self.who
    }

    /// What is cast at the moment.
    pub fn magic(&self) -> Option<FormId> {
        self.magic
    }

    /// How far it is.
    pub fn progress(&self) -> Progress {
        self.progress
    }

    /// How long it still has to charge, or how long it is held already, in seconds.
    pub fn timer(&self) -> f32 {
        self.timer
    }

    /// What was paid while it charged.
    pub fn charged(&self) -> f32 {
        self.charged
    }

    /// Whether it is cast with both hands.
    pub fn is_with_both_hands(&self) -> bool {
        self.with_both_hands
    }

    /// Says who is to blame for what an object casts from now on. People cast for themselves.
    pub fn blame(&mut self, somebody: Option<ActorKey>) {
        if let Who::Object { blamed, .. } = &mut self.who {
            *blamed = somebody;
        }
    }

    /// Objects never cast with both hands, whoever is to blame.
    fn use_both_hands(&mut self, with_both_hands: bool) {
        self.with_both_hands = with_both_hands && matches!(self.who, Who::Person(..));
    }

    /// From now on, and until something was cast, nothing is checked and paid. Scripts and the behaviour of people in
    /// combat cast like this.
    pub fn skip_checks(&mut self) {
        self.is_free = true;
    }

    /// Together with everything that it needs to cast.
    pub fn on<'a, S: Scene>(&'a mut self, rules: &'a Rules<'a>, scene: &'a mut S) -> AtWork<'a, S> {
        AtWork { channel: self, rules, scene }
    }

    /// What a save has of it. `id` gives the number of anybody.
    pub fn saved(&self, id: impl Fn(ReferenceKey) -> FormId) -> SavedMagic {
        SavedMagic {
            state: self.progress as u32,
            spell: self.magic.unwrap_or_default(),
            timer: self.timer,
            cost: self.cost,
            target: self.target.map(id).unwrap_or_default(),
            projectile_timer: self.next_shot,
        }
    }

    /// The bits that a save has beside that for people.
    pub fn saved_flags(&self) -> u32 {
        flag::of(self.with_both_hands, flag::BOTH_HANDS) | flag::of(self.is_free, flag::IS_FREE)
    }

    /// What `who` cast when the game was saved. `charged` and `flags` are only there for people.
    ///
    /// Held magic hits again with the next update.
    pub fn from_saved(
        who: Who,
        saved: &SavedMagic,
        (charged, flags): (f32, u32),
        find: impl Fn(FormId) -> Option<ReferenceKey>,
    ) -> Self {
        let progress = Progress::ALL.into_iter().find(|&progress| progress as u32 == saved.state);
        Self {
            magic: (saved.spell != FormId(0)).then_some(saved.spell),
            progress: progress.unwrap_or_default(),
            timer: saved.timer,
            cost: saved.cost,
            charged,
            target: find(saved.target),
            next_shot: saved.projectile_timer,
            with_both_hands: flags & flag::BOTH_HANDS != 0,
            is_free: flags & flag::IS_FREE != 0,
            ..Self::new(who)
        }
    }
}

/// Bits of [`f4_save::actor::Caster::flags`]. The others belong to how casting looks.
mod flag {
    pub const BOTH_HANDS: u32 = 1;
    pub const IS_FREE: u32 = 1 << 1;

    pub fn of(is_set: bool, flag: u32) -> u32 {
        if is_set { flag } else { 0 }
    }
}

/// A [`Channel`], with everything that it needs to cast.
pub struct AtWork<'a, S> {
    channel: &'a mut Channel,
    rules: &'a Rules<'a>,
    scene: &'a mut S,
}

#[cfg(test)]
mod tests {
    use super::SavedMagic;
    use f4_forms::FormId;
    use f4_world::{ActorKey, ReferenceKey};

    use super::{Channel, Hand, Progress, Who};

    #[test]
    fn a_save_keeps_what_is_cast() {
        let who = Who::Person(ActorKey::default(), Hand::Left);
        let (magic, somebody) = (FormId(0x12345), FormId(0xff00_0800));
        let saved =
            SavedMagic { state: 4, spell: magic, timer: 1.5, cost: 20.0, target: somebody, projectile_timer: 0.25 };
        // 4 is a bit of how it looks.
        let find = |id| (id == somebody).then(ReferenceKey::default);
        let channel = Channel::from_saved(who, &saved, (5.0, 1 | 2 | 4), find);
        assert_eq!((channel.progress(), channel.magic(), channel.charged()), (Progress::Starting, Some(magic), 5.0));
        assert_eq!((channel.saved(|_| somebody), channel.saved_flags()), (saved, 3));
    }

    #[test]
    fn what_a_save_cannot_mean_is_nothing() {
        let who = Who::Object { object: ReferenceKey::default(), blamed: None };
        let saved = SavedMagic { state: 77, ..Channel::new(who).saved(|_| FormId(0)) };
        assert_eq!(Channel::from_saved(who, &saved, (0.0, 0), |_| None), Channel::new(who));
    }
}
