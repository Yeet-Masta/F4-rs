//! Somebody wanders about in an area.
//!
//! They look for a random place that they can get to, go there, wait for a while, and look for the next one.

use std::f32::consts::FRAC_PI_4;

use f4_core::{formulas::activities::Wandering, maths, random::Random, settings::settings};
use f4_navigation::Facing;
use f4_world::ReferenceKey;
use glam::{Vec2, Vec3};

use super::order::{Aim, Order, Walker, WayKey, Where};
use crate::{
    life::Movement,
    packages::{
        places::{Area, Space, Surroundings},
        range::Moment,
    },
};

settings! {
    /// How people wander.
    pub struct WanderSettings {
        /// How far they go at least from where they are, if the package does not say it.
        least_distance: f32 = Game("fAIWanderDefaultMinDist", 200.0),
        /// The smallest area, and how close they come to a place.
        least_radius: f32 = Game("fAIDistanceRadiusMinLocation", 100.0),
        /// For how many frames they wait until a place is found.
        frames_to_wait: i32 = Ini("iFramesBetweenClosePointRequests:AI", 10),
    }
}

/// What a package says about wandering.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inputs {
    /// Whether people stay on roads and paths.
    pub prefers_roads: bool,
    /// Whether they ride.
    pub rides: bool,
    /// How far they go at least from where they are, in game units.
    pub least_distance: Option<f32>,
}

/// What somebody remembers who wanders.
#[derive(Clone, Debug, PartialEq)]
pub struct Wander {
    /// Where they wander.
    pub area: Option<Area>,
    /// Until then, they stay where they are.
    pub pause: Moment,
    /// How far they go at least.
    pub least_distance: f32,
    /// Whether they stay on roads and paths.
    pub prefers_roads: bool,
    /// What they have asked for last.
    pub asked: Option<Asked>,
    /// For how many frames a search goes on already. If there were too many, they stay on roads, or off them.
    pub frames_waited: i32,
}

/// What somebody has asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// A way to a place.
    Way(WayKey),
    /// A search for a place to go to.
    Search(WayKey),
}

/// The search for a random place that one can get to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Search {
    /// The middle of the area. The search begins there.
    pub center: Vec3,
    /// How far the place is from the middle at most, along the ways.
    pub most_distance: f32,
    /// How far it is from the person at least.
    pub least_distance: f32,
    /// Whether it is on a road or path, or not on any. Nothing if that does not matter.
    pub on_road: Option<bool>,
}

/// Somebody who can wander.
pub trait Wanderer: Walker {
    /// Begins a search, which takes the place of their way.
    fn search(&mut self, search: &Search) -> WayKey;

    /// The place that a search has found.
    fn found(&self, search: WayKey) -> Option<Vec3>;

    /// Whether they are on furniture, or on the way to it.
    fn is_on_furniture(&self) -> bool;

    /// Whether they stay off roads.
    fn avoids_roads(&self) -> bool;

    /// How much energy they have, as their record says it.
    fn energy(&self) -> i32;

    /// Whether they are in water and live only there.
    fn is_bound_to_water(&self) -> bool;

    /// How high the water is at a position.
    fn water_height(&self, position: Vec3) -> f32;

    /// The room or world that they are in.
    fn space(&self) -> Option<Space>;
}

/// What surrounds somebody for a frame.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'a, W> {
    /// The person.
    pub person: ReferenceKey,
    /// What their package says.
    pub inputs: Inputs,
    /// Where everything is.
    pub world: &'a W,
    /// Whether they are so close to the player that it matters how they go.
    pub is_near_player: bool,
    /// The time on the clock of the AI, in seconds.
    pub now: f32,
    /// The settings for wandering.
    pub settings: &'a WanderSettings,
    /// How long people wait between two ways.
    pub pauses: &'a Wandering,
}

impl Default for Wander {
    /// Somebody who has not begun.
    fn default() -> Self {
        Self {
            area: None,
            pause: Moment::LONG_AGO,
            least_distance: 0.0,
            prefers_roads: false,
            asked: None,
            frames_waited: 0,
        }
    }
}

impl Wander {
    /// Wanders for a frame. `area` gives the one of the package, which is asked for if there is none yet, or if it is gone.
    pub fn go_on<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        area: impl FnOnce() -> Option<Area>,
        walker: &mut impl Wanderer,
        random: &mut Random,
    ) {
        if !self.begin(scene, area) {
            return;
        }
        if scene.is_near_player {
            self.go_on_near(scene, walker, random);
        } else if !walker.on_way().walks {
            self.come_back(scene, walker, random);
        }
    }

    /// Lets a pause that goes on now end in so many seconds. If there is none, nothing changes.
    pub fn end_pause_in(&mut self, seconds: f32, now: f32) {
        if self.pause.seconds_left(now) > 0.0 {
            self.pause = Moment::after(now, seconds);
        }
    }

    /// Finds the area if it is not known, and says whether there is one.
    pub(super) fn begin<W: Surroundings>(&mut self, scene: &Scene<'_, W>, area: impl FnOnce() -> Option<Area>) -> bool {
        if !self.has_area(scene.world) {
            self.area = area();
            self.prefers_roads = scene.inputs.prefers_roads;
            self.least_distance = scene.inputs.least_distance.unwrap_or(scene.settings.least_distance);
        }
        self.has_area(scene.world)
    }

    fn has_area(&self, world: &impl Surroundings) -> bool {
        self.area.as_ref().is_some_and(|area| area.is_valid(world))
    }

    fn go_on_near<W: Surroundings>(&mut self, scene: &Scene<'_, W>, walker: &mut impl Wanderer, random: &mut Random) {
        let search = match self.asked {
            Some(Asked::Search(search)) => Some(search),
            _ => None,
        };
        let mut walks = search.is_none() && walker.on_way().walks;
        if walks && self.asked != walker.way().map(Asked::Way) {
            // Somebody else has sent them away.
            (self.asked, walks) = (None, false);
        }
        if walker.is_on_furniture() {
            walker.get_up();
        } else if walks {
            walker.set_movement(Movement::WALKS, true);
        } else if !self.come_back(scene, walker, random) {
            if let Some(search) = search {
                if let Some(place) = walker.found(search) {
                    self.frames_waited = 0;
                    self.set_out(scene, place, walker, random);
                    return;
                }
                self.frames_waited = self.frames_waited.wrapping_add(1);
                if self.frames_waited <= scene.settings.frames_to_wait {
                    return;
                }
            }
            self.search(scene, walker, random);
        }
    }

    /// Goes back to the area if somebody has left it. Says whether they have.
    fn come_back<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        walker: &mut impl Wanderer,
        random: &mut Random,
    ) -> bool {
        let Some(area) = self.area.as_mut().filter(|area| !area.contains(scene.person, scene.world)) else {
            return false;
        };
        if !walker.mount(scene.inputs.rides) {
            let space = area.spot(scene.world).and_then(|spot| spot.space);
            let position = area.find_position(scene.world).unwrap_or_default();
            let order = Order::new(Where { position, space }, area.radius(scene.world));
            self.asked = walker.go(&order).map(Asked::Way);
            if self.asked.is_some() {
                self.pause = Moment::after(scene.now, scene.pauses.pause(walker.energy(), random));
            }
        }
        true
    }

    /// Goes to a place that was found, if it is time for that.
    fn set_out<W: Surroundings>(
        &mut self,
        scene: &Scene<'_, W>,
        place: Vec3,
        walker: &mut impl Wanderer,
        random: &mut Random,
    ) {
        /// How long those pause who live in water, in seconds.
        const PAUSE_IN_WATER: f32 = 1.0;

        let is_bound_to_water = walker.is_bound_to_water();
        if walker.mount(scene.inputs.rides) || self.pause.seconds_left(scene.now) > 0.0 || !walker.may_search() {
            return;
        }
        let Some(center) = self.area.as_mut().and_then(|area| area.find_position(scene.world)) else { return };
        let mut position = place;
        if is_bound_to_water {
            position.z = random.between(walker.water_height(place), place.z);
        }
        // They look roughly to the middle of the area.
        let to_center = maths::direction((center - position).with_z(0.0)).truncate();
        let turned = Vec2::from_angle(-random.signed_unit() * FRAC_PI_4).rotate(to_center);
        let looks_at = center + (turned * random.unit() * self.reach(scene)).extend(0.0);
        let order = Order {
            is_soft: true,
            aim: Some(Aim { at: Facing::Toward(looks_at), tolerance: None }),
            ..Order::new(Where { position, space: walker.space() }, scene.settings.least_radius)
        };
        self.asked = walker.go(&order).map(Asked::Way);
        if self.asked.is_some() {
            let pause = if is_bound_to_water { PAUSE_IN_WATER } else { scene.pauses.pause(walker.energy(), random) };
            self.pause = Moment::after(scene.now, pause);
        }
    }

    /// Looks for a place to go to.
    fn search<W: Surroundings>(&mut self, scene: &Scene<'_, W>, walker: &mut impl Wanderer, random: &mut Random) {
        let reach = self.reach(scene);
        let Some(area) = &mut self.area else { return };
        let Some(center) = area.find_position(scene.world) else { return };
        // At first it does not matter, as nothing would be found so quickly.
        let on_road = if self.frames_waited <= scene.settings.frames_to_wait {
            None
        } else if walker.avoids_roads() {
            Some(false)
        } else {
            self.prefers_roads.then_some(true)
        };
        let search = Search {
            center,
            most_distance: area.outer_radius(scene.world),
            least_distance: random.between(self.least_distance, reach * 2.0),
            on_road,
        };
        self.asked = Some(Asked::Search(walker.search(&search)));
        self.frames_waited = 0;
    }

    /// How far the area reaches, as far as it matters for where somebody goes.
    fn reach<W: Surroundings>(&self, scene: &Scene<'_, W>) -> f32 {
        let radius = self.area.as_ref().map_or(0.0, |area| area.radius(scene.world));
        radius.max(scene.settings.least_radius)
    }
}
