//! The view from behind the player. The views of somebody who sits, rides, is down or is moved by an animation are
//! built on it.

mod search;

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use f4_core::{
    maths::{AngleOrder, direction, rotation},
    settings::settings,
};
use glam::{Mat3, Quat, Vec2, Vec3};

use super::{Effect, Eye, Followed, Moment, View, bones::Bones, looking_along, turned, wrapped};

settings! {
    /// The view from behind.
    pub struct ThirdPersonSettings {
        /// Distance when zoomed in completely.
        nearest: f32 = Ini("fVanityModeMinDist:Camera", 0.0),
        /// Distance when zoomed out completely.
        farthest: f32 = Ini("fVanityModeMaxDist:Camera", 150.0),
        /// The nearest distance from a vertibird, or whatever else is followed in place of the player.
        vertibird_nearest: f32 = Ini("fVertibirdVanityModeMinDist:Camera", 975.0),
        /// The farthest distance from a vertibird.
        vertibird_farthest: f32 = Ini("fVertibirdVanityModeMaxDist:Camera", 2000.0),
        /// The smallest zoom. Below it, the view changes to the first person.
        least_zoom: f32 = Ini("fMinCurrentZoom:Camera", 0.0),
        /// How much one step of the mouse wheel zooms.
        wheel_zoom: f32 = Ini("fMouseWheelZoomIncrement:Camera", 0.075),
        /// How fast the camera follows the zoom, for each second.
        zoom_speed: f32 = Ini("fMouseWheelZoomSpeed:Camera", 3.0),
        /// How fast a stick of the gamepad zooms.
        stick_zoom_speed: f32 = Ini("fThumbstickZoomSpeed:Camera", 0.05),
        /// Whether up and down are the other way around for sticks.
        inverts_y: bool = Preferences("bInvertYValues:Controls", false),
        /// How fast one looks around while the player does not turn along.
        free_speed: f32 = Ini("fFreeRotationSpeed:Camera", 3.0),
        /// The same in a dialogue.
        free_speed_in_dialogue: f32 = Ini("fFreeRotationDialogueSpeed:Camera", 0.1),
        /// To the right of the player.
        shoulder_x: f32 = Ini("fOverShoulderPosX:Camera", 0.0),
        /// Above the player's eyes.
        shoulder_z: f32 = Ini("fOverShoulderPosZ:Camera", 0.0),
        /// To the right, with a gun in hand.
        gun_x: f32 = Ini("fOverShoulderCombatPosX:Camera", 0.0),
        /// Ahead, with a gun in hand.
        gun_y: f32 = Ini("fOverShoulderCombatAddY:Camera", 0.0),
        /// Above, with a gun in hand.
        gun_z: f32 = Ini("fOverShoulderCombatPosZ:Camera", 0.0),
        /// To the right, with another weapon in hand.
        melee_x: f32 = Ini("fOverShoulderMeleeCombatPosX:Camera", 0.0),
        /// Ahead, with another weapon in hand.
        melee_y: f32 = Ini("fOverShoulderMeleeCombatAddY:Camera", 0.0),
        /// Above, with another weapon in hand.
        melee_z: f32 = Ini("fOverShoulderMeleeCombatPosZ:Camera", 0.0),
        /// How fast the camera moves over to the other shoulder.
        shoulder_speed: f32 = Ini("fShoulderDollySpeed:Camera", 3.0),
        /// How much of the way out of a wall is left after each frame, from 0 to 1.
        recovery: f32 = Ini("fCameraRecoveryMult:Camera", 0.9),
        /// Whether the animation of the player moves the camera.
        follows_animation: bool = Ini("bApplyCameraNodeAnimations:Camera", true),
        /// How much higher the camera is for somebody in power armor.
        power_armor_height: f32 = Ini("f3rdPersonPowerArmorCameraAdjust:Camera", -6.0),
        /// How much farther away it is for somebody who looks straight up.
        pitch_distance: f32 = Ini("fPitchZoomOutMaxDist:Camera", 100.0),
        /// How fast the camera turns after the player, in radians for each second.
        chase_speed: f32 = Ini("fChaseCameraSpeed:Camera", 10.0),
        /// By how much it lags behind at most, in degrees.
        chase_lag: f32 = Ini("fChaseCameraMaxAngle:Camera", 30.0),
        /// How wide one sees while aiming, in degrees.
        aim_width: f32 = Ini("f3rdPersonAimFOV:Camera", 50.0),
        /// How long it takes to get there, in seconds.
        aim_time: f32 = Ini("f3rdPersonAimFOVAnimateSec:Camera", 0.15),
        /// How far from the head the camera is while aiming.
        aim_distance: f32 = Ini("f3rdPersonAimDist:Camera", 30.0),
        /// How fast it moves there.
        aim_speed: f32 = Ini("f3rdPersonAimDollySpeed:Camera", 6.0),
        /// For how long a button has to be down to switch the view, in seconds.
        toggle_delay: f32 = Ini("fTogglePOVDelay:Controls", 0.0),
        /// For how long it has to be down to come back from looking around.
        switch_delay: f32 = Ini("f1st3rdSwitchDelay:Camera", 0.25),
        /// Whether that button also leads to the first person after looking around.
        returns_from_looking_around: bool = Ini("bReturnTo1stPersonFromVanity:Camera", false),
    }
}

/// What somebody has in their hands, as far as the camera stands elsewhere for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drawn {
    /// Nothing, or it is put away.
    #[default]
    Nothing,
    /// A gun.
    Gun,
    /// Anything else, such as a knife or a grenade.
    Other,
}

/// A button for the view changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    /// The one that switches the view.
    Toggle(Button),
    /// The mouse wheel, towards the player.
    ZoomIn,
    /// The mouse wheel, away from the player.
    ZoomOut,
}

/// What a button does in this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Button {
    /// Whether it is down.
    pub is_down: bool,
    /// For how long it has been down, in seconds. 0 if it has just gone down.
    pub held: f32,
}

/// A view from behind.
#[derive(Clone, Debug, PartialEq)]
pub struct ThirdPerson {
    /// Where the camera is and how it is turned.
    pub(super) eye: Eye,
    /// Where it would be without walls.
    before_walls: Vec3,
    /// Where it is from the head, as seen by the camera.
    shoulder: Vec3,
    /// Where that moves to.
    shoulder_goal: Vec3,
    /// The turn and the movement of the bone that an animation moves the camera with, as they were last.
    bone: (Quat, Vec3),
    /// How much of that counts, from 0 to 1.
    bone_part: f32,
    /// Whether that gets more, or less.
    bone_part_grows: bool,
    /// Whether an animation moves the camera. The bone itself is in [`Bones::animated`].
    pub(super) follows_bone: bool,
    /// How far the player's body is moved out of the camera's way.
    body_shift: Vec3,
    /// How far the camera's target was moved to the side by walls.
    side_shift: Vec3,
    search: search::Search,
    /// Where one looks while the player does not turn along: to the right, and down.
    pub(super) free: Vec2,
    /// Whether one looks around like that.
    pub(super) is_free: bool,
    /// How far the camera is zoomed out, from 0 to 1.
    pub(super) zoom: f32,
    zoom_goal: f32,
    /// The zoom to come back to.
    saved_zoom: f32,
    /// How much farther away the camera is as it looks up.
    pub(super) pitch_distance: f32,
    /// The heading.
    pub(super) yaw: f32,
    pub(super) yaw_goal: f32,
    /// How far the head's bone is above the one that the camera looks at.
    pub(super) height: f32,
    /// How much was zoomed since the button to switch the view went down.
    zoomed: f32,
    /// Where one looked when it went down.
    free_at_press: Vec2,
    is_toggle_down: bool,
    /// How much of the way to the camera is free, recovering slowly after a wall.
    free_way: f32,
    is_zooming_in: bool,
    has_to_show_body: bool,
    /// Whether [`free`](Self::free) stays when the view ends.
    pub(super) keeps_free: bool,
    /// Whether mouse and sticks only move the camera. For those who make animations.
    pub is_for_animators: bool,
    /// Whether the camera stands behind the one followed, and not at their feet.
    pub(super) stands_back: bool,
    was_screen_space: bool,
    is_aiming: bool,
    /// Which of the views this is.
    kind: View,
}

impl ThirdPerson {
    pub(super) fn new(settings: &ThirdPersonSettings, kind: View) -> Self {
        let shoulder = Vec3::new(settings.shoulder_x, 0.0, settings.shoulder_z);
        Self { shoulder_goal: shoulder, stands_back: kind != View::Animated, kind, ..Self::reverted() }
    }

    /// How it is before a save is loaded.
    pub(super) fn reverted() -> Self {
        Self {
            eye: Eye::default(),
            before_walls: Vec3::ZERO,
            shoulder: Vec3::ZERO,
            shoulder_goal: Vec3::ZERO,
            bone: (Quat::IDENTITY, Vec3::ZERO),
            bone_part: 0.0,
            bone_part_grows: true,
            follows_bone: false,
            body_shift: Vec3::ZERO,
            side_shift: Vec3::ZERO,
            search: search::Search::default(),
            free: Vec2::ZERO,
            is_free: true,
            zoom: 0.0,
            zoom_goal: 0.0,
            saved_zoom: 0.0,
            pitch_distance: 0.0,
            yaw: 0.0,
            yaw_goal: 0.0,
            height: 0.0,
            zoomed: f32::MAX,
            free_at_press: Vec2::MAX,
            is_toggle_down: false,
            free_way: 0.0,
            is_zooming_in: false,
            has_to_show_body: false,
            keeps_free: false,
            is_for_animators: false,
            stands_back: true,
            was_screen_space: false,
            is_aiming: false,
            kind: View::ThirdPerson,
        }
    }

    /// How far the body of the one followed is drawn from where they are, so that the camera does not see into it.
    pub fn body_shift(&self) -> Vec3 {
        self.body_shift
    }

    /// Where the camera is from the head, in the world.
    pub fn shoulder(&self) -> Vec3 {
        self.eye.turn * self.shoulder
    }

    /// Where it is from the head to the side and up, in the world, without what is ahead.
    pub fn shoulder_beside(&self) -> Vec3 {
        self.eye.turn * Vec3 { y: 0.0, ..self.shoulder }
    }

    /// Whether looking around does not turn the one followed.
    pub(super) fn is_looking_around(&self, moment: &Moment<'_>) -> bool {
        self.is_for_animators || self.is_free || moment.frame.is_toggle_held
    }

    pub(super) fn begin(&mut self, moment: &Moment<'_>) {
        let followed = &*moment.followed;
        self.was_screen_space = followed.is_screen_space && self.kind != View::Animated && self.is_free;
        if self.was_screen_space {
            self.free.x = followed.heading;
            (self.yaw, self.yaw_goal) = (0.0, 0.0);
        } else {
            (self.yaw, self.yaw_goal) = (followed.heading, followed.heading);
        }
        self.is_zooming_in = false;
        self.has_to_show_body = true;
        self.free_way = 1.0;
        self.zoomed = f32::MAX;
        self.free_at_press = Vec2::MAX;
        self.search.forget();
    }

    pub(super) fn end(&mut self, is_screen_space: bool) {
        if !self.keeps_free && !is_screen_space {
            self.free = Vec2::ZERO;
        }
        self.keeps_free = false;
        self.follows_bone = false;
        self.bone_part = 0.0;
    }

    /// Comes from the first person: the camera moves back from the head to where it was before, or stays there.
    pub(super) fn come_from_first_person(&mut self, settings: &ThirdPersonSettings, moves_back: bool) {
        self.shoulder = self.shoulder_goal;
        self.zoom = settings.least_zoom;
        self.zoom_goal = if moves_back { self.saved_zoom } else { self.zoom };
    }

    /// Lets an animation move the camera, or stops that, slowly or at once.
    pub(super) fn follow_bone(&mut self, follows: bool, slowly: bool) {
        self.follows_bone = follows;
        self.bone_part_grows = follows;
        if !slowly {
            self.bone_part = if follows { 1.0 } else { 0.0 };
        } else if follows {
            self.bone_part = 0.0;
        }
    }

    /// Takes the place over the shoulder that fits to what the player has in their hands.
    pub(super) fn hold(&mut self, settings: &ThirdPersonSettings, drawn: Drawn) {
        self.shoulder_goal = match drawn {
            Drawn::Nothing => Vec3::new(settings.shoulder_x, 0.0, settings.shoulder_z),
            Drawn::Gun => Vec3::new(settings.gun_x, settings.gun_y, settings.gun_z),
            Drawn::Other => Vec3::new(settings.melee_x, settings.melee_y, settings.melee_z),
        };
    }

    /// Takes a place over the shoulder, at once if it is not to move there.
    pub(super) fn stand_at(&mut self, shoulder: Vec3, at_once: bool) {
        self.shoulder_goal = shoulder;
        if at_once {
            self.shoulder = shoulder;
        }
    }

    /// Decides whether one looks around without turning the one followed.
    pub(super) fn set_free(&mut self, moment: &mut Moment<'_>, is_wanted: bool, modifies_followed: bool) {
        let followed = &mut *moment.followed;
        let is_screen_space = followed.is_screen_space && moment.view.is_from_behind();
        let is_busy = followed.desired_speed > 0.0 || followed.is_bleeding_out;
        let is_free = is_wanted && (!is_busy || is_screen_space)
            || followed.pivots_to_face_camera
            || moment.view == View::Dialogue;
        if self.is_free != is_free && !moment.frame.is_toggle_held && !self.is_for_animators {
            if modifies_followed && !self.was_screen_space && (is_busy || !is_wanted) && followed.is_player {
                followed.heading += self.free.x;
                followed.look_to(followed.pitch - self.free.y);
            }
            self.free = if is_screen_space { Vec2::new(followed.heading, self.free.y) } else { Vec2::ZERO };
            self.is_free = is_free;
        }
        self.was_screen_space = is_screen_space;
    }

    /// Mouse or stick move the camera, in the way of the third person view.
    pub(super) fn look(&mut self, moment: &mut Moment<'_>) {
        let settings = &moment.settings.third_person;
        let input = moment.frame.look;
        let seconds = moment.frame.real_seconds;
        let followed = &mut *moment.followed;
        if self.is_free {
            if followed.pivots_to_face_camera {
                self.free.x = 0.0;
            }
            if !followed.is_player {
                self.free += Vec2::new(input.x, -input.y) * settings.free_speed * seconds;
                let first_person = &moment.settings.first_person;
                let down = -first_person.look_down.to_radians();
                let up = -first_person.look_up.to_radians();
                self.free.y = limited(self.free.y, up, down);
            } else if moment.view == View::Dialogue {
                self.free += Vec2::new(input.x, -input.y) * settings.free_speed_in_dialogue * seconds;
            } else {
                self.free += input * settings.free_speed * seconds;
                self.free.x = wrapped(self.free.x, -PI, PI);
                let looking = followed.looking();
                let pitch = limited(self.free.y, looking - FRAC_PI_2, looking + FRAC_PI_2);
                followed.look_to(followed.pitch - pitch);
                self.free.y = 0.0;
            }
        }
        let pitch = if followed.is_player { -followed.looking() } else { self.free.y };
        if pitch < 0.0 {
            self.pitch_distance = pitch * (-2.0 / PI) * settings.pitch_distance;
        }
    }

    /// A stick zooms and turns the camera while the button to switch the view is held.
    pub(super) fn look_around(&mut self, moment: &Moment<'_>) {
        let settings = &moment.settings.third_person;
        let input = moment.frame.look;
        if moment.frame.is_vanity_allowed {
            let step = settings.stick_zoom_speed * input.y;
            self.zoom_goal -= if settings.inverts_y { -step } else { step };
            self.zoom_goal = limited(self.zoom_goal, settings.least_zoom, 1.0);
            self.zoomed += (self.zoom_goal - self.zoom).abs();
            self.zoom = self.zoom_goal;
        }
        self.free.x += settings.free_speed * input.x * moment.frame.real_seconds;
    }

    /// What a button does. Gives whether the view has to change to the first person.
    pub(super) fn press(&mut self, moment: &Moment<'_>, press: Press) -> bool {
        let settings = &moment.settings.third_person;
        let frame = moment.frame;
        let can_change = frame.can_change_view;
        let (step, is_zooming_in) = match press {
            Press::Toggle(button) => {
                self.toggle(moment, button);
                return false;
            }
            Press::ZoomIn => (-1.0, true),
            Press::ZoomOut => (1.0, false),
        };
        if frame.is_toggle_held || self.is_for_animators || self.is_zooming_in || !can_change {
            return false;
        }
        if is_zooming_in && settings.least_zoom >= self.zoom && !frame.is_player_knocked_down {
            self.saved_zoom = settings.least_zoom;
            return true;
        }
        self.zoom_goal += step * settings.wheel_zoom;
        self.zoom_goal = limited(self.zoom_goal, settings.least_zoom, 1.0);
        false
    }

    /// The same for somebody who rides: the button to switch the view only ends looking around.
    pub(super) fn press_on_mount(&mut self, moment: &Moment<'_>, press: Press) -> bool {
        if let Press::Toggle(Button { is_down: false, held: 0.0.. }) = press
            && self.is_toggle_down
        {
            self.free = Vec2::ZERO;
            return false;
        }
        self.press(moment, press)
    }

    /// The button to switch the view goes down, or up again.
    fn toggle(&mut self, moment: &Moment<'_>, Button { is_down, held }: Button) {
        let settings = &moment.settings.third_person;
        let frame = moment.frame;
        if is_down && held == 0.0 {
            self.zoomed = 0.0;
            self.is_toggle_down = true;
            self.free_at_press = self.free;
        } else if self.is_toggle_down && !is_down {
            if held >= settings.toggle_delay && frame.is_vanity_allowed {
                let has_not_looked_around = self.zoomed == 0.0 && self.free_at_press == self.free;
                let returns = settings.returns_from_looking_around && held > settings.switch_delay;
                if (has_not_looked_around || returns) && !frame.is_player_knocked_down && frame.can_change_view {
                    self.saved_zoom = self.zoom;
                    self.zoom_goal = settings.least_zoom;
                    self.free_at_press = Vec2::MAX;
                    self.is_zooming_in = true;
                    self.zoomed = f32::MAX;
                }
            }
            if !self.is_free {
                self.free = Vec2::ZERO;
            }
        }
        if !is_down && held >= 0.0 {
            self.is_toggle_down = false;
        }
    }

    /// Lets a frame pass, and gives where the camera is.
    pub(super) fn update(&mut self, moment: &mut Moment<'_>, bones: &Bones) -> Eye {
        if self.turns_with_input(moment) {
            moment.update_looking(None);
            self.look(moment);
        }
        self.look_around_if_asked(moment);
        self.turn(moment);
        self.place(moment, bones)
    }

    /// Whether mouse and sticks turn the one followed in this frame.
    pub(super) fn turns_with_input(&self, moment: &Moment<'_>) -> bool {
        !moment.frame.is_toggle_held && !self.is_for_animators
    }

    /// Lets mouse and sticks move only the camera, if they do that in this frame.
    pub(super) fn look_around_if_asked(&mut self, moment: &Moment<'_>) {
        if moment.frame.is_toggle_held && !self.is_aiming || self.is_for_animators {
            self.look_around(moment);
        }
    }

    /// Whether the player aims.
    pub(super) fn is_aiming(&self) -> bool {
        self.is_aiming
    }

    /// Keeps the zoom that the camera has.
    pub(super) fn stop_zooming(&mut self) {
        self.zoom_goal = self.zoom;
    }

    /// Puts the camera where it has to be after it was [turned](Self::turn).
    pub(super) fn place(&mut self, moment: &mut Moment<'_>, bones: &Bones) -> Eye {
        if std::mem::take(&mut self.has_to_show_body) {
            moment.effects.push(Effect::ShowArms(false));
        }
        moment.fov.world = moment.settings.widths.world;
        let target = bones.target.filter(|_| moment.settings.third_person.follows_animation && !self.follows_bone);
        let mut turn = self.eye.turn;
        if target.is_none() {
            turn *= moment.shake();
        }
        let (rotation, shift) = self.animate(moment, bones, Mat3::from_quat(turn));
        self.eye = Eye { position: shift, turn: Quat::from_mat3(&rotation) };
        let target = target.map(|target| {
            if let Some(head) = bones.camera {
                self.height = head.translation.z - target.place.translation.z;
            }
            target.at(self.free_turn(moment), Vec3::ZERO)
        });
        self.stand(moment, &rotation, target);

        let turn = match target {
            Some(target) => self.look_at(moment, bones, target),
            None => Quat::from_mat3(&rotation),
        };
        moment.animate_picture(bones);
        self.aim(moment);
        Eye { position: self.eye.position, turn }
    }

    /// Turns the camera so that it looks at its target from where it would be without walls.
    fn look_at(&mut self, moment: &mut Moment<'_>, bones: &Bones, mut target: Vec3) -> Quat {
        if moment.followed.pivots_to_face_camera {
            let position = moment.followed.position;
            target = position + turned(0.0, 0.0, self.yaw + self.free.x) * (target - position);
        }
        let way = direction(self.before_walls - target);
        let shake = Mat3::from_quat(moment.shake());
        let (shaken, _) = self.animate(moment, bones, shake);
        Quat::from_mat3(&(shaken * looking_along(-way)))
    }

    /// How the one followed has to be turned so that the camera's target is behind them as it should.
    pub(super) fn free_turn(&self, moment: &Moment<'_>) -> Mat3 {
        if self.is_free {
            Mat3::from_quat(turned(0.0, 0.0, self.free.x - moment.followed.heading))
        } else {
            Mat3::IDENTITY
        }
    }

    /// Turns the camera after the one followed, and moves everything else on to where it should be.
    pub(super) fn turn(&mut self, moment: &mut Moment<'_>) {
        let followed = &mut *moment.followed;
        if self.kind == View::Animated {
            if let Some(root) = followed.root {
                self.eye.turn = Quat::from_mat3(&root.rotation);
            }
            followed.look_to(0.0);
            return;
        }
        self.yaw_goal = self.yaw_of(moment.followed);
        self.move_on(moment);
        let mut pitch = 0.0;
        if !moment.followed.has_special_seat && self.stands_back {
            pitch = if moment.followed.is_player { moment.followed.looking() } else { self.free.y };
            if self.is_looking_around(moment) {
                self.yaw_goal += self.free.x;
                self.yaw = wrapped(self.yaw_goal, 0.0, TAU);
            }
        }
        self.eye.turn = turned(pitch, 0.0, self.yaw);
    }

    /// The heading that the camera should have without looking around.
    pub(super) fn yaw_of(&self, followed: &Followed) -> f32 {
        if followed.pivots_to_face_camera {
            self.yaw
        } else if followed.is_screen_space {
            0.0
        } else {
            followed.heading
        }
    }

    fn move_on(&mut self, moment: &mut Moment<'_>) {
        let settings = &moment.settings.third_person;
        let seconds = moment.frame.seconds;
        let zoom_speed = if self.is_aiming { settings.aim_speed } else { settings.zoom_speed };
        self.zoom = approach(self.zoom, self.zoom_goal, seconds * zoom_speed * moment.frame.player_time);
        self.chase(settings, seconds);
        if self.shoulder != self.shoulder_goal {
            let speed = if self.is_aiming { settings.aim_speed } else { settings.shoulder_speed };
            let way = self.shoulder_goal - self.shoulder;
            let step = way * speed * seconds;
            if step.length_squared() > way.length_squared() {
                self.shoulder = self.shoulder_goal;
            } else {
                self.shoulder += step;
            }
        }
        if self.is_zooming_in && self.zoom <= settings.least_zoom {
            if moment.frame.can_change_view {
                if !moment.followed.is_in_furniture {
                    let heading = if self.is_free { self.free.x } else { self.yaw };
                    moment.turn_player(heading);
                }
                moment.obstruction.show_again(moment.effects);
                moment.view = View::FirstPerson;
                moment.asks_for_first_person = true;
                self.end(moment.followed.is_screen_space);
            } else {
                self.is_zooming_in = false;
            }
        }
    }

    /// Turns the camera after the heading of the one followed.
    fn chase(&mut self, settings: &ThirdPersonSettings, seconds: f32) {
        if self.yaw == self.yaw_goal {
            return;
        }
        // The original takes the other way around already from a quarter turn on, and not from half a turn. Together
        // with the largest lag, the camera then jumps to the other side.
        if self.yaw - self.yaw_goal > FRAC_PI_2 {
            self.yaw_goal += TAU;
        } else if self.yaw_goal - self.yaw > FRAC_PI_2 {
            self.yaw_goal -= TAU;
        }
        self.yaw = approach(self.yaw, self.yaw_goal, settings.chase_speed * seconds);
        let lag = settings.chase_lag.to_radians();
        if (self.yaw_goal - self.yaw).abs() > lag {
            if self.yaw_goal < self.yaw {
                self.yaw = self.yaw_goal + lag;
            } else if self.yaw_goal > self.yaw {
                self.yaw = self.yaw_goal - lag;
            }
        }
        self.yaw = wrapped(self.yaw, 0.0, TAU);
    }

    /// What animations add to a rotation, and how far they move the camera.
    pub(super) fn animate(&mut self, moment: &Moment<'_>, bones: &Bones, rotation: Mat3) -> (Mat3, Vec3) {
        let speed = if self.bone_part_grows { 1.0 } else { -1.0 };
        self.bone_part = (self.bone_part + speed * moment.frame.seconds * 2.0).clamp(0.0, 1.0);
        let mut shift = Vec3::ZERO;
        let mut result = rotation;
        let bone = bones.animated.filter(|_| self.follows_bone);
        if self.bone_part > 0.0 {
            if let Some(bone) = bone {
                self.bone = (Quat::from_mat3(&bone.rotation), bone.translation);
            }
            let (turn, translation) = self.bone;
            shift += result * (translation * self.bone_part);
            result *= Mat3::from_quat(rotation::blend(Quat::IDENTITY, turn, self.bone_part));
        }
        if let Some(head) =
            bones.camera.filter(|_| moment.settings.third_person.follows_animation && !self.follows_bone)
        {
            let pitch = if moment.followed.is_player { moment.followed.looking() } else { self.free.y };
            let beside = Vec3 { z: 0.0, ..head.translation };
            let tilt = rotation::from_angles(AngleOrder::Xyz, Vec3::new(pitch, 0.0, 0.0));
            let heading = rotation::from_angles(AngleOrder::Xyz, Vec3::new(0.0, 0.0, self.yaw));
            shift += heading * (tilt * beside);
            // The bone looks along another axis than the camera.
            let Vec3 { x, y, z } = rotation::to_angles(AngleOrder::Xyz, &head.rotation);
            result *= rotation::from_angles(AngleOrder::Xyz, Vec3::new(x + FRAC_PI_2, -z, y));
        }
        (result, shift)
    }

    /// Puts the camera behind the one followed, as far as walls allow it.
    ///
    /// [`eye`](Self::eye) has to be how far animations move it.
    pub(super) fn stand(&mut self, moment: &mut Moment<'_>, rotation: &Mat3, target: Option<Vec3>) {
        let settings = &moment.settings.third_person;
        let followed = &*moment.followed;
        let position = &mut self.eye.position;
        *position += followed.root.map_or(followed.position, |root| root.translation);
        if followed.has_special_seat {
            position.z += followed.eye_height;
        } else if self.stands_back {
            position.z += followed.eye_height;
            let (nearest, farthest) = if followed.is_player {
                (settings.nearest, settings.farthest)
            } else {
                (settings.vertibird_nearest, settings.vertibird_farthest)
            };
            let mut shoulder = self.shoulder;
            shoulder.y -= (farthest - nearest) * self.zoom + nearest;
            shoulder.y -= self.pitch_distance;
            *position += *rotation * shoulder;
        }
        self.before_walls = self.eye.position;
        self.come_out_of_walls(moment, target);
    }

    /// Like [`stand`](Self::stand), without animations, to have a place to change to from another view.
    pub(super) fn stand_still(&mut self, moment: &mut Moment<'_>) {
        self.eye.position = Vec3::ZERO;
        let rotation = Mat3::from_quat(self.eye.turn);
        self.stand(moment, &rotation, None);
    }

    /// Begins or ends to aim.
    fn aim(&mut self, moment: &mut Moment<'_>) {
        let settings = &moment.settings.third_person;
        let is_aiming = moment.frame.is_aiming;
        if is_aiming == self.is_aiming {
            return;
        }
        self.is_aiming = is_aiming;
        if is_aiming {
            moment.fov.adjust(settings.aim_width - moment.default_width(), settings.aim_time);
            let beside = Vec3::new(settings.gun_x, settings.gun_y, settings.gun_z);
            self.shoulder_goal = direction(beside) * settings.aim_distance;
            if self.is_zooming_in {
                self.is_zooming_in = false;
            } else {
                self.saved_zoom = self.zoom;
            }
            self.zoom_goal = settings.least_zoom;
            self.free = Vec2::ZERO;
        } else {
            moment.fov.adjust(0.0, settings.aim_time);
            self.hold(settings, moment.frame.drawn);
            self.zoom_goal = self.saved_zoom;
        }
    }
}

/// A value between two limits, where the upper one wins if they are the wrong way around.
pub(super) fn limited(value: f32, least: f32, most: f32) -> f32 {
    if value > most {
        most
    } else if value < least {
        least
    } else {
        value
    }
}

/// A step towards a goal, but not past it. A negative step leads away from it.
fn approach(value: f32, goal: f32, step: f32) -> f32 {
    if step.abs() > (goal - value).abs() {
        goal
    } else if goal < value {
        value - step
    } else {
        value + step
    }
}
