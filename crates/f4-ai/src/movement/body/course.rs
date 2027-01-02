//! How somebody moves, and one frame of it.
//!
//! [`Course`] is what others see of somebody's movement. [`advance`] lets a frame pass: who steers them says how they
//! go, and then either their body goes there or, if animations move them, what was steered is kept for the animation.
//! [`Drive`] says which of the two it is.

use f4_core::maths::is_position;
use f4_navigation::walk::{
    Motion,
    angles::{self, elevation_between, heading_between},
};
use glam::Vec3;

use super::{
    angles::{LookLimits, Looker, Poise, full_turn, limit_roll},
    is_airborne,
    place::way_in_world,
};
use crate::life::Flight;

/// How somebody moves now. All angles are seen from their body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Course {
    /// How fast, in game units per second.
    pub speed: f32,
    /// In which direction: `x` is down, `y` leans, `z` is to the right.
    pub direction: Vec3,
    /// How fast they turn around each axis, in radians per second.
    pub turn: Vec3,
}

/// What the course of somebody has beside where they go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Traveler {
    /// Whether they fly.
    pub flight: Flight,
    /// Whether somebody rides on them.
    pub is_ridden: bool,
    /// Whether their race floats.
    pub floats: bool,
}

impl Course {
    /// How fast they go by themselves. Who rides does not: see the mount.
    pub fn own_speed(&self, rides: bool) -> f32 {
        if rides { 0.0 } else { self.speed }
    }

    /// Takes over how they were steered. Only those in the air, and mounts, go up and down by themselves.
    fn follow(&mut self, steered: &Steered, traveler: &Traveler) {
        let Motion { direction, speed } = steered.motion;
        let is_airborne = is_airborne(traveler.flight);
        self.speed = speed;
        self.direction.z = direction.z;
        if traveler.is_ridden || is_airborne {
            self.direction.x = direction.x;
            self.turn.x = steered.turn.x;
        }
        if is_airborne {
            self.turn.y = steered.turn.y;
        }
        self.direction.y = direction.y;
        self.turn.z = steered.turn.z;
    }

    /// Works it out from how far somebody was `moved` and `turned`, seen from their body. Nothing changes if hardly
    /// any time passed.
    pub fn follow_way(&mut self, moved: Vec3, turned: Vec3, seconds: f32, traveler: &Traveler) {
        /// Who was moved less far stands.
        const LEAST: f32 = 1e-6;

        if seconds <= f32::EPSILON {
            return;
        }
        let per_second = 1.0 / seconds;
        let [moved, turned] = [moved, turned].map(or_zero);
        let length = moved.length();
        let length = if length > LEAST { length } else { 0.0 };
        let way = f4_core::maths::direction(moved);
        self.speed = length * per_second;
        if self.speed > 0.0 {
            self.direction.z = heading_between(Vec3::Y, way);
        }

        let is_airborne = is_airborne(traveler.flight);
        if !traveler.is_ridden || is_airborne || traveler.floats {
            self.direction.x = elevation_between(way, Vec3::Y);
            self.turn.x = turned.x * per_second;
            if is_airborne {
                self.turn.y = turned.y * per_second;
            }
        }
        self.direction.y = 0.0;
        self.turn.z = turned.z * per_second;
    }
}

/// What can be used of numbers that something else worked out.
fn or_zero(vector: Vec3) -> Vec3 {
    if is_position(vector) { vector } else { Vec3::ZERO }
}

/// How somebody is steered in a frame, seen from their body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steered {
    /// Where they go, and how fast.
    pub motion: Motion,
    /// How fast they turn, in radians per second.
    pub turn: Vec3,
    /// What corrects the way of an animation, in game units per second.
    pub correction: Vec3,
    /// What corrects its turn, in radians per second.
    pub turn_correction: Vec3,
}

/// What [`advance`] has to know and do elsewhere.
pub trait Body {
    /// Who steers them says how they go in this frame.
    fn steer(&mut self, course: &Course, seconds: f32) -> Steered;

    /// Changes the speed of somebody who is about to use furniture, so that they get there in step.
    fn fit_speed_to_furniture(&mut self, speed: f32) -> f32;

    /// Tells animations how fast they have to walk.
    fn animate_at(&mut self, speed: f32);

    /// Changes how far they are moved and turned: see [`Influence`], and for the player also the recoil of weapons and
    /// help with aiming.
    fn influence(&mut self, moved: &mut Vec3, turned: &mut Vec3, seconds: f32);
}

/// Somebody at the beginning of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// How long it is.
    pub seconds: f32,
    /// How far something throws them, if they are knocked down.
    pub thrown: Option<Vec3>,
    /// Whether they sit on a mount, which then goes for them.
    pub sits_on_mount: bool,
    /// Whether they have animations.
    pub has_animations: bool,
    /// The speed of the animation, if that is what counts. It is for somebody of the usual size.
    pub animation_speed: Option<f32>,
    /// How large they are, where 1 is usual.
    pub scale: f32,
    /// Whether animations move them. See [`Drive`].
    pub follows_animation: bool,
    /// How they get along.
    pub traveler: Traveler,
}

/// What happens to the body at the end of [`advance`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Passed {
    /// It goes and turns this far, seen from itself.
    Goes {
        /// How far it goes.
        moved: Vec3,
        /// How far it turns.
        turned: Vec3,
    },
    /// Something throws it this far, seen from itself. What animations got from steering does not count any more.
    Thrown(Vec3),
    /// An animation moves it, and gets what was steered. Nothing if that stays as it was.
    Animated(Option<Steered>),
}

/// Lets a frame pass.
pub fn advance(course: &mut Course, frame: &Frame, body: &mut impl Body) -> Passed {
    let seconds = frame.seconds;
    if let Some(moved) = frame.thrown {
        if !frame.follows_animation {
            return Passed::Thrown(moved);
        }
        course.follow_way(moved, Vec3::ZERO, seconds, &frame.traveler);
        return Passed::Animated(Some(Steered::default()));
    }
    if frame.sits_on_mount {
        return if frame.follows_animation {
            Passed::Animated(None)
        } else {
            Passed::Goes { moved: Vec3::ZERO, turned: Vec3::ZERO }
        };
    }

    let steered = if frame.has_animations { steer(course, frame, body) } else { Steered::default() };
    if frame.follows_animation {
        return Passed::Animated(Some(steered));
    }
    let speed = body.fit_speed_to_furniture(steered.motion.speed);
    let mut moved = angles::direction(steered.motion.direction) * distance(speed, seconds);
    let mut turned = steered.turn * seconds;
    body.animate_at(speed);
    body.influence(&mut moved, &mut turned, seconds);
    Passed::Goes { moved: moved + steered.correction * seconds, turned: turned + steered.turn_correction * seconds }
}

fn steer(course: &mut Course, frame: &Frame, body: &mut impl Body) -> Steered {
    if let Some(speed) = frame.animation_speed {
        course.speed = speed * frame.scale;
    }
    let mut steered = body.steer(course, frame.seconds);
    steered.motion.direction = or_zero(steered.motion.direction);
    steered.turn = or_zero(steered.turn);
    course.follow(&steered, &frame.traveler);
    steered
}

/// How far somebody gets in a frame. Who is very slow does not move.
fn distance(speed: f32, seconds: f32) -> f32 {
    if speed >= f4_navigation::walk::speed::SLOWEST { speed * seconds } else { 0.0 }
}

/// What changes how far everybody is moved in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Influence {
    /// Whether physics keeps them in their place for now.
    pub is_stopped: bool,
    /// Whether animations say how fast they go, or move them. Magic does not change that.
    pub is_animated: bool,
    /// The actor value for how fast animations are, in percent. See [`factor`](crate::movement::speed::factor).
    pub animation_percent: f32,
}

impl Influence {
    /// How far somebody is moved who was to be moved by `moved`.
    pub fn apply(&self, moved: Vec3) -> Vec3 {
        if self.is_stopped {
            Vec3::ZERO
        } else if self.is_animated {
            moved
        } else {
            moved * crate::movement::speed::factor(self.animation_percent)
        }
    }
}

/// How a body gets to where a frame leads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// Physics moves it, and things are in its way.
    Physics,
    /// It goes through everything, and floats or not.
    Through {
        /// Whether an animation or a scene moves the player, who then does not go where they look.
        is_led: bool,
    },
    /// Nothing around it is loaded, or the player sleeps. It is moved over the ground and does not turn.
    Unseen,
}

/// The body of somebody at the end of a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Where its feet are.
    pub feet: Vec3,
    /// How it stands.
    pub poise: Poise,
}

/// What decides how a body turns.
#[derive(Clone, Copy, Debug)]
pub struct Turning<'a> {
    /// Whether they can be given another heading. See [`Steering::can_face`](super::angles::Steering::can_face).
    pub can_face: bool,
    /// Whether the ground is asked anew how it tilts them. Then the turn is added to that.
    pub tilt_is_new: bool,
    /// How far up and down they can look.
    pub looker: Looker,
    /// How far they can lean, in degrees. Nothing without a race.
    pub highest_roll: Option<f32>,
    /// The limits for everybody.
    pub limits: &'a LookLimits,
}

impl Place {
    /// Takes a turn: to the side for everybody, and up, down and over for the ground, for who flies, and for the
    /// player, where up is the other way round. `heading` is where the body faces.
    pub fn turn(&mut self, turned: Vec3, heading: f32, turning: &Turning<'_>) {
        let Poise { angles, tilt, flight, is_player, .. } = &mut self.poise;
        if turning.can_face {
            angles.z = full_turn(heading + turned.z);
        }
        if let Some(tilt) = tilt.as_mut().filter(|_| turning.tilt_is_new) {
            tilt.pitch += turned.x;
            tilt.roll += turned.y;
        } else if is_airborne(*flight) {
            angles.x = turning.limits.limit(angles.x + turned.x, &turning.looker);
            angles.y = limit_roll(turned.y + angles.y, turning.highest_roll);
        } else if *is_player {
            angles.x = turning.limits.limit(-turned.x + angles.x, &turning.looker);
        }
    }

    /// Goes as far as it was moved, seen from itself, if physics does not do that. Gives the angles that somebody who
    /// floats gets by it.
    pub fn go(&mut self, moved: Vec3, heading: f32, way: Way) -> Option<Vec3> {
        let pitch = match way {
            Way::Physics => return None,
            Way::Unseen | Way::Through { is_led: true } => 0.0,
            Way::Through { is_led: false } => self.poise.pitch(),
        };
        self.feet += way_in_world(moved, heading, pitch);
        (way != Way::Unseen && self.poise.nature.floats).then_some(Vec3::new(pitch, 0.0, heading))
    }
}

/// What moves somebody, as far as animations were told about it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drive {
    /// Whether the animation allows that they turn while it moves them.
    pub may_turn: bool,
    /// Whether the speed of animations is that of the body.
    pub by_graph: bool,
}

/// What the animations of somebody say about who moves them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wishes {
    /// Whether the animation is to move them. Nothing if their animations do not know that.
    pub moves: Option<bool>,
    /// Whether it is to move them without regard to anything else.
    pub moves_alone: bool,
    /// Whether it is to move them while they still turn. Nothing if their animations do not know that.
    pub may_turn: Option<bool>,
    /// Whether corrections are on.
    pub is_corrected: bool,
}

/// What animations are told when something else moves somebody now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takeover {
    /// The game moves them.
    Game,
    /// The animation moves them, and the game turns them.
    AnimationWithTurns,
    /// The animation does both.
    Animation,
}

impl Drive {
    /// Finds out what moves somebody. `by_graph` is whether the speed of animations is that of the body now: then their
    /// highest speeds have to be worked out again if it was not before, and the other way round. `is_game` is whether
    /// the game moves them so far, and `can_correct` whether who steers them can correct animations.
    pub fn update(&mut self, wishes: &Wishes, by_graph: bool, is_game: bool, can_correct: bool) -> Option<Takeover> {
        let may_turn = wishes.may_turn.unwrap_or(false);
        let game = match (wishes.moves, wishes.may_turn) {
            (None, None) => true,
            (moves, _) => !moves.unwrap_or(false) && !(moves.is_some() && wishes.moves_alone) && !may_turn,
        };
        let now = Self { may_turn, by_graph };
        if *self == now && is_game == game && wishes.is_corrected == (can_correct && game) {
            return None;
        }
        *self = now;
        Some(match (game, may_turn) {
            (true, _) => Takeover::Game,
            (false, true) => Takeover::AnimationWithTurns,
            (false, false) => Takeover::Animation,
        })
    }
}
