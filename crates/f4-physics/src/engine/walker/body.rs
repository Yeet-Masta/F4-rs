//! Somebody whose body the solver moves.

use std::{f32::consts::FRAC_PI_3, sync::Arc};

use f4_core::maths::Transform;
use glam::Vec3;

use super::{
    Ground, Hold, LEAST_RISE,
    surfaces::{Firmness, Surface, Wish, glide},
};
use crate::{
    BodyKey, Change, Physics, Pose, SystemKey,
    body::{Body, Damping, Filter, Mass, Motion, System, TopSpeed},
    engine::{
        self, Engine, Start,
        body::Activity,
        contact::{Found, PieceKey, Point, PointMemory},
        properties::Properties,
        quality::Quality,
        solver::{
            self, Mover, Movers, Pace,
            friction::{Friction, Patch, Slide},
            movers::End,
            rows::{Arms, arms_at, give, mass_of, push, speed_apart},
        },
    },
    shape::{Material, Shape},
};

/// A real body that walks. It cannot be turned by what it touches.
///
/// In each step, [`look`](Self::look) comes after [`Engine::begin_step`]. It goes through what the body touches, and takes
/// out of the solver's hands what [somebody](Kept) wants to treat in another way. After that, [`ground`](Self::ground) says
/// what it stands on, and it can be given a velocity. What should hold it besides its contacts goes into an [`Extra`], with
/// which [`Engine::solve`] ends the step.
#[derive(Clone, Debug)]
pub struct BodyWalker {
    /// Its body.
    pub body: BodyKey,
    /// The direction up.
    pub up: Vec3,
    /// The cosine of the steepest slope that it can go up. In front of what is steeper, there is a wall for it.
    pub steepest: f32,
    /// How far below it something carries it, in meters.
    pub reach: f32,
    /// How far away the ground should be, in meters.
    pub gap: f32,
    /// How fast surfaces can push it along any axis when it is looked what it stands on, in meters a second.
    pub top_speed: f32,
    /// What it touches in this step, in the order in which it was found. The wall in front of a slope comes after it.
    pub footfalls: Vec<Footfall>,
}

/// Where a [`BodyWalker`] touches something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footfall {
    /// The other body, or nothing for a wall that stands in the world by itself.
    pub body: Option<BodyKey>,
    /// Where on its surface, in meters.
    pub point: Vec3,
    /// The direction from it to the walker.
    pub normal: Vec3,
    /// How much room there is, in meters. It is negative if one is in the other.
    pub distance: f32,
    /// How much the walker is taken along if the other body moves, from 0 to 1.
    pub carries: f32,
    /// Which piece of the walker touches.
    pub own_piece: PieceKey,
    /// Which piece of the other body it is.
    pub piece: PieceKey,
    /// Whether it is no real contact, but the wall in front of a slope that is too steep.
    pub is_wall: bool,
}

/// What becomes of a contact of a [`BodyWalker`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// The solver gets it.
    Yes,
    /// Nothing holds the walker there. Whoever says so can put something else into an [`Extra`].
    No,
}

impl BodyWalker {
    /// The numbers that the game takes for all of them, for a body that can walk, such as one that was
    /// [added](Engine::add_walker).
    pub fn new(body: BodyKey) -> Self {
        Self {
            body,
            up: Vec3::Z,
            steepest: FRAC_PI_3.cos(),
            reach: 0.05,
            gap: 1e-6,
            top_speed: 10.0,
            footfalls: Vec::new(),
        }
    }

    /// Goes through the contacts of a step that has begun. `keep` decides what becomes of each, also of the walls in front
    /// of steep slopes. Those that it keeps go into `extra`.
    pub fn look(&mut self, engine: &mut Engine, extra: &mut Extra, mut keep: impl FnMut(&Engine, &Footfall) -> Kept) {
        self.footfalls.clear();
        // Of two walkers who touch each other, both decide.
        for found in &extra.dropped {
            if let Some(footfall) = self.footfall(engine, found)
                && keep(engine, &footfall) == Kept::Yes
            {
                self.footfalls.push(footfall);
            }
        }
        let mut kept = Vec::new();
        for found in std::mem::take(&mut engine.contacts.found) {
            let Some(footfall) = self.footfall(engine, &found) else {
                kept.push(found);
                continue;
            };
            if keep(engine, &footfall) == Kept::No {
                // Nothing pushes here in this step.
                engine.contacts.remember(&found, &[PointMemory::default(); 4], false);
                extra.dropped.push(found);
                continue;
            }
            kept.push(found);
            self.footfalls.push(footfall);
            if let Some(wall) = self.wall_before(&footfall)
                && keep(engine, &wall) == Kept::Yes
            {
                self.footfalls.push(wall);
                extra.add(engine, self.body, &wall, 0.0);
            }
        }
        engine.contacts.found = kept;
    }

    /// A contact as the walker sees it, if it is one of its own.
    fn footfall(&self, engine: &Engine, found: &Found) -> Option<Footfall> {
        let own = found.bodies.iter().position(|body| *body == self.body)?;
        let other = 1 - own;
        let body = found.bodies[other];
        let first = *found.contact.points().first()?;
        let deepest = found.contact.points()[1..]
            .iter()
            .fold(first, |deepest, point| if point.distance < deepest.distance { *point } else { deepest });
        let Point { position, distance } = deepest;
        let normal = found.contact.normal;
        // Points are on the surface of the second body, and the normal points to the first one.
        let (point, normal) = if own == 0 { (position, normal) } else { (position + normal * distance, -normal) };
        let carries = if engine.firmness(body) == Firmness::Loose { 0.0 } else { 1.0 };
        let (own_piece, piece) = (found.pieces[own], found.pieces[other]);
        Some(Footfall { body: Some(body), point, normal, distance, carries, own_piece, piece, is_wall: false })
    }

    /// The wall in front of a slope that is too steep to go up.
    fn wall_before(&self, slope: &Footfall) -> Option<Footfall> {
        let rise = self.up.dot(slope.normal);
        (rise > f32::EPSILON && rise < self.steepest).then(|| Footfall {
            normal: (slope.normal - self.up * rise).normalize_or_zero(),
            distance: slope.distance.min(0.0),
            carries: 0.0,
            is_wall: true,
            ..*slope
        })
    }

    /// Finds out what it stands on, from what it [touches](Self::footfalls), for a step of some seconds.
    ///
    /// Of ground on which it rests, nothing is known but that it stands.
    pub fn ground(&self, engine: &Engine, seconds: f32) -> Ground {
        /// The square of a speed that is nothing.
        const NOTHING: f32 = 1e-3;

        let is_awake = |body: &engine::body::Body| matches!(body.activity, Activity::Awake(_));
        if !engine.details(self.body).is_some_and(is_awake) {
            return Ground { hold: Hold::Stands, ..Ground::default() };
        }
        let under: Vec<_> = self
            .footfalls
            .iter()
            .filter(|footfall| !footfall.is_wall && footfall.body.is_some_and(|body| engine.present(body).is_some()))
            .collect();
        let surfaces: Vec<_> = under
            .iter()
            .map(|footfall| Surface {
                normal: footfall.normal,
                room: footfall.distance,
                firmness: footfall.body.map_or(Firmness::Fixed, |body| engine.firmness(body)),
                ..Surface::default()
            })
            .collect();
        let down = self.up * (-self.reach / seconds);
        let wish = Wish { velocity: down, up: self.up, top_speed: self.top_speed, seconds, least_seconds: seconds };
        let glide = glide(&surfaces, &wish);
        if glide.velocity.abs_diff_eq(down, f32::EPSILON) {
            return Ground::default();
        }
        let carrying: Vec<_> = under
            .into_iter()
            .zip(&glide.touched)
            .filter(|(footfall, is_touched)| **is_touched && footfall.normal.dot(self.up) > LEAST_RISE)
            .map(|(footfall, _)| footfall)
            .collect();
        if carrying.is_empty() {
            return Ground::default();
        }
        let speed_squared = glide.velocity.length_squared();
        let rise = glide.velocity.dot(self.up);
        let slides =
            speed_squared >= NOTHING && speed_squared - rise * rise < speed_squared * self.steepest * self.steepest;
        let hold = if slides { Hold::Slides } else { Hold::Stands };
        Ground { hold, ..self.mean_of(engine, &carrying) }
    }

    /// What several footfalls are like together.
    fn mean_of(&self, engine: &Engine, carrying: &[&Footfall]) -> Ground {
        /// How far away loose things count as being, however far they are.
        const GAP_OF_LOOSE: f32 = 0.01;

        let part = (carrying.len() as f32).recip();
        let mut ground = Ground::default();
        for footfall in carrying {
            ground.normal += footfall.normal;
            ground.gap += footfall.distance;
            let Some(body) = footfall.body else { continue };
            ground.velocity += engine.velocity_at(body, footfall.point) * footfall.carries;
            ground.is_loose |= engine.firmness(body) == Firmness::Loose;
        }
        Ground {
            normal: ground.normal.normalize_or_zero(),
            velocity: ground.velocity * part,
            gap: if ground.is_loose { GAP_OF_LOOSE } else { ground.gap * part - self.gap },
            ..ground
        }
    }
}

impl Engine {
    /// Adds the body of somebody who walks. Nothing that it touches can turn it, and it does not fall by itself.
    pub fn add_walker(
        &mut self,
        shape: Arc<Shape>,
        material: Material,
        filter: Filter,
        mass: f32,
        pose: Pose,
    ) -> SystemKey {
        let center = Mass::of(&shape).map_or(Vec3::ZERO, |mass| mass.center);
        let body = Body {
            shape,
            materials: vec![material],
            pose,
            motion: Motion::Dynamic,
            mass: Mass { kilograms: mass, center, inertia: Some(Vec3::INFINITY), ..Mass::default() },
            shape_mass: None,
            damping: Damping::default(),
            top_speed: TopSpeed::default(),
            filter,
            is_trigger: false,
            reports_hits: false,
            starts_held: false,
        };
        let system =
            self.add_as(&System { bodies: vec![body], joints: Vec::new() }, &Transform::default(), Start::Awake);
        for body in self.world.bodies(system).to_vec() {
            self.set_quality(body, Quality::Character);
            self.set_properties(body, Properties { gravity: 0.0, ..Properties::MOVING });
        }
        system
    }
}

/// What walkers change of the contacts of one step.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    /// Contacts that were not found but made up.
    added: Vec<Contact>,
    /// Those that were found, and that somebody [did not keep](Kept::No).
    dropped: Vec<Found>,
}

/// A contact at one point that was made up.
#[derive(Clone, Debug)]
struct Contact {
    /// The cells of both motions and their places there. What never moves has none.
    places: [Option<(u8, usize)>; 2],
    ends: [End; 2],
    normal: Vec3,
    point: Point,
    friction: f32,
    /// How strong gravity is.
    weight: f32,
    /// What the rounds of the step need, from the first one on.
    prepared: Option<Prepared>,
}

#[derive(Clone, Debug)]
struct Prepared {
    arms: Arms,
    /// How hard to push to change the speed at the point by 1.
    mass: f32,
    /// How fast both have to go apart there.
    wanted: f32,
    friction: Option<Friction>,
    /// How hard it was pushed in all rounds so far.
    impulse: f32,
}

impl Extra {
    /// Holds a walker back at a footfall. Without a body there, the world itself does it.
    ///
    /// The other body wakes if it rests, and is pushed from the next step on.
    pub fn add(&mut self, engine: &mut Engine, walker: BodyKey, footfall: &Footfall, friction: f32) {
        if let Some(body) =
            footfall.body.filter(|body| engine.details(*body).is_some_and(engine::body::Body::is_resting))
        {
            engine.change(body, Change::Wake);
        }
        let motions = [Some(walker), footfall.body].map(|body| engine.motion(body?));
        self.added.push(Contact {
            places: motions.map(|motion| motion.and_then(|motion| Some((motion.cell, motion.place?)))),
            ends: motions.map(End::new),
            normal: footfall.normal,
            point: Point { position: footfall.point, distance: footfall.distance },
            friction,
            weight: engine.gravity.length(),
            prepared: None,
        });
    }
}

impl solver::Hold for Extra {
    /// The original solves these after the contacts between two bodies that move, and before those with what never moves.
    /// Here they come before both.
    fn hold(&mut self, round: usize, pace: &Pace, movers: &mut Movers) {
        for contact in &mut self.added {
            let places = contact.places.map(|place| place.map_or(0, |(cell, place)| movers.place_in(cell, place)));
            let mut pair = movers.pair(places);
            contact.solve(pace, round + 1 == pace.rounds, &mut pair);
            movers.set_pair(places, pair);
        }
    }
}

impl Contact {
    fn prepare(&self, pace: &Pace) -> Prepared {
        let arms = arms_at(&self.ends, self.point.position, Vec3::ZERO, self.normal);
        // Nothing is known of how hard it pushed before, so friction counts with the weight of both.
        let [first, second] = &self.ends;
        let impulse = self.weight * pace.round * mass_of(first.inverse_mass + second.inverse_mass);
        let friction = (self.friction != 0.0).then(|| {
            let patch = Patch { normal: self.normal, points: &[self.point], impulse, friction: self.friction };
            Friction::new(&patch, &self.ends, &mut Slide::default(), pace)
        });
        Prepared {
            mass: mass_of(give(&self.ends, &arms, &arms, 1.0)),
            arms,
            wanted: -pace.push_back * self.point.distance,
            friction,
            impulse: 0.0,
        }
    }

    fn solve(&mut self, pace: &Pace, is_last: bool, movers: &mut [Mover; 2]) {
        let normal = self.normal;
        if self.prepared.is_none() {
            self.prepared = Some(self.prepare(pace));
        }
        let Some(prepared) = &mut self.prepared else { return };
        let missing = prepared.wanted - speed_apart(movers, normal, &prepared.arms);
        let more = (prepared.mass * missing).max(-prepared.impulse);
        prepared.impulse += more;
        push(movers, more, normal, &prepared.arms);
        if let Some(friction) = &prepared.friction {
            friction.solve(movers, is_last, &mut 0.0);
        }
    }
}
