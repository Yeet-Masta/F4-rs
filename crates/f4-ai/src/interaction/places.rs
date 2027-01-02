//! Who has which place of some furniture, and who keeps one for later.

use f4_core::settings::settings;
use f4_forms::{Link, activator::Furniture, keyword::Keyword};
use f4_world::ActorKey;

settings! {
    /// How long places are kept.
    pub struct Keeping {
        /// For how many seconds a place stays reserved for somebody who has left it.
        seconds_after: f32 = Game("fReservationExpirationSeconds", 5.0),
    }
}

/// How long a place is kept for somebody who is on the way to it, in seconds: for good.
const UNTIL_USED: f32 = 5.0e9;

/// The places of one piece of furniture that somebody has or keeps.
///
/// Some people may be gone. So whoever asks says who is still there, with `exists`. Times are on the clock of the AI.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    used: Vec<(u32, ActorKey)>,
    reserved: Vec<Reservation>,
}

/// A place that is kept for somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reservation {
    place: u32,
    user: ActorKey,
    /// When it ends.
    end: f32,
}

impl Places {
    /// Who uses a place.
    pub fn user(&self, place: u32, exists: impl Fn(ActorKey) -> bool) -> Option<ActorKey> {
        let &(_, user) = self.used.iter().find(|(used, _)| *used == place)?;
        exists(user).then_some(user)
    }

    /// Who has reserved a place at this time.
    pub fn reserver(&self, place: u32, now: f32, exists: impl Fn(ActorKey) -> bool) -> Option<ActorKey> {
        let reservation = self.reserved.iter().find(|reservation| reservation.place == place)?;
        (reservation.end - now > 0.0 && exists(reservation.user)).then_some(reservation.user)
    }

    /// Whether a place is used or reserved, also by somebody who is gone.
    pub fn is_taken(&self, place: u32, now: f32) -> bool {
        let reservation = self.reserved.iter().find(|reservation| reservation.place == place);
        self.is_used(place) || reservation.is_some_and(|reservation| reservation.end - now > 0.0)
    }

    fn is_used(&self, place: u32) -> bool {
        self.used.iter().any(|(used, _)| *used == place)
    }

    /// Lets somebody have a place, whoever has reserved it. Returns whether nobody else was there.
    pub fn take(&mut self, place: u32, user: ActorKey, exists: impl Fn(ActorKey) -> bool) -> bool {
        if self.user(place, exists).is_some_and(|other| other != user) {
            return false;
        }
        if !self.used.contains(&(place, user)) {
            self.used.push((place, user));
        }
        true
    }

    /// Somebody leaves a place. Anybody but the player can come back to it for a while, if places here were ever
    /// reserved. Nothing happens if somebody else is there.
    pub fn leave(
        &mut self,
        place: u32,
        user: ActorKey,
        is_player: bool,
        end: f32,
        exists: impl Fn(ActorKey) -> bool,
    ) -> bool {
        if self.user(place, exists).is_some_and(|other| other != user) {
            return false;
        }
        let was_used = self.is_used(place);
        if let Some(index) = self.used.iter().position(|used| *used == (place, user)) {
            self.used.swap_remove(index);
        }
        if was_used && !is_player && !self.reserved.is_empty() {
            self.keep(Reservation { place, user, end });
        }
        true
    }

    /// Reserves a place for somebody until they use it. Returns false if another person uses or reserves it.
    pub fn reserve(&mut self, place: u32, user: ActorKey, now: f32, exists: impl Fn(ActorKey) -> bool) -> bool {
        let others = [self.user(place, &exists), self.reserver(place, now, &exists)];
        let is_free = others.into_iter().flatten().all(|other| other == user);
        if is_free {
            self.keep(Reservation { place, user, end: now + UNTIL_USED });
        }
        is_free
    }

    /// Somebody gives up a place that they had reserved. It is still kept for them until `end`. Returns false if it is
    /// reserved by another person.
    pub fn give_up(
        &mut self,
        place: u32,
        user: ActorKey,
        now: f32,
        end: f32,
        exists: impl Fn(ActorKey) -> bool,
    ) -> bool {
        let is_free = self.reserver(place, now, exists).is_none_or(|other| other == user);
        if is_free && !self.reserved.is_empty() {
            self.keep(Reservation { place, user, end });
        }
        is_free
    }

    fn keep(&mut self, reservation: Reservation) {
        match self.reserved.iter_mut().find(|other| other.place == reservation.place) {
            Some(other) => *other = reservation,
            None => self.reserved.push(reservation),
        }
    }

    /// The first place that somebody can have, or that anybody can if nobody is named. `reserved_at` is the time if
    /// reservations count.
    ///
    /// Who has a place already, or a label for one, gets that one before the first.
    pub fn first_free(
        &self,
        furniture: &Furniture,
        user: Option<ActorKey>,
        reserved_at: Option<f32>,
        has: impl Fn(Link<Keyword>) -> bool,
        exists: impl Fn(ActorKey) -> bool,
    ) -> Option<u32> {
        let mut first = None;
        for place in enabled(furniture) {
            let owner = self
                .user(place, &exists)
                .or_else(|| reserved_at.and_then(|now| self.reserver(place, now, &exists)));
            if let Some(owner) = owner {
                if user == Some(owner) {
                    return Some(place);
                }
                continue;
            }
            if user.is_none() {
                return Some(place);
            }
            match furniture.markers.get(place as usize).and_then(|marker| marker.keyword) {
                Some(label) if has(label) => return Some(place),
                Some(_) => {}
                None => first = first.or(Some(place)),
            }
        }
        first
    }

    /// Whether somebody is at each place that can be used, and `has_settled` for all of them.
    pub fn are_all_settled(
        &self,
        furniture: &Furniture,
        has_settled: impl Fn(ActorKey) -> bool,
        exists: impl Fn(ActorKey) -> bool,
    ) -> bool {
        enabled(furniture).all(|place| self.user(place, &exists).is_some_and(&has_settled))
    }
}

/// The places of furniture that can be used at all.
pub(super) fn enabled(furniture: &Furniture) -> impl Iterator<Item = u32> {
    /// The most places that a record can enable.
    const MOST: u32 = 22;
    (0..MOST).filter(|&place| furniture.is_marker_enabled(place as usize))
}
