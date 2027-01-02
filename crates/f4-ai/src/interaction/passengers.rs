//! The seats of mounts that carry several people, such as vertibirds.

use f4_forms::{Link, keyword::Keyword};
use f4_world::ActorKey;

use super::{Kind, Label, Scene, Seating};
use crate::life::Interacting;

/// The label of a seat: a point of the model where others can be attached has the name of a keyword.
type Seat = Option<Link<Keyword>>;

/// The seat that is meant for somebody who `has` its label, such as the gunner's.
pub fn own_seat(seats: &[Seat], has: impl Fn(Link<Keyword>) -> bool) -> Seat {
    seats.iter().copied().flatten().find(|seat| has(*seat))
}

/// The first seat that nobody has.
pub fn first_free_seat(seats: &[Seat], is_taken: impl Fn(Link<Keyword>) -> bool) -> Seat {
    seats.iter().copied().flatten().find(|seat| !is_taken(*seat))
}

impl<S: Scene> Seating<'_, S> {
    /// Whether a passenger of a mount has this seat.
    pub fn is_seat_taken(&self, mount: ActorKey, seat: Link<Keyword>) -> bool {
        self.state.of(mount).any(|(_, interaction)| interaction.kind == Kind::Passenger { seat: Some(seat) })
    }

    /// Whether a passenger sits in this seat of a mount, and is neither getting in nor out.
    pub fn is_seat_occupied(&self, mount: ActorKey, seat: Link<Keyword>) -> bool {
        self.carries_passengers(mount)
            && self.state.of(mount).any(|(_, interaction)| {
                interaction.kind == Kind::Passenger { seat: Some(seat) }
                    && self.scene.exists(interaction.user)
                    && self.scene.interacting(interaction.user) == Interacting::Yes
            })
    }

    /// Whether anybody gets on or off a mount at the moment.
    pub fn is_seat_changing(&self, mount: ActorKey) -> bool {
        self.state.of(mount).any(|(_, interaction)| {
            self.scene.exists(interaction.user)
                && matches!(self.scene.interacting(interaction.user), Interacting::Beginning | Interacting::Ending)
        })
    }

    /// Whether a mount has a seat for somebody: their own if they have one, or any other.
    pub(super) fn has_seat_for(&self, rider: ActorKey, mount: ActorKey) -> bool {
        if !self.is_ridden(mount) {
            return true;
        }
        if !self.scene.has_label(mount.into(), Label::CarriesPassengers) {
            return false;
        }
        let seats = self.scene.seats(mount);
        match own_seat(&seats, |seat| self.scene.has_keyword(rider, seat)) {
            Some(own) => !self.is_seat_taken(mount, own),
            None => first_free_seat(&seats, |seat| self.is_seat_taken(mount, seat)).is_some(),
        }
    }
}
