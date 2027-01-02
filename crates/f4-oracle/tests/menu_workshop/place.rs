//! A place with the same things in the game's physics and in ours.

use std::{f32::consts::TAU, ffi::c_void};

use f4_core::{
    maths::{AngleOrder, rotation::from_angles},
    random::Random,
};
use f4_gameplay::settlement::{
    placing::{Neighbor, Soil, Surroundings, View},
    snapping::Point,
};
use f4_oracle::game::Game;
use f4_physics::{BodyKey, Bounds, Change, Filter, Physics, Sought};
use glam::Vec3;

use crate::{
    havok::bits,
    original::{Object, call, read, write},
    stage::{Placed, Stage},
    world::{Description, Ours},
};

/// Where a reference has its base.
pub const BASE: usize = 0xe0;

pub struct Place<'a> {
    pub stage: Stage<'a>,
    pub ours: Ours,
    /// The things of the game, by our numbers.
    pub placed: Vec<Placed<'a>>,
    /// The points of each thing, some of which have another name than in its file.
    points: Vec<Vec<Point<'static>>>,
    /// Our bodies of everything but the last thing.
    bodies: Vec<BodyKey>,
}

const EVERYWHERE: Bounds = Bounds { min: Vec3::splat(-1e5), max: Vec3::splat(1e5) };

impl<'a> Place<'a> {
    pub fn new(game: &'a Game) -> Self {
        Self { stage: Stage::new(game), ours: Ours::new(), placed: Vec::new(), points: Vec::new(), bodies: Vec::new() }
    }

    /// Adds something, or a joined mesh, which belongs to nothing.
    pub fn add(&mut self, what: &Description, place: Vec3, heading: f32, is_joined: bool) {
        self.bodies.clear();
        let all = Sought { layers: Some(u64::MAX), ..Sought::default() };
        self.ours.engine.bodies_in(EVERYWHERE, all, &mut self.bodies);
        let id = 0x200 + self.placed.len() as u32;
        let angles = Vec3::Z * heading;
        let placed = self.stage.add(id, what, place, angles, false);
        let group = self.stage.bodies(&placed).first().map_or(0, |(_, state)| (state.filter >> 16) as u16);
        if is_joined {
            self.stage.join(&placed);
        }
        self.ours.add(what, place, angles, group, is_joined);
        self.placed.push(placed);
        self.points.push(self.ours.things.last().map_or_else(Vec::new, |thing| thing.points().to_vec()));
    }

    /// Puts all bodies of the last thing into another layer, and into a group if there is one.
    pub fn change_layer(&mut self, layer: u8, group: Option<u16>) {
        let change = |filter: Filter| Filter { layer, group: group.unwrap_or(filter.group), ..filter };
        let Some(placed) = self.placed.last() else { return };
        for (body, state) in self.stage.bodies(placed) {
            self.stage.physics.physics.set_filter(body, bits(change(f4_scene::collision::filter(state.filter))));
        }
        let mut bodies = Vec::new();
        self.ours.engine.bodies_in(EVERYWHERE, Sought { layers: Some(u64::MAX), ..Sought::default() }, &mut bodies);
        for body in bodies {
            if !self.bodies.contains(&body) {
                let filter = self.ours.engine.body(body).map(|body| body.filter).unwrap_or_default();
                self.ours.engine.change(body, Change::Filter(change(filter)));
            }
        }
    }

    /// Calls the first points of the last thing so.
    pub fn rename_points(&mut self, names: &[&'static str]) {
        let points = self.points.last_mut().into_iter().flatten();
        points.zip(names).for_each(|(point, name)| point.name = name);
    }

    pub fn look(&mut self, view: View) {
        self.stage.look(&view);
        self.ours.view = view;
    }

    /// The handle of one of the things, or that of nothing.
    pub fn handle(&self, thing: Option<usize>) -> u32 {
        thing.map_or(0, |thing| handle(self.stage.game, self.placed[thing].reference))
    }

    /// Our number of what a handle stands for.
    pub fn number(&self, number: u32) -> Option<usize> {
        (0..self.placed.len()).find(|&thing| self.handle(Some(thing)) == number)
    }

    /// Somewhere at a thing.
    pub fn spot(&self, random: &mut Random) -> Vec3 {
        let thing = &self.ours.things[random.below(self.ours.things.len() as u32) as usize];
        let size = thing.bounds.half_size();
        let away = Vec3::from_array(std::array::from_fn(|_| random.signed_unit()));
        thing.place.point(thing.bounds.center() + away * size)
    }
}

impl Surroundings for Place<'_> {
    type Thing = usize;

    fn physics(&self) -> &dyn Physics {
        self.ours.physics()
    }

    fn owner(&self, body: BodyKey) -> Option<usize> {
        self.ours.owner(body)
    }

    fn neighbor(&self, thing: usize) -> Option<Neighbor<'_>> {
        Some(Neighbor { points: &self.points[thing], ..self.ours.neighbor(thing)? })
    }

    fn is_in_view(&self, place: Vec3) -> bool {
        self.ours.is_in_view(place)
    }

    fn is_inside(&self, place: Vec3) -> bool {
        self.ours.is_inside(place)
    }

    fn soil(&self, surface: u32) -> Soil {
        self.ours.soil(surface)
    }

    fn water(&self, place: Vec3) -> Option<f32> {
        self.ours.water(place)
    }

    fn is_under_water(&self, place: Vec3) -> bool {
        self.ours.is_under_water(place)
    }

    fn looked_at(&self) -> Option<usize> {
        self.ours.looked_at()
    }
}

pub fn handle(game: &Game, reference: Object) -> u32 {
    let mut handle = 0_u32;
    call!(game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, reference, &mut handle);
    handle
}

/// The starts of functions that have stand-ins, which are put back when this goes, also if a test fails.
#[must_use = "the game's own functions are back once this is gone"]
pub struct Starts(Vec<(usize, [u8; START_SIZE])>);

/// More than what a jump to a stand-in takes.
const START_SIZE: usize = 16;

impl Drop for Starts {
    fn drop(&mut self) {
        for (address, start) in self.0.drain(..).rev() {
            write(address, 0, start);
        }
    }
}

/// Lets the game call these functions in place of its own, for one test.
pub fn replace_all(game: &mut Game, functions: &[(usize, *const c_void)]) -> Starts {
    let mut starts = Starts(Vec::new());
    for &(address, function) in functions {
        starts.0.push((address, read(address, 0)));
        // SAFETY: each has the signature of the original, or looks at no argument.
        unsafe { game.replace(address, function) };
    }
    starts
}

/// Somebody who looks from `place`.
pub fn view(place: Vec3, heading: f32, pitch: f32) -> View {
    let direction = from_angles(AngleOrder::Zxy, Vec3::Z * heading) * Vec3::new(0.0, pitch.cos(), pitch.sin());
    View { place, direction, heading, player: place - Vec3::Z * 120.0, eyes: place.z }
}

/// Somebody who looks at a goal, from up to `reach` away.
pub fn view_at(random: &mut Random, goal: Vec3, reach: f32) -> View {
    let (heading, pitch) = (random.between(0.0, TAU), random.between(-1.0, 0.5));
    let ahead = view(goal, heading, pitch).direction;
    view(goal - ahead * random.between(30.0, reach), heading, pitch)
}
