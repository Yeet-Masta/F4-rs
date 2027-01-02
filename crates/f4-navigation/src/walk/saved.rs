//! What a save keeps of somebody who moves.
//!
//! The same code writes and reads: an [`Archive`] is shown each value in the order of the file, and either keeps or changes
//! it. So the two cannot differ.

use glam::Vec3;

use super::{
    Motion,
    animated::{Animated, Handover},
    correction::{Correction, Goal, Nudge, Window},
    flight::Planned,
    player::Control,
    steering::{State, Steering},
    transitions::{From, To, Transition},
};

/// A save that is written or read. If something is missing while it is read, it notes that and leaves the value as it is.
pub trait Archive {
    /// The version of what is written here. The game writes 33 or more.
    fn version(&self) -> u32;

    /// A number.
    fn number(&mut self, value: &mut f32);

    /// A whole number.
    fn whole(&mut self, value: &mut u32);

    /// A byte that is 0 or 1.
    fn flag(&mut self, value: &mut bool);
}

/// What can be in a save.
pub trait Saved {
    /// Shows all values to an archive.
    fn visit(&mut self, archive: &mut impl Archive);
}

impl Saved for Vec3 {
    fn visit(&mut self, archive: &mut impl Archive) {
        archive.number(&mut self.x);
        archive.number(&mut self.y);
        archive.number(&mut self.z);
    }
}

impl Saved for Motion {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.direction.visit(archive);
        archive.number(&mut self.speed);
    }
}

/// Shows a value that is a number in the file. A number that stands for nothing leaves it as it is.
pub(super) fn visit_number<T: Copy>(
    value: &mut T,
    number: impl Fn(T) -> u32,
    from: impl Fn(u32) -> Option<T>,
    archive: &mut impl Archive,
) {
    let mut whole = number(*value);
    archive.whole(&mut whole);
    if let Some(other) = from(whole) {
        *value = other;
    }
}

impl Saved for Transition {
    fn visit(&mut self, archive: &mut impl Archive) {
        let mut parts = [self.from.number(), self.to.number()].map(|number| [number >> 16, number & 0xffff]);
        parts.as_flattened_mut().iter_mut().for_each(|part| archive.whole(part));
        let [from, to] =
            parts.map(|[gait, direction]| (gait <= 0xffff && direction <= 0xffff).then_some(gait << 16 | direction));
        self.from = from.and_then(From::from_number).unwrap_or(self.from);
        self.to = to.and_then(To::from_number).unwrap_or(self.to);
    }
}

impl State {
    /// The number that stands for it in saves.
    fn number(self) -> u32 {
        match self {
            Self::Steers => 0,
            Self::Animated => 2,
            Self::Waits => 3,
            Self::Adjusts => 4,
            Self::Stops => 5,
            Self::Ended => 6,
            Self::Turns => 8,
        }
    }

    fn from_number(number: u32) -> Option<Self> {
        Some(match number {
            // Old versions of the game had a state for the start of an animation.
            0 | 1 => Self::Steers,
            2 => Self::Animated,
            3 => Self::Waits,
            4 => Self::Adjusts,
            5 => Self::Stops,
            // They had one for its end too.
            6 | 7 => Self::Ended,
            8 => Self::Turns,
            _ => return None,
        })
    }
}

impl Saved for Steering {
    fn visit(&mut self, archive: &mut impl Archive) {
        /// Before this version, nobody remembered whether they turned.
        const WITH_TURNS: u32 = 9;
        self.transition.visit(archive);
        // Two vectors of the original that are always 0.
        [Vec3::ZERO; 2].iter_mut().for_each(|vector| vector.visit(archive));
        visit_number(&mut self.state, State::number, State::from_number, archive);
        self.swing.visit(archive);
        if archive.version() >= WITH_TURNS {
            archive.flag(&mut self.turned_in_place);
        } else {
            self.turned_in_place = false;
        }
    }
}

impl Control {
    fn number(self) -> u32 {
        match self {
            Self::Whole => 0,
            Self::Looking => 1,
            Self::Pitch => 2,
        }
    }

    fn from_number(number: u32) -> Option<Self> {
        [Self::Whole, Self::Looking, Self::Pitch].into_iter().find(|control| control.number() == number)
    }

    pub(super) fn visit(&mut self, archive: &mut impl Archive) {
        visit_number(self, Self::number, Self::from_number, archive);
    }
}

impl Saved for Planned {
    fn visit(&mut self, archive: &mut impl Archive) {
        let (motion, turn) = self.parts();
        motion.visit(archive);
        turn.visit(archive);
    }
}

impl Saved for Handover {
    fn visit(&mut self, archive: &mut impl Archive) {
        let number = |handover| match handover {
            Self::None => 0,
            Self::Blending => 1,
            Self::Done => 2,
        };
        let from = |number| [Self::None, Self::Blending, Self::Done].get(number as usize).copied();
        visit_number(self, number, from, archive);
    }
}

impl Saved for Nudge {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.translation.visit(archive);
        self.rotation.visit(archive);
    }
}

impl Saved for Animated {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.handover.visit(archive);
        self.moved.visit(archive);
    }
}

impl Saved for Window {
    fn visit(&mut self, archive: &mut impl Archive) {
        archive.number(&mut self.start);
        archive.number(&mut self.end);
    }
}

impl Saved for Option<Correction> {
    fn visit(&mut self, archive: &mut impl Archive) {
        let mut kind = match self {
            None => 0,
            Some(Correction::ToGoal { keeps_facing: false, .. }) => 1,
            Some(Correction::By { .. }) => 2,
            Some(Correction::ToGoal { keeps_facing: true, .. }) => 3,
        };
        let (mut goal, mut movement) = match *self {
            None => Default::default(),
            Some(Correction::ToGoal { goal, movement, .. }) => (goal, movement),
            Some(Correction::By { translation, rotation, movement }) => {
                (Goal { position: translation, angles: rotation, ..Goal::default() }, movement)
            }
        };
        archive.whole(&mut kind);
        let vectors = [
            &mut goal.position,
            &mut goal.angles,
            &mut goal.velocity,
            &mut movement.translation,
            &mut movement.rotation,
            &mut movement.start_velocity,
            &mut movement.end_velocity,
            &mut goal.turn,
            &mut movement.start_turn,
            &mut movement.end_turn,
        ];
        vectors.into_iter().for_each(|vector| vector.visit(archive));
        movement.window.visit(archive);
        archive.number(&mut movement.duration);
        movement.turn_window.visit(archive);
        *self = match kind {
            1 | 3 => Some(Correction::ToGoal { goal, keeps_facing: kind == 3, movement }),
            2 => Some(Correction::By { translation: goal.position, rotation: goal.angles, movement }),
            _ => None,
        };
    }
}
