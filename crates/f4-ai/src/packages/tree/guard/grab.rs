//! Somebody flies to somebody else, and grabs them.

use f4_forms::{Link, world::World};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Arrival, Deed, Doer, Fly, Given, Maneuver, Others, Route, Stage, WayKey, flight::Flyer, there};
use crate::{
    life::Flight,
    packages::{
        places::{Kind, Presence, Space},
        tree::Outcome,
    },
};

/// Somebody grabs somebody in flight. Where the player does not see it, this kills.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grab {
    /// Whom.
    pub target: Option<ReferenceKey>,
    /// The way that they asked for last.
    pub way: Option<WayKey>,
    /// Whether they have to begin to fly once their model is there.
    pub begins_in_air: bool,
    /// Whether they have begun to grab.
    pub is_grabbing: bool,
}

/// The places of the inputs.
mod input {
    pub(super) const TARGET: usize = 0;
    pub(super) const IGNORES_COLLISIONS: usize = 1;
}

impl Grab {
    /// Goes on for a frame. A dead target only counts while they are [doing something](Flight::Acting) in the air, as
    /// then it can be they who killed it.
    pub fn go_on(&mut self, given: &mut Given<'_, impl Others>, flyer: &Flyer, doer: &mut impl Doer) -> Outcome {
        let world = given.finder.world;
        self.look_up(given);
        let Some((target, presence)) = there(self.target, world) else { return Outcome::Failed };
        let is_lost = presence.is_absent || (world.is_dead(target) && flyer.flight != Flight::Acting);
        let usual = if is_lost { Outcome::Failed } else { Outcome::Continues };
        if !flyer.has_wings {
            return usual;
        }
        // In the original, they still do this frame if the target is lost, and a success counts more.
        let has_succeeded = if flyer.closeness.is_near() {
            self.go_on_near(given, flyer, target, doer)
        } else {
            self.go_on_far(flyer, (target, presence), doer)
        };
        if has_succeeded { Outcome::Succeeded } else { usual }
    }

    /// Looks for a target, if that from before is gone. Objects that are gone are taken from the input.
    fn look_up(&mut self, given: &mut Given<'_, impl Others>) {
        let world = given.finder.world;
        let is_there = |target: &ReferenceKey| world.presence(*target).is_some();
        if self.target.as_ref().is_some_and(is_there) {
            return;
        }
        let Some(number) = given.number(input::TARGET) else { return };
        loop {
            self.target = given.everybody(input::TARGET).first().copied().filter(is_there);
            if self.target.is_some() {
                return;
            }
            let Some(objects) = given.inputs.objects_mut(number) else { return };
            if objects.objects().is_empty() {
                return;
            }
            objects.drop_first();
        }
    }

    fn go_on_near(
        &mut self,
        given: &Given<'_, impl Others>,
        flyer: &Flyer,
        target: ReferenceKey,
        doer: &mut impl Doer,
    ) -> bool {
        let mut flight = flyer.flight;
        if self.begins_in_air && flyer.has_model {
            self.begins_in_air = false;
            doer.act(Deed::BeginFlight(Flight::Cruising));
            self.way = None;
            flight = Flight::Cruising;
        }
        if self.is_grabbing {
            let is_over = flight != Flight::Acting;
            if is_over {
                self.is_grabbing = false;
                self.way = None;
            }
            return is_over;
        }
        if matches!(flight, Flight::None | Flight::Perching) {
            doer.act(Deed::GetUp);
            return false;
        }
        match self.stage(true, doer) {
            Some(Stage::Arrived) if flight == Flight::Acting => {
                self.is_grabbing = true;
                return false;
            }
            Some(Stage::Queued | Stage::Going | Stage::Arrived) => return false,
            Some(Stage::Failed) | None => {}
        }
        /// Lets whoever finds the way decide how near is near enough.
        const ANY_RADIUS: f32 = -1.0;

        let Some(person) = given.person() else { return false };
        // The way leads to where they are: the maneuver has the target.
        let maneuver = Maneuver::Grab { target, ignores_collisions: given.is_on(input::IGNORES_COLLISIONS) };
        doer.count_search();
        let asked = doer.set_out(fly_to(&person, ANY_RADIUS, maneuver));
        if asked.is_accepted {
            self.way = Some(asked.id);
        }
        false
    }

    /// Where nobody sees it, they fly to the target, and kill them there.
    fn go_on_far(&mut self, flyer: &Flyer, (target, presence): (ReferenceKey, Presence), doer: &mut impl Doer) -> bool {
        if matches!(flyer.flight, Flight::None | Flight::Perching) {
            doer.act(Deed::SetFlight(Flight::Cruising));
        }
        match self.stage(false, doer) {
            Some(Stage::Arrived) => {
                if presence.kind == Kind::Actor {
                    doer.act(Deed::Kill(target));
                }
                return true;
            }
            Some(Stage::Queued | Stage::Going) => return false,
            Some(Stage::Failed) | None => {}
        }
        doer.count_search();
        // They remember it also if they do not go it.
        self.way = Some(doer.set_out(fly_to(&presence, f32::MAX, Maneuver::Halt)).id);
        false
    }

    /// How far they are with the way that they asked for, if they still go it and it ends as it has to. Ways of near
    /// people end with the grab, and those of others do not.
    fn stage(&self, is_grab: bool, doer: &impl Doer) -> Option<Stage> {
        doer.way().filter(|way| Some(way.id) == self.way && way.is_grab == is_grab).map(|way| way.stage)
    }

    /// Puts somebody high over the target who comes near again, and returns whether that was possible.
    pub fn arrive(&mut self, given: &mut Given<'_, impl Others>, arrival: Arrival, doer: &mut impl Doer) -> bool {
        const HEIGHT: f32 = 1000.0;

        if arrival == Arrival::Safe {
            return false;
        }
        self.look_up(given);
        if let Some((_, target)) = there(self.target, given.finder.world) {
            let position = target.position + Vec3::Z * HEIGHT;
            doer.act(Deed::Appear { position, cell: target.cell, world: world_of(&target), heading: None });
            doer.act(Deed::BeginFlight(Flight::Cruising));
            self.way = None;
        }
        true
    }

    /// Notes that somebody has to begin to fly whose model has just come.
    pub fn take_pose(&mut self, flyer: &Flyer) {
        self.begins_in_air |= flyer.has_wings;
    }

    /// Ends it.
    pub fn stop(self, flyer: &Flyer, doer: &mut impl Doer) {
        if (self.begins_in_air || self.is_grabbing) && flyer.has_model {
            doer.act(Deed::BeginFlight(Flight::Cruising));
        }
    }
}

/// The world that something is in, if it is in no room.
fn world_of(presence: &Presence) -> Option<Link<World>> {
    if let Some(Space::World(world)) = presence.space { Some(world) } else { None }
}

fn fly_to(presence: &Presence, radius: f32, maneuver: Maneuver) -> Route {
    Route::Fly(Fly { position: presence.position, cell: presence.cell, world: world_of(presence), radius, maneuver })
}
