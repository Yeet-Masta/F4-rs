//! Ways to furniture, and into it.

use f4_core::maths;
use f4_navigation::Spline;
use f4_world::ReferenceKey;

use super::{super::apart, Activation, Awaited, AwaitedEvent, Deed, Facing, Habits, Handler, Rest, Thing, Walk};
use crate::{
    life::Flight,
    packages::{
        choose::Closeness,
        places::{Area, Around, Fixed, Kind, Presence, Space, Surroundings},
    },
};

/// What somebody does after a part of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// They go on with the rest of the frame.
    GoOn,
    /// They do no more in this frame.
    Wait,
}

impl<W: Clone + PartialEq> Activation<W> {
    /// Chooses a place in furniture, and goes there. Sets `is_at_target` if they are in it already.
    pub(super) fn approach(
        &mut self,
        (target, presence, thing): (ReferenceKey, &Presence, &Thing),
        habits: &Habits,
        is_at_target: &mut bool,
        person: &mut impl Handler<Way = W>,
    ) -> Step {
        if self.awaited.is_none_or(|awaited| awaited.event != AwaitedEvent::Entered) {
            self.awaited = Some(Awaited { event: AwaitedEvent::Entered, person: person.me(), target });
        }
        let rest = person.rest();
        if person.occupied_furniture() == Some(target) && rest != Rest::Up {
            *is_at_target = true;
        }
        if rest == Rest::Up && person.is_place_used(target, person.place_in_furniture()) && !person.has_arrived() {
            person.act(Deed::ForgetFurniture);
            person.set_target(None);
            return Step::Wait;
        }
        let has_failed = person.has_way_failed();
        let is_beside_it = self.can_choose_place(person) && thing.is_loaded;
        if is_beside_it {
            self.way = None;
        }
        let needs_way = person.place_in_furniture().is_none() && self.way.is_none()
            || (has_failed || self.has_failed) && !person.waits_for_way()
            || is_beside_it
            || self.is_exact && !person.way_in().has_idle;
        if *is_at_target || !needs_way {
            return Step::GoOn;
        }

        if person.furniture() != Some(target) {
            person.act(Deed::ForgetFurniture);
        }
        person.act(Deed::ChooseFurniture(target));
        if thing.is_loaded {
            self.is_exact = is_high(person) && person.choose_place(self.has_to_stop);
        }
        if self.is_exact {
            self.area = Some(way_in_area(presence, habits, person));
            if has_failed && !self.has_failed {
                self.has_failed = true;
                person.act(Deed::ForgetWay);
                person.act(Deed::GiveUpWay);
                return Step::Wait;
            }
        } else {
            let radius = marker_radius(habits, person);
            self.area = Some(Area::Around(Around::new(target, Kind::Furniture, radius, &habits.nearness)));
            if has_failed || is_beside_it {
                if self.goal.has_next(person) {
                    self.choose_next(habits, person);
                } else {
                    person.act(Deed::GiveUpWay);
                }
                return Step::Wait;
            }
        }
        if fly_to_perch(target, thing, person) {
            return Step::Wait;
        }
        let Some(mut walk) = self.walk_to_furniture(habits, person) else { return Step::Wait };
        if std::mem::take(&mut self.has_failed) {
            (walk.may_end_early, walk.stops_at_edge) = (Some(true), true);
        }
        self.way = Some(person.go(&walk, None).0);
        Step::GoOn
    }

    /// Whether they are where the furniture is, and do not know yet how to get into it.
    fn can_choose_place(&self, person: &impl Handler<Way = W>) -> bool {
        !self.is_exact && is_high(person) && is_in_same_space(self.area.as_ref(), person)
    }

    /// Looks for another way to furniture, as it has moved or they have none.
    pub(super) fn follow_furniture(
        &mut self,
        (target, presence, thing): (ReferenceKey, &Presence, &Thing),
        habits: &Habits,
        person: &mut impl Handler<Way = W>,
    ) -> Option<Walk> {
        person.act(Deed::ChooseFurniture(target));
        let is_beside_it = self.can_choose_place(person);
        if is_high(person) && (person.place_in_furniture().is_none() || is_beside_it) {
            self.is_exact = person.choose_place(self.has_to_stop);
            if self.is_exact {
                self.area = Some(way_in_area(presence, habits, person));
            }
        }
        if fly_to_perch(target, thing, person) {
            return None;
        }
        let walk = self.walk_to_furniture(habits, person)?;
        Some(Walk { has_exact_height: true, ..walk })
    }

    /// The way to the area from which they get into furniture.
    fn walk_to_furniture(&mut self, habits: &Habits, person: &impl Handler<Way = W>) -> Option<Walk> {
        let area = self.area.as_mut()?;
        let position = area.find_position(person)?;
        let keeps_speed = person.way_in().keeps_walking;
        if keeps_speed {
            self.has_checked_approach = false;
        }
        let tolerance = Some(habits.nearness.furniture_angle.to_radians());
        let facing = area.turns_at_end(person).then(|| Facing::Heading { heading: area.heading(person), tolerance });
        Some(Walk {
            position,
            space: space_of(area, person),
            is_on_mesh: false,
            radius: habits.nearness.marker,
            stops_at_edge: false,
            facing,
            may_end_early: Some(false),
            may_warp: true,
            has_exact_height: false,
            keeps_speed,
        })
    }

    /// Finds out whether they come from the right side to get into furniture without slowing down.
    ///
    /// If not, they look for an animation that begins while they stand, and for a way to that.
    pub(super) fn check_approach(&mut self, habits: &Habits, person: &mut impl Handler<Way = W>) -> Step {
        /// How far along the last curve of the way the direction is measured from.
        const NEAR_END: f32 = 0.95;

        let Some((from, to)) = person.last_points() else { return Step::GoOn };
        let direction = to.position - Spline::new(&from, &to).point(NEAR_END);
        let Some(heading) = maths::heading(direction) else { return Step::GoOn };
        let way_in = person.way_in();
        if apart(heading - way_in.heading).abs() >= habits.reach.approach_angle {
            if let Some(way) = &self.way {
                person.slow_down_at_end(way);
            }
            if !self.has_to_stop && way_in.keeps_walking {
                person.act(Deed::ForgetPlace);
                self.way = None;
                self.has_to_stop = true;
                return Step::Wait;
            }
        }
        self.has_checked_approach = true;
        Step::GoOn
    }
}

/// The room or the world that an area is in.
pub(super) fn space_of(area: &Area, world: &impl Surroundings) -> Option<Space> {
    match area {
        Area::Fixed(fixed) => fixed.space,
        Area::Cell { cell, .. } => Some(Space::Room(*cell)),
        Area::Around(_) | Area::Trigger(_) => world.presence(area.reference()?)?.space,
    }
}

/// Whether the game does everything for the person, as they are near enough.
fn is_high(person: &impl Handler) -> bool {
    person.closeness() == Some(Closeness::High)
}

/// Whether somebody is in the room or the world that an area is in.
fn is_in_same_space(area: Option<&Area>, person: &impl Handler) -> bool {
    let Some((area, me)) = area.zip(person.presence(person.me())) else { return false };
    space_of(area, person) == me.space
}

/// How near somebody comes to a place. Those who fly cannot do it so exactly.
fn marker_radius(habits: &Habits, person: &impl Handler) -> f32 {
    let is_flying = !matches!(person.flight(), Flight::None | Flight::Perching);
    habits.nearness.marker * if is_flying { 10.0 } else { 1.0 }
}

/// The area in which the animation begins that leads into the chosen place.
fn way_in_area(furniture: &Presence, habits: &Habits, person: &impl Handler) -> Area {
    let way_in = person.way_in();
    let radius = marker_radius(habits, person);
    Area::Fixed(Fixed::new(way_in.position, furniture.space, Some(way_in.heading), radius, &habits.nearness))
}

/// Lets somebody who can fly land on a perch, or take off first. Returns whether it is one for them.
fn fly_to_perch(target: ReferenceKey, thing: &Thing, person: &mut impl Handler) -> bool {
    let is_perch = person.can_fly() && thing.is_perch;
    if is_perch {
        person.act(if person.flight() == Flight::Cruising { Deed::LandOn(target) } else { Deed::StandUp });
    }
    is_perch
}
