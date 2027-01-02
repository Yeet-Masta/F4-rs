//! The way to furniture.

use std::ops::ControlFlow::{self, Break, Continue};

use f4_core::maths;
use glam::Vec3;

use super::{
    Exactness, Goal, Memory, Seat, Seated, TravelDeed, Voyager,
    in_sight::{Journey, Next, ask, entry_way},
    leave_seat,
};
use crate::{
    life::Weapon,
    packages::{
        old::{
            deeds::Deed,
            going::{Avoids, Move, Way},
        },
        places::Space,
        tree::walk::order::{Order, Where},
    },
};

impl Journey<'_> {
    /// Goes to furniture. Gives back whether that is all but for what the player has to do, and ends the frame otherwise.
    pub(super) fn go_to_seat(
        &mut self,
        goal: &Goal,
        memory: &mut Memory,
        them: &mut impl Voyager,
    ) -> ControlFlow<(), Next> {
        let seat = &mut memory.seat;
        let current = them.furniture(*seat.furniture.get_or_insert(goal.key));
        if seat.marker.is_none() && self.can_reach(&current) {
            if self.me.weapon != Weapon::Away {
                them.act(Deed::LowerWeapon);
                return Break(());
            }
            if self.choose_entry(&current, seat, them)? == Break(()) {
                return Continue(Break(()));
            }
        }
        if self.me.seated != Seated::No {
            self.is_there = true;
        } else if seat.marker.is_some() && them.is_taken(current.key, seat.marker) && !them.on_way().is_done {
            leave_seat(seat, them);
            them.act(Deed::GoOn(1));
            return Continue(Break(()));
        } else {
            let entry = Exactness::default().entry;
            self.is_there |= self.me.place.position.distance_squared(seat.entry) <= entry * entry;
        }
        Continue(Continue(()))
    }

    /// Whether they can choose a place on furniture: in a room, only if it is in the same one.
    pub(super) fn can_reach(&self, furniture: &Goal) -> bool {
        match self.me.place.space {
            None => false,
            Some(Space::Room(_)) => furniture.place.space == self.me.place.space,
            Some(Space::World(_)) => true,
        }
    }

    /// Chooses a place on the furniture and sets out to it, or does what is left if there is none.
    fn choose_entry(&mut self, current: &Goal, seat: &mut Seat, them: &mut impl Voyager) -> ControlFlow<(), Next> {
        /// Who is so far away goes closer, and tries it again. In game units.
        const FAR: f32 = 200.0;

        if them.find_entry(seat) {
            return Continue(if seat.entry == Vec3::ZERO {
                Continue(())
            } else if self.me.is_player && !them.walks_to(current.key) {
                them.act(Deed::Halt);
                (self.is_there, self.stands) = (true, true);
                them.travel(TravelDeed::Stand { position: seat.entry, heading: seat.heading });
                them.travel(TravelDeed::PassThrough);
                Continue(())
            } else {
                self.go_to_entry(current, seat, them)
            });
        }
        if self.me.is_player {
            return Continue(Break(()));
        }
        let mut ends = true;
        if self.me.command.is_none() {
            let distance = self.me.place.position.distance_squared(current.place.position);
            if distance > FAR * FAR {
                ask(Way::new(Order::new(current.place, FAR)), them)?;
                if !current.has_model {
                    return Continue(Break(()));
                }
            }
            ends = self.manner.ends;
        }
        if ends {
            them.act(Deed::GoOn(1));
        }
        if self.me.seated == Seated::No {
            leave_seat(seat, them);
        }
        Continue(Break(()))
    }

    /// Goes to exactly where they begin to sit down.
    fn go_to_entry(&mut self, current: &Goal, seat: &Seat, them: &mut impl Voyager) -> Next {
        let exactness = Exactness::default();
        let goal = Where { position: seat.entry, ..current.place };
        let mut way = entry_way(goal, seat.heading, &exactness);
        if self.me.is_player {
            let direction = maths::heading(seat.entry - self.me.place.position);
            way.order.aim = None;
            way.order.start_heading = Some(direction.unwrap_or(self.me.heading));
            way.avoids = Avoids::AllBut(them.followers_of_player());
            way.player_pace = Some(exactness.player_pace);
        }
        them.go(Move::Go(way));
        if them.on_way().has_failed {
            return Break(());
        }
        self.stands = false;
        if self.me.is_player {
            /// How far in front of the furniture the player looks, in game units.
            const AHEAD: f32 = 75.0;

            let ahead = Vec3::new(seat.heading.sin(), seat.heading.cos(), 0.0) * AHEAD;
            them.travel(TravelDeed::Lead(true));
            them.travel(TravelDeed::Face(Some((seat.entry + ahead, exactness.furniture_angle.to_radians()))));
        }
        Continue(())
    }

    /// The way to furniture that they are not at yet, for who is on none. Nothing if there is no place on it.
    pub(super) fn way_to_seat(
        &self,
        goal: &Goal,
        space: Option<Space>,
        seat: &mut Seat,
        them: &mut impl Voyager,
    ) -> Option<Way> {
        let exactness = Exactness::default();
        let current = them.furniture(seat.furniture?);
        if !current.has_model {
            let place = Where { space, ..current.place };
            return Some(Way::new(Order { is_soft: true, ..Order::new(place, exactness.furniture) }));
        }
        them.find_entry(seat).then(|| {
            seat.furniture = Some(goal.key);
            entry_way(Where { position: seat.entry, space }, seat.heading, &exactness)
        })
    }
}
