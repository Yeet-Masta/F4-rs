//! The camera while the player picks whom and what to hit in V.A.T.S. The menu moves it, and no [view](super::View).

use f4_core::{
    maths::{AngleOrder, direction, rotation},
    settings::settings,
};
use glam::{Mat3, Quat, Vec3};

use super::{Eye, looking_along_angles, smooth, spring::Spring, staged::angles_of, staged::within_half_turn};

settings! {
    /// How the camera looks at what the player picks in V.A.T.S.
    pub struct PickingSettings {
        /// How wide one sees at most, in degrees.
        widest: f32 = Ini("fDefaultFOV:Display", 80.0),
        /// How wide one sees at least.
        narrowest: f32 = Ini("fVATSTargetSelectMinFOVDegrees:VATS", 5.0),
        /// How fast the camera follows whom it looks at.
        place_spring: f32 = Ini("fVATSLookAtPositionSpring:VATS", 10.0),
        /// How fast it finds out that they became larger or smaller.
        size_spring: f32 = Ini("fVATSLookAtExtentSpring:VATS", 10.0),
        /// How fast it turns.
        turn_spring: f32 = Ini("fVATSRotationSpring:VATS", 120.0),
        /// How fast it narrows.
        width_spring: f32 = Ini("fVATSFOVSpring:VATS", 50.0),
    }
}

/// What the camera shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Picture {
    /// Where the camera is, and how it is turned.
    pub eye: Eye,
    /// How wide one sees, in degrees.
    pub width: f32,
}

/// What somebody takes up in the world.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    /// The middle of it.
    pub middle: Vec3,
    /// Its longest side, with the 30 units that the game adds.
    pub size: f32,
}

/// What the camera looks at, as it is in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Picked {
    /// Nothing: it stands still.
    #[default]
    Nothing,
    /// All of somebody or something, as large as it can be shown. Without bounds, it keeps its direction.
    Whole(Option<Bounds>),
    /// A part of somebody.
    Part(Vec3),
    /// What somebody looks at.
    SameAs {
        /// How far down they look.
        pitch: f32,
        /// Where they face.
        heading: f32,
    },
}

/// The world as the camera needs it in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// How long the frame takes.
    pub seconds: f32,
    /// What it looks at. Its kind is the one that was picked last.
    pub picked: Picked,
    /// How many times wider than high the screen is.
    pub shape: f32,
    /// Where the player's eyes are if they stand on something that moves, such as a lift.
    pub carried_eyes: Option<Vec3>,
}

/// The camera while the player picks.
#[derive(Clone, Debug, PartialEq)]
pub struct Picking {
    /// What is shown now.
    shown: Picture,
    /// What was shown when the last change began.
    from: Picture,
    /// From where the camera looks at what was picked.
    base: Picture,
    /// How long the change takes, and how much of that is over.
    change: [f32; 2],
    /// Whether the change begins with the next frame.
    is_new: bool,
    /// How the camera turns. Only the speed stays from frame to frame, and that of the width as well.
    turn: Spring<Vec3>,
    width: Spring<f32>,
    /// Where the camera takes the other to be, and how large.
    place: Spring<Vec3>,
    size: Spring<f32>,
}

impl Picking {
    /// Begins with what is shown.
    pub fn new(shown: Picture) -> Self {
        Self {
            shown,
            from: shown,
            base: shown,
            change: [0.0; 2],
            is_new: false,
            turn: Spring::default(),
            width: Spring::default(),
            place: Spring::default(),
            size: Spring::default(),
        }
    }

    /// What is shown now.
    pub fn shown(&self) -> Picture {
        self.shown
    }

    /// Looks at something else, from `base`, after a change that takes some time. What it is comes with each frame.
    pub fn pick(&mut self, picked: Picked, base: Picture, seconds: f32) {
        let bounds = if let Picked::Whole(Some(bounds)) = picked { bounds } else { Bounds::default() };
        *self = Self {
            from: self.shown,
            base,
            change: [seconds, 0.0],
            is_new: true,
            place: Spring::at(bounds.middle),
            size: Spring::at(bounds.size),
            ..Self::new(self.shown)
        };
    }

    /// Lets a frame pass, and says whether the change has just ended.
    pub fn update(&mut self, settings: &PickingSettings, moment: &Moment) -> bool {
        let [length, over] = &mut self.change;
        if *over < *length {
            *over = (*over + moment.seconds).min(*length);
        } else {
            (*length, *over) = (0.0, 0.0);
        }
        let [length, over] = self.change;

        let mut next = self.goal(settings, moment);
        let has_ended = if length > 0.0 { length <= over } else { length == 0.0 && self.is_new };
        self.is_new = false;
        if length > 0.0 {
            let (part, from) = (smooth(over / length), &self.from);
            next.eye.position = from.eye.position + (next.eye.position - from.eye.position) * part;
            let start = angles_of(from.eye.turn * Vec3::Y);
            let way = angles_of(next.eye.turn * Vec3::Y) - start;
            next.eye.turn = looking_along_angles(start + way.with_x(within_half_turn(way.x)) * part);
            next.width = (next.width - from.width) * part + from.width;
        }
        self.shown = next;
        has_ended
    }

    /// What the camera would show without the change.
    fn goal(&mut self, settings: &PickingSettings, moment: &Moment) -> Picture {
        let mut next = self.base;
        let turns_softly = match moment.picked {
            Picked::SameAs { pitch, heading } => {
                next.eye.turn = turn_by(Vec3::new(pitch, 0.0, heading));
                false
            }
            Picked::Nothing | Picked::Whole(None) => true,
            Picked::Whole(Some(bounds)) => {
                self.look_at(settings, moment, bounds, &mut next);
                true
            }
            Picked::Part(place) => {
                next.eye.turn = looking_along_angles(angles_of(place - next.eye.position));
                next.width = settings.widest;
                true
            }
        };
        if !matches!(moment.picked, Picked::Nothing | Picked::Whole(None)) {
            next.eye.position = moment.carried_eyes.unwrap_or(next.eye.position);
        }
        if turns_softly {
            let angles = |turn: Quat| rotation::to_angles(AngleOrder::Zyx, &Mat3::from_quat(turn));
            let goal = angles(next.eye.turn);
            self.turn.position = (angles(self.shown.eye.turn) - goal).map(within_half_turn);
            self.turn.strength = settings.turn_spring;
            self.turn.follow(Vec3::ZERO, moment.seconds);
            next.eye.turn = turn_by(goal + self.turn.position);

            self.width.position = self.shown.width;
            self.width.strength = settings.width_spring;
            self.width.follow(next.width, moment.seconds);
            next.width = self.width.position;
        }
        next
    }

    /// Looks at all of somebody, and lets them fill the screen.
    fn look_at(&mut self, settings: &PickingSettings, moment: &Moment, bounds: Bounds, next: &mut Picture) {
        self.size.strength = settings.size_spring;
        self.size.follow(bounds.size, moment.seconds);
        self.place.strength = settings.place_spring;
        self.place.follow(bounds.middle, moment.seconds);
        let way = self.place.position - next.eye.position;
        next.eye.turn = looking_along_angles(angles_of(direction(way)));
        let width = (self.size.position * 0.5 / way.length()).atan().to_degrees() * 2.0 * moment.shape.max(1.0);
        next.width = if width > settings.widest { settings.widest } else { width.max(settings.narrowest) };
    }
}

fn turn_by(angles: Vec3) -> Quat {
    Quat::from_mat3(&rotation::from_angles(AngleOrder::Zxy, angles))
}
