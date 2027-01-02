//! Getting to a place where one can stand, for somebody who was just put or loaded somewhere: into a wall, into others,
//! or to where they would be by now.

use f4_navigation::{
    Hazard, HazardKind, Moves,
    follow::{
        Course,
        track::{Mark, Track},
    },
};
use glam::Vec3;

use super::goer::{Goer, way_back};
use crate::movement::{
    body::{Nature, is_airborne},
    controller::Errand,
};

/// What the package of somebody says about where they are to begin.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    /// Where that is. Nothing if the place is gone, or if they can begin where they are.
    pub center: Option<Vec3>,
    /// How far from there they can begin. Nothing if the place has no size.
    pub radius: Option<f32>,
    /// Which way they look there.
    pub heading: Option<f32>,
    /// How far above the ground the place can be.
    pub height: f32,
    /// Whether they only begin on roads and where people like to walk.
    pub only_roads: bool,
}

/// What a package says about moving somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Advice {
    /// Nothing, as they have no package with steps.
    #[default]
    None,
    /// They stay where they are.
    Stay,
    /// They begin somewhere in this area. Without a place in it, they only get to the closest mesh.
    Begin(Area),
}

/// A search for any place that is close to another one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroll {
    /// Where it begins. This is on a mesh.
    pub from: Vec3,
    /// How far away the place is at least and at most, in game units.
    pub distance: [f32; 2],
    /// How they get there.
    pub moves: Moves,
    /// Whether it leads only over [preferred](f4_navigation::Surface::PREFERRED) triangles.
    pub only_roads: bool,
}

/// Who knows the meshes around somebody.
pub trait Finder {
    /// A better place for who stands where their path cannot lead on, such as in a closed door.
    fn way_out(&mut self) -> Option<Vec3>;

    /// Finds a path at once.
    fn path(&mut self, errand: &Errand) -> Option<Course>;

    /// Asks their package where they begin.
    fn advice(&mut self) -> Advice;

    /// The closest place on a mesh that is at most so far below and above.
    fn on_mesh(&mut self, position: Vec3, moves: Moves, below: f32, above: f32) -> Option<Vec3>;

    /// Any place close to another one, by chance.
    fn stroll(&mut self, stroll: &Stroll) -> Option<Vec3>;

    /// The place on any mesh of the cell around `near` that is closest to a position.
    fn closest(&mut self, near: Vec3, position: Vec3) -> Option<Vec3>;

    /// Whether the cells around a position are loaded.
    fn is_loaded(&mut self, position: Vec3) -> bool;

    /// The closest place where a ball of this radius has room on the meshes, and is in none of the hazards. It is at most
    /// so far away. They can be in water there.
    fn room(&mut self, from: Vec3, within: f32, radius: f32, moves: Moves, hazards: &[Hazard]) -> Option<Vec3>;
}

/// Another one who is in the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Neighbor {
    /// Where they are.
    pub position: Vec3,
    /// How much room they take, from their middle.
    pub radius: f32,
}

/// Somebody who may not stand well.
#[derive(Clone, Debug)]
pub struct Lost<'a> {
    /// They, as if they wanted to go somewhere.
    pub goer: &'a Goer,
    /// Which way they look.
    pub heading: f32,
    /// How much room they take, from their middle.
    pub radius: f32,
    /// Whether their race swims, also if they are not allowed to at the moment.
    pub swims: bool,
    /// Whether they sit, lie or ride, or are about to.
    pub is_seated: bool,
    /// Whether nothing holds them in their place.
    pub can_move: bool,
    /// Whether they fight.
    pub fights: bool,
    /// Whether their package wants them to be exactly where they are: at a marker that says which way to look, or at a
    /// place without a size from where they were put in the world.
    pub is_posted: bool,
    /// Whether their package begins in furniture.
    pub begins_in_furniture: bool,
    /// Whether the picture is dark, or the loading screen is shown, so that nobody sees them.
    pub is_covered: bool,
    /// The way that they are on.
    pub errand: Option<&'a Errand>,
    /// The others who are near, without the player.
    pub others: &'a [Neighbor],
    /// The player, or their mount, if they are anywhere.
    pub player: Option<Neighbor>,
}

/// Where somebody is from now on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rescue {
    /// At this place on the ground, looking in this heading.
    Stand(Vec3, f32),
    /// At this height above it. They do not turn.
    Float(Vec3),
}

/// Others who are closer than this are in the way, in game units. Where an area is large, they also get at least so far
/// from its center.
const REACH: f32 = 256.0;

/// So far away can a place with enough room be, in game units.
const FARTHEST_ROOM: f32 = 512.0;

impl Lost<'_> {
    /// Finds a better place for them, or nothing if they stay. `is_forced` is for who has to move in any case.
    pub fn rescue(&self, is_forced: bool, finder: &mut impl Finder) -> Option<Rescue> {
        let Nature { walks, flies, floats, is_fixed, .. } = self.goer.nature;
        if self.is_seated || is_fixed || !(self.can_move || is_forced) {
            return None;
        }
        if floats {
            return if self.fights { None } else { self.float(finder) };
        }
        let only_swims = self.swims && !walks && !flies;
        if (only_swims && !is_forced) || is_airborne(self.goer.flight) || self.is_posted {
            return None;
        }
        self.stand(is_forced, finder)
    }

    fn stand(&self, is_forced: bool, finder: &mut impl Finder) -> Option<Rescue> {
        let here = self.goer.position;
        let on_way = finder.way_out().or_else(|| is_forced.then(|| self.along_path(finder)).flatten());
        if let Some(place) = on_way {
            return Some(Rescue::Stand(place, self.heading));
        }
        let area = match finder.advice() {
            Advice::None => Area::default(),
            Advice::Stay => return None,
            Advice::Begin(area) => area,
        };
        let heading = area.heading.unwrap_or(self.heading);
        let wanted = self.in_area(&area, finder).unwrap_or_else(|| {
            let near = area.center.unwrap_or(here);
            finder.closest(near, here).unwrap_or(near)
        });
        let wanted = if finder.is_loaded(wanted) { wanted } else { here };
        let hazards = self.hazards();
        let room = finder.room(wanted, FARTHEST_ROOM, self.radius, self.goer.moves, &hazards);
        Some(Rescue::Stand(room.unwrap_or(wanted), heading))
    }

    /// The place on their way that is as far from the goal as they are now. It is only looked for while nobody sees them.
    fn along_path(&self, finder: &mut impl Finder) -> Option<Vec3> {
        if !self.is_covered || (self.begins_in_furniture && !self.fights) {
            return None;
        }
        let course = finder.path(&way_back(self.goer, self.errand?))?;
        let points = &course.path.points;
        let last = points.last().filter(|_| course.is_valid() && points.len() > 1)?.position;
        let length: f32 = points.windows(2).map(|pair| pair[0].position.distance(pair[1].position)).sum();
        let distance = last.distance(self.goer.position);
        if length > distance {
            let spot = Track::new(points).after_walking(Mark::default(), length - distance);
            Some(spot.map_or(last, |spot| spot.position))
        } else {
            Some(last)
        }
    }

    /// Any place in an area, if that has a size or only its roads count.
    fn in_area(&self, area: &Area, finder: &mut impl Finder) -> Option<Vec3> {
        /// Nobody is put further away than this.
        const FARTHEST: f32 = 5000.0;

        let center = area.center?;
        let spread = area.radius.unwrap_or(0.0).min(FARTHEST);
        if spread <= 0.0 && !area.only_roads {
            return None;
        }
        let moves = self.goer.moves;
        let Some(from) = finder.on_mesh(center, moves, f32::MAX, area.height) else { return Some(center) };
        let is_far = |place: Vec3| place.distance_squared(from) > spread * spread;
        let distance = [(spread * 0.5).min(REACH), spread];
        // Who walks does not swim to get there.
        let wet = self.swims && !self.goer.nature.walks;
        let first = if wet { moves | Moves::SWIM } else { moves - Moves::SWIM };
        let stroll = Stroll { from, distance, moves: first, only_roads: area.only_roads };
        let mut place = finder.stroll(&stroll).unwrap_or(center);
        if (area.only_roads || self.swims) && is_far(place) {
            let anywhere = Stroll { moves, only_roads: false, ..stroll };
            place = finder.stroll(&anywhere).unwrap_or(place);
        }
        Some(if is_far(place) { from } else { place })
    }

    /// Everybody around whom they have to find room.
    fn hazards(&self) -> Vec<Hazard> {
        let is_near = |other: &&Neighbor| {
            let reach = other.radius + REACH;
            self.goer.position.distance_squared(other.position) < reach * reach
        };
        let others = self.others.iter().filter(is_near).chain(&self.player);
        let hazard = |other: &Neighbor| Hazard {
            position: other.position,
            radius: self.radius + other.radius,
            cost: other.radius,
            kind: HazardKind::Sphere,
        };
        others.map(hazard).collect()
    }

    /// Who floats only gets higher if the ground is too close.
    fn float(&self, finder: &mut impl Finder) -> Option<Rescue> {
        let here = self.goer.position;
        let ground = finder.closest(here, here)?;
        let height = self.goer.float_height;
        (here.z - ground.z < height).then(|| Rescue::Float(ground + Vec3::Z * height))
    }
}
