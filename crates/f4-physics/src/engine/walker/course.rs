//! How somebody gets on: whether they stand, jump, fall, climb, swim or hover, and what velocity comes of that.
//!
//! In each step, [`Course::advance`] looks at what is [under](Course::ground) somebody and what they
//! [want](Course::wanted), changes their [stance](Course::stance) if it has to, and works out
//! [how fast they go](Course::velocity). It does not move anybody: that is what walkers are for.

use glam::{Vec3, Vec3Swizzles};

use super::{
    Ground,
    steering::{Approach, Wanted},
};
use crate::{METER, character::Stance};

/// What somebody wants and does. Lengths are in meters.
#[derive(Clone, Debug, PartialEq)]
pub struct Course {
    /// How they stand or move.
    pub stance: Stance,
    /// How they want to stand or move from now on. Each stance decides whether it lets them.
    pub wanted: Option<Stance>,
    /// Where they look, along the ground.
    pub facing: Vec3,
    /// How they want to move, seen from themselves: to the right, forward and up.
    pub wish: Vec3,
    /// How they move, in the world. A step changes it.
    pub velocity: Vec3,
    /// How their body really moved before the step.
    pub moved: Vec3,
    /// Where their feet are.
    pub feet: Vec3,
    /// How much room they leave below their feet. Real bodies leave none.
    pub gap: f32,
    /// How tall they are.
    pub height: f32,
    /// What is under them.
    pub ground: Ground,
    /// The direction away from everything together that carries them.
    pub normal: Vec3,
    /// What they touch.
    pub footing: Contact,
    /// Whether they are on the way up from a jump.
    pub is_rising: bool,
    /// Whether they came down in this step.
    pub has_landed: bool,
    /// Whether they stand on nothing, as they were stuck in the air. It is where that began.
    pub rests_in_air: Option<Vec3>,
    /// What pushes them on top of their own wish.
    pub push: Option<Push>,
    /// How high they want to jump.
    pub jump_height: f32,
    /// How they fall.
    pub fall: Fall,
    /// What water there is.
    pub water: Water,
    /// What they can do.
    pub skills: Skills,
}

/// What somebody touches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contact {
    /// Whether something carries them.
    pub is_supported: bool,
    /// Whether something is under them that could carry them, also if it is too steep.
    pub touches_ground: bool,
    /// Whether they can push themselves off.
    pub can_jump: bool,
    /// Whether the ground below them is too steep to stand on, so that they can jump without touching it.
    pub is_above_slope: bool,
}

/// A push that lasts for some time, as from an explosion or somebody who runs into them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Push {
    /// How much velocity it adds for each second that is left.
    pub velocity: Vec3,
    /// How long it goes on, in seconds.
    pub seconds: f32,
}

/// How somebody falls.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fall {
    /// The highest point since they left the ground, in meters. 0 is none, as in the original.
    pub start: f32,
    /// How long they have been falling, in seconds.
    pub seconds: f32,
}

/// The water around somebody.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Water {
    /// How high its surface is, in meters. It is [`f32::MIN`] where there is none.
    pub height: f32,
    /// Which part of them is above it. Half and more is for those who swim on the surface. Who hovers stays this many units
    /// of the game above it.
    pub float_height: f32,
    /// Whether their shoulders are under it.
    pub covers_shoulders: bool,
}

impl Default for Water {
    fn default() -> Self {
        Self { height: f32::MIN, float_height: 0.0, covers_shoulders: false }
    }
}

/// What somebody can do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skills {
    /// How well they can steer in the air. 0 is not at all.
    pub acrobatics: f32,
    /// How strong gravity is for them.
    pub gravity: f32,
    /// The cosine of the steepest slope that they can stand on.
    pub steepest: f32,
    /// Whether an animation or a ragdoll leads them, so that they follow it also up and down.
    pub follows: Following,
    /// Whether gravity does nothing while they stand.
    pub ignores_gravity_on_ground: bool,
    /// Whether they stop to hover when they come to the ground.
    pub lands: bool,
    /// Whether they swim on the surface and never sink.
    pub swims_at_surface: bool,
}

/// What leads somebody instead of their own wish.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Following {
    /// Nothing.
    #[default]
    Nothing,
    /// Their bones, which an animation moves.
    Bones,
    /// Their ragdoll.
    Ragdoll,
}

impl Default for Skills {
    /// An ordinary person. The game's steepest slope for feet has 47 degrees.
    fn default() -> Self {
        Self {
            acrobatics: 0.0,
            gravity: 1.0,
            steepest: 47.0_f32.to_radians().cos(),
            follows: Following::Nothing,
            ignores_gravity_on_ground: false,
            lands: false,
            swims_at_surface: false,
        }
    }
}

/// Something below somebody that does not carry them yet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Below {
    /// Which part of the way was before it.
    pub fraction: f32,
    /// The direction away from it.
    pub normal: Vec3,
    /// Whether only the game moves it. Nobody waits for that to carry them.
    pub is_moved: bool,
}

/// What [`Course::advance`] has to know of the world.
pub struct Scene<'a> {
    /// How long the step is, in seconds.
    pub seconds: f32,
    /// How much faster everything falls after a second, in meters a second.
    pub gravity: Vec3,
    /// What is first met between two points, in meters.
    pub look: &'a dyn Fn(Vec3, Vec3) -> Option<Below>,
}

/// What came of a step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    /// From which stance to which one they changed, in this order. Both can be the same.
    pub changes: Vec<[Stance; 2]>,
    /// Whether they hang on an edge in the air, so that they may go up higher steps for a while.
    pub needs_higher_steps: bool,
}

impl Course {
    /// Somebody who stands still and looks to the north.
    pub fn new(skills: Skills) -> Self {
        Self {
            stance: Stance::Ground,
            wanted: None,
            facing: Vec3::Y,
            wish: Vec3::ZERO,
            velocity: Vec3::ZERO,
            moved: Vec3::ZERO,
            feet: Vec3::ZERO,
            gap: 0.0,
            height: 0.0,
            ground: Ground::default(),
            normal: Vec3::ZERO,
            footing: Contact::default(),
            is_rising: false,
            has_landed: false,
            rests_in_air: None,
            push: None,
            jump_height: 0.0,
            fall: Fall::default(),
            water: Water::default(),
            skills,
        }
    }

    /// How far they have fallen, in meters.
    pub fn fallen(&self) -> f32 {
        if self.fall.start == 0.0 { 0.0 } else { (self.fall.start - self.feet.z).max(0.0) }
    }

    /// Lets a step pass.
    pub fn advance(&mut self, scene: &Scene) -> Progress {
        let mut progress = Progress::default();
        self.go_on(scene, &mut progress);
        progress
    }

    fn go_on(&mut self, scene: &Scene, progress: &mut Progress) {
        match self.stance {
            Stance::Ground => self.walk(scene, progress),
            Stance::Jump => self.jump(scene, progress),
            Stance::Air => self.fall(scene, progress),
            Stance::Climb => self.climb(progress),
            // Who flies is put where they want to be, and needs no velocity.
            Stance::Fly => {}
            Stance::Swim => self.swim(scene, progress),
            Stance::Hover => self.hover(progress),
        }
    }

    /// Adds a push if it is stronger than the one that they have. `way` is how far it moves them in all, in meters.
    pub fn nudge(&mut self, way: Vec3, seconds: f32) {
        if seconds <= 0.0 {
            return;
        }
        let velocity = way / seconds;
        if velocity.length_squared() > self.push.map_or(0.0, |push| push.velocity.length_squared()) {
            self.push = Some(Push { velocity, seconds });
        }
    }

    /// Lets the time of a push go by.
    pub fn wear_off(&mut self, seconds: f32) {
        if let Some(push) = &mut self.push {
            push.seconds -= seconds;
            if push.seconds <= 0.0 {
                self.push = None;
            }
        }
    }

    /// Takes the stance that they want.
    fn change(&mut self, progress: &mut Progress) {
        if let Some(wanted) = self.wanted.take() {
            progress.changes.push([self.stance, wanted]);
            self.stance = wanted;
        }
    }

    /// Gets closer to the velocity that they want. `wish` is to the right, forward and up.
    fn approach(&mut self, wish: Vec3, ground: Vec3, ground_velocity: Vec3, gain: f32, most_change: f32) {
        // Havok's characters look backward, seen from those of the game.
        let approach = Approach {
            forward: -self.facing,
            up: Vec3::Z,
            ground,
            ground_velocity,
            velocity: self.velocity,
            wish: Wanted::Along(Vec3::new(wish.y, wish.x, wish.z)),
            gain,
            most_change,
        };
        self.velocity = approach.velocity().unwrap_or(self.velocity);
    }

    fn is_led(&self) -> bool {
        self.skills.follows != Following::Nothing
    }

    fn add_push(&mut self) {
        if let Some(push) = self.push
            && !self.is_led()
        {
            self.velocity += push.velocity * push.seconds;
        }
    }

    fn support(&self) -> Vec3 {
        if self.footing.is_supported { self.normal } else { Vec3::Z }
    }

    fn walk(&mut self, scene: &Scene, progress: &mut Progress) {
        const MOST_CHANGE: f32 = 500.0;
        /// So far somebody can go on nothing after they were stuck in the air, in meters.
        const WAY_ON_NOTHING: f32 = 64.0 / METER;

        let mut ground_velocity = self.ground.velocity;
        let mut gravity = if self.skills.ignores_gravity_on_ground { Vec3::ZERO } else { scene.gravity };
        let stays = matches!(self.wanted, None | Some(Stance::Ground | Stance::Jump));
        if !self.footing.is_supported && self.rests_in_air.is_none() && stays {
            let Some(below) = self.look_below(scene).filter(|below| !below.is_moved) else {
                self.leave_ground(scene, progress);
                return;
            };
            gravity *= self.pull_to(&below, gravity.z, scene.seconds);
            self.footing.is_above_slope |= below.normal.z < self.skills.steepest;
            ground_velocity = Vec3::ZERO;
        }
        if let Some(start) = self.rests_in_air
            && (self.feet.distance(start) > WAY_ON_NOTHING || self.wanted.is_some())
        {
            self.rests_in_air = None;
        }

        let follows_bones = self.skills.follows == Following::Bones;
        let wish = if follows_bones { self.wish } else { self.wish.with_z(0.0) };
        let rise = self.velocity.z;
        self.approach(wish, self.normal, ground_velocity, 1.0, MOST_CHANGE);
        if !follows_bones && !self.footing.is_supported {
            self.velocity.z = rise;
            self.velocity += gravity * scene.seconds;
        }
        self.add_push();
        let Ground { gap, normal, velocity: ground_velocity, .. } = self.ground;
        if gap > 0.0 {
            self.velocity += normal * (gravity.dot(normal) * scene.seconds);
        }
        self.velocity = self.keep_pace_uphill(self.velocity - ground_velocity) + ground_velocity;

        let falls_back = self.wanted == Some(Stance::Jump) && !self.footing.can_jump;
        self.change(progress);
        if falls_back {
            self.wanted = Some(Stance::Ground);
            self.change(progress);
        }
    }

    /// Looks for ground below them.
    fn look_below(&self, scene: &Scene) -> Option<Below> {
        let start = self.feet + Vec3::Z * self.gap;
        (scene.look)(start, start - Vec3::Z * Self::DEPTH)
    }

    /// How far somebody looks for ground, in meters: `fUnsupportCastLength`.
    const DEPTH: f32 = 1.0;

    /// How much stronger gravity has to be so that they reach the ground below them in this step. There is a limit.
    fn pull_to(&self, below: &Below, gravity: f32, seconds: f32) -> f32 {
        /// `fUnsupportedGravMult`
        const STRONGEST: f32 = 4.0;

        // The way that was looked along is a little shorter than this. The original has it so.
        let distance = below.fraction * (self.gap + Self::DEPTH);
        if distance < 0.0 || seconds <= 0.0 || gravity == 0.0 {
            return STRONGEST;
        }
        let needed = -(distance / (seconds * seconds)) / gravity;
        if STRONGEST >= needed { needed } else { STRONGEST }
    }

    /// Goes over an edge.
    fn leave_ground(&mut self, scene: &Scene, progress: &mut Progress) {
        self.velocity.z = 0.0;
        self.fall.start = self.feet.z + self.gap;
        self.wanted = Some(Stance::Air);
        self.change(progress);
        self.go_on(scene, progress);
    }

    /// Who goes up a slope goes as fast along the map as on even ground.
    fn keep_pace_uphill(&self, velocity: Vec3) -> Vec3 {
        /// Who rises more slowly does not go uphill, in meters a second.
        const RISES: f32 = 0.001;

        let slope = self.normal.z;
        if velocity.z <= RISES || slope.abs() <= f32::EPSILON {
            return velocity;
        }
        let across = self.normal.cross(velocity.normalize_or_zero());
        across.cross(Vec3::Z) * (velocity.length() / slope)
    }

    fn jump(&mut self, scene: &Scene, progress: &mut Progress) {
        if matches!(self.wanted, Some(Stance::Ground | Stance::Climb)) {
            self.change(progress);
            return;
        }
        self.is_rising = true;
        let pull = scene.gravity * self.skills.gravity;
        let speed = (2.0 * pull.length() * self.jump_height.abs()).sqrt();
        self.velocity = self.moved.with_z(0.0) - pull.normalize_or_zero() * speed;
        self.fall.start = self.feet.z;
        self.wanted = Some(Stance::Air);
        self.change(progress);
        self.footing.is_supported = false;
        self.go_on(scene, progress);
    }

    fn fall(&mut self, scene: &Scene, progress: &mut Progress) {
        /// `fInAirFallingCharGravityMult`: who falls gets faster more quickly than who rises gets slower.
        const ON_THE_WAY_DOWN: f32 = 1.85;

        if self.footing.is_supported {
            self.has_landed = true;
            self.wanted = Some(Stance::Ground);
        }
        self.notice_being_stuck(progress);
        match self.wanted {
            None => {}
            Some(Stance::Jump) => self.wanted = None,
            Some(_) => {
                self.fall.seconds = 0.0;
                self.change(progress);
                if self.stance == Stance::Ground {
                    self.go_on(scene, progress);
                }
                return;
            }
        }
        if self.skills.acrobatics > 0.0 {
            self.steer_in_air();
        }
        let strength = if self.feet.z > self.fall.start {
            self.fall.start = self.feet.z;
            1.0
        } else {
            ON_THE_WAY_DOWN
        };
        self.velocity += scene.gravity * (strength * self.skills.gravity * scene.seconds);
        self.fall.seconds += scene.seconds;
    }

    /// Somebody can hang between things without falling. First they get over higher edges, and then they stand in the air.
    fn notice_being_stuck(&mut self, progress: &mut Progress) {
        /// Who falls more slowly than this hangs somewhere, in meters a second.
        const SLOW: f32 = 8.0 / METER;
        /// Who did not fall farther than this does not fall at all, in meters.
        const NOTHING: f32 = 0.1 / METER;
        /// How long it takes until somebody notices each, in seconds.
        const TIME_TO_STEP: f32 = 2.0;
        const TIME_TO_STAND: f32 = 1.0;

        if self.wanted.is_some() {
            return;
        }
        let Fall { seconds, .. } = self.fall;
        progress.needs_higher_steps |=
            seconds > TIME_TO_STEP && self.footing.touches_ground && self.fallen() / seconds < SLOW;
        if seconds > TIME_TO_STAND && self.fallen() < NOTHING {
            self.wanted = Some(Stance::Ground);
            self.rests_in_air = Some(self.feet);
        }
    }

    /// Who is good at it can change where they fall, but not how fast.
    fn steer_in_air(&mut self) {
        const MOST_CHANGE: f32 = 2000.0;
        /// `fJumpMoveMult`. What `fJumpMoveBase` adds is 0.
        const PART: f32 = 0.3;

        let right = self.facing.cross(Vec3::Z);
        let mut wish = self.wish.with_z(0.0);
        // The original adds both directions to see whether a wall points to a side. So one that points exactly to the
        // south-east or the north-west does not count.
        if self.footing.touches_ground && self.normal.x + self.normal.y != 0.0 {
            // They can only go along what they touch.
            let along = self.normal.with_z(0.0).normalize_or_zero().cross(Vec3::Z).normalize_or_zero();
            let way = along * (self.facing * wish.y + right * wish.x).dot(along);
            wish = Vec3::new(way.dot(right), way.dot(self.facing), 0.0);
        }
        let gain = if self.is_led() { 1.0 } else { PART * self.skills.acrobatics };
        let rise = self.velocity.z;
        self.approach(wish, Vec3::Z, self.ground.velocity, gain, MOST_CHANGE);
        self.velocity.z = rise;
    }

    /// On a ladder, forward is up.
    fn climb(&mut self, progress: &mut Progress) {
        if self.wanted.is_some() {
            self.change(progress);
            return;
        }
        self.footing.can_jump = true;
        self.velocity = Vec3::Z * self.wish.y;
    }

    fn swim(&mut self, scene: &Scene, progress: &mut Progress) {
        const MOST_CHANGE: f32 = 100.0;

        self.approach(self.wish, self.support(), self.ground.velocity, 1.0, MOST_CHANGE);
        let pull = scene.gravity * (self.skills.gravity * scene.seconds);
        if self.water.float_height < 0.5 {
            self.dive(pull, progress);
        } else {
            self.stay_at_surface(pull, progress);
        }
        self.add_push();
        if matches!(self.wanted, Some(Stance::Ground | Stance::Air)) {
            self.change(progress);
        }
    }

    /// Swims under water. Whoever is deep enough is lifted.
    fn dive(&mut self, pull: Vec3, progress: &mut Progress) {
        /// One can jump out of the water if the surface is nearer, in meters.
        const NEAR_SURFACE: f32 = 5.0;
        /// How far below the surface nothing lifts them any more, in meters.
        const LIFTED: f32 = 10.0 / METER;

        self.footing.can_jump |= self.feet.z > self.water.height - NEAR_SURFACE;
        if self.wanted == Some(Stance::Jump) && self.footing.can_jump {
            self.change(progress);
        } else if self.feet.z < self.water.height - LIFTED {
            self.velocity -= pull;
        }
    }

    /// Swims with a part above the water.
    fn stay_at_surface(&mut self, pull: Vec3, progress: &mut Progress) {
        /// Who is this far above the water can jump, in meters.
        const OUT_OF_WATER: f32 = 0.1;

        let wants_to_jump = self.wanted == Some(Stance::Jump);
        if !self.water.covers_shoulders {
            self.footing.can_jump = true;
            if wants_to_jump {
                self.change(progress);
            } else {
                self.velocity.z = self.velocity.z.min(0.0);
                self.velocity += pull;
            }
        } else if self.skills.swims_at_surface && self.velocity.z < 0.0 {
            self.velocity.z = 0.0;
        } else if self.skills.gravity != 1.0 && !self.footing.is_supported && !self.footing.touches_ground {
            self.velocity += pull;
        } else if wants_to_jump && self.surface_height() - self.water.height >= OUT_OF_WATER {
            self.footing.can_jump = true;
            self.change(progress);
        }
    }

    /// How high the part of them is that should be at the surface, in meters.
    fn surface_height(&self) -> f32 {
        self.feet.z + self.height * 0.5 * self.water.float_height
    }

    fn hover(&mut self, progress: &mut Progress) {
        const MOST_CHANGE: f32 = 100_000.0;

        if self.skills.lands && self.footing.is_supported {
            self.has_landed = true;
            self.fall.seconds = 0.0;
            self.wanted = Some(Stance::Ground);
            self.change(progress);
            return;
        }
        self.approach(self.wish, self.support(), self.ground.velocity, 1.0, MOST_CHANGE);
        self.add_push();
        self.change(progress);
        if self.water.height * METER > f32::MIN {
            let missing = self.water.height * METER + self.water.float_height - self.feet.z * METER;
            if missing > 0.0 {
                let rise = self.moved.z.max(0.0) + missing / METER;
                self.moved = self.moved.xy().extend(rise);
            }
        }
    }
}
