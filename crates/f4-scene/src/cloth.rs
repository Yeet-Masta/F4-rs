//! Hair and clothes of actors, which hang on their bones and fall.
//!
//! [`Garment::read`] gives what a mesh has. Its [fabrics](Garment::fabrics) fall one by one, each of them as a [`Worn`].
//! That hangs bones of its own on those of the body, and moves them in each [frame](Worn::frame). The meshes of hair and
//! clothes hang on these bones like on all others, so nothing else is needed to show them. No file of the game lets cloth
//! move the corners of a mesh itself.

mod bones;
mod fields;
mod read;

use std::sync::Arc;

use f4_animation::Skeleton;
use f4_core::{maths::Transform, name::Name, settings};
use f4_physics::cloth::{Cloth, Fabric, Mode, Operator};
use glam::{Affine3A, Vec3};

use self::bones::{Bones, pose};
pub use self::read::Garment;

settings! {
    /// What is too much for cloth.
    pub struct Limits {
        /// How far the topmost bone can go in a frame, in units. Beyond that, the cloth is taken along at once.
        longest_way: f32 = Ini("fMaxRootDistanceBeforeTeleport:Cloth", 100.0),
        /// How far it can turn in a frame, in radians.
        largest_turn: f32 = Ini("fMaxRootAngleBeforeTeleport:Cloth", 1.570_796_4),
        /// How fast a bone can be before the cloth is as stiff as usual in slow motion, too, in meters in a second.
        fastest_bone: f32 = Ini("fMaxBoneSpeedBeforeDefaultStiffness", 50.0),
        /// Whether cloth can just follow the bones when somebody is far away.
        can_follow: bool = Ini("bAnimClothLOD:Cloth", true),
        /// How many steps cloth gets at once that is to hang still at first.
        steps_to_settle: u32 = Ini("uNumSimSettleSteps:Cloth", 10),
    }
}

/// Where somebody is who wears cloth.
#[derive(Clone, Copy, Debug)]
pub struct Body<'a> {
    /// The place of them as a whole.
    pub place: Transform,
    /// The places of their bones in the world, by the numbers that these have in the skeleton of the [`Garment`]. Bones
    /// that the body does not have are missing.
    pub bones: &'a [Option<Transform>],
}

/// How the time of a frame is cut into steps of the same length, which do not quite end with it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// The time since the last step, at the end of the frame before and at the end of this one.
    pub rest: [f32; 2],
    /// How long the frame is, in seconds.
    pub length: f32,
    /// How long a step is, in seconds.
    pub step: f32,
    /// How many steps there are.
    pub steps: u32,
    /// How many times slower than usual time passes. It is less than 1 if time passes faster.
    pub slowdown: f32,
}

/// A fabric that somebody wears.
#[derive(Clone, Debug)]
pub struct Worn {
    cloth: Cloth,
    bones: Bones,
    /// What it should do.
    wanted: Mode,
    fall: Fall,
    /// Whether it is to hang still when it is seen first, like the hair of the player.
    pub settles: bool,
}

/// How far a cloth that follows the bones is on its way to fall. It needs two steps to learn how fast the bones are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fall {
    /// It was just put on.
    New,
    /// It follows.
    Ready,
    /// It stood still for a step.
    Stopped,
}

impl Body<'_> {
    fn bone(&self, bone: usize) -> Option<Transform> {
        *self.bones.get(bone)?
    }
}

impl Worn {
    /// Puts a part of a garment on somebody.
    pub fn new(fabric: Arc<Fabric>, skeleton: Arc<Skeleton>, body: &Body) -> Self {
        let bones = Bones::new(skeleton, &fabric, body);
        let mut cloth = Cloth::new(fabric, &pose(&body.place));
        cloth.set_mode(Mode::Following);
        Self { cloth, bones, wanted: Mode::Falling, fall: Fall::New, settles: false }
    }

    /// The cloth itself.
    pub fn cloth(&self) -> &Cloth {
        &self.cloth
    }

    /// Lets it fall, or only follow the bones, which is enough for somebody far away.
    pub fn set_mode(&mut self, mode: Mode) {
        self.wanted = mode;
    }

    /// Says that it was not seen for a while, so that it does not matter how the bones moved until now.
    pub fn restart(&mut self) {
        self.cloth.set_mode(Mode::Following);
        self.bones.forget();
        self.fall = Fall::New;
    }

    /// Says how large bones of the body are, by name. What hangs on them is stretched in the same way.
    pub fn set_sizes(&mut self, size: impl Fn(Name) -> Option<Vec3>) {
        self.bones.set_sizes(size);
    }

    /// Takes it along to where a bone of the body is, as if it had always been there. The game does this with hair and the
    /// bone `head_skin`, after it has made a new head.
    pub fn follow(&mut self, body: &Body, bone: Name) {
        self.bones.follow(&mut self.cloth, body, bone);
    }

    /// The bones that it moves, by their numbers in the skeleton of the [`Garment`], with their places in the world.
    pub fn moved_bones(&self) -> impl Iterator<Item = (usize, Transform)> {
        self.bones.moved()
    }

    /// Lets its bones go along with the body, without any time for the cloth.
    pub fn hang(&mut self, body: &Body) {
        self.bones.hang(body);
    }

    /// Lets a frame go by. `body` is where it is at the end of that.
    ///
    /// `run` does what the [operators](Operator) say. It gets the time of a step, and matrices for all bones of the
    /// skeleton.
    pub fn frame(
        &mut self,
        body: &Body,
        frame: &Frame,
        limits: &Limits,
        mut run: impl FnMut(&Operator, &mut Cloth, &mut [Affine3A], f32),
    ) {
        self.cloth.slowdown = frame.slowdown.max(1.0);
        self.bones.recenter(&mut self.cloth, body);
        self.bones.begin_frame(*frame);
        let seconds = frame.step * frame.slowdown;
        for _ in 0..frame.steps {
            let mut steps = 1;
            if self.settles && self.wanted == Mode::Falling && self.fall != Fall::Ready && self.bones.is_new() {
                steps = limits.steps_to_settle;
                let length = steps as f32 * frame.step;
                self.bones.begin_frame(Frame { rest: [0.0; 2], length, steps, ..*frame });
            }
            for _ in 0..steps {
                self.step(body, limits, seconds, &mut run);
            }
        }
    }

    fn step(
        &mut self,
        body: &Body,
        limits: &Limits,
        seconds: f32,
        run: &mut impl FnMut(&Operator, &mut Cloth, &mut [Affine3A], f32),
    ) {
        if !limits.can_follow {
            self.cloth.set_mode(Mode::Falling);
        }
        let starts_to_fall = limits.can_follow && self.cloth.fabric().following.is_some() && self.change_mode();
        self.bones.begin_step(&mut self.cloth, body, limits, starts_to_fall);
        self.cloth
            .step(&mut self.bones.matrices, seconds, |operator, cloth, bones| run(operator, cloth, bones, seconds));
        if self.cloth.is_finite() {
            self.bones.end_step(body);
        } else {
            // It was torn to pieces, and follows the bones from now on.
            self.wanted = Mode::Following;
        }
    }

    /// Does what it should, or comes nearer to that. Says whether it starts to fall.
    fn change_mode(&mut self) -> bool {
        match (self.wanted, self.cloth.mode()) {
            (Mode::Falling, Mode::Falling) => false,
            (Mode::Following, mode) => {
                if mode == Mode::Falling {
                    self.cloth.set_mode(Mode::Following);
                    self.bones.forget();
                }
                self.fall = Fall::Ready;
                false
            }
            (Mode::Falling, Mode::Following) => {
                let fall = self.fall;
                self.fall = match fall {
                    Fall::Ready => Fall::Stopped,
                    Fall::New | Fall::Stopped => Fall::Ready,
                };
                match fall {
                    Fall::New => {}
                    Fall::Ready => self.cloth.stop(&self.bones.matrices),
                    Fall::Stopped => self.cloth.let_go(&self.bones.matrices),
                }
                fall == Fall::Stopped
            }
        }
    }
}
