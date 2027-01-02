//! Somebody goes to a place, on foot, on a horse or through the air.
//!
//! Most packages begin with this, and other procedures use it for their way to where they do something.

use f4_core::settings::settings;
use f4_formats::Result;
use f4_navigation::Facing;
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    order::{Aim, Order, Walker, WayKey, Where},
    saves::{SavedWays, load_flags, save_flags},
};
use crate::{
    life::{Flight, Movement},
    packages::{
        choose::Closeness,
        places::{Area, Kind, Nearness, Presence, Surroundings},
        tree::Outcome,
    },
};

settings! {
    /// How people travel.
    pub struct TravelSettings {
        /// How far a goal has to move until people look for another way, in game units.
        moved: f32 = Game("fAIMoveDistanceToRecalcTravelPath", 300.0),
        /// The same if the goal is somebody.
        person_moved: f32 = Game("fAIMoveDistanceToRecalcTravelToActor", 100.0),
        /// From how far away those run to a place who were sent there by the player.
        commanded_run: f32 = Game("fCommandRunDistance", 500.0),
        /// The smallest area, as a radius, in which people who are just loaded are put anywhere, and not in its middle.
        spread_radius: f32 = Game("fAIRandomizeInitialLocationMinRadius", 200.0),
    }
}

/// What the package says about it. What a package leaves out is off, but for the roads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inputs {
    /// Whether they ride if they can.
    pub rides: bool,
    /// Whether they stay on roads and paths where they can. It only counts when they begin.
    pub prefers_roads: bool,
    /// Whether anywhere in the area will do, also if that is a small one.
    pub goes_inside: bool,
    /// Whether they look where they like when they are there.
    pub ignores_heading: bool,
    /// Whether those who fly look for a good place around the goal to land on.
    pub searches_landing: bool,
    /// Whether they stop at the edge of the area.
    pub stops_at_edge: bool,
    /// Whether they may be put somewhere else if there is no way, even while they talk.
    pub warps_in_dialogue: bool,
}

impl Default for Inputs {
    fn default() -> Self {
        Self {
            rides: false,
            prefers_roads: true,
            goes_inside: false,
            ignores_heading: false,
            searches_landing: false,
            stops_at_edge: false,
            warps_in_dialogue: false,
        }
    }
}

/// What somebody remembers who travels.
#[derive(Clone, Debug, PartialEq)]
pub struct Travel {
    /// Where they go.
    pub goal: Option<Area>,
    /// The number of the input that says so. There is none if another procedure lets them travel.
    pub input: Option<u8>,
    /// The way that they have asked for.
    pub way: Option<WayKey>,
    /// Whether they have not done anything yet.
    pub is_new: bool,
    /// Whether they have taken off their weapons at the goal, if the package wants that.
    pub has_disarmed: bool,
    /// Whether they stay on roads and paths.
    pub prefers_roads: bool,
    /// Whether they are there.
    pub is_there: bool,
    /// Whether they are about to land.
    pub is_landing: bool,
}

impl Default for Travel {
    fn default() -> Self {
        Self {
            goal: None,
            input: None,
            way: None,
            is_new: true,
            has_disarmed: false,
            prefers_roads: false,
            is_there: false,
            is_landing: false,
        }
    }
}

/// Somebody who travels, as they are now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guest {
    /// How closely the game looks at them.
    pub closeness: Closeness,
    /// Whether they are the player, whom the game can lead too.
    pub is_player: bool,
    /// Whether their race never moves.
    pub is_immobile: bool,
    /// Whether an animation moves them.
    pub is_animated: bool,
    /// Whether they sit on a mount behind somebody else.
    pub is_passenger: bool,
    /// Whether they are on furniture, or on the way to it. Mounts do not count.
    pub is_on_furniture: bool,
    /// Whether and how they fly.
    pub flight: Flight,
    /// Whether they float in the water or the air.
    pub floats: bool,
    /// Whether they stand, can turn, are not turning yet, and look at nothing special.
    pub may_turn: bool,
    /// What decides how fast they go.
    pub haste: Haste,
}

/// What decides how fast somebody travels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Haste {
    /// The player has sent them: they run until they are close.
    Command,
    /// The package says it.
    Package,
    /// Nothing special.
    Nothing,
}

/// Somebody who can travel.
pub trait Traveler: Walker {
    /// The person themselves.
    fn guest(&self) -> Guest;

    /// Where the way leads that was asked for with this key.
    fn goal_of(&self, way: WayKey) -> Option<Vec3>;

    /// Whether the way that they are on is still good.
    fn is_way_valid(&self) -> bool;

    /// Whether a reference marks a place in the sky, where nobody lands.
    fn is_sky_marker(&self, reference: ReferenceKey) -> bool;

    /// Whether there is still time for a search for a way in this frame. Unlike with [`Walker::may_search`], it does not
    /// count yet.
    fn has_time_to_search(&mut self) -> bool;

    /// Counts a search for a way.
    fn count_search(&mut self);

    /// Where the goal was when they set out, if anybody noted it.
    fn noted_goal(&self) -> Option<Vec3>;

    /// Notes where the goal is.
    fn note_goal(&mut self, position: Vec3);

    /// How they move as fast as their package says.
    fn movement_of_package(&self) -> Movement;

    /// How they move if they only travel. That is walking, but for those who fight or have to run.
    fn movement_to_travel(&self) -> Movement;

    /// How they move at a distance from the goal: they begin to run beyond `limit`, and to walk before it. Both are squares.
    fn movement_within(&self, distance_squared: f32, limit: f32) -> Movement;

    /// They cannot go on. `may_warp` says whether they may be put to the goal even while they talk. Nothing changes that if
    /// it is not said.
    fn be_blocked(&mut self, may_warp: Option<bool>);

    /// Lands at a reference, or close to it if they look for a good place.
    fn land_at(&mut self, reference: ReferenceKey, searches: bool);

    /// Lands at the place of an input.
    fn land_in(&mut self, input: u8, searches: bool);

    /// Begins to fly to where somebody can land, far from the player. The order says where that is, and `perch` on what.
    fn fly(&mut self, order: &Order, perch: Option<ReferenceKey>) -> Option<WayKey>;

    /// Flies along from now on, with the animation for it.
    fn take_off(&mut self);

    /// Is on the ground from now on.
    fn stop_flying(&mut self);

    /// Is somewhere else at once, with everybody who follows them.
    fn warp(&mut self, to: Where, heading: f32);

    /// Looks in this direction at once.
    fn face(&mut self, heading: f32);

    /// Turns to a direction, as exactly as `tolerance` in radians.
    fn turn(&mut self, heading: f32, tolerance: f32);

    /// Waits again until the next animation of the package, unless one has just ended.
    fn rest_idles(&mut self);

    /// Looks for another package as soon as possible.
    fn reconsider_package(&mut self);

    /// Takes off the weapons that they have in their hands.
    fn disarm(&mut self);
}

/// What surrounds somebody who travels, for a frame.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a, W> {
    /// The person.
    pub person: ReferenceKey,
    /// What the package says.
    pub inputs: Inputs,
    /// Where everything is.
    pub world: &'a W,
    /// Whether they look for another package when they are there: if the package
    /// [has to reach the place](crate::packages::rules::flags::Flags::MUST_REACH_PLACE), and is not for once a day.
    pub reconsiders: bool,
    /// Whether the package wants them to have [no weapon](crate::packages::rules::flags::Flags::WEAPON_UNEQUIPPED).
    pub disarms: bool,
    /// How near is near.
    pub nearness: &'a Nearness,
    /// The settings.
    pub settings: &'a TravelSettings,
}

/// Where somebody is put in an area who is loaded while they travel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Spread {
    /// In the middle.
    Middle,
    /// Anywhere in it.
    Inside,
    /// Anywhere at its edge.
    Edge,
}

/// The goal for a frame.
struct Goal {
    area: Area,
    place: Where,
    radius: f32,
    /// Who or what it is, if that is still there.
    target: Option<(ReferenceKey, Presence)>,
}

impl Goal {
    /// How far it has to move until somebody looks for another way, squared.
    fn moved(&self, settings: &TravelSettings) -> f32 {
        let is_person = self.target.is_some_and(|(_, target)| target.kind == Kind::Actor);
        let moved = if is_person { settings.person_moved } else { settings.moved };
        moved * moved
    }
}

impl Travel {
    /// Somebody begins to travel to an area for another procedure. There is no input for it, and roads do not matter.
    pub fn to(goal: Area) -> Self {
        Self { goal: Some(goal), ..Self::default() }
    }

    /// Travels for a frame. `area` gives the one of the package, which is asked for if there is none yet, or if it is gone.
    /// Without any, nothing happens, and never ends.
    pub fn go_on<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        area: impl FnOnce() -> Option<(u8, Area)>,
        traveler: &mut impl Traveler,
    ) -> Outcome {
        if !self.begin(scene, area) {
            return Outcome::Continues;
        }
        let Some(goal) = self.look_up(scene.world) else { return Outcome::Continues };
        self.is_new = false;
        match traveler.guest().closeness {
            Closeness::High => self.go_on_near(scene, &goal, traveler),
            Closeness::MiddleHigh => self.go_on_unseen(scene, &goal, traveler),
            Closeness::MiddleLow | Closeness::Low => self.go_on_far(scene, &goal, traveler),
        }
    }

    /// Where somebody is put who is loaded while they travel. If they have not begun, they do.
    pub fn start<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        area: impl FnOnce() -> Option<(u8, Area)>,
    ) -> Option<(Area, Spread)> {
        if !self.begin(scene, area) {
            return None;
        }
        let goal = self.goal?;
        let spread = if scene.inputs.stops_at_edge || !(scene.inputs.goes_inside || goal.prefers_soft_path()) {
            Spread::Edge
        } else if !goal.is_round() || goal.radius(scene.world) > scene.settings.spread_radius {
            Spread::Inside
        } else {
            Spread::Middle
        };
        Some((goal, spread))
    }

    /// Finds the goal if it is not known, and says whether there is one.
    fn begin<W: Surroundings>(&mut self, scene: &Scene<'_, W>, area: impl FnOnce() -> Option<(u8, Area)>) -> bool {
        let is_known = |goal: &Option<Area>| goal.is_some_and(|goal| goal.is_valid(scene.world));
        if !is_known(&self.goal) {
            (self.input, self.goal) = area().unzip();
            self.prefers_roads = scene.inputs.prefers_roads;
        }
        is_known(&self.goal)
    }

    fn look_up(&mut self, world: &impl Surroundings) -> Option<Goal> {
        let area = self.goal.as_mut()?;
        let position = area.find_position(world).unwrap_or_default();
        let space = area.spot(world).and_then(|spot| spot.space);
        let target = area.reference().and_then(|target| Some((target, world.presence(target)?)));
        Some(Goal { area: *area, place: Where { position, space }, radius: area.radius(world), target })
    }

    fn go_on_near<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        goal: &Goal,
        traveler: &mut impl Traveler,
    ) -> Outcome {
        let guest = traveler.guest();
        let is_self = goal.target.is_some_and(|(target, _)| target == scene.person);
        let stays = guest.is_immobile
            || self.is_there && (guest.is_animated || is_self || goal.area.contains(scene.person, scene.world));
        let is_passenger = !stays && guest.is_passenger;
        let (mut has_failed, mut goes_on) = (false, false);
        if stays || scene.inputs.rides && is_passenger {
            self.way = None;
            return self.be_there(scene, goal, traveler);
        }
        self.is_there = false;
        if self.way.is_some() && self.way == traveler.way() && self.leads_to(goal, scene.settings, traveler) {
            let on_way = traveler.on_way();
            has_failed = on_way.has_failed;
            goes_on = !on_way.is_done && !has_failed;
            self.is_there = on_way.is_done && !has_failed;
        }
        self.is_landing &= !is_flying(guest.flight);
        if self.is_there || self.is_landing {
            return self.be_there(scene, goal, traveler);
        }

        if has_failed {
            self.way = None;
            traveler.be_blocked(Some(scene.inputs.warps_in_dialogue));
            return Outcome::Continues;
        }
        if guest.is_on_furniture {
            traveler.get_up();
            if !goes_on {
                return Outcome::Continues;
            }
        } else if goes_on {
            let has_moved = |traveler: &_| has_moved(goal, scene.settings, traveler);
            if traveler.is_way_valid()
                && !is_self
                && traveler.has_time_to_search()
                && goal.area.can_move(scene.world)
                && has_moved(traveler)
                && !traveler.mount(scene.inputs.rides)
            {
                traveler.count_search();
                if !self.set_out(scene, goal, traveler) {
                    return Outcome::Continues;
                }
            }
        } else if is_flying(guest.flight) {
            self.land(scene, goal, traveler);
            return Outcome::Continues;
        } else if !traveler.mount(scene.inputs.rides)
            && !is_passenger
            && !is_self
            && traveler.may_search()
            && !self.set_out(scene, goal, traveler)
        {
            return Outcome::Continues;
        }
        if is_self {
            if !guest.is_on_furniture {
                traveler.stop();
            }
            self.is_there = true;
        }
        Outcome::Continues
    }

    /// Whether their way still leads to the goal, or close to it.
    fn leads_to(&self, goal: &Goal, settings: &TravelSettings, traveler: &impl Traveler) -> bool {
        let end = self.way.and_then(|way| traveler.goal_of(way));
        end.is_some_and(|end| goal.moved(settings) > end.distance_squared(goal.place.position))
    }

    /// Asks for a way, and sets out in sight of the player. Says whether that could be.
    fn set_out<W: Surroundings>(&mut self, scene: &Scene<'_, W>, goal: &Goal, traveler: &mut impl Traveler) -> bool {
        let guest = traveler.guest();
        if !guest.is_player {
            let movement = hurry(scene, goal, guest.haste, traveler);
            traveler.set_movement(movement, true);
        }
        let order = Order {
            prefers_roads: self.prefers_roads,
            aim: (goal.area.turns_at_end(scene.world) && !scene.inputs.ignores_heading).then(|| Aim {
                at: Facing::Heading(goal.area.heading(scene.world)),
                tolerance: Some(goal.area.angle_tolerance(scene.nearness)),
            }),
            ..self.order(scene, goal, guest.floats)
        };
        self.way = traveler.go(&order);
        if self.way.is_some() {
            traveler.note_goal(goal.place.position);
        }
        self.way.is_some()
    }

    /// The simplest way to the goal.
    fn order<W: Surroundings>(&self, scene: &Scene<'_, W>, goal: &Goal, floats: bool) -> Order {
        let Inputs { goes_inside, stops_at_edge, .. } = scene.inputs;
        Order {
            is_soft: !stops_at_edge && (goes_inside || goal.area.prefers_soft_path()),
            floats: floats && goal.area.is_airborne(scene.world),
            ..Order::new(goal.place, goal.radius)
        }
    }

    /// Whoever flies has to land before they can go on. That is not so for goals in the sky.
    fn land<W: Surroundings>(&mut self, scene: &Scene<'_, W>, goal: &Goal, traveler: &mut impl Traveler) {
        let searches = scene.inputs.searches_landing;
        match (goal.target, self.input) {
            (Some((target, _)), _) if traveler.is_sky_marker(target) => {}
            (Some((target, _)), _) if traveler.guest().flight == Flight::Cruising => {
                traveler.land_at(target, searches);
                self.is_landing = true;
            }
            // This also ends flying.
            (Some(_), _) => traveler.get_up(),
            (None, Some(input)) => traveler.land_in(input, searches),
            (None, None) => {}
        }
    }

    /// They have come to the goal, or cannot get any closer.
    fn be_there<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        goal: &Goal,
        traveler: &mut impl Traveler,
    ) -> Outcome {
        traveler.rest_idles();
        if traveler.guest().may_turn && !scene.inputs.ignores_heading && goal.area.turns_at_end(scene.world) {
            traveler.turn(goal.area.heading(scene.world), goal.area.angle_tolerance(scene.nearness));
        }
        if scene.reconsiders {
            traveler.reconsider_package();
        }
        if scene.disarms && !self.has_disarmed {
            self.has_disarmed = true;
            traveler.disarm();
        }
        Outcome::Succeeded
    }

    /// Travels where the player could come soon.
    fn go_on_unseen<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        goal: &Goal,
        traveler: &mut impl Traveler,
    ) -> Outcome {
        let guest = traveler.guest();
        if is_flying(guest.flight) {
            return self.fly_on(scene, goal, traveler);
        }
        if traveler.mount(scene.inputs.rides) || scene.inputs.rides && guest.is_passenger {
            return Outcome::Continues;
        }
        let (mut is_done, mut has_failed) = (true, false);
        if self.is_there && goal.area.contains(scene.person, scene.world) {
            self.way = None;
        } else {
            self.is_there = false;
            if self.way.is_some() && self.way == traveler.way() {
                let on_way = traveler.on_way();
                (is_done, has_failed) = (on_way.is_done, on_way.has_failed);
                self.is_there = is_done && !has_failed;
            }
        }
        if self.is_there || has_failed {
            return self.end_unseen(scene, goal, traveler);
        }
        if guest.is_on_furniture {
            traveler.get_up();
            return Outcome::Continues;
        }
        if is_done && !guest.is_immobile {
            self.way = traveler.go(&self.order(scene, goal, guest.floats));
            if self.way.is_none() {
                return Outcome::Continues;
            }
        }
        let is_outside = || {
            let distance = goal.area.distance_squared(scene.person, scene.world);
            distance.unwrap_or(f32::MAX) > goal.radius * goal.radius
        };
        if (has_moved(goal, scene.settings, traveler) || is_done && is_outside()) && !traveler.mount(scene.inputs.rides)
        {
            traveler.note_goal(goal.place.position);
            self.way = traveler.go(&self.order(scene, goal, guest.floats));
        }
        Outcome::Continues
    }

    fn end_unseen<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        goal: &Goal,
        traveler: &mut impl Traveler,
    ) -> Outcome {
        if goal.area.turns_at_end(scene.world) && !scene.inputs.ignores_heading {
            traveler.face(goal.area.heading(scene.world));
        }
        traveler.stop();
        if self.is_there {
            return Outcome::Succeeded;
        }
        self.way = None;
        traveler.be_blocked(None);
        Outcome::Continues
    }

    /// Travels where nobody can see it.
    fn go_on_far<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        goal: &Goal,
        traveler: &mut impl Traveler,
    ) -> Outcome {
        let on_way = traveler.on_way();
        if on_way.waits {
            return Outcome::Continues;
        }
        let guest = traveler.guest();
        if is_flying(guest.flight) {
            return self.fly_on(scene, goal, traveler);
        }
        self.is_there = goal.area.contains(scene.person, scene.world);
        if self.is_there {
            if on_way.walks {
                traveler.stop();
            }
            return Outcome::Succeeded;
        }
        if !traveler.mount(scene.inputs.rides) && !on_way.walks && !guest.is_immobile {
            self.way = traveler.go(&self.order(scene, goal, false));
        }
        Outcome::Continues
    }

    /// Flies to the goal far from the player, and is put on the ground there.
    fn fly_on<W: Surroundings>(&mut self, scene: &Scene<'_, W>, goal: &Goal, traveler: &mut impl Traveler) -> Outcome {
        /// How near is near enough is up to who finds the way.
        const ANY_RADIUS: f32 = -1.0;

        if self.way.is_some() && self.way == traveler.way() {
            if !traveler.on_way().is_done {
                return Outcome::Continues;
            }
            let is_in_sky = goal.target.is_some_and(|(target, _)| traveler.is_sky_marker(target));
            if !self.is_landing && !is_in_sky {
                self.is_landing = true;
                traveler.warp(goal.place, goal.area.heading(scene.world));
                traveler.stop_flying();
            }
            return Outcome::Succeeded;
        }
        traveler.take_off();
        let order = Order {
            flies: true,
            aim: goal
                .area
                .turns_at_end(scene.world)
                .then(|| Aim { at: Facing::Heading(goal.area.heading(scene.world)), tolerance: Some(0.0) }),
            ..Order::new(goal.place, ANY_RADIUS)
        };
        self.way = traveler.fly(&order, goal.target.map(|(target, _)| target));
        Outcome::Continues
    }
}

/// Whether the goal is somewhere else than when they set out. If nobody noted it, it is not.
fn has_moved(goal: &Goal, settings: &TravelSettings, traveler: &impl Traveler) -> bool {
    let noted = traveler.noted_goal();
    noted.is_some_and(|noted| noted.distance_squared(goal.place.position) > goal.moved(settings))
}

/// How somebody moves to the goal.
fn hurry<W: Surroundings>(scene: &Scene<'_, W>, goal: &Goal, haste: Haste, traveler: &impl Traveler) -> Movement {
    match haste {
        Haste::Command => {
            let limit = scene.settings.commanded_run * scene.settings.commanded_run;
            let distance = goal.area.distance_squared(scene.person, scene.world);
            traveler.movement_within(distance.unwrap_or(f32::MAX), limit)
        }
        Haste::Package => traveler.movement_of_package(),
        Haste::Nothing => traveler.movement_to_travel(),
    }
}

/// Whether somebody is in the air. Who sits on a perch is not.
fn is_flying(flight: Flight) -> bool {
    !matches!(flight, Flight::None | Flight::Perching)
}

impl Travel {
    /// Writes it into a save.
    pub fn save(&self, world: &impl Surroundings, ways: &mut impl SavedWays, writer: &mut Writer<'_>) {
        save_flags([self.is_new, self.has_disarmed, self.is_there], writer);
        Area::save(self.goal.as_ref(), world, writer);
        writer.bytes([self.input.unwrap_or(NO_INPUT)]);
        ways.save_way(self.way, writer);
        save_flags([self.is_landing], writer);
    }

    /// Reads it from a save. Whether they stay on roads is not in there, so they do not after loading.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, ways: &mut impl SavedWays, reader: &mut Reader<'_>) -> Result<Self> {
        /// Since this version, a save says whether somebody is about to land.
        const SAYS_LANDING: u8 = 0x2d;

        let [is_new, has_disarmed, is_there] = load_flags(reader)?;
        let goal = Area::load(world, reader)?;
        let input = Some(reader.read()?).filter(|&input| input != NO_INPUT);
        let way = ways.load_way(reader)?;
        let [is_landing] = if reader.version() >= SAYS_LANDING { load_flags(reader)? } else { [false] };
        Ok(Self { goal, input, way, is_new, has_disarmed, prefers_roads: false, is_there, is_landing })
    }
}

/// What a save has in place of the number of an input if there is none.
const NO_INPUT: u8 = u8::MAX;
