//! The view from behind somebody who rides. The game has no mounts of its own, but all that they need.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use f4_core::settings::settings;
use glam::{Vec2, Vec3};

use super::{
    Eye, Moment, View,
    bones::Bones,
    third_person::{Drawn, ThirdPerson, ThirdPersonSettings, limited},
    turned, wrapped,
};

settings! {
    /// The view from behind somebody who rides.
    pub struct MountedSettings {
        /// To the right of the head, if the race of the mount does not say it.
        x: f32 = Ini("fOverShoulderHorsePosX:Camera", 0.0),
        /// Above the head.
        z: f32 = Ini("fOverShoulderHorsePosZ:Camera", 0.0),
        /// Ahead of the head, so a negative number is behind it.
        y: f32 = Ini("fOverShoulderHorseAddY:Camera", -300.0),
        /// To the right, with a weapon in hand.
        armed_x: f32 = Game("fOverShoulderRangedMountedPosX", 0.0),
        /// Above, with a weapon in hand.
        armed_z: f32 = Game("fOverShoulderRangedMountedPosZ", 90.0),
        /// Ahead, with a weapon in hand.
        armed_y: f32 = Game("fOverShoulderRangedMountedAddY", -150.0),
        /// How far to the side one can look before the mount turns, in degrees.
        turn: f32 = Ini("fHorseMaxAngleBeforeTurn:Camera", 90.0),
        /// How far up one can look, in degrees.
        look_up: f32 = Game("fHorseMaxUpwardPitch", 25.0),
        /// To which side one looks after getting down, in radians.
        dismount_yaw: f32 = Ini("fHorseDismountYawCorrection:Camera", 0.32),
        /// How long the view takes to change after getting down, in milliseconds.
        dismount_time: i32 = Ini("iHorseTransitionMillis:Camera", 500),
    }
}

/// What the player rides.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mount {
    /// Its heading, in radians.
    pub heading: f32,
    /// Whether it moves, and goes where the rider looks.
    pub is_steered: bool,
    /// Where the camera is from the head, by its race.
    pub camera: Option<Vec3>,
}

/// The view from behind somebody who rides.
#[derive(Clone, Debug, PartialEq)]
pub struct Mounted {
    /// The view that it is built on.
    pub body: ThirdPerson,
    pub(super) last_heading: f32,
    pub(super) is_at_limit: bool,
}

impl Mounted {
    pub(super) fn new(settings: &ThirdPersonSettings) -> Self {
        Self { body: ThirdPerson::new(settings, View::Mounted), last_heading: 0.0, is_at_limit: false }
    }

    /// Whether one looks as far to the side as one can, so that the mount should turn.
    pub fn is_at_limit(&self) -> bool {
        self.is_at_limit
    }

    /// Takes the place behind a mount.
    pub(super) fn mount(&mut self, settings: &MountedSettings, mount: Option<Mount>) {
        self.body.stand_at(Self::place(settings, mount), true);
    }

    fn place(settings: &MountedSettings, mount: Option<Mount>) -> Vec3 {
        let camera = mount.and_then(|mount| mount.camera);
        camera.unwrap_or(Vec3::new(settings.x, settings.y, settings.z))
    }

    pub(super) fn hold(&mut self, settings: &MountedSettings, mount: Option<Mount>, drawn: Drawn) {
        let place = match drawn {
            Drawn::Nothing => Self::place(settings, mount),
            Drawn::Gun | Drawn::Other => Vec3::new(settings.armed_x, settings.armed_y, settings.armed_z),
        };
        self.body.stand_at(place, false);
    }

    pub(super) fn begin(&mut self, moment: &Moment<'_>) {
        self.body.begin(moment);
        self.last_heading = moment.frame.riding.map_or(0.0, |mount| mount.heading);
    }

    pub(super) fn end(&mut self, is_screen_space: bool) {
        self.body.end(is_screen_space);
        self.is_at_limit = false;
    }

    /// Mouse or stick move the camera.
    pub(super) fn look(&mut self, moment: &Moment<'_>) {
        let settings = moment.settings;
        let free = &mut self.body.free;
        *free += moment.frame.look * settings.third_person.free_speed * moment.frame.real_seconds;
        free.y = limited(-moment.followed.looking(), -FRAC_PI_2, settings.mounted.look_up.to_radians());
        if free.y < 0.0 {
            self.body.pitch_distance = free.y * (-2.0 / PI) * settings.third_person.pitch_distance;
        }
    }

    /// Turns the camera. While the mount goes where the rider looks, they look in the same direction of the world
    /// as it turns.
    pub(super) fn turn(&mut self, moment: &Moment<'_>) {
        let Some(mount) = moment.frame.riding else { return };
        let Vec2 { x: side, y: up } = &mut self.body.free;
        if !mount.is_steered {
            *side = wrapped(*side, -PI, PI);
            self.body.eye.turn = turned(-*up, 0.0, mount.heading + *side);
            return;
        }
        let most = moment.settings.mounted.turn.to_radians();
        let way = self.last_heading - mount.heading;
        let way = if way > PI {
            (way + PI) % TAU - PI
        } else if way < -PI {
            (way + PI) % TAU + PI
        } else {
            way
        };
        *side += way;
        if way == 0.0 {
            *side = limited(*side, -most, most);
        }
        self.body.eye.turn = turned(-*up, 0.0, mount.heading + *side);
        self.is_at_limit = side.abs() > most;
        *side = limited(*side, -most, most);
        self.last_heading = mount.heading;
    }

    pub(super) fn update(&mut self, moment: &mut Moment<'_>, bones: &Bones) -> Eye {
        let was_aiming = self.body.is_aiming();
        if self.body.turns_with_input(moment) {
            moment.update_looking(None);
            self.look(moment);
        }
        self.body.look_around_if_asked(moment);
        self.turn(moment);
        let eye = self.body.place(moment, bones);
        if was_aiming && !self.body.is_aiming() {
            self.hold(&moment.settings.mounted, moment.frame.riding, moment.frame.drawn);
        }
        eye
    }
}
