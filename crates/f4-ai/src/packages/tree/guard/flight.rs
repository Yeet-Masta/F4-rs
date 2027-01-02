//! Somebody flies to a place, and hovers there or circles around it.

use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Arrival, Deed, Doer, Fly, Given, Maneuver, Route, Stage, Turning, Way, WayKey, distance};
use crate::{
    life::Flight,
    packages::{
        choose::Closeness,
        places::{Area, Surroundings},
        tree::Outcome,
    },
};

/// What somebody who flies is like in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flyer {
    /// How closely the game looks at them.
    pub closeness: Closeness,
    /// Whether and how they fly.
    pub flight: Flight,
    /// Whether their race flies.
    pub has_wings: bool,
    /// Whether they can fly now: nothing forbids it, and their wings are not hurt.
    pub can_fly: bool,
    /// Whether their model is there.
    pub has_model: bool,
    /// Whether they attack, cast, recoil, or play an animation that should not end.
    pub is_busy: bool,
    /// Whether the package says how fast they are.
    pub has_speed: bool,
}

/// A way that somebody flies for a procedure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trip {
    /// They have not asked for one.
    #[default]
    None,
    /// The one with this number.
    Asked(WayKey),
    /// The one that they go, whichever that is. A save only says that there was one.
    FromSave,
}

impl Trip {
    /// Takes over the way that somebody goes after loading.
    pub fn resume(&mut self, way: Option<WayKey>) {
        if *self == Self::FromSave {
            *self = way.map_or(Self::None, Self::Asked);
        }
    }

    /// How far they are, if they still go this way.
    fn stage(self, way: Option<Way>) -> Option<Stage> {
        way.filter(|way| self == Self::Asked(way.id)).map(|way| way.stage)
    }
}

/// Where a procedure of these takes place.
struct Center {
    position: Vec3,
    area: Area,
}

impl Center {
    /// A way that leads there.
    fn fly(&self, radius: f32, maneuver: Maneuver, world: &impl Surroundings) -> Route {
        let (cell, land) = (self.area.cell(world), self.area.world(world));
        Route::Fly(Fly { position: self.position, cell, world: land, radius, maneuver })
    }

    /// To be there at once.
    fn appear(&self, heading: Option<f32>, world: &impl Surroundings) -> Deed {
        Deed::Appear { position: self.position, cell: self.area.cell(world), world: self.area.world(world), heading }
    }
}

/// Keeps the area of the first input. It is only looked up again if it is no longer [valid](Area::is_valid).
///
/// Returns nothing if there is none, and otherwise whether it is a new one.
fn look_up<W: Surroundings>(area: &mut Option<Area>, given: &Given<'_, W>) -> Option<bool> {
    const AREA: usize = 0;
    let world = given.finder.world;
    let is_known = area.is_some_and(|area| area.is_valid(world));
    if !is_known {
        *area = given.area(AREA);
    }
    area.is_some_and(|area| area.is_valid(world)).then_some(!is_known)
}

/// Somebody hovers in one place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hover {
    /// Where.
    pub area: Option<Area>,
    /// The way there.
    pub trip: Trip,
}

impl Hover {
    /// Goes on for a frame. It ends as soon as they hover there.
    pub fn go_on<W: Surroundings>(&mut self, given: &Given<'_, W>, flyer: &Flyer, doer: &mut impl Doer) -> Outcome {
        let world = given.finder.world;
        if look_up(&mut self.area, given).is_none() {
            return Outcome::Failed;
        }
        let is_near = flyer.closeness.is_near();
        if !flyer.can_fly {
            return Outcome::Continues;
        }
        if is_near && matches!(flyer.flight, Flight::None | Flight::Perching) {
            doer.act(Deed::GetUp);
            return Outcome::Continues;
        }
        let Some(center) = self.center(given) else { return Outcome::Failed };
        let is_there = flyer.flight == Flight::Hovering && is_at(&center, given.finder.person, world);
        let settled = if is_there { Outcome::Succeeded } else { Outcome::Continues };
        match self.trip.stage(doer.way()) {
            Some(Stage::Arrived) => return settled,
            Some(Stage::Queued | Stage::Going) => return Outcome::Continues,
            Some(Stage::Failed) | None => {}
        }
        if is_near && flyer.is_busy {
            return Outcome::Continues;
        }
        if is_there {
            return Outcome::Succeeded;
        }
        if is_near {
            // This counts also if they cannot set out yet.
            doer.count_search();
            if flyer.flight != Flight::Cruising {
                doer.act(Deed::GetUp);
                return Outcome::Continues;
            }
        } else {
            doer.act(Deed::SetFlight(Flight::Cruising));
        }
        let maneuver = Maneuver::Hover { heading: center.area.heading(world) };
        let asked = doer.set_out(center.fly(center.area.radius(world), maneuver, world));
        if asked.is_accepted {
            self.trip = Trip::Asked(asked.id);
        }
        doer.act(Deed::AnimateSpeed);
        Outcome::Continues
    }

    /// The height of the package only counts for areas that are [round](Area::is_round).
    fn center<W: Surroundings>(&self, given: &Given<'_, W>) -> Option<Center> {
        let mut area = self.area?;
        let height = if area.is_round() { given.float(HEIGHT).unwrap_or(0.0) } else { 0.0 };
        let position = area.find_position(given.finder.world)? + Vec3::Z * height;
        Some(Center { position, area })
    }

    /// Puts somebody there who comes near again, and returns whether that was possible.
    pub fn arrive<W: Surroundings>(&mut self, given: &Given<'_, W>, arrival: Arrival, doer: &mut impl Doer) -> bool {
        if arrival == Arrival::Safe {
            return false;
        }
        let world = given.finder.world;
        if look_up(&mut self.area, given).is_some()
            && let Some(mut area) = self.area
            && let Some(position) = area.find_position(world)
        {
            // Other than in flight, the height counts for all areas.
            let position = position + Vec3::Z * given.float(HEIGHT).unwrap_or(0.0);
            let heading = area.turns_at_end(world).then(|| area.heading(world));
            doer.act(Center { position, area }.appear(heading, world));
            doer.act(Deed::BeginFlight(Flight::Hovering));
            self.trip = Trip::None;
        }
        true
    }

    /// Lets somebody fly whose model has just come.
    pub fn take_pose(&mut self, flyer: &Flyer, doer: &mut impl Doer) {
        if flyer.has_wings {
            let is_hovering = flyer.flight == Flight::Hovering;
            doer.act(Deed::BeginFlight(if is_hovering { Flight::Hovering } else { Flight::Cruising }));
            self.trip = Trip::None;
        }
    }
}

/// The place of the input of [`Hover`] that says how far above the area it is.
const HEIGHT: usize = 1;

/// Whether somebody is at the center of an area, as far as its radius allows.
fn is_at(center: &Center, person: ReferenceKey, world: &impl Surroundings) -> bool {
    if center.area.is_round() {
        let radius = center.area.radius(world);
        world.presence(person).is_some_and(|presence| distance(center.position, presence.position) <= radius)
    } else {
        center.area.contains(person, world)
    }
}

/// Somebody circles around a place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Orbit {
    /// Around what.
    pub area: Option<Area>,
    /// The way that they fly now.
    pub trip: Trip,
    /// Whether they have to begin to fly once their model is there.
    pub begins_in_air: bool,
}

impl Orbit {
    /// The places of the inputs.
    const INNER_RADIUS: usize = 1;
    const OUTER_RADIUS: usize = 2;
    const HEIGHT: usize = 3;
    const DIRECTION: usize = 4;
    /// What counts if the package does not say it.
    const USUAL_RADII: [f32; 2] = [3000.0, 3500.0];
    const USUAL_HEIGHT: f32 = 1000.0;

    /// Goes on for a frame. Each way that they flew to its end counts as a success, and near people begin with another
    /// one in the same moment.
    pub fn go_on<W: Surroundings>(&mut self, given: &Given<'_, W>, flyer: &Flyer, doer: &mut impl Doer) -> Outcome {
        let is_near = flyer.closeness.is_near();
        if !self.look_up(given, flyer, doer) {
            return Outcome::Failed;
        }
        if !flyer.has_wings {
            return Outcome::Continues;
        }
        let mut flight = flyer.flight;
        if is_near && self.begins_in_air && flyer.has_model {
            self.begin(doer);
            flight = Flight::Cruising;
        }
        if flight != Flight::Cruising {
            if !is_near {
                doer.act(Deed::SetFlight(Flight::Cruising));
            } else if flyer.can_fly {
                doer.act(Deed::GetUp);
            } else {
                return Outcome::Failed;
            }
            return Outcome::Continues;
        }
        let outcome = match self.trip.stage(doer.way()) {
            Some(Stage::Queued | Stage::Going) => return Outcome::Continues,
            Some(Stage::Arrived) if is_near => Outcome::Succeeded,
            Some(Stage::Arrived) => return Outcome::Succeeded,
            Some(Stage::Failed) | None => Outcome::Continues,
        };
        self.set_out(given, is_near, doer);
        outcome
    }

    fn set_out<W: Surroundings>(&mut self, given: &Given<'_, W>, is_near: bool, doer: &mut impl Doer) {
        let world = given.finder.world;
        if is_near {
            doer.count_search();
        }
        let radii = [Self::INNER_RADIUS, Self::OUTER_RADIUS].map(|place| given.float(place));
        let [inner, outer] = [0, 1].map(|end| radii[end].unwrap_or(Self::USUAL_RADII[end]));
        let (inner, outer) = if inner > outer { (outer, inner) } else { (inner, outer) };
        let radius = doer.random().between(inner, outer);
        let Some(center) = self.center(given) else { return };
        let maneuver = if is_near {
            let direction = given.float(Self::DIRECTION).filter(|&direction| direction != 0.0);
            let turning = |direction| if direction > 0.0 { Turning::Clockwise } else { Turning::Counterclockwise };
            Maneuver::Orbit { direction: direction.map(turning) }
        } else {
            Maneuver::Arrive
        };
        let asked = doer.set_out(center.fly(radius, maneuver, world));
        if asked.is_accepted {
            self.trip = Trip::Asked(asked.id);
        }
    }

    /// Looks up the area if that is necessary, and returns whether there is one. Who is far away takes the speed of the
    /// package then.
    fn look_up<W: Surroundings>(&mut self, given: &Given<'_, W>, flyer: &Flyer, doer: &mut impl Doer) -> bool {
        let found = look_up(&mut self.area, given);
        if found == Some(true) && !flyer.closeness.is_near() && flyer.has_speed {
            doer.act(Deed::TakeSpeed);
        }
        found.is_some()
    }

    fn center<W: Surroundings>(&self, given: &Given<'_, W>) -> Option<Center> {
        let mut area = self.area?;
        let height = given.float(Self::HEIGHT).unwrap_or(Self::USUAL_HEIGHT);
        Some(Center { position: area.find_position(given.finder.world)? + Vec3::Z * height, area })
    }

    fn begin(&mut self, doer: &mut impl Doer) {
        self.begins_in_air = false;
        doer.act(Deed::BeginFlight(Flight::Cruising));
        self.trip = Trip::None;
    }

    /// Puts somebody over the middle who comes near again, and returns whether that was possible. Without a model they
    /// begin to fly later.
    pub fn arrive<W: Surroundings>(
        &mut self,
        given: &Given<'_, W>,
        arrival: Arrival,
        flyer: &Flyer,
        doer: &mut impl Doer,
    ) -> bool {
        if arrival == Arrival::Safe {
            return false;
        }
        if self.look_up(given, flyer, doer)
            && let Some(center) = self.center(given)
        {
            doer.act(center.appear(None, given.finder.world));
            if flyer.has_model {
                doer.act(Deed::BeginFlight(Flight::Cruising));
            } else {
                self.begins_in_air = true;
            }
            self.trip = Trip::None;
        }
        true
    }

    /// Notes that somebody has to begin to fly whose model has just come.
    pub fn take_pose(&mut self, flyer: &Flyer) {
        self.begins_in_air |= flyer.has_wings;
    }

    /// Ends it.
    pub fn stop(mut self, flyer: &Flyer, doer: &mut impl Doer) {
        if flyer.has_wings && self.begins_in_air && flyer.has_model {
            self.begin(doer);
        }
    }
}
