//! The edge of what is loaded: six walls that throw back what flies against them, and the way back for what fell out.

use f4_core::maths::Transform;
use f4_physics::{
    Body, BodyKey, Bounds, Change, Engine, Event, Filter, Layers, METER, Material, Motion, Physics, Pose, Shape,
    System, SystemKey, Velocity,
    body::{Damping, Mass, TopSpeed},
};
use glam::Vec3;

use super::CellPhysics;
use crate::{ReferenceKey, body};

/// What has to be known to bring something back. All places are in units of the game.
pub trait Guide {
    /// What a body belongs to.
    fn thing_of(&self, body: BodyKey) -> Option<Lost>;

    /// The nearest place to walk on, however high it is above or below.
    fn nearest_way(&self, thing: ReferenceKey, from: Vec3) -> Option<Vec3>;

    /// Where somebody has put a thing in the editor. Of people, only if that is in the cell where the player is, and of
    /// others, only if the cell there is loaded.
    fn home(&self, thing: ReferenceKey) -> Option<Vec3>;

    /// How high one can walk at a place.
    fn height_of_way(&self, thing: ReferenceKey, at: Vec3) -> Option<f32>;

    /// Where somebody appears who comes into the cell of a place without a door, as by a command of the console. Without a
    /// thing, the cell may also be the one where the player is.
    fn arrival(&self, thing: Option<ReferenceKey>, at: Vec3) -> Option<Vec3>;

    /// Puts somebody who walks somewhere else. They do not fall any more then.
    fn put(&mut self, who: ReferenceKey, place: Vec3);

    /// The limbs of somebody were put somewhere else, and have to be looked after so that they are not in a wall.
    fn free_limbs(&mut self, who: ReferenceKey);
}

/// Something that is out of the world, or about to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lost {
    /// The thing.
    pub thing: ReferenceKey,
    /// What is known of it if it is a person.
    pub person: Option<Person>,
}

/// Somebody who is out of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Person {
    /// Where they are.
    pub place: Vec3,
    /// Whether their cell is being taken away. Then they stay where they are.
    pub is_leaving: bool,
}

/// A cell that is loaded outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Land {
    /// The bodies of its ground.
    pub ground: Vec<BodyKey>,
    /// How high it goes, in units of the game, if that is known.
    pub highest: Option<f32>,
}

/// The edge of what is loaded in a world.
#[derive(Clone, Debug, Default)]
pub struct Edge {
    walls: Option<Walls>,
    /// What came against a wall, each with the place of the wall.
    hits: Vec<(BodyKey, usize)>,
}

/// Walls around a world.
#[derive(Clone, Debug)]
struct Walls {
    system: SystemKey,
    /// What is loaded.
    loaded: Bounds,
    /// What is inside of the walls.
    inside: Bounds,
    is_room: bool,
}

/// How far a wall is from what is loaded, in meters.
const GAP: f32 = 1.0;
/// How thick it is, in meters.
const THICKNESS: f32 = 0.5;
/// How much higher walls are outside, in meters.
const MORE_SKY: f32 = 5.0;
/// The place of the wall below everything.
const FLOOR: usize = 0;

/// The walls around a box, in meters. The floor comes first, then the one above, in the south, west, east and north.
fn walls(loaded: Bounds, sky: f32) -> [Bounds; 6] {
    let Bounds { min, max } = loaded;
    let (low, high) = (min - GAP, max + GAP + Vec3::Z * sky);
    let (left, right) = (min - THICKNESS, max + THICKNESS);
    let wall = |min: [f32; 3], max: [f32; 3]| Bounds { min: min.into(), max: max.into() };
    [
        wall([left.x, left.y, low.z - THICKNESS], [right.x, right.y, low.z]),
        wall([left.x, left.y, high.z], [right.x, right.y, high.z + THICKNESS]),
        wall([low.x, low.y - THICKNESS, low.z], [high.x, low.y, high.z]),
        wall([low.x - THICKNESS, left.y, low.z], [low.x, right.y, high.z]),
        wall([high.x, left.y, low.z], [high.x + THICKNESS, right.y, high.z]),
        wall([low.x, high.y, low.z], [high.x, high.y + THICKNESS, high.z]),
    ]
}

/// A wall, which stops nothing by itself.
fn wall(bounds: Bounds) -> Body {
    Body {
        shape: Shape::block(bounds.half_size() * METER).into(),
        materials: vec![Material::default()],
        pose: Pose { position: bounds.center() * METER, ..Pose::default() },
        motion: Motion::Fixed,
        mass: Mass::default(),
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter::default(),
        is_trigger: true,
        reports_hits: false,
        starts_held: false,
    }
}

impl CellPhysics {
    /// What a room takes up: everything in it that never moves. There is none for an empty one.
    pub fn size_of_room(&self) -> Option<Bounds> {
        let fixed = self.engine.keys().into_iter().filter(|&body| {
            let is_fixed = self.engine.details(body).is_some_and(|body| body.motion.is_none());
            is_fixed && !self.engine.triggers().contains(&body)
        });
        let bounds = fixed.filter_map(|body| self.engine.reach(body)).fold(Bounds::EMPTY, Bounds::with);
        (!bounds.is_empty()).then_some(bounds)
    }

    /// What is loaded outside: the ground of all cells, with room for what is above it and for caves.
    pub fn size_of_lands(&self, lands: &[Land]) -> Option<Bounds> {
        const ABOVE: f32 = 200.0 * METER;
        const BELOW: f32 = 30.0 * METER;

        let grow = |bounds: Bounds, land: &Land| {
            let ground = land.ground.iter().filter_map(|&body| self.engine.world().bounds(body));
            let mut bounds = ground.fold(bounds, Bounds::with);
            bounds.max.z = land.highest.map_or(bounds.max.z, |highest| bounds.max.z.max(highest));
            bounds
        };
        let Bounds { min, max } = lands.iter().fold(Bounds::EMPTY, grow);
        let bounds = Bounds { min: min - Vec3::Z * BELOW, max: max + Vec3::Z * ABOVE };
        (!bounds.is_empty()).then_some(bounds)
    }
}

impl Edge {
    /// The box that things are kept in, in units of the game.
    pub fn inside(&self) -> Option<Bounds> {
        self.walls.as_ref().map(|walls| walls.inside)
    }

    /// The box around what is loaded, in units of the game. Projectiles that leave it are gone.
    pub fn loaded(&self) -> Option<Bounds> {
        self.walls.as_ref().map(|walls| walls.loaded)
    }

    /// Builds walls around what is loaded, after it has changed, and brings back what is outside of them. What is `loaded`
    /// comes from [`CellPhysics::size_of_room`] or [`CellPhysics::size_of_lands`].
    ///
    /// The old walls stay in the world of another cell, if they are not [taken down](Self::clear) before.
    pub fn build(&mut self, physics: &mut CellPhysics, loaded: Bounds, guide: &mut impl Guide) {
        let is_room = physics.is_room();
        let engine = &mut physics.engine;
        self.take_down(engine);
        let meters = Bounds { min: loaded.min / METER, max: loaded.max / METER };
        let bodies = walls(meters, if is_room { 0.0 } else { MORE_SKY }).map(wall).into();
        let system = engine.add(&System { bodies, joints: Vec::new() }, &Transform::IDENTITY);
        engine.bodies(system).to_vec().into_iter().for_each(|wall| engine.notice_boxes(wall));
        let inside = loaded.grown(GAP * METER);
        self.walls = Some(Walls { system, loaded, inside, is_room });
        self.hits.clear();
        if !physics.is_on {
            return;
        }
        let engine = &mut physics.engine;
        let mut done = Vec::new();
        for body in engine.keys() {
            let is_there = engine.details(body).is_some_and(|body| body.is_added);
            let is_outside = engine.reach(body).is_some_and(|bounds| !bounds.touches(&inside));
            if is_there && is_outside && !engine.bodies(system).contains(&body) && !done.contains(&body) {
                self.bring_back(engine, body, guide, &mut done);
            }
        }
    }

    fn take_down(&mut self, engine: &mut Engine) {
        if let Some(walls) = self.walls.take() {
            engine.remove(walls.system);
        }
    }

    /// Takes the walls down and forgets what is outside, as when a game is loaded.
    pub fn clear(&mut self, engine: &mut Engine) {
        self.take_down(engine);
        self.hits.clear();
    }

    /// Hears of what happened in a step.
    pub fn hear(&mut self, event: &Event, engine: &Engine) {
        let (&Event::Entered { trigger, body }, Some(walls)) = (event, &self.walls) else { return };
        let wall = engine.bodies(walls.system).iter().position(|wall| *wall == trigger);
        self.hits.extend(wall.map(|wall| (body, wall)));
    }

    /// Throws back or brings back what has come to the edge in the last frame of physics, and what has left the space of the
    /// world altogether.
    ///
    /// In rooms, and if it falls through the floor, something is brought back. Outside, the other walls throw it back.
    pub fn update(&mut self, engine: &mut Engine, guide: &mut impl Guide) {
        let mut done = Vec::new();
        for (body, wall) in std::mem::take(&mut self.hits) {
            let Some(walls) = self.walls.as_ref().filter(|_| !done.contains(&body)) else { continue };
            let Some(filter) = engine.world().filter(body).filter(|_| engine.details(body).is_some()) else { continue };
            let Some(state) = engine.body(body) else { continue };
            if state.motion != Motion::Dynamic && filter.layer != Layers::CHARACTER {
                continue;
            }
            if walls.is_room || wall == FLOOR {
                self.bring_back(engine, body, guide, &mut done);
                continue;
            }
            let back = Velocity { linear: state.velocity.linear * reflection(wall), angular: Vec3::ZERO };
            engine.change(body, Change::Velocity(back));
            for other in body::connected(engine, body) {
                if engine.details(other).is_some_and(|body| body.is_added) {
                    engine.change(other, Change::Velocity(back));
                    done.push(other);
                }
            }
            done.push(body);
        }
        let mut done = Vec::new();
        for body in engine.outside().collect::<Vec<_>>() {
            if !done.contains(&body) {
                self.bring_back(engine, body, guide, &mut done);
            }
        }
    }

    /// Brings something back with all that hangs on it. What was seen to is added to `done`.
    fn bring_back(&self, engine: &mut Engine, body: BodyKey, guide: &mut impl Guide, done: &mut Vec<BodyKey>) {
        let (Some(filter), Some(state)) = (engine.world().filter(body), engine.body(body)) else { return };
        let Some(bounds) = engine.reach(body) else { return };
        let lost = guide.thing_of(body);
        if filter.layer == Layers::CHARACTER {
            if let Some(Lost { thing, person: Some(person) }) = lost
                && !person.is_leaving
            {
                let place = self.way_back(Some(thing), person.place, bounds, guide);
                guide.put(thing, place);
                done.push(body);
            }
            return;
        }
        if state.motion != Motion::Dynamic || !bounds.min.cmplt(bounds.max).all() {
            return;
        }
        let (thing, from) = (lost.map(|lost| lost.thing), state.pose.position);
        let others = body::connected(engine, body);
        if others.is_empty() && !engine.hangs_on_world(body) {
            /// How fast it moves then, in meters a second, so that it does not rest in the air.
            const START: Vec3 = Vec3::new(0.0, 0.0, 0.01);
            let place = self.way_back(thing, from, bounds, guide) + height(&bounds);
            engine.change(body, Change::Pose(Pose { position: place, ..state.pose }));
            engine.change(body, Change::Velocity(Velocity { linear: START * METER, ..state.velocity }));
            done.push(body);
            return;
        }
        let all: Vec<_> = others.into_iter().chain([body]).collect();
        let bounds = all.iter().filter_map(|&body| engine.reach(body)).fold(Bounds::EMPTY, Bounds::with);
        let is_held = |&body: &BodyKey| engine.motion(body).is_none() || engine.hangs_on_world(body);
        if !all.iter().any(is_held) {
            let way = self.way_back(thing, from, bounds, guide) - from + height(&bounds);
            for &body in &all {
                // What is joined with others goes along with the first of them.
                if engine.motion(body).is_some_and(|motion| motion.bodies.first() == Some(&body)) {
                    let Some(state) = engine.body(body) else { continue };
                    let pose = Pose { position: state.pose.position + way, ..state.pose };
                    engine.change(body, Change::Pose(pose));
                    engine.change(body, Change::Velocity(Velocity::default()));
                    engine.change(body, Change::Wake);
                }
            }
            done.extend(all);
            if let Some(Lost { thing, person: Some(_) }) = lost {
                guide.free_limbs(thing);
            }
        }
    }

    /// Where something that is outside has to come back, for a box around it.
    fn way_back(&self, thing: Option<ReferenceKey>, from: Vec3, bounds: Bounds, guide: &impl Guide) -> Vec3 {
        /// How far above the way something appears, in units of the game.
        const ABOVE_WAY: f32 = 0.1;

        let Some(inside) = self.inside() else { return from };
        let known = thing.and_then(|thing| guide.nearest_way(thing, from).or_else(|| guide.home(thing)));
        if let Some(place) = known.filter(|place| inside.touches(&Bounds { min: *place, max: *place })) {
            return place;
        }
        // Only as far as it has to be moved to be inside.
        let (low, high) = (inside.min - bounds.min, inside.max - bounds.max);
        let way = Vec3::select(high.cmplt(Vec3::ZERO), high, low.max(Vec3::ZERO));
        let place = from + way;
        if low.z <= 0.0 {
            return place;
        }
        match thing.and_then(|thing| guide.height_of_way(thing, place)) {
            Some(height) => place.with_z(height + ABOVE_WAY),
            None => guide.arrival(thing, place).unwrap_or(place),
        }
    }
}

/// By what the velocity along each axis is multiplied at a wall.
fn reflection(wall: usize) -> Vec3 {
    /// What is left of it, the other way.
    const BACK: f32 = -0.3;
    match wall {
        0 | 1 => Vec3::ONE.with_z(BACK),
        2 | 5 => Vec3::ONE.with_y(BACK),
        _ => Vec3::ONE.with_x(BACK),
    }
}

/// How high a box is. Something comes back so much higher, so that it is not in the ground.
fn height(bounds: &Bounds) -> Vec3 {
    Vec3::Z * (bounds.max.z - bounds.min.z).abs()
}
