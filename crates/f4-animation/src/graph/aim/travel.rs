//! Modifiers for what flies: one carries it to its place, and one tells when it has passed somebody.

use f4_formats::{Result, hkx::Object};
use glam::{Quat, Vec3, Vec4, Vec4Swizzles};

use super::{Around, Surroundings};
use crate::{
    graph::{
        blend::Output,
        node::Signal,
        rule::{Tween, Tweening},
        variables::Slot,
    },
    members::Members,
};

/// Carries the whole character somewhere, as a vertibird does when it lands.
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Carry {
    tween: Tween,
    /// Where it goes in the world, which variables give.
    place: Vec4,
    rotation: Vec4,
    /// Nothing until the first step, which begins where the character is then.
    going: Option<Tweening>,
}

/// Sends an event when the character has passed something.
#[derive(Clone, Debug)]
pub(in super::super) struct Pass {
    /// How near it has to be for that.
    radius: f32,
    sent: Signal,
    has_passed: bool,
}

/// Something that a character can fly past.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passing {
    /// Where it is in the world.
    pub target: Vec3,
    /// Which way the character moves.
    pub direction: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Setting {
    Place,
    Rotation,
}

impl Setting {
    pub(super) fn find(path: &str) -> Option<Self> {
        match path {
            "targetPosition" => Some(Self::Place),
            "targetRotation" => Some(Self::Rotation),
            _ => None,
        }
    }
}

impl Carry {
    pub(super) fn read(object: Object) -> Result<Self> {
        let tween = Tween::read(object)?;
        Ok(Self {
            tween,
            place: tween.translation.unwrap_or_default().extend(0.0),
            rotation: tween.rotation.unwrap_or_default().into(),
            going: None,
        })
    }

    pub(super) fn slot(&mut self, setting: Setting) -> Slot<'_> {
        Slot::Vector(match setting {
            Setting::Place => &mut self.place,
            Setting::Rotation => &mut self.rotation,
        })
    }

    pub(super) fn activate(&mut self) {
        self.going = None;
    }

    pub(super) fn update(&mut self, seconds: f32, around: &Around) {
        self.going.get_or_insert(Tweening::new(around.place)).step(&self.tween, seconds, 0.0);
    }

    pub(super) fn modify(&mut self, output: &mut Output, surroundings: &Surroundings) {
        let tween = Tween {
            translation: self.tween.translation.map(|_| self.place.xyz()),
            rotation: self.tween.rotation.map(|_| Quat::from_vec4(self.rotation)),
            ..self.tween
        };
        let begun = surroundings.around.place;
        let going = self.going.get_or_insert(Tweening::new(begun));
        going.step(&tween, 0.0, surroundings.played);
        output.motion = begun.inverse() * going.place(&tween, begun * output.motion);
    }
}

impl Pass {
    pub(super) fn read(members: Members, sent: Signal) -> Result<Self> {
        Ok(Self { radius: members.real("radius")?, sent, has_passed: false })
    }

    /// Finds out whether the character is past it, and gives the event if it was not before.
    pub(super) fn modify(&mut self, around: &Around) -> Option<Signal> {
        let has_passed = around.passing.is_some_and(|passing| {
            let way = passing.target - around.place.translation;
            way.length() < self.radius && passing.direction.dot(way) < 0.0
        });
        let had_passed = std::mem::replace(&mut self.has_passed, has_passed);
        (has_passed && !had_passed).then(|| self.sent.clone())
    }
}
