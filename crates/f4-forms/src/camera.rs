//! What the camera does by itself, such as when somebody is killed.

pub mod extra;

use f4_formats::plugin::Tag;

use crate::{FormType, Forms, Link, condition::Conditions, image::ImageModifier, model::Model, record::Field};

/// One movement of the camera.
#[derive(Clone, Debug, PartialEq)]
pub struct CameraShot {
    /// A model with the movement.
    pub model: Model,
    /// When it is for.
    pub conditions: Conditions,
    /// How it changes the whole picture.
    pub image_modifier: Option<Link<ImageModifier>>,
    /// What is shown, as a number: 0 for a shot, 1 for what flies, 2 for a hit, and 3 for a closer look.
    pub action: u32,
    /// What the camera is at: see [`CameraShot::ATTACKER`] and the others.
    pub location: u32,
    /// What the camera looks at, from the same numbers.
    pub target: u32,
    /// See the constants.
    pub flags: u32,
    /// How fast time goes by for the player, what is looked at, and all others.
    pub time_factors: [f32; 3],
    /// How long it takes at most and at least, in seconds.
    pub time: [f32; 2],
    /// Where to look between the two actors, from 0 to 1.
    pub target_between: f32,
    /// What counts as near what is looked at.
    pub near_distance: f32,
    /// How fast the camera follows what it is at.
    pub location_spring: f32,
    /// How fast the camera follows what it looks at.
    pub target_spring: f32,
    /// How the camera is turned.
    pub rotation: [f32; 3],
}

impl CameraShot {
    /// The one who attacks.
    pub const ATTACKER: u32 = 0;
    /// What flies.
    pub const PROJECTILE: u32 = 1;
    /// The one who is attacked.
    pub const TARGET: u32 = 2;
    /// The first actor of a scene.
    pub const LEAD_ACTOR: u32 = 3;

    /// The flag of one that moves along.
    pub const FOLLOWS_POSITION: u32 = 1;
    /// The flag of one that turns along.
    pub const FOLLOWS_ROTATION: u32 = 1 << 1;
    /// The flag of one that hides the traces of bullets.
    pub const NO_TRACER: u32 = 1 << 4;
    /// The flag of one whose movement begins at its start.
    pub const FROM_START: u32 = 1 << 5;
    /// The flag of one that goes on with the last speed at which the camera followed what it is at.
    pub const KEEPS_LOCATION_SPRING: u32 = 1 << 6;
    /// The flag of one that goes on with the last speed at which the camera followed what it looks at.
    pub const KEEPS_TARGET_SPRING: u32 = 1 << 7;
}

impl Default for CameraShot {
    fn default() -> Self {
        Self {
            model: Model::default(),
            conditions: Conditions::default(),
            image_modifier: None,
            action: 2,
            location: Self::TARGET,
            target: Self::ATTACKER,
            flags: Self::FOLLOWS_POSITION | Self::FOLLOWS_ROTATION,
            time_factors: [0.0, 0.0, 1.0],
            time: [0.0; 2],
            target_between: 0.0,
            near_distance: 0.0,
            location_spring: 0.0,
            target_spring: 0.0,
            rotation: [0.0; 3],
        }
    }
}

impl FormType for CameraShot {
    const TAG: Tag = Tag(*b"CAMS");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"MODL" | b"MODT" => self.model.read(field),
            b"MNAM" => self.image_modifier = field.link(),
            // Old records end earlier.
            b"DATA" => {
                self.action = field.number().unwrap_or(0);
                self.location = field.number().unwrap_or(0);
                self.target = field.number().unwrap_or(0);
                self.flags = field.number().unwrap_or(0);
                self.time_factors = std::array::from_fn(|_| field.number().unwrap_or(0.0));
                self.time = std::array::from_fn(|_| field.number().unwrap_or(0.0));
                self.target_between = field.number().unwrap_or(0.0);
                self.near_distance = field.number().unwrap_or(0.0);
                self.location_spring = field.number().unwrap_or(0.0);
                self.target_spring = field.number().unwrap_or(0.0);
                self.rotation = std::array::from_fn(|_| field.number().unwrap_or(0.0));
            }
            _ => self.conditions.read(field),
        }
    }
}

/// Movements of the camera for one occasion.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CameraPath {
    /// When it is for.
    pub conditions: Conditions,
    /// The movements.
    pub shots: Vec<Link<CameraShot>>,
    /// The path that it is a part of.
    pub parent: Option<Link<CameraPath>>,
    /// The part of the same path that is tried before it.
    pub previous: Option<Link<CameraPath>>,
    /// See the constants.
    pub flags: u8,
}

impl CameraPath {
    /// The flag of one without closer looks.
    pub const NO_ZOOM: u8 = 1;
    /// The flag of one with closer looks only where the list of movements has them.
    pub const ZOOM_IN_LIST: u8 = 1 << 1;
    /// The flag of one whose parts are tried in any order.
    pub const RANDOM: u8 = 1 << 6;
    /// The flag of one that counts even if none of its movements can be shown.
    pub const ALLOWS_NO_SHOTS: u8 = 1 << 7;
}

impl FormType for CameraPath {
    const TAG: Tag = Tag(*b"CPTH");

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"DATA" => field.set(&mut self.flags),
            b"SNAM" => self.shots.extend(field.link()),
            b"ANAM" => {
                self.parent = field.link();
                self.previous = field.link();
            }
            _ => self.conditions.read(field),
        }
    }

    fn link(&mut self, forms: &Forms) {
        self.shots.retain(|&shot| forms.has(shot));
    }
}

/// How the view changes when somebody aims with a weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zoom {
    /// What the angle of the view is divided by.
    pub factor: f32,
    /// The number of the picture over the view, such as that of a scope.
    pub overlay: u32,
    /// A change of the whole picture.
    pub image: Option<Link<ImageModifier>>,
    /// By how much the camera moves.
    pub offset: [f32; 3],
}

impl Default for Zoom {
    fn default() -> Self {
        Self { factor: 1.0, overlay: 0, image: None, offset: [0.0; 3] }
    }
}

impl FormType for Zoom {
    const TAG: Tag = Tag(*b"ZOOM");

    fn read(&mut self, field: &mut Field<'_>) {
        if field.tag.0 == *b"GNAM" {
            field.set(&mut self.factor);
            field.set(&mut self.overlay);
            self.image = field.link();
            field.set_all(&mut self.offset);
        }
    }
}
