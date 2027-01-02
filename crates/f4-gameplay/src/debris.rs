//! "Weapon debris" (`bNVFlexEnable`): splinters and crumbs that fly off what was hit, and stay there for a while.
//!
//! This says who makes debris, how much of it, of which model, how fast it is, what it falls on, and when it goes. How it
//! moves is up to [`f4_physics::debris`]. In the original, a library of Nvidia did that, on their graphics cards only.
//!
//! [`Debris`] does nothing at all while the setting is off.

mod clock;
mod kind;
mod list;
mod shapes;
mod source;

use std::{mem, sync::Arc};

use f4_core::{
    maths::{Transform, rotation},
    random::Random,
    settings::settings,
};
use f4_physics::{
    METER, Pose, Velocity,
    debris::{Grains, PieceKey, Push, Rules, Solver, State},
};
use glam::{Mat3, Vec3};

pub use self::{
    clock::{Clock, Tick},
    kind::{ExtraKind, Kind},
    list::{Blast, Design, List, Shower},
    shapes::{Near, Shapes, Solid, Surroundings, solids},
    source::{Explosion, Hit, Obstruction, Shot, Start, ray},
};

settings! {
    /// The settings of debris, which are in the part `[NVFlex]` of `Fallout4Prefs.ini`.
    ///
    /// The original has three more, `iMaxNeighbors0` to `iMaxNeighbors2`, for how much memory its library sets aside. Ours
    /// has no use for them. Nor has it for `bNVFlexInstanceDebris`, as all pieces of a form are always drawn at once.
    pub struct Preferences {
        /// Whether there is debris.
        is_on: bool = Preferences("bNVFlexEnable:NVFlex", false),
        /// Whether one can see it.
        is_shown: bool = Preferences("bNVFlexDrawDebris:NVFlex", true),
        /// Which of the three limits count: 0 for low, 1 for medium, and anything above for high.
        quality: i32 = Preferences("iQuality:NVFlex", 2),
        /// How far from the player debris can be, on low.
        low_distance: f32 = Preferences("fKillRadius0:NVFlex", 2000.0),
        /// The same on medium.
        medium_distance: f32 = Preferences("fKillRadius1:NVFlex", 3000.0),
        /// The same on high.
        high_distance: f32 = Preferences("fKillRadius2:NVFlex", 4000.0),
        /// How many balls all pieces have together at the most, on low.
        low_balls: i32 = Preferences("iMaxParticles0:NVFlex", 6000),
        /// The same on medium.
        medium_balls: i32 = Preferences("iMaxParticles1:NVFlex", 16000),
        /// The same on high.
        high_balls: i32 = Preferences("iMaxParticles2:NVFlex", 32768),
    }
}

/// The room that a ball of debris has among others. To walls and floors it comes half as near.
const RADIUS: f32 = 0.05 * METER;
/// The radius of the balls.
const BALL: f32 = RADIUS * 0.5;

/// How debris moves, in the numbers of the original.
pub const RULES: Rules = Rules {
    gravity: Vec3::new(0.0, 0.0, -9.81 * METER),
    radius: BALL,
    friction: [0.6, 0.6],
    friction_between: 0.3,
    bounce: 0.25,
    damping: 0.5,
    top_speed: 50.0 * METER,
    rest_speed: 0.3 * RADIUS,
};

/// All debris around the player.
#[derive(Debug)]
pub struct Debris {
    preferences: Preferences,
    list: List,
    /// What the pieces of the list are made of.
    forms: Vec<Arc<Grains>>,
    solver: Solver,
    shapes: Shapes,
    clock: Clock,
    time_scale: f32,
    pace: Pace,
    /// The oldest first.
    pieces: Vec<Piece>,
    causes: Causes,
    /// What explosions do to debris in the next step.
    pushes: Vec<Push>,
}

/// A model of debris, in its own space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    /// The corners of its triangles.
    pub points: Vec<Vec3>,
    /// The triangles.
    pub triangles: Vec<[u32; 3]>,
}

/// What made debris in this frame.
#[derive(Clone, Debug, Default)]
struct Causes {
    hits: Vec<Hit>,
    explosions: Vec<Explosion>,
    shots: Vec<Shot>,
}

/// A piece that one can see.
#[derive(Clone, Copy, Debug)]
struct Piece {
    key: PieceKey,
    /// Its place in the list.
    design: usize,
    balls: usize,
    seconds_left: f32,
    /// Where one saw it before the last step.
    before: Pose,
    /// Where it is after it.
    now: Pose,
    /// Where one sees it.
    shown: Pose,
}

/// A frame, as debris lives through it.
pub struct Moment<'a> {
    /// How long it is.
    pub seconds: f32,
    /// How fast time goes by, compared with the usual.
    pub time_scale: f32,
    /// Where the player is.
    pub player: Vec3,
    /// What debris can touch.
    pub surroundings: &'a dyn Surroundings,
    /// What is in the way from one place to another, by a [`ray`]. Nothing if there is no world.
    pub look: &'a dyn Fn(Vec3, Vec3) -> Option<Obstruction>,
    /// Where chance comes from.
    pub random: &'a mut Random,
}

/// All pieces of a form, for drawing them at once.
#[derive(Clone, Debug, PartialEq)]
pub struct Instances<'a> {
    /// The path of their model.
    pub model: &'a str,
    /// Where they are.
    pub places: Vec<Transform>,
}

/// Keeps what a frame spends on debris below a limit, however slow the processor is.
#[derive(Clone, Copy, Debug)]
struct Pace {
    /// What a frame may spend, in seconds.
    limit: f32,
    /// How many seconds a ball costs that moves.
    cost: f32,
}

impl Default for Pace {
    fn default() -> Self {
        Self { limit: 0.002, cost: 1e-6 }
    }
}

impl Pace {
    /// Few balls say little about the cost of each.
    const ENOUGH: usize = 100;
    /// How many balls can always move.
    const LEAST: usize = 200;

    /// How many balls can move at once.
    fn most(self) -> usize {
        ((self.limit / self.cost) as usize).max(Self::LEAST)
    }

    fn learn(&mut self, seconds: f32, balls: usize) {
        /// How much the last frame counts.
        const PART: f32 = 0.1;
        if balls >= Self::ENOUGH && seconds.is_finite() {
            self.cost = (self.cost + (seconds / balls as f32 - self.cost) * PART).clamp(1e-8, 1e-3);
        }
    }
}

impl Preferences {
    /// How far from the player debris can be, and how many balls it can have.
    pub fn limits(&self) -> (f32, usize) {
        let (distance, balls) = match self.quality {
            ..1 => (self.low_distance, self.low_balls),
            1 => (self.medium_distance, self.medium_balls),
            2.. => (self.high_distance, self.high_balls),
        };
        (distance, usize::try_from(balls).unwrap_or(0))
    }
}

impl Debris {
    /// Gets debris ready. `load` reads the model with a path. Pieces without one are left out.
    ///
    /// Nothing is loaded if the preferences have debris off.
    pub fn new(preferences: Preferences, mut list: List, mut load: impl FnMut(&str) -> Option<Model>) -> Self {
        /// How far apart balls are in a model, compared with the room that each has.
        const SPACING: f32 = 0.75;

        let mut forms = Vec::new();
        if preferences.is_on {
            list.pieces.retain(|piece| {
                let form = load(&piece.model).and_then(|Model { points, triangles }| {
                    let points: Vec<_> = points.iter().map(|&point| point * piece.scale.abs()).collect();
                    Grains::fill(&points, &triangles, RADIUS * piece.spacing * SPACING, BALL).map(Arc::new)
                });
                forms.extend(form.clone());
                form.is_some()
            });
        }
        Self {
            preferences,
            list,
            forms,
            solver: Solver::new(RULES),
            shapes: Shapes::default(),
            clock: Clock::default(),
            time_scale: 1.0,
            pace: Pace::default(),
            pieces: Vec::new(),
            causes: Causes::default(),
            pushes: Vec::new(),
        }
    }

    /// Something was hit. Its debris comes at the end of the frame.
    pub fn hit(&mut self, hit: Hit) {
        if self.preferences.is_on {
            self.causes.hits.push(hit);
        }
    }

    /// Something exploded. Without force, that is nothing to debris.
    pub fn explode(&mut self, explosion: Explosion) {
        if self.preferences.is_on && explosion.force > 0.0 {
            self.causes.explosions.push(explosion);
        }
    }

    /// Somebody fired a weapon.
    pub fn shoot(&mut self, shot: Shot) {
        if self.preferences.is_on && shot.shower(&self.list).is_some() {
            self.causes.shots.push(shot);
        }
    }

    /// Takes all debris away, as when a game is loaded or the player comes into another world.
    pub fn clear(&mut self) {
        self.solver.retain(|_| false);
        self.pieces.clear();
        self.causes = Causes::default();
        self.pushes.clear();
    }

    /// Lets a frame pass: some of what is there goes, the rest moves, and then new pieces come.
    pub fn frame(&mut self, moment: Moment<'_>) {
        /// What is longer counts as this.
        const LONGEST: f32 = 1.0 / 24.0;

        if !self.preferences.is_on {
            return;
        }
        let seconds = moment.seconds.min(LONGEST);
        if mem::replace(&mut self.time_scale, moment.time_scale) != moment.time_scale {
            self.clock.forget();
        }
        self.make_room(seconds, moment.player);
        self.advance(seconds, moment.surroundings);
        self.add_all(moment);
    }

    /// Says how many seconds a frame may spend on debris, instead of 2 milliseconds.
    pub fn limit_time(&mut self, seconds: f32) {
        self.pace.limit = seconds;
    }

    /// Says how many seconds the last [`frame`](Self::frame) took. If that is too much, fewer pieces can move at once.
    ///
    /// It is the only thing here that depends on the computer.
    pub fn took(&mut self, seconds: f32) {
        self.pace.learn(seconds, self.solver.moving_balls());
    }

    /// Everything that is to be seen, in the order of the list.
    pub fn instances(&self) -> Vec<Instances<'_>> {
        let mut all: Vec<_> =
            self.list.pieces.iter().map(|design| Instances { model: &design.model, places: Vec::new() }).collect();
        if self.preferences.is_shown {
            for piece in &self.pieces {
                all[piece.design].places.push(Transform {
                    rotation: Mat3::from_quat(piece.shown.rotation),
                    translation: piece.shown.position,
                    scale: self.list.pieces[piece.design].scale.abs(),
                });
            }
        }
        all.retain(|instances| !instances.places.is_empty());
        all
    }

    /// The pieces as the solver has them, each with its place in [`List::pieces`], the oldest first.
    pub fn states(&self) -> impl Iterator<Item = (PieceKey, usize, State)> {
        self.pieces.iter().filter_map(|piece| Some((piece.key, piece.design, self.solver.state(piece.key)?)))
    }

    /// What explosions will do to debris in the next step.
    pub fn pushes(&self) -> &[Push] {
        &self.pushes
    }

    /// The pieces that there are.
    pub fn list(&self) -> &List {
        &self.list
    }

    fn advance(&mut self, seconds: f32, surroundings: &dyn Surroundings) {
        let Tick { step, part } = self.clock.tick(seconds);
        if let Some(step) = step {
            let obstacles = self.shapes.obstacles(surroundings, &self.solver.surroundings(step));
            self.solver.step(step, &obstacles, &mem::take(&mut self.pushes));
            for piece in &mut self.pieces {
                // It goes on from where it is seen, so that it does not jump if steps begin to be longer than frames.
                piece.before = piece.shown;
                piece.now = pose(&self.solver, piece.key);
            }
        }
        for piece in &mut self.pieces {
            piece.shown = part.map_or(piece.now, |part| Pose {
                position: piece.before.position.lerp(piece.now.position, part),
                rotation: rotation::blend(piece.before.rotation, piece.now.rotation, part),
            });
        }
    }

    /// Takes away what is too old, too far away or too much. Of what is too much, the oldest goes first.
    fn make_room(&mut self, seconds: f32, player: Vec3) {
        /// Debris is never more than this part of the limit for long, so that there is room for new one.
        const FULL: f32 = 0.9;

        let (distance, most) = self.preferences.limits();
        let most = (most as f32 * FULL) as usize;
        let mut balls = self.balls();
        self.pieces.retain_mut(|piece| {
            let stays = balls <= most && {
                piece.seconds_left -= seconds;
                piece.seconds_left > 0.0 && piece.shown.position.distance_squared(player) <= distance * distance
            };
            if !stays {
                balls -= piece.balls;
            }
            stays
        });
        self.slow_down();
        let pieces = &self.pieces;
        self.solver.retain(|key| pieces.binary_search_by_key(&key, |piece| piece.key).is_ok());
    }

    /// If the processor cannot move all pieces in time, the oldest ones that lie on something stop, and then the oldest
    /// that fly go.
    fn slow_down(&mut self) {
        let (solver, most) = (&mut self.solver, self.pace.most());
        let mut moving = solver.moving_balls();
        for piece in &self.pieces {
            let is_awake = solver.state(piece.key).is_some_and(|state| state.is_awake);
            if moving > most && is_awake && solver.lay_to_rest(piece.key) {
                moving -= piece.balls;
            }
        }
        self.pieces.retain(|piece| {
            let is_awake = solver.state(piece.key).is_some_and(|state| state.is_awake);
            let goes = moving > most && is_awake;
            if goes {
                moving -= piece.balls;
            }
            !goes
        });
    }

    fn add_all(&mut self, moment: Moment<'_>) {
        let Moment { player, look, random, .. } = moment;
        let Causes { hits, explosions, shots } = mem::take(&mut self.causes);
        for hit in hits {
            for _ in 0..hit.count {
                // What has no place among the pieces has none later in this frame.
                if let Some(start) = hit.start(&self.list, random, look)
                    && !self.add(start, player, random)
                {
                    break;
                }
            }
        }
        for explosion in explosions {
            self.add_explosion(&explosion, player, random);
        }
        for shot in shots {
            let Some(shower) = shot.shower(&self.list).cloned() else { continue };
            for _ in 0..random.integer_between(shower.count[0], shower.count[1]) {
                if let Some(start) = shot.start(&shower, &self.list, random)
                    && !self.add(start, player, random)
                {
                    break;
                }
            }
        }
    }

    fn add_explosion(&mut self, explosion: &Explosion, player: Vec3, random: &mut Random) {
        let Some(blast) = self.list.blast(&explosion.weapon) else { return };
        self.pushes.push(Push {
            center: explosion.place,
            radius: explosion.radius * blast.radius,
            speeds: blast.strengths.map(|strength| explosion.force * strength),
            lift: explosion.lift * blast.lift,
        });
        for _ in 0..random.integer_between(blast.count[0], blast.count[1]) {
            if let Some(design) = self.list.any(Kind::Explosion, 1.0, random) {
                let start = Start { design, place: explosion.place, velocity: Vec3::ZERO };
                self.add(start, player, random);
            }
        }
    }

    /// Adds a piece, if it is not too far away and there is room for it.
    fn add(&mut self, start: Start, player: Vec3, random: &mut Random) -> bool {
        let (distance, most) = self.preferences.limits();
        let Some(form) = self.forms.get(start.design) else { return false };
        let balls = form.count();
        let is_near = start.place.distance_squared(player) <= distance * distance;
        if !is_near || self.balls() + balls >= most || self.solver.moving_balls() + balls > self.pace.most() {
            return false;
        }
        let (rotation, spin) = source::any_motion(random);
        let pose = Pose { position: start.place, rotation };
        // It turns around the origin of its model, which need not be its center.
        let linear = start.velocity + spin.cross(rotation * form.center());
        let key = self.solver.add(form, pose, Velocity { linear, angular: spin });
        let seconds_left = self.list.pieces[start.design].lifetime;
        self.pieces.push(Piece {
            key,
            design: start.design,
            balls,
            seconds_left,
            before: pose,
            now: pose,
            shown: pose,
        });
        true
    }

    fn balls(&self) -> usize {
        self.pieces.iter().map(|piece| piece.balls).sum()
    }
}

/// Where a piece is that the solver has.
fn pose(solver: &Solver, key: PieceKey) -> Pose {
    solver.state(key).map(|state| state.pose).unwrap_or_default()
}
