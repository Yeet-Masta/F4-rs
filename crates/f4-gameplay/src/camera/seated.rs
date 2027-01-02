//! The view from behind somebody who sits or uses a workbench.

use f4_core::{
    maths::{AngleOrder, direction, rotation},
    settings::settings,
};
use glam::{Mat3, Quat, Vec3};

use super::{
    Eye, Moment, View,
    bones::{Bones, Target},
    looking_along,
    third_person::{ThirdPerson, ThirdPersonSettings, limited},
    turned,
};

settings! {
    /// The view from behind somebody who sits or uses a workbench. It only counts while animations do not move the
    /// camera ([`ThirdPersonSettings::follows_animation`]).
    pub struct SeatedSettings {
        /// How far away the camera is.
        distance: f32 = Ini("fFurnitureCameraZoom:Camera", 250.0),
        /// How far it looks down, in radians.
        pitch: f32 = Ini("fFurnitureCameraAngle:Camera", std::f32::consts::FRAC_PI_8),
        /// How far away it is at a workbench.
        workbench_distance: f32 = Ini("fWorkbenchCameraZoom:Camera", 100.0),
        /// How far it looks down there, in radians.
        workbench_pitch: f32 = Ini("fWorkbenchCameraPitch:Camera", 0.5),
        /// How far it looks to the side there, in radians.
        workbench_yaw: f32 = Ini("fWorkbenchCameraYaw:Camera", -1.0),
        /// What it looks at there, from the head: to the right.
        workbench_x: f32 = Ini("fWorkbenchCameraTranslateX:Camera", 0.0),
        /// What it looks at there, from the head: ahead.
        workbench_y: f32 = Ini("fWorkbenchCameraTranslateY:Camera", 50.0),
        /// What it looks at there, from the head: up.
        workbench_z: f32 = Ini("fWorkbenchCameraTranslateZ:Camera", -50.0),
    }
}

/// The view from behind somebody who sits.
#[derive(Clone, Debug, PartialEq)]
pub struct Seated {
    /// The view that it is built on.
    pub body: ThirdPerson,
    focus: Vec3,
    distance: f32,
    pitch: f32,
    yaw: f32,
    /// Whether the camera turns with the one who sits, as at a workbench.
    turns_along: bool,
    /// Whether it stays when the one followed goes on to the next seat.
    pub(super) stays_for_next: bool,
    /// Whether the view around the player was allowed before.
    pub(super) allowed_vanity: bool,
}

impl Seated {
    pub(super) fn new(settings: &ThirdPersonSettings) -> Self {
        Self {
            body: ThirdPerson::new(settings, View::Seated),
            focus: Vec3::ZERO,
            distance: 0.0,
            pitch: 0.0,
            yaw: 0.0,
            turns_along: false,
            stays_for_next: false,
            allowed_vanity: false,
        }
    }

    /// Takes the place for a seat or a workbench.
    pub(super) fn sit_on(&mut self, settings: &SeatedSettings, is_workbench: bool) {
        self.turns_along = is_workbench;
        if is_workbench {
            self.distance = settings.workbench_distance;
            self.pitch = settings.workbench_pitch;
            self.yaw = settings.workbench_yaw;
            self.focus = Vec3::new(settings.workbench_x, settings.workbench_y, settings.workbench_z);
        } else {
            self.distance = settings.distance;
            self.pitch = settings.pitch;
            self.yaw = 0.0;
            self.focus = Vec3::ZERO;
        }
    }

    pub(super) fn begin(&mut self, moment: &mut Moment<'_>, allows_vanity: bool) {
        self.allowed_vanity = allows_vanity;
        moment.followed.look_to(0.0);
        self.body.stop_zooming();
        let yaw = self.body.yaw_of(moment.followed);
        (self.body.yaw, self.body.yaw_goal) = (yaw, yaw);
    }

    fn turn(&self, moment: &Moment<'_>) -> Quat {
        if self.turns_along { turned(self.pitch, 0.0, moment.followed.heading + self.yaw) } else { self.body.eye.turn }
    }

    /// Where the camera is without animations, and how it is turned.
    pub(super) fn eye(&self, moment: &mut Moment<'_>) -> Eye {
        let turn = self.turn(moment);
        let followed = &*moment.followed;
        let Some(root) = followed.root else { return Eye { position: Vec3::ZERO, turn } };
        let heading = rotation::from_angles(AngleOrder::Zxy, Vec3::new(0.0, 0.0, followed.heading));
        let up = Vec3::Z * followed.eye_height;
        let mut position = root.translation + up + heading * self.focus + turn * (Vec3::NEG_Y * self.distance);
        let (_, person) = moment.keep_out_of_walls(moment.followed.position + up, &mut position, None);
        moment.fade_who_is_close(position, person, true);
        Eye { position, turn }
    }

    pub(super) fn update(&mut self, moment: &mut Moment<'_>, bones: &Bones) -> Eye {
        moment.fov.world = moment.settings.widths.first_person;
        moment.update_looking(None);
        self.body.turn(moment);
        let eye = if moment.settings.third_person.follows_animation {
            let start = Mat3::from_quat(self.turn(moment));
            let (rotation, shift) = self.body.animate(moment, bones, start);
            self.body.eye = Eye { position: shift, turn: Quat::from_mat3(&rotation) };
            self.body.stand(moment, &rotation, None);
            let position = self.body.eye.position;
            let turn = match bones.target {
                Some(target) => self.look_at(moment, bones, target),
                None => Quat::from_mat3(&rotation),
            };
            Eye { position, turn }
        } else {
            self.eye(moment)
        };
        moment.animate_picture(bones);
        eye
    }

    /// Turns the camera to its target. If a wall brings it closer, the target comes closer to the body as well.
    fn look_at(&mut self, moment: &mut Moment<'_>, bones: &Bones, target: Target) -> Quat {
        let mut shift = Vec3::ZERO;
        let free_part = moment.obstruction.free_part;
        if free_part != 1.0 {
            let missing = limited(free_part, 0.5, 1.0) - 1.0;
            shift = Vec3 { z: 0.0, ..target.place.translation } * missing;
            if moment.followed.is_screen_space {
                shift = Mat3::from_quat(turned(0.0, 0.0, self.body.free.x - moment.followed.heading)) * shift;
            }
        }
        if let Some(head) = bones.camera {
            self.body.height = head.translation.z - target.place.translation.z;
        }
        let way = self.body.eye.position - target.at(self.body.free_turn(moment), shift);
        let shake = Mat3::from_quat(moment.shake());
        let (shaken, _) = self.body.animate(moment, bones, shake);
        Quat::from_mat3(&(shaken * looking_along(-direction(way))))
    }
}
