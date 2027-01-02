//! Where the player goes and how they turn, from what their sticks and keys say.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use f4_ai::life::Movement;
use f4_core::{maths::heading, settings::settings};
use glam::{Vec2, Vec3};

use super::curves::{CurveSettings, Curves};

settings! {
    /// What changes the way of the player.
    pub struct CourseSettings {
        /// Factor for the speed with one crippled leg.
        one_leg: f32 = Game("fPlayerMobilityOneLegCrippledSpeedMult", 0.5),
        /// Factor for the speed with two of them.
        both_legs: f32 = Game("fPlayerMobilityBothLegsCrippledSpeedMult", 0.4),
        /// If the player has to turn by this many degrees or more to go where the stick says, they turn fastest.
        full_turn: f32 = Ini("fMaxAngleToConsiderFullInput:Controls", 60.0),
        /// How fast they turn then, as a multiple of the fastest in the first person.
        turn_by_screen: f32 = Ini("fFirstToThirdPersonAngularScalar:Controls", 4.0),
        /// Who rides can only go back within this many degrees of straight back.
        riding_back: f32 = Ini("fHorseClampAngle:Controls", 10.0),
        /// Factor for the speed while the menu of a dialogue is open.
        in_dialogue: f32 = Game("fDialogueMenuPlayerSlowDownMult", 0.4),
        /// How far up the player can look, in degrees.
        highest: f32 = Ini("fPlayerMaxLookUp:Controls", 80.0),
        /// How far down, as degrees below 0.
        lowest: f32 = Ini("fPlayerMaxLookDown:Controls", -80.0),
    }

    /// How softly the player starts and stops.
    pub struct SoftnessSettings {
        /// Whether they do in the view from behind.
        in_third_person: bool = Ini("bDampenThirdPlayerControls:Controls", true),
        /// Whether they do in the first person.
        in_first_person: bool = Ini("bDampenFirstPlayerControls:Controls", true),
        /// Seconds until they run, in the view from behind.
        third_start: f32 = Ini("fPlayerThirdAccelerationDampenTime:Controls", 0.25),
        /// Seconds until they stand.
        third_stop: f32 = Ini("fPlayerThirdDecelerationDampenTime:Controls", 0.05),
        /// Seconds until they run in power armor.
        third_armored_start: f32 = Ini("fPlayerThirdPowerArmorAccelerationDampenTime:Controls", 0.35),
        /// Seconds until they stand in power armor.
        third_armored_stop: f32 = Ini("fPlayerThirdPowerArmorDecelerationDampenTime:Controls", 0.1),
        /// Seconds until they run, in the first person.
        first_start: f32 = Ini("fPlayerFirstAccelerationDampenTime:Controls", 0.25),
        /// Seconds until they stand.
        first_stop: f32 = Ini("fPlayerFirstDecelerationDampenTime:Controls", 0.05),
        /// Seconds until they run in power armor.
        first_armored_start: f32 = Ini("fPlayerFirstPowerArmorAccelerationDampenTime:Controls", 0.35),
        /// Seconds until they stand in power armor.
        first_armored_stop: f32 = Ini("fPlayerFirstPowerArmorDecelerationDampenTime:Controls", 0.1),
    }
}

/// What the player wants to do with their body, before their speeds are known. Angles are in radians: how far down one
/// looks, how one leans, and the heading.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Course {
    /// The direction to go to, from where one looks.
    pub direction: Vec3,
    /// How fast to turn around each axis, where 1 is the fastest that one can.
    pub turn: Vec3,
    /// How fast to go: 1 is walking and 2 is running.
    pub speed: f32,
    /// Where one will look.
    pub target: Vec3,
}

/// What the player did with their hands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hands {
    /// Where they want to go, to the right and forward, as in [`Steps`](super::Steps).
    pub movement: Vec2,
    /// How they want to turn, to the right and up, as part of the fastest.
    pub look: Vec2,
    /// Whether they use a gamepad, on which the way of the stick says how fast to go, or run with keys.
    pub runs: bool,
    /// Whether the key for the view is held.
    pub is_toggling_view: bool,
}

/// What matters of the player's body and camera for their way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Walker {
    /// Where they look.
    pub facing: Vec3,
    /// Whether they can step to the side.
    pub can_strafe: bool,
    /// Whether one sees them from outside.
    pub is_seen: bool,
    /// Whether sticks mean directions on the screen. That is so in the view from behind, without a weapon that is out.
    pub moves_by_screen: bool,
    /// Whether they turn to where the camera looks, which is around them.
    pub follows_camera: bool,
    /// Where the camera looks, as a heading: the one that counts while they move by the screen.
    pub camera: f32,
    /// The same for who follows the camera.
    pub free_camera: f32,
    /// How many of their legs are crippled.
    pub crippled_legs: u8,
}

/// A stick that is moved less counts as not moved at all.
const MIDDLE: f32 = 1e-6;

impl Walker {
    /// Where the player's hands lead them.
    pub fn course(&self, hands: &Hands, curves: &Curves, which: &CurveSettings, settings: &CourseSettings) -> Course {
        let way = |length: f32| {
            let factor = if hands.runs { 2.0 } else { 1.0 };
            factor * curves.of(!self.is_seen, which).at(length)
        };
        let mut course =
            if self.moves_by_screen { self.by_screen(hands.movement, settings, way) } else { self.by_eyes(hands, way) };
        match self.crippled_legs {
            0 => {}
            1 => course.speed *= settings.one_leg,
            _ => course.speed *= settings.both_legs,
        }
        course
    }

    /// The stick means directions from where the player looks.
    fn by_eyes(&self, hands: &Hands, way: impl Fn(f32) -> f32) -> Course {
        /// Where one will look if one goes on turning, in radians.
        const AHEAD: Vec2 = Vec2::new(PI, FRAC_PI_2);

        let up = if hands.is_toggling_view { 0.0 } else { hands.look.y };
        let ahead = hands.look * AHEAD;
        let mut course = Course {
            turn: Vec3::new(up, 0.0, hands.look.x),
            target: self.facing + Vec3::new(ahead.y, 0.0, ahead.x),
            ..Course::default()
        };
        let sideways = if self.can_strafe { hands.movement.x } else { 0.0 };
        let movement = Vec2::new(sideways, hands.movement.y);
        if movement != Vec2::ZERO {
            course.direction.z = movement.x.atan2(movement.y);
            course.speed = way(pushed(movement));
        }
        if self.follows_camera {
            course.direction.z = wrap(self.free_camera - self.facing.z + course.direction.z);
        }
        course
    }

    /// The stick means directions on the screen, and the player turns to there and goes forward.
    fn by_screen(&self, movement: Vec2, settings: &CourseSettings, way: impl Fn(f32) -> f32) -> Course {
        /// Who moves the stick less goes on looking to where they look.
        const LEAST: f32 = 0.01;
        /// Who has to turn less goes straight on, in degrees.
        const STRAIGHT: f32 = 1.0;

        let length = length(movement);
        let mut target = self.facing;
        if length >= LEAST {
            target.z = self.camera + heading((movement * (1.0 / length)).extend(0.0)).unwrap_or(0.0);
            target = target.to_array().map(wrap).into();
        }
        let length = pushed(movement);
        let missing = Vec3::from((target - self.facing).to_array().map(wrap));
        let full = settings.full_turn.to_radians();
        let aside = if missing.z.abs() < STRAIGHT.to_radians() { 0.0 } else { missing.z };
        // Not `clamp`, as the setting can be negative.
        let part = if aside > full {
            1.0
        } else if aside < -full {
            -1.0
        } else {
            aside / full
        };
        Course {
            direction: Vec3::ZERO,
            turn: Vec3::new(missing.x * length, missing.y, part.abs() * part * settings.turn_by_screen),
            speed: way(length),
            target,
        }
    }
}

/// What the camera and a mount still let the player do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    /// Whether the camera lets them turn. See [`Camera::lets_player_turn`](crate::camera::Camera::lets_player_turn).
    pub may_turn: bool,
    /// Whether looking up and down only moves the camera.
    pub only_camera_pitches: bool,
    /// Whether they stand still: the key for the view is held, or the camera flies freely.
    pub stands: bool,
    /// Whether they ride.
    pub is_riding: bool,
    /// The direction in which the camera looks around them, if they turn to there.
    pub follows_camera: Option<f32>,
}

impl Course {
    /// Takes off what the player may not do now. `before` is their course in the last frame, with the speed in game
    /// units per second, `heading` where they look, and `seconds` how long the frame takes.
    ///
    /// [`Self::turn`] is in radians per second here, and has the factors of
    /// [`Looking::turn`](crate::controls::Looking::turn) already.
    pub fn limit(&mut self, before: &Self, limits: &Limits, heading: f32, seconds: f32, settings: &CourseSettings) {
        /// Nobody turns faster to where the camera looks, in radians per second.
        const FASTEST: f32 = 2.0 * TAU;
        /// How much of turning is taken off the direction, as the body turns below it.
        const TAKEN_OFF: f32 = 3.0;

        if !limits.may_turn {
            self.turn.z = 0.0;
        }
        if limits.only_camera_pitches {
            self.turn.x = 0.0;
        }
        if limits.stands {
            (self.direction, self.speed) = (before.direction, 0.0);
        } else if limits.is_riding {
            self.ride(before, settings);
        }
        if let Some(camera) = limits.follows_camera {
            let aside = wrap(camera - heading);
            let speed = aside / if seconds > 0.0 { seconds } else { 1.0 };
            self.turn.z += speed.clamp(-FASTEST, FASTEST);
            self.direction.z -= seconds * self.turn.z * TAKEN_OFF;
        }
    }

    /// A mount only goes forward, to the sides, or straight back, and it has to stop or go back already for that.
    fn ride(&mut self, before: &Self, settings: &CourseSettings) {
        /// Slower mounts stand, in game units per second.
        const SLOWEST: f32 = 5.0;

        let moved = before.speed >= SLOWEST;
        let went_back = moved && PI - before.direction.z.abs() < settings.riding_back.to_radians();
        let direction = &mut self.direction.z;
        *direction = wrap(*direction);
        if direction.abs() > FRAC_PI_2 {
            *direction = if moved && !went_back { FRAC_PI_2 } else { PI };
        }
    }

    /// Takes off what makes no difference after the course was made softer: turning farther up or down than one can
    /// look, which is where [`Self::direction`] has how far down one looks. `slows_down` is whether the menu of a
    /// dialogue is open that lets the player walk.
    pub fn settle(&mut self, slows_down: bool, settings: &CourseSettings) {
        /// How close to a limit one has to look, in radians.
        const CLOSE: f32 = 0.001;

        let is_at = |limit: f32| (self.direction.x - limit.to_radians()).abs() < CLOSE;
        let turns_beyond =
            (is_at(settings.lowest) && self.turn.x < 0.0) || (is_at(settings.highest) && self.turn.x > 0.0);
        if turns_beyond {
            self.turn.x = 0.0;
        }
        if slows_down && self.speed > 0.0 {
            self.speed *= settings.in_dialogue;
        }
    }
}

/// How quickly somebody becomes faster and slower, in game units per second, in each second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Softness {
    /// Until they run.
    pub faster: f32,
    /// Until they stand.
    pub slower: f32,
}

impl SoftnessSettings {
    /// How softly the player starts and stops, if they do. `running` is how fast their race runs forward, or they
    /// themselves, if that is known, and `speed` how fast they go.
    pub fn softness(&self, is_seen: bool, has_power_armor: bool, running: Option<f32>, speed: f32) -> Option<Softness> {
        /// What takes no time at all still takes this long, in seconds.
        const SHORTEST: f32 = 0.1;

        let (is_soft, [start, stop]) = match (is_seen, has_power_armor) {
            (true, false) => (self.in_third_person, [self.third_start, self.third_stop]),
            (true, true) => (self.in_third_person, [self.third_armored_start, self.third_armored_stop]),
            (false, false) => (self.in_first_person, [self.first_start, self.first_stop]),
            (false, true) => (self.in_first_person, [self.first_armored_start, self.first_armored_stop]),
        };
        if !is_soft {
            return None;
        }
        // The original also sets the time for starting if the one for stopping is too short.
        let start = if start < f32::EPSILON || stop < f32::EPSILON { SHORTEST } else { start };
        Some(match running {
            Some(running) => {
                Softness { faster: running / start, slower: if running > speed { running } else { speed } / stop }
            }
            None => Softness { faster: speed * 10.0, slower: speed * 10.0 },
        })
    }
}

/// What animations hear of how the player moves, as bits that saves have too.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    /// The direction in which they go, from where they look.
    pub direction: f32,
    /// How fast they want to go, in game units per second.
    pub speed: f32,
    /// How fast they turn to the right, in radians per second.
    pub turning: f32,
    /// Whether they sprint, and can.
    pub is_sprinting: bool,
    /// Whether they swim.
    pub is_swimming: bool,
    /// Whether they use a gamepad, or run.
    pub runs: bool,
}

impl Motion {
    /// The bits for [`Posture`](f4_ai::life::Posture).
    pub fn bits(&self) -> Movement {
        // These have no names there.
        const BACK: u16 = 1;
        const FORWARD: u16 = 1 << 1;
        const RIGHT: u16 = 1 << 2;
        const LEFT: u16 = 1 << 3;
        const TURNS_LEFT: u16 = 1 << 4;
        const TURNS_RIGHT: u16 = 1 << 5;

        let mut movement = Movement::empty();
        movement.set(Movement::SPRINTS, self.is_sprinting);
        movement.set(Movement::SWIMS, self.is_swimming);
        if self.speed > 0.0 {
            let direction = wrap(self.direction);
            let is_forward = direction > -FRAC_PI_2 && direction < FRAC_PI_2;
            movement |= Movement::from_bits_retain(if direction >= 0.0 { RIGHT } else { LEFT });
            movement |= Movement::from_bits_retain(if is_forward { FORWARD } else { BACK });
            movement |= Movement::from_bits_retain(if self.turning < 0.0 { TURNS_LEFT } else { TURNS_RIGHT });
            movement |= if self.runs { Movement::RUNS } else { Movement::WALKS };
        }
        movement
    }
}

/// How far a stick is moved, between 0 and 1.
fn pushed(movement: Vec2) -> f32 {
    let length = length(movement);
    if length > MIDDLE { length.min(1.0) } else { 0.0 }
}

pub(super) fn length(way: Vec2) -> f32 {
    (way.x * way.x + way.y * way.y).sqrt()
}

/// The same angle between minus half a turn and half a turn.
pub(in crate::player) fn wrap(angle: f32) -> f32 {
    if angle > PI {
        (angle + PI) % TAU - PI
    } else if angle < -PI {
        (angle + PI) % TAU + PI
    } else {
        angle
    }
}
