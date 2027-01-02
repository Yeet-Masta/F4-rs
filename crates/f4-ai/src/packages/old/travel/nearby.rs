//! Travelling where the player cannot see it, but near.

use glam::Vec3;

use super::{Destination, Goal, GoalKind, Itinerary, Memory, Seated, TravelDeed, Traveler, Voyager, leave_seat};
use crate::{
    life::Movement,
    packages::{
        old::{deeds::Deed, follow::Pursuit, going::Move},
        rules::kind::Kind,
        tree::walk::order::Where,
    },
};

/// How somebody travels near the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearbyManner {
    /// Whether the package is new, or tried again.
    pub is_new: bool,
    /// Whether they go on with the next step once they are there.
    pub ends: bool,
    /// How they move.
    pub movement: Movement,
    /// Whether the player sleeps, waits or travels, so that an hour passes at once.
    pub player_rests: bool,
}

/// Goes somewhere, and says whether there is a way.
fn goes(place: Where, them: &mut impl Voyager) -> bool {
    them.go(Move::GoNear(place));
    !them.on_way().has_failed
}

impl Traveler {
    /// Goes on for a turn, where nobody sees it. `found` is what they go to whatever the package says, as long as nothing
    /// interrupts it.
    pub fn travel_nearby(
        &self,
        package: &Itinerary,
        destination: &Destination,
        found: Option<Goal>,
        manner: NearbyManner,
        memory: &mut Memory,
        them: &mut impl Voyager,
    ) {
        let on_way = them.on_way();
        let is_there = destination.is_there;
        if !is_there && (manner.is_new || on_way.is_done && !on_way.has_failed) {
            them.travel(TravelDeed::SetMovement(manner.movement));
            if !goes(destination.place, them) {
                return;
            }
        }
        let goal = found.filter(|_| !self.is_interrupted).or(destination.goal);
        let furniture = goal.filter(Goal::is_furniture);
        let mut is_seated = false;
        if let Some(furniture) = furniture.filter(|_| package.kind != Kind::Wander) {
            let current = *memory.seat.furniture.get_or_insert(furniture.key);
            is_seated = self.seated != Seated::No;
            if !is_seated && them.is_taken(current, memory.seat.marker) && !them.on_way().is_done {
                leave_seat(&mut memory.seat, them);
                them.act(Deed::GoOn(1));
                return;
            }
        }
        if !is_seated && !is_there && !them.on_way().has_failed {
            self.go_on_nearby(package, destination, furniture, memory, them);
            return;
        }
        if package.disarms && !memory.has_disarmed {
            memory.has_disarmed = true;
            them.travel(TravelDeed::Disarm);
        }
        match furniture {
            Some(_) if self.seated.is_settled() => {
                if manner.ends {
                    them.act(Deed::GoOn(1));
                }
            }
            Some(furniture) if manner.player_rests => {
                them.travel(TravelDeed::TakeSeat(furniture.key));
                memory.seat.furniture = Some(furniture.key);
                them.find_entry(&mut memory.seat);
                them.travel(TravelDeed::Stand { position: memory.seat.entry, heading: memory.seat.heading });
                them.travel(TravelDeed::SettleAtOnce { sleeps: package.kind == Kind::Sleep });
            }
            Some(_) => them.travel(TravelDeed::Sit),
            None => self.stop_nearby(package, goal, manner.ends, them),
        }
    }

    /// Goes on with the way, or looks for another one.
    fn go_on_nearby(
        &self,
        package: &Itinerary,
        destination: &Destination,
        furniture: Option<Goal>,
        memory: &mut Memory,
        them: &mut impl Voyager,
    ) {
        if self.seated.is_settled() {
            them.act(Deed::GetUp);
            return;
        }
        if let Some(furniture) = furniture {
            let seat = &mut memory.seat;
            seat.furniture.get_or_insert(furniture.key);
            if !them.find_entry(seat) {
                leave_seat(seat, them);
                them.travel(TravelDeed::SkipToEnd);
            } else if seat.entry != Vec3::ZERO {
                goes(Where { position: seat.entry, ..destination.place }, them);
            }
            return;
        }
        let Some(person) = destination.goal.filter(Goal::is_person) else { return };
        let radius = if package.kind == Kind::Wander {
            /// How near to a place somebody goes who wanders, in game units.
            const WANDERS: f32 = 20.0;
            WANDERS
        } else {
            destination.radius
        };
        let has_gone = memory.last_seen.distance(person.place.position);
        let is_far = self.place.position.distance_squared(destination.place.position) > radius * radius;
        let needs_way = has_gone > Pursuit::default().new_way_distance || is_far && them.on_way().is_done;
        if needs_way && goes(person.place, them) {
            memory.last_seen = person.place.position;
        }
    }

    /// Ends their way at a place that is no furniture.
    fn stop_nearby(&self, package: &Itinerary, goal: Option<Goal>, ends: bool, them: &mut impl Voyager) {
        let has_failed = them.on_way().has_failed;
        let is_marked = goal.is_some_and(|goal| goal.kind == GoalKind::HeadingMarker);
        let has_heading = is_marked || package.has_place && package.is_first_place;
        if has_heading && !has_failed && self.seated == Seated::No {
            them.travel(TravelDeed::LookTo(goal.map_or(self.first_heading, |goal| goal.heading)));
        }
        if ends && !(has_failed && package.keeps_speed) {
            them.act(Deed::GoOn(1));
        }
    }
}
