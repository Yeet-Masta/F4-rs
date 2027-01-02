//! To lock or unlock the doors of a room.

use f4_core::settings::settings;
use f4_formats::Result;
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;

use super::{Given, User, keep_area};
use crate::packages::{
    choose::Closeness,
    places::{Area, Surroundings},
    tree::Outcome,
};

settings! {
    /// When people see somebody before they lock the doors.
    pub struct LastLook {
        /// For how many seconds somebody counts who was noticed before.
        remembered: f32 = Game("fAILockDoorsSeenRecentlySeconds", 5.0),
    }
}

/// Somebody who can lock doors.
pub trait Doorkeeper: User {
    /// The room that an area is in. Nothing if it is outdoors.
    fn room(&self, area: &Area) -> Option<Room>;
    /// Everybody whom the person knows of, in the order in which they came to know them.
    fn known_people(&self) -> Vec<ReferenceKey>;
    /// What is known of somebody who is in the same room, if they are still there.
    fn guest(&self, who: ReferenceKey) -> Option<Guest>;
    /// How well the person notices somebody. Nothing if that is not worked out yet, which is then asked for.
    fn notice(&mut self, who: ReferenceKey) -> Option<Notice>;
    /// Whether the person would fight somebody who attacks them. Those who would not do not mind if they stay.
    fn would_fight_back(&self, who: ReferenceKey) -> bool;

    /// Locks or unlocks all doors in the room of an area that the person may use.
    fn turn_locks(&mut self, area: &Area, locks: bool);
    /// Tells somebody to leave the room of an area. From now on, everybody who is there is told to.
    fn warn_to_leave(&mut self, who: ReferenceKey, area: &Area);
}

/// A room whose doors somebody locks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Room {
    /// Whether it is being loaded or unloaded.
    pub is_changing: bool,
    /// Whether everybody may be there.
    pub is_public: bool,
    /// Whether people are told to leave it already.
    pub warns_to_leave: bool,
}

/// Somebody who is in the same room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Guest {
    /// Whether they are dead, dying, out cold or paralyzed, so that nobody can send them away.
    pub is_helpless: bool,
    /// Whether the room is theirs.
    pub owns_room: bool,
    /// Whether they are the player, asleep or waiting.
    pub is_sleeping_player: bool,
}

/// How well somebody is noticed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Notice {
    /// Whether they are seen or heard now, or could be seen if one turned around.
    pub is_noticed: bool,
    /// How many seconds ago they were noticed for the last time.
    pub seconds_ago: f32,
}

/// What somebody is to do with the doors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Lock them.
    Lock {
        /// Whether whoever does not belong there is told to leave before.
        warns: bool,
    },
    /// Unlock them.
    Unlock,
}

impl Order {
    /// The order to lock doors, with what a step says.
    pub fn lock(given: Given<'_>) -> Self {
        Self::Lock { warns: given.bool(1).unwrap_or(true) }
    }
}

/// What is remembered of somebody who locks or unlocks doors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorRound {
    /// The place whose doors are meant.
    pub area: Option<Area>,
    /// Whether they lock them.
    pub locks: bool,
    /// Whether it is done.
    pub is_done: bool,
    /// Whether whoever does not belong there is told to leave before.
    pub warns: bool,
}

impl Default for DoorRound {
    fn default() -> Self {
        Self { area: None, locks: true, is_done: false, warns: true }
    }
}

/// What came of looking for somebody to warn.
enum LastGuest {
    Nobody,
    NotKnownYet,
    Found(ReferenceKey),
}

impl DoorRound {
    /// Goes on for a frame.
    ///
    /// Without an area, people wait until there is one. If somebody has to leave first, the doors are unlocked for
    /// them, and locked once nobody is left.
    pub fn go_on(&mut self, order: Order, settings: &LastLook, person: &mut impl Doorkeeper) -> Outcome {
        let Some(area) = self.first_area(order, person) else { return Outcome::Continues };
        if !self.is_done {
            self.is_done = self.lock_or_unlock(&area, settings, person);
        }
        if self.is_done { Outcome::Succeeded } else { Outcome::Continues }
    }

    /// Where somebody is put who begins with this while nobody sees it: somewhere in
    /// the place whose doors are meant.
    pub fn first_area(&mut self, order: Order, person: &impl User) -> Option<Area> {
        if !self.area.as_ref().is_some_and(|area| area.is_valid(person)) {
            (self.locks, self.warns) = match order {
                Order::Lock { warns } => (true, warns),
                Order::Unlock => (false, false),
            };
        }
        keep_area(&mut self.area, person).then_some(self.area?)
    }

    /// Returns whether it is done.
    fn lock_or_unlock(&self, area: &Area, settings: &LastLook, person: &mut impl Doorkeeper) -> bool {
        let Some(room) = person.room(area) else { return true };
        if room.is_changing {
            return false;
        }
        if self.locks {
            if room.warns_to_leave {
                return true;
            }
            let is_seen = person.closeness() == Some(Closeness::High);
            if !room.is_public && self.warns && is_seen {
                match last_guest(settings, person) {
                    LastGuest::Nobody => {}
                    LastGuest::NotKnownYet => return false,
                    LastGuest::Found(guest) => {
                        person.turn_locks(area, false);
                        person.warn_to_leave(guest, area);
                        return false;
                    }
                }
            }
        }
        person.turn_locks(area, self.locks);
        true
    }

    /// Writes what is remembered. After loading, others are always warned, as in the original.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        Area::save(self.area.as_ref(), world, writer);
        writer.bytes([u8::from(self.locks), u8::from(self.is_done)]);
    }

    /// Reads what is remembered.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        let area = Area::load(world, reader)?;
        let [locks, is_done] = reader.read::<[u8; 2]>()?.map(|flag| flag != 0);
        Ok(Self { area, locks, is_done, ..Self::default() })
    }
}

/// Looks for somebody in the room who has to leave before the doors are locked.
fn last_guest(settings: &LastLook, person: &mut impl Doorkeeper) -> LastGuest {
    for who in person.known_people() {
        let Some(guest) = person.guest(who).filter(|guest| !guest.is_helpless && !guest.owns_room) else { continue };
        let Some(notice) = person.notice(who) else { return LastGuest::NotKnownYet };
        // A time that is no number counts as recent, as in the original.
        let was_noticed = guest.is_sleeping_player
            || notice.is_noticed
            || notice.seconds_ago.partial_cmp(&settings.remembered).is_none_or(std::cmp::Ordering::is_lt);
        if was_noticed && person.would_fight_back(who) {
            return LastGuest::Found(who);
        }
    }
    LastGuest::Nobody
}
