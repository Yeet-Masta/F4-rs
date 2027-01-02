//! The view out of the player's own eyes.

use f4_core::{
    maths::{AngleOrder, Transform, rotation},
    settings::settings,
};
use glam::{Quat, Vec3};

use super::{Eye, Moment, bones::Control, field_of_view::through_sights, third_person::limited};

settings! {
    /// The view out of the player's own eyes.
    pub struct FirstPersonSettings {
        /// How far up one can look, in degrees.
        look_up: f32 = Ini("fPlayerMaxLookUp:Controls", 80.0),
        /// How far down, in degrees, as a negative number.
        look_down: f32 = Ini("fPlayerMaxLookDown:Controls", -80.0),
        /// How far down one can look while sitting, in degrees.
        seated_look_down: f32 = Game("fSittingMaxLookingDown", 40.0),
        /// How fast the view comes back to straight ahead where one may not look around while sitting.
        seated_return_speed: f32 = Ini("fFirstPersonDisablePOVLerpDPS:Camera", 2.0),
        /// How fast one looks to the side while sitting.
        seated_speed_x: f32 = Ini("fFirstPersonSittingRotationSpeedX:Camera", 0.1),
        /// How fast one looks up and down while sitting.
        seated_speed_y: f32 = Ini("fFirstPersonSittingRotationSpeedY:Camera", 0.05),
        /// How far to the side one can look while sitting, in radians.
        seated_limit: f32 = Ini("fFirstPersonSittingAngleLimit:Camera", 1.570_796_4),
        /// How much of a step up or down is left after a second.
        step_rest: f32 = Ini("f1stVertDampeningSpringConstant:Camera", 0.001),
        /// How much of the speed up or down goes on.
        step_speed: f32 = Ini("f1stVertDampeningVelocityDampening:Camera", 0.6),
        /// How much of a step to the side is left after a second.
        side_rest: f32 = Ini("f1stHorzDampeningSpringConstant:Camera", 0.0001),
        /// How much of the speed to the side goes on.
        side_speed: f32 = Ini("f1stHorzDampeningVelocityDampening:Camera", 0.4),
        /// How much of the pitch the arms take over while they do nothing.
        arms_part: f32 = Ini("f1stPitchOffsetTarget:Camera", 0.75),
        /// How fast they get there: the most that the speed changes in a second.
        arms_on_acceleration: f32 = Ini("f1stPitchOffsetMultOnAccel:Camera", 0.5),
        /// The highest speed of that.
        arms_on_speed: f32 = Ini("f1stPitchOffsetMultOnMaxSpeed:Camera", 0.6),
        /// How fast they come back to take over all of it.
        arms_off_acceleration: f32 = Ini("f1stPitchOffsetMultOffAccel:Camera", 1.0),
        /// The highest speed of that.
        arms_off_speed: f32 = Ini("f1stPitchOffsetMultOffMaxSpeed:Camera", 1.0),
        /// How fast the arms follow the mouse, in degrees for each second.
        arms_follow_speed: f32 = Ini("f1stPitchOffsetMouseFollowSpeed:Camera", 15.0),
        /// By how much they lag behind at most, in degrees.
        arms_lag: f32 = Ini("f1stPitchOffsetMouseMaxLag:Camera", 4.0),
        /// How long it takes to look through sights if the weapon does not say so, in seconds.
        sights_time: f32 = Game("fIronSightsAnimSec", 0.25),
        /// How much higher the camera is in V.A.T.S.
        vats_height: f32 = Game("fVATS1stPersonOffset", -2.0),
    }
}

/// The player's own arms, and the camera that hangs on them.
///
/// Their places are measured from where the player stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arms {
    /// The camera.
    pub camera: Transform,
    /// What the animation wants the camera to do.
    pub control: Option<Control>,
    /// How much of the pitch the animation of the arms has now, in degrees: its variable `PitchOffset`.
    pub pitch_offset: f32,
    /// How the weapon in hand moves the camera while one looks through its sights (`ZOOM`), as seen by the camera.
    /// Nothing without a weapon that is drawn, and zero if it has no such sights.
    pub weapon_offset: Option<Vec3>,
    /// The sights of the weapon in hand, if it has a weapon.
    pub sights: Option<Sights>,
}

/// The sights of a weapon.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sights {
    /// How much larger everything is through them (`ZOOM`). Nothing if the weapon has none that enlarge.
    pub zoom: Option<f32>,
    /// How long it takes to look through them, in seconds.
    pub seconds: f32,
}

/// What the player does, as far as their own view depends on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Doing {
    /// Whether they attack, block or cast.
    pub uses_arms: bool,
    /// Whether they sit, or the game moves them.
    pub is_seated: bool,
    /// Whether they may look around.
    pub may_look: bool,
    /// The global variable that says how far to the side they may look in a seat, in radians. Above 0, it counts more than
    /// the setting.
    pub seat_limit: Option<f32>,
    /// Whether they walk by themselves on solid ground: not on a lift, not on a mount and not moved by an animation.
    pub walks_freely: bool,
}

/// The view out of the player's own eyes.
#[derive(Clone, Debug, PartialEq)]
pub struct FirstPerson {
    /// Where the camera was in the last frame, without what the arms do.
    last_position: Vec3,
    /// How fast it came after the player.
    velocity: Vec3,
    /// How far it is behind the player.
    lag: Vec3,
    /// How much of that counts, from 0 to 1.
    lag_part: f32,
    /// To which side one looks while sitting, in radians.
    pub(super) seated_yaw: f32,
    /// How far down one looks while sitting, in radians.
    pub(super) seated_pitch: f32,
    /// How much of the pitch the arms take over, and how much it was in the last frame.
    arms_part: [f32; 2],
    /// The pitch of the arms, in degrees.
    arms_pitch: f32,
    /// How far the sights are up, from 0 to 1.
    sights: f32,
    /// Whether an animation alone moves the camera.
    pub(super) is_led: bool,
    /// Whether the arms have to take over all of the pitch.
    pub(super) leads_pitch: bool,
    is_at_rest: bool,
    was_aiming: bool,
    /// Whether the button that switches the view went down here.
    pub(super) is_toggle_down: bool,
}

impl FirstPerson {
    /// How it is when a game begins, and before a save is loaded.
    pub(super) fn new() -> Self {
        Self {
            last_position: Vec3::MAX,
            velocity: Vec3::ZERO,
            lag: Vec3::ZERO,
            lag_part: 1.0,
            seated_yaw: 0.0,
            seated_pitch: 0.0,
            arms_part: [1.0; 2],
            arms_pitch: 0.0,
            sights: 0.0,
            is_led: false,
            leads_pitch: false,
            is_at_rest: true,
            was_aiming: false,
            is_toggle_down: false,
        }
    }

    /// How far the camera is behind the player. What lights up the arms has to move along.
    pub fn lag(&self) -> Vec3 {
        self.lag
    }

    /// The pitch for the variable `PitchOffset` of the arms' animation, in degrees.
    pub fn arms_pitch(&self) -> f32 {
        self.arms_pitch
    }

    pub(super) fn begin(&mut self, player: Vec3) {
        self.is_toggle_down = false;
        self.last_position = player;
        self.velocity = Vec3::ZERO;
        self.lag_part = 1.0;
    }

    /// How far the player looks down, by their own eyes.
    pub(super) fn pitch_of(arms: &Arms) -> f32 {
        let ahead = arms.camera.rotation.y_axis;
        -limited(ahead.z / ahead.length(), -1.0, 1.0).asin()
    }

    /// How far the weapon moves the camera.
    pub fn weapon_offset(&self, vats_height: Option<f32>, arms: &Arms) -> Vec3 {
        let Some(offset) = arms.weapon_offset else { return Vec3::ZERO };
        let mut offset = arms.camera.rotation * offset * -self.sights;
        offset.z += vats_height.unwrap_or(0.0);
        offset
    }

    /// Where the camera is, measured from the player, and how it is turned.
    pub(super) fn eye(&self, moment: &Moment<'_>, arms: Option<&Arms>) -> Eye {
        let Some(arms) = arms else { return Eye::default() };
        let angles = rotation::to_angles(AngleOrder::Zxy, &arms.camera.rotation);
        let angles = angles + Vec3::new(self.seated_pitch, 0.0, self.seated_yaw);
        let vats_height = moment.frame.is_vats_on.then_some(moment.settings.first_person.vats_height);
        Eye {
            position: arms.camera.translation - self.weapon_offset(vats_height, arms),
            turn: Quat::from_mat3(&rotation::from_angles(AngleOrder::Zxy, angles)),
        }
    }

    pub(super) fn update(&mut self, moment: &mut Moment<'_>, arms: Option<&Arms>) -> Eye {
        moment.update_looking(arms.filter(|_| self.is_led));
        let seconds = moment.frame.seconds;
        self.sit(moment);
        if let (Some(arms), false) = (arms, moment.frame.is_vats_on) {
            self.share_pitch(moment, arms);
        }
        moment.fov.world = moment.settings.widths.first_person;
        if let Some(arms) = arms {
            self.pitch_arms(moment, arms);
        }
        let eye = self.eye(moment, arms);
        self.follow(&moment.settings.first_person, moment.frame.player_position, moment.frame.doing, seconds);
        let turn = eye.turn * moment.shake();
        moment.fov.animated = 0.0;
        let is_adjusting = self.look_through_sights(moment, arms.and_then(|arms| arms.sights));
        if let (Some(control), false) = (arms.and_then(|arms| arms.control), is_adjusting) {
            moment.obey(control);
        }
        Eye { position: eye.position + self.lag + moment.frame.player_position, turn }
    }

    /// Looks around while sitting.
    fn sit(&mut self, moment: &Moment<'_>) {
        let settings = &moment.settings.first_person;
        let doing = &moment.frame.doing;
        if self.is_led || !doing.is_seated {
            (self.seated_yaw, self.seated_pitch) = (0.0, 0.0);
            return;
        }
        if doing.may_look {
            self.seated_yaw += settings.seated_speed_x * moment.frame.look.x;
            self.seated_pitch -= settings.seated_speed_y * moment.frame.look.y;
        } else {
            let step = settings.seated_return_speed * moment.frame.seconds;
            self.seated_yaw = if self.seated_yaw > 0.0 {
                (self.seated_yaw - step).max(0.0)
            } else {
                (self.seated_yaw + step).min(0.0)
            };
        }
        let side = doing.seat_limit.filter(|&limit| limit > 0.0).unwrap_or(settings.seated_limit);
        self.seated_yaw = limited(self.seated_yaw, -side, side);
        let down = settings.seated_look_down.to_radians();
        self.seated_pitch = limited(self.seated_pitch, -settings.look_up.to_radians(), down);
    }

    /// Lets the arms take over less of the pitch while they do nothing, so that one sees more of what is ahead.
    fn share_pitch(&mut self, moment: &Moment<'_>, arms: &Arms) {
        let settings = &moment.settings.first_person;
        let is_at_rest = !self.leads_pitch && !moment.frame.doing.uses_arms;
        let goal = if is_at_rest { settings.arms_part } else { 1.0 };
        if self.is_at_rest != is_at_rest {
            self.is_at_rest = is_at_rest;
            self.arms_part = [Self::part_of_animation(moment, arms); 2];
        }
        if self.arms_part[0] < goal * 0.99 || self.arms_part[0] > goal * 1.01 {
            self.move_part(settings, goal, moment.frame.player_time * moment.frame.seconds);
        }
    }

    /// How much of the pitch the arms have in their animation now.
    fn part_of_animation(moment: &Moment<'_>, arms: &Arms) -> f32 {
        let pitch = rotation::to_angles(AngleOrder::Zxy, &arms.camera.rotation).x + moment.followed.looking();
        let part = if pitch.abs() > f32::EPSILON { -(arms.pitch_offset / pitch.to_degrees()) } else { 1.0 };
        Self::limited_part(&moment.settings.first_person, part)
    }

    fn limited_part(settings: &FirstPersonSettings, part: f32) -> f32 {
        limited(part, settings.arms_part * 0.99, 1.01)
    }

    fn move_part(&mut self, settings: &FirstPersonSettings, goal: f32, seconds: f32) {
        if seconds < f32::EPSILON {
            return;
        }
        let [now, before] = self.arms_part;
        let (acceleration, speed) = if goal == 1.0 {
            (settings.arms_off_acceleration, settings.arms_off_speed)
        } else {
            (settings.arms_on_acceleration, settings.arms_on_speed)
        };
        let part = glide(now, (now - before) / seconds, goal, seconds, acceleration, speed);
        self.arms_part = [Self::limited_part(settings, part), now];
    }

    /// Turns the arms up and down with the view.
    fn pitch_arms(&mut self, moment: &Moment<'_>, arms: &Arms) {
        if self.seated_pitch != 0.0 {
            return;
        }
        let settings = &moment.settings.first_person;
        let pitch = rotation::to_angles(AngleOrder::Zxy, &arms.camera.rotation).x + moment.followed.looking();
        let goal = -(pitch * self.arms_part[0]).to_degrees();
        if moment.frame.uses_gamepad {
            self.arms_pitch = goal;
            return;
        }
        let step = moment.frame.real_seconds * settings.arms_follow_speed;
        let way = goal - self.arms_pitch;
        let pitch = if step.abs() > way.abs() {
            goal
        } else if way < 0.0 {
            self.arms_pitch - step
        } else {
            self.arms_pitch + step
        };
        let lag = settings.arms_lag;
        self.arms_pitch = if pitch - goal > lag {
            goal + lag
        } else if goal - pitch > lag {
            goal - lag
        } else {
            pitch
        };
    }

    /// Lets the camera come after the player softly, so that it does not jump on stairs.
    fn follow(&mut self, settings: &FirstPersonSettings, player: Vec3, doing: Doing, seconds: f32) {
        /// From this distance on, the player was not walking but brought there.
        const JUMP: f32 = 300.0;
        /// Above this speed, the camera comes along at once.
        const TOO_FAST: f32 = 500.0;
        /// How fast that begins and ends, in parts for each second.
        const CHANGE: f32 = 1.5;

        let behind = self.last_position - player;
        let has_jumped = behind.length() > JUMP;
        let is_soft = doing.walks_freely && self.velocity.length() <= TOO_FAST && !self.is_led;
        self.lag_part = if is_soft {
            (self.lag_part + CHANGE * seconds).min(1.0)
        } else {
            (self.lag_part - CHANGE * seconds).max(0.0)
        };
        self.lag = if has_jumped {
            Vec3::ZERO
        } else {
            let side = behind * settings.side_rest.powf(seconds) + self.velocity * (settings.side_speed * seconds);
            let up = behind.z * settings.step_rest.powf(seconds) + settings.step_speed * seconds * self.velocity.z;
            Vec3 { z: up, ..side } * self.lag_part
        };
        self.last_position = player + self.lag;
        self.velocity = if has_jumped || seconds == 0.0 { Vec3::ZERO } else { (self.lag - behind) * (1.0 / seconds) };
    }

    /// Changes how wide one sees while aiming. Gives whether the sights do that now.
    fn look_through_sights(&mut self, moment: &mut Moment<'_>, sights: Option<Sights>) -> bool {
        let is_aiming = moment.frame.is_aiming;
        let zoom = sights.and_then(|sights| sights.zoom).filter(|&zoom| zoom != 1.0 && zoom != 0.0);
        let seconds = sights.map_or(0.0, |sights| sights.seconds);
        let seconds = if seconds > 0.0 { seconds } else { moment.settings.first_person.sights_time };
        let is_adjusting = self.sights > 0.0 && moment.fov.adjustment.abs() > 0.0;
        if let (Some(zoom), true) = (zoom, is_aiming) {
            let width = moment.default_width();
            moment.fov.adjust(through_sights(width, zoom) - width, seconds);
        } else if !is_aiming && self.was_aiming && is_adjusting {
            moment.fov.adjust(0.0, seconds);
        }
        self.was_aiming = is_aiming;
        let step = moment.frame.seconds * moment.frame.player_time / seconds;
        self.sights = (self.sights + if is_aiming { step } else { -step }).clamp(0.0, 1.0);
        is_adjusting
    }
}

/// How the camera of the arms is turned, without anything else. What the original has as a view for iron sights.
pub(super) fn plain_eye(arms: Option<&Arms>) -> Eye {
    arms.map_or_else(Eye::default, |arms| Eye {
        position: arms.camera.translation,
        turn: Quat::from_mat3(&arms.camera.rotation),
    })
}

/// A step from a value to a goal that first gets faster, and brakes in time to stop there.
fn glide(value: f32, velocity: f32, goal: f32, seconds: f32, acceleration: f32, top_speed: f32) -> f32 {
    let (near, slow) = (goal * 0.01, top_speed * 0.01);
    let way = goal - value;
    let change = -velocity;
    let mut next = 0.0;
    if way.abs() >= near || change.abs() >= slow {
        let braking = change * change * 0.5;
        let mut work = way * acceleration;
        let mut pull = acceleration;
        if work < -braking {
            work = -work;
            pull = -acceleration;
        }
        let total = braking + work;
        if total > slow * slow * slow {
            let brake_time = total.sqrt() / acceleration;
            let turn_time = change / pull + brake_time;
            let gained = if seconds > turn_time + brake_time {
                way / seconds + change
            } else if seconds > turn_time {
                (2.0 * turn_time - turn_time * turn_time / seconds - 0.5 * seconds) * pull
            } else {
                speed_until(turn_time, velocity, pull, way, seconds, slow) - velocity
            };
            let most = seconds * acceleration;
            next = limited(gained, -most, most) + velocity;
        }
    }
    limited(next, -top_speed, top_speed) * seconds + value
}

/// The speed after a step that gets faster all the time, but less if it would go past where it has to brake.
fn speed_until(turn_time: f32, velocity: f32, pull: f32, way: f32, seconds: f32, slow: f32) -> f32 {
    let speed = pull * seconds + velocity;
    let step = speed * seconds;
    let mut part = 1.0;
    if (step / seconds).abs() > slow {
        let to_turn = turn_time * pull * turn_time * 0.5 + turn_time * velocity;
        for limit in [to_turn / step, way / step] {
            if limit >= 0.0 && limit < part {
                part = limit;
            }
        }
    }
    part * speed
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Transform;
    use glam::{Mat3, Vec3};

    use super::{Arms, Doing, FirstPerson, FirstPersonSettings, glide};

    #[test]
    fn stairs_are_climbed_softly() {
        let settings = FirstPersonSettings::default();
        let doing = Doing { walks_freely: true, ..Doing::default() };
        let mut view = FirstPerson::new();
        view.begin(Vec3::ZERO);
        let step = Vec3::Z * 10.0;
        view.follow(&settings, step, doing, 1.0 / 60.0);
        assert!(view.lag().z < -5.0, "the camera has not come up yet: {}", view.lag());
        for _ in 0..120 {
            view.follow(&settings, step, doing, 1.0 / 60.0);
        }
        assert!(view.lag().length() < 0.1, "{}", view.lag());
        view.follow(&settings, step * 100.0, doing, 1.0 / 60.0);
        assert_eq!(view.lag(), Vec3::ZERO, "a door leads there at once");
    }

    #[test]
    fn a_glide_ends_at_its_goal() {
        let (mut value, mut before) = (1.0f32, 1.0f32);
        for _ in 0..400 {
            let next = glide(value, (value - before) / 0.01, 0.75, 0.01, 0.5, 0.6);
            (before, value) = (value, next);
        }
        assert!((value - 0.75).abs() < 0.01, "{value}");
    }

    #[test]
    fn looking_up_is_negative() {
        let up = Transform { rotation: Mat3::from_rotation_x(0.5), ..Transform::IDENTITY };
        let arms = Arms { camera: up, control: None, pitch_offset: 0.0, weapon_offset: None, sights: None };
        assert!((FirstPerson::pitch_of(&arms) + 0.5).abs() < 1e-6);
    }
}
