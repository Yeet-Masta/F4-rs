//! Who commands whom: summoned creatures, bodies that were made to walk, and people under a spell.

use f4_core::settings::settings;
use f4_world::ActorKey;
use slotmap::SecondaryMap;

settings! {
    /// How many one can command.
    pub struct CommandLimit {
        /// How many, before perks.
        most: i32 = Game("iMaxSummonedCreatures", 1),
    }
}

impl CommandLimit {
    /// The number that somebody's perks get to change, at the place for the limit of commanded actors. They are asked
    /// with the magic that makes the new one obey. A setting below 0 counts as a very large one.
    pub fn before_perks(&self) -> f32 {
        self.most as u32 as f32
    }
}

/// Somebody who obeys, and the magic that makes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Follower<E> {
    /// Who obeys.
    pub actor: ActorKey,
    /// The active effect that makes them. Nothing if it has ended, or was never known.
    pub effect: Option<E>,
}

/// What one actor has to do with commands.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Bonds<E> {
    commander: Option<ActorKey>,
    followers: Vec<Follower<E>>,
}

// A derive would ask for `E: Default`.
impl<E> Default for Bonds<E> {
    fn default() -> Self {
        Self { commander: None, followers: Vec::new() }
    }
}

/// Who commands whom. `E` is the key of an active effect.
///
/// Only actors near the player can command or obey, so whoever goes away has to be [forgotten](Self::forget).
#[derive(Clone, Debug)]
pub struct Commands<E> {
    bonds: SecondaryMap<ActorKey, Bonds<E>>,
}

// A derive would ask for `E: Default`.
impl<E> Default for Commands<E> {
    fn default() -> Self {
        Self { bonds: SecondaryMap::new() }
    }
}

/// What the magic behind a new bond knows about others of its kind.
pub trait Effects<E> {
    /// How many seconds an effect has lasted.
    fn age(&self, effect: E) -> f32;

    /// How many `commander` can command, if `effect` adds one more. See [`CommandLimit::before_perks`].
    fn limit(&self, commander: ActorKey, effect: Option<E>) -> f32;
}

impl<E: Copy + PartialEq> Commands<E> {
    /// Who commands somebody.
    pub fn commander(&self, actor: ActorKey) -> Option<ActorKey> {
        self.bonds.get(actor)?.commander
    }

    /// Whom somebody commands. The order matters only for which one has to go if there are too many.
    pub fn followers(&self, commander: ActorKey) -> &[Follower<E>] {
        self.bonds.get(commander).map_or(&[], |bonds| &bonds.followers)
    }

    /// Lets `follower` obey `commander` from now on, or nobody, and no longer whom they obeyed so far.
    ///
    /// If that is one too many for the commander, others have to go, and those whose magic is oldest first. Returns
    /// the effects that have to be dispelled for that. Nothing happens if they obey `commander` already.
    #[must_use]
    pub fn set_commander(
        &mut self,
        follower: Follower<E>,
        commander: Option<ActorKey>,
        effects: &impl Effects<E>,
    ) -> Vec<E> {
        let before = self.commander(follower.actor);
        if before == commander {
            return Vec::new();
        }
        if let Some(before) = before {
            self.remove(before, follower.actor);
        }
        self.restore(follower.actor, commander);
        let Some(commander) = commander else { return Vec::new() };
        let Some(entry) = self.bonds.entry(commander) else { return Vec::new() };
        let bonds = entry.or_default();
        if bonds.followers.contains(&follower) {
            return Vec::new();
        }
        let limit = round(effects.limit(commander, follower.effect)).unwrap_or(i32::MAX);
        let excess = i64::try_from(bonds.followers.len()).unwrap_or(i64::MAX) - i64::from(limit) + 1;
        let mut dispelled = Vec::new();
        for _ in 0..excess {
            let Some(oldest) = oldest(&bonds.followers, effects) else { break };
            dispelled.extend(oldest.effect);
            remove_from(&mut bonds.followers, oldest.actor);
        }
        bonds.followers.push(follower);
        dispelled
    }

    /// Says that `follower` obeys `commander`, as a save has it. What the commander knows about it comes with
    /// [`restore_follower`](Self::restore_follower).
    pub fn restore(&mut self, follower: ActorKey, commander: Option<ActorKey>) {
        if let Some(entry) = self.bonds.entry(follower) {
            entry.or_default().commander = commander;
        }
    }

    /// Adds somebody to those whom `commander` commands, as a save has it, however many there are.
    pub fn restore_follower(&mut self, commander: ActorKey, follower: Follower<E>) {
        if let Some(entry) = self.bonds.entry(commander) {
            let followers = &mut entry.or_default().followers;
            if !followers.contains(&follower) {
                followers.push(follower);
            }
        }
    }

    /// An effect of `commander` is gone. Those whom it made obey still do, until somebody says otherwise.
    pub fn forget_effect(&mut self, commander: ActorKey, effect: E) {
        let Some(bonds) = self.bonds.get_mut(commander) else { return };
        for follower in &mut bonds.followers {
            follower.effect = follower.effect.filter(|own| *own != effect);
        }
    }

    /// Forgets whom somebody commands and obeys, because they are far away or gone. Others are not told.
    pub fn forget(&mut self, actor: ActorKey) {
        self.bonds.remove(actor);
    }

    fn remove(&mut self, commander: ActorKey, follower: ActorKey) {
        if let Some(bonds) = self.bonds.get_mut(commander) {
            remove_from(&mut bonds.followers, follower);
        }
    }
}

/// Takes the first bond with `actor` out. The last one takes its place.
fn remove_from<E>(followers: &mut Vec<Follower<E>>, actor: ActorKey) {
    if let Some(place) = followers.iter().position(|follower| follower.actor == actor) {
        followers.swap_remove(place);
    }
}

/// Who has to go if there are too many: the last one without an effect, or else the one whose effect is oldest.
fn oldest<E: Copy>(followers: &[Follower<E>], effects: &impl Effects<E>) -> Option<Follower<E>> {
    followers.iter().copied().reduce(|best, follower| match (best.effect, follower.effect) {
        (_, None) => follower,
        (Some(best_effect), Some(effect)) if effects.age(effect) > effects.age(best_effect) => follower,
        _ => best,
    })
}

/// Rounds to the next whole number. Halves go up, and what is negative goes toward zero. Nothing if that does not fit,
/// which is then no limit at all.
fn round(number: f32) -> Option<i32> {
    const TOO_LARGE: f32 = -(i32::MIN as f32);
    if number.is_nan() || number.abs() >= TOO_LARGE {
        return None;
    }
    let whole = number as i32;
    Some(whole + i32::from(number - whole as f32 >= 0.5))
}
