//! What the game adds to the two kinds of walkers: who steps aside for whom, what one can stand on, and steps.
//!
//! [`Footing`] is that for a [`ShapeWalker`](super::ShapeWalker), and [`Steps`] for a [`BodyWalker`](super::BodyWalker).
//! What they need to know of the one who walks is in [`Temper`], and what they need to know of others, and of the shape of the
//! world around a step, they ask of somebody who knows [`Others`].

use glam::{Vec3, Vec3Swizzles};

use super::{BodyWalker, Extra, Firmness, Footfall, Kept, Manners, Met, Question, Shove, Surface, Touch, Wish};
use crate::{
    BodyKey, Layers,
    engine::{Engine, contact::PieceKey},
};

/// How somebody treats others, and lets others treat them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Temper {
    /// Whether they and others who walk go through each other.
    pub ignores_people: bool,
    /// Whether nobody can push them.
    pub is_immovable: bool,
    /// Whoever stands still gives way to others with a lower number.
    pub priority: u32,
    /// The cosine of the steepest slope that they can go up.
    pub steepest: f32,
    /// The mass from which on something loose is like a wall, in kilograms: `fMoveLimitMass`.
    pub heaviest: f32,
}

impl Default for Temper {
    /// An ordinary person. The game has other slopes for some.
    fn default() -> Self {
        Self {
            ignores_people: false,
            is_immovable: false,
            priority: 0,
            steepest: std::f32::consts::FRAC_PI_3.cos(),
            heaviest: 95.0,
        }
    }
}

/// Who knows others who walk, and steps.
pub trait Others {
    /// How somebody else is, if the body is that of somebody who walks.
    fn temper(&self, body: BodyKey) -> Option<Temper>;

    /// Whether something that is as steep as a wall is a step that they can go up.
    fn is_step(&mut self, engine: &Engine, touch: &Touch) -> bool;

    /// Changes how hard somebody pushes something loose that they walk into.
    fn shove(&mut self, engine: &Engine, shove: &mut Shove);
}

/// Something else that somebody met, which the game wants to know.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Encounter {
    /// Somebody else who walks.
    Person(Met),
    /// Something that does not carry them.
    Obstacle(Touch),
    /// Ground that helps them: a step, or a ramp that is there for stairs.
    Help(Touch),
}

/// What is under somebody, as [`Footing`] found it the last time.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// What carries them. It is the last one if there are several.
    pub support: Option<Touch>,
    /// The first one, whose material decides how steps sound.
    pub ground: Option<Touch>,
    /// How many things carry them.
    pub supports: u32,
    /// The direction away from all of these together. It is up if there is nothing.
    pub normal: Vec3,
    /// Whether they cannot go on anywhere, as all that carries them is too steep. It is also so in the air.
    pub is_stopped: bool,
    /// Whether they go up a step.
    pub is_on_step: bool,
    /// Whether they touch something that only animations move, such as a door.
    pub touches_moving_part: bool,
    /// Whether something touches the top of the leg that [`Footing::leg`] has.
    pub touches_leg: bool,
}

impl Default for Found {
    fn default() -> Self {
        Self {
            support: None,
            ground: None,
            supports: 0,
            normal: Vec3::Z,
            is_stopped: true,
            is_on_step: false,
            touches_moving_part: false,
            touches_leg: false,
        }
    }
}

/// How the game lets a shape walk.
#[derive(Debug)]
pub struct Footing<'a, O> {
    /// The one who walks.
    pub temper: Temper,
    /// How they moved before this step, in meters a second.
    pub last_velocity: Vec3,
    /// Whether they can tell a step from a wall. They cannot as long as they are too fast.
    pub sees_steps: bool,
    /// Whether steep slopes are no walls for them.
    pub climbs_slopes: bool,
    /// Whether friction holds them on steps too.
    pub drags_on_steps: bool,
    /// Whether they slide down a ramp for stairs as on any other ground.
    pub slips_on_ramps: bool,
    /// The part of their shape that cannot stand on anything, such as what keeps others away.
    pub bumper: Option<u32>,
    /// The top of a leg of an animal, in meters, and its radius.
    pub leg: Option<(Vec3, f32)>,
    /// What was found.
    pub found: Found,
    /// Whom and what they met.
    pub encounters: Vec<Encounter>,
    /// Who knows everybody else.
    pub others: &'a mut O,
}

/// Layers as `COLL` records number them, which walkers treat in their own way.
mod layer {
    /// What only animations move, such as doors.
    pub const MOVING_PART: u8 = 2;
    pub const CLUTTER: u8 = 4;
    pub const WEAPON: u8 = 5;
    pub const PROJECTILE: u8 = 6;
    pub const PROP: u8 = 10;
    pub const LARGE_CLUTTER: u8 = 29;
    /// Ramps that are over stairs, for feet only.
    pub const STAIR_HELPER: u8 = 31;
}

/// The tangent of 30 degrees, as the game has it. It is the friction on what is slanted.
const SLANT_FRICTION: f32 = 0.577;

/// How the game treats a surface before it knows whether it carries somebody.
struct Treatment {
    /// The direction that counts for standing.
    normal: Vec3,
    /// How much that points up.
    rise: f32,
    /// Whether it goes where the walker goes, and so is never in the way.
    gives_way: bool,
    /// Whether there is a wall in front of it if it is steep.
    has_wall: bool,
    /// Whether one could stand on it at all.
    can_carry: bool,
}

impl<'a, O: Others> Footing<'a, O> {
    /// The manners of an ordinary person.
    pub fn new(temper: Temper, last_velocity: Vec3, others: &'a mut O) -> Self {
        Self {
            temper,
            last_velocity,
            sees_steps: true,
            climbs_slopes: false,
            drags_on_steps: false,
            slips_on_ramps: false,
            bumper: None,
            leg: None,
            found: Found::default(),
            encounters: Vec::new(),
            others,
        }
    }

    fn treat(&mut self, engine: &Engine, touch: &Touch, surface: &mut Surface, question: Question) -> Treatment {
        let mut treatment = Treatment {
            normal: surface.normal,
            rise: touch.normal.z,
            gives_way: false,
            has_wall: !self.climbs_slopes,
            can_carry: true,
        };
        let is_loose = engine.firmness(touch.body) == Firmness::Loose;
        let is_way = question == Question::Way;
        match engine.layer(touch.body) {
            Some(layer::MOVING_PART) => {
                self.found.touches_moving_part = true;
                if !is_loose && treatment.rise > 0.0 {
                    surface.friction.down = SLANT_FRICTION;
                }
            }
            Some(layer::CLUTTER | layer::WEAPON | layer::PROJECTILE | layer::LARGE_CLUTTER) => {
                treatment.gives_way = is_loose && engine.mass_of(touch.body) < self.temper.heaviest;
            }
            Some(layer::PROP) if is_loose => {
                treatment.has_wall = false;
                if is_way {
                    (treatment.normal, treatment.rise) = (Vec3::Z, 1.0);
                    surface.friction.sliding = 0.0;
                    surface.velocity = Vec3::ZERO;
                }
            }
            Some(Layers::CHARACTER) => {
                treatment.can_carry = false;
                treatment.gives_way = self.pass_by(touch, surface);
                treatment.rise = surface.normal.z;
            }
            Some(Layers::BIPED_ALONE) => {
                treatment.can_carry = false;
                treatment.gives_way = self.temper.ignores_people || !stand_up(surface);
            }
            _ => {
                let is_at = |(top, radius): (Vec3, f32)| touch.point.distance_squared(top) < radius * radius;
                self.found.touches_leg |= self.leg.is_some_and(is_at);
            }
        }
        treatment
    }

    /// What happens with somebody else who walks. Returns whether they can be gone through.
    fn pass_by(&mut self, touch: &Touch, surface: &mut Surface) -> bool {
        /// So slow somebody stands still along each axis, in meters a second.
        const STILL: f32 = 1e-4;

        if self.temper.ignores_people {
            return true;
        }
        let Some(other) = self.others.temper(touch.body) else { return false };
        if other.ignores_people {
            return true;
        }
        // Nobody climbs on somebody's head.
        surface.normal = surface.normal.with_z(0.0).normalize_or_zero();
        self.encounters.push(Encounter::Person(Met { body: touch.body, point: touch.point, normal: touch.normal }));
        let stands = self.last_velocity.xy().abs().max_element() <= STILL;
        if self.temper.is_immovable {
            surface.velocity = Vec3::ZERO;
        }
        stands && other.priority < self.temper.priority
    }

    /// Finds out whether a surface carries them, and returns the wall that is in front of it if there is one.
    fn stand_on(
        &mut self,
        engine: &Engine,
        touch: &Touch,
        surface: &mut Surface,
        treatment: &mut Treatment,
        question: Question,
    ) -> Carried {
        /// A surface that rises less never carries anybody.
        const WALL: f32 = 0.2;

        if engine.layer(touch.body) == Some(layer::STAIR_HELPER) {
            if treatment.rise < self.temper.steepest {
                if question == Question::Way {
                    self.encounters.push(Encounter::Help(*touch));
                }
                if !self.slips_on_ramps {
                    surface.friction.down = SLANT_FRICTION * 10.0;
                }
            }
            return Carried::Yes;
        }
        if treatment.rise >= self.temper.steepest {
            return Carried::Yes;
        }
        if self.others.is_step(engine, touch) {
            if self.sees_steps && engine.firmness(touch.body) != Firmness::Loose {
                if !self.climbs_slopes && !self.drags_on_steps {
                    surface.friction.sliding = 0.0;
                }
                self.found.is_on_step = true;
                treatment.normal = treatment.normal.with_z(1.0).normalize();
                surface.normal = treatment.normal;
                if question == Question::Way {
                    self.encounters.push(Encounter::Help(*touch));
                }
            }
            return Carried::Yes;
        }
        let is_wall = (treatment.has_wall || self.climbs_slopes) && treatment.rise < WALL;
        if treatment.has_wall {
            Carried::Steeply { is_wall }
        } else if is_wall {
            Carried::No
        } else {
            Carried::Yes
        }
    }
}

/// Whether a surface carries somebody.
enum Carried {
    No,
    Yes,
    /// It is steep, and they get a wall in front of it. If it is almost a wall itself, it does not carry them.
    Steeply {
        is_wall: bool,
    },
}

/// Turns a surface so that it points to a side, and returns whether it did at all.
///
/// The original takes `x + y` for how much it points to a side. So nothing stands up that points exactly to the south-east
/// or the north-west.
fn stand_up(surface: &mut Surface) -> bool {
    let has_side = surface.normal.x + surface.normal.y != 0.0;
    if has_side {
        surface.normal = surface.normal.with_z(0.0).normalize_or_zero();
    }
    has_side
}

impl<O: Others> Manners for Footing<'_, O> {
    fn arrange(
        &mut self,
        engine: &Engine,
        question: Question,
        touches: &[Touch],
        wish: &Wish,
        surfaces: &mut Vec<Surface>,
    ) {
        /// What points down by less than this still counts as level.
        const LEVEL: f32 = -0.003;
        /// There are not more walls in front of slopes.
        const MOST_WALLS: usize = 4;

        /// The square of about 22 meters a second.
        const TOO_FAST: f32 = 500.0;

        if question == Question::Way {
            self.sees_steps = wish.velocity.length_squared() <= TOO_FAST;
        }
        // What an animal's legs touched stays known until somebody looks.
        self.found = Found { touches_leg: self.found.touches_leg, ..Found::default() };
        let mut walls = Vec::new();
        let (mut normal, mut stopped) = (Vec3::ZERO, 0);
        for (touch, surface) in touches.iter().zip(surfaces.iter_mut()) {
            let mut treatment = self.treat(engine, touch, surface, question);
            let mut carries = false;
            if treatment.gives_way {
                surface.velocity = wish.velocity;
            } else if treatment.can_carry && treatment.rise >= LEVEL {
                if self.bumper.is_some() && touch.own_part == self.bumper {
                    if !stand_up(surface) {
                        surface.velocity = wish.velocity;
                    }
                } else {
                    carries = match self.stand_on(engine, touch, surface, &mut treatment, question) {
                        Carried::No => false,
                        Carried::Yes => true,
                        Carried::Steeply { is_wall } => {
                            if walls.len() < MOST_WALLS {
                                let side = surface.normal.with_z(0.0).normalize_or_zero();
                                walls.push(Surface { normal: side, velocity: Vec3::ZERO, ..*surface });
                                stopped += u32::from(!is_wall);
                            }
                            !is_wall
                        }
                    };
                }
            }
            if carries {
                if engine.firmness(touch.body) == Firmness::Loose {
                    surface.velocity = Vec3::ZERO;
                }
                self.found.supports += 1;
                self.found.support = Some(*touch);
                self.found.ground.get_or_insert(*touch);
                normal += treatment.normal;
            } else if question == Question::Way {
                self.encounters.push(Encounter::Obstacle(*touch));
            }
        }
        surfaces.extend(walls);
        self.found.is_stopped = self.found.supports == stopped;
        if self.found.supports > 0 {
            self.found.normal = normal.normalize_or_zero();
        }
    }

    fn shove(&mut self, engine: &Engine, shove: &mut Shove) {
        self.others.shove(engine, shove);
    }

    fn is_walker(&self, _: &Engine, body: BodyKey) -> bool {
        self.others.temper(body).is_some()
    }
}

/// How the game lets a body walk: what is taken out of the solver's hands, and what it gets for that.
#[derive(Debug)]
pub struct Steps<'a, O> {
    /// The one who walks.
    pub temper: Temper,
    /// The piece of their shape that only people bump into.
    pub bumper: Option<PieceKey>,
    /// Whether they go up a step.
    pub is_on_step: bool,
    /// Whom and what they met.
    pub encounters: Vec<Encounter>,
    /// Who knows everybody else.
    pub others: &'a mut O,
    /// Loose things and people that they touch.
    loose: Vec<Footfall>,
    steps: Vec<Footfall>,
}

impl<'a, O: Others> Steps<'a, O> {
    /// The manners of somebody.
    pub fn new(temper: Temper, others: &'a mut O) -> Self {
        Self {
            temper,
            bumper: None,
            is_on_step: false,
            encounters: Vec::new(),
            others,
            loose: Vec::new(),
            steps: Vec::new(),
        }
    }

    /// Decides what becomes of a contact, for [`BodyWalker::look`].
    pub fn keep(&mut self, engine: &Engine, footfall: &Footfall) -> Kept {
        let Some(body) = footfall.body else { return Kept::Yes };
        let layer = engine.layer(body);
        let is_person = layer == Some(Layers::CHARACTER);
        let passes = if self.temper.ignores_people {
            is_person || layer == Some(Layers::BIPED_ALONE)
        } else {
            is_person && self.others.temper(body).is_some_and(|other| other.ignores_people)
        };
        if passes {
            return Kept::No;
        }
        if engine.firmness(body) == Firmness::Loose {
            self.loose.push(*footfall);
            return Kept::No;
        }
        if footfall.normal.z < self.temper.steepest {
            let touch = Touch {
                body,
                point: footfall.point,
                normal: footfall.normal,
                distance: footfall.distance,
                fraction: 0.0,
                piece: footfall.piece,
                own_part: footfall.own_piece.part,
                surface: 0,
            };
            if self.others.is_step(engine, &touch) {
                self.steps.push(*footfall);
                self.encounters.push(Encounter::Help(touch));
                return Kept::No;
            }
        }
        if self.bumper == Some(footfall.own_piece) && !is_person { Kept::No } else { Kept::Yes }
    }

    /// Adds somebody else who ran into them, and who is no body in the eyes of the solver.
    pub fn bumped(&mut self, footfall: Footfall) {
        self.loose.push(footfall);
    }

    /// Gives the solver what it gets in place of the contacts that it did not [keep](Self::keep): something without friction
    /// where there are loose things and people, and ground where there are steps.
    pub fn replace(&mut self, engine: &mut Engine, walker: &mut BodyWalker, extra: &mut Extra) {
        const STEP_FRICTION: f32 = 1.0;

        for mut footfall in std::mem::take(&mut self.loose) {
            let Some(body) = footfall.body else { continue };
            if engine.layer(body) == Some(Layers::CHARACTER) {
                if self.temper.ignores_people {
                    continue;
                }
                let other = self.others.temper(body);
                if other.is_some() {
                    let Footfall { point, normal, .. } = footfall;
                    self.encounters.push(Encounter::Person(Met { body, point, normal }));
                }
                if other.is_some_and(|other| other.is_immovable) {
                    footfall.body = None;
                } else if self.temper.is_immovable {
                    continue;
                }
            } else if engine.mass_of(body) >= self.temper.heaviest {
                footfall.body = None;
            }
            extra.add(engine, walker.body, &footfall, 0.0);
        }
        for mut step in std::mem::take(&mut self.steps) {
            self.is_on_step = true;
            step.normal = step.normal.with_z(1.0).normalize();
            walker.footfalls.push(step);
            extra.add(engine, walker.body, &step, STEP_FRICTION);
        }
    }
}
