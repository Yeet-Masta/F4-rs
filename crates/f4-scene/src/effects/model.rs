//! Models that stick to somebody: when they begin, where they are, and when they are gone.

use bitflags::bitflags;
use f4_core::{
    maths::{self, Transform},
    settings::settings,
};
use f4_forms::{Link, effect::ArtObject};
use glam::{Mat3, Vec3};

use super::{
    lead::{Hold, Lead},
    state::{Clock, Target},
};
use crate::decals::facing;

settings! {
    /// How long models stay.
    pub struct ModelSettings {
        /// How long a model has for its last animation, in seconds.
        last_animation: f32 = Game("fModelReferenceEffectMaxWaitTime", 3.0),
    }
}

/// The sequence of a model without a behavior graph that runs while it is there.
pub const SEQUENCE: &str = "SpecialIdle_HitEffect";
/// The event that lets a behavior graph play its last animation.
pub const LAST_EVENT: &str = "StopEffect";
/// The event by which a behavior graph says that this is over.
pub const END_EVENT: &str = "EndAnim";

bitflags! {
    /// How far a model is. Saves have these bits.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Flags: u32 {
        /// It hangs on its target, and goes along with it by itself.
        const ATTACHED = 1;
        /// Its target is the player, as others see them.
        const THIRD_PERSON = 1 << 1;
        /// Its last animation runs.
        const LAST_ANIMATION = 1 << 2;
        /// Its last animation is over.
        const DONE = 1 << 3;
        /// It was there once. A save does not say so, as the model has to be loaded anew.
        const READY = 1 << 4;
    }
}

/// Whoever loads, moves and draws a model.
pub trait Stage {
    /// Whether the model with its animations is loaded, and what it has to hang on is there: a
    /// [weapon](super::weapon) may have to be loaded too.
    fn is_loaded(&mut self) -> bool;

    /// Makes the model so many times as large, and starts its animations: its behavior graph or, without one, the
    /// [`SEQUENCE`] at this age.
    fn start(&mut self, scale: f32, age: f32);

    /// Hangs the model [on its target](super::attach::seats), and says whether there was one.
    fn attach(&mut self) -> bool;

    /// Hangs the model on the other body of the player.
    fn change_body(&mut self, is_third_person: bool);

    /// Lets time go on for its animations, and says what is moving.
    fn animate(&mut self, seconds: f32) -> Motion;

    /// Stops its [`SEQUENCE`].
    fn stop_sequence(&mut self);

    /// Sends the [`LAST_EVENT`] to its behavior graph, and says whether the graph took it.
    fn finish(&mut self) -> bool;
}

/// What moves a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// A behavior graph, or nothing.
    Graph,
    /// Its [`SEQUENCE`], which starts again after its end.
    Repeats,
    /// Its [`SEQUENCE`], which has an end.
    Ends,
}

/// A model on somebody. `K` names who.
#[derive(Clone, Debug, PartialEq)]
pub struct Model<K> {
    /// What leads it, until that is over.
    pub lead: Option<Lead<K>>,
    /// Whom it is on.
    pub target: Option<K>,
    /// Whom it faces.
    pub facing: Option<K>,
    /// What is shown.
    pub art: Option<Link<ArtObject>>,
    /// How long it has been there, and how long it stays.
    pub clock: Clock,
    /// How far it is.
    pub flags: Flags,
}

impl<K: Copy> Model<K> {
    /// A model that stays for `lifetime` seconds, or else as long as its lead.
    pub fn new(lead: Lead<K>, lifetime: Option<f32>, is_third_person: bool) -> Self {
        let mut flags = Flags::empty();
        flags.set(Flags::THIRD_PERSON, is_third_person);
        let Lead { target, facing, art, .. } = lead;
        Self { lead: Some(lead), target, facing, art, clock: Clock::new(0.0, lifetime), flags }
    }

    /// Lets time go on, and says whether it is still there.
    ///
    /// Time stands still until it is loaded. At its end, a behavior graph can still play a last animation.
    #[must_use]
    pub fn update(&mut self, seconds: f32, target: Target, settings: &ModelSettings, stage: &mut impl Stage) -> bool {
        if !self.flags.is_empty() && !target.can_hold() {
            return false;
        }
        if !self.begin(target, stage) {
            return true;
        }
        self.clock.go_on(seconds);
        if !target.is_there() {
            return false;
        }
        self.clock.is_over |= self.clock.is_late() || self.lead.is_none();
        let motion = stage.animate(seconds);
        if motion == Motion::Ends || (motion == Motion::Repeats && self.clock.is_over) {
            self.clock.is_over = true;
            stage.stop_sequence();
            self.clock.lifetime = Some(self.clock.age);
        }
        !self.clock.is_over || self.finish(settings, stage)
    }

    /// Whether it has begun, or can begin now.
    fn begin(&mut self, target: Target, stage: &mut impl Stage) -> bool {
        if self.flags.contains(Flags::READY) {
            return true;
        }
        if !target.can_hold() || !stage.is_loaded() {
            return false;
        }
        stage.start(self.lead.as_ref().map_or(1.0, |lead| lead.scale.abs()), self.clock.age);
        self.flags.set(Flags::ATTACHED, stage.attach());
        self.flags |= Flags::READY;
        true
    }

    /// Whether it still has something to do at its end.
    fn finish(&mut self, settings: &ModelSettings, stage: &mut impl Stage) -> bool {
        if !self.flags.contains(Flags::LAST_ANIMATION) {
            if stage.finish() {
                self.flags |= Flags::LAST_ANIMATION;
                self.clock.lifetime = Some(self.clock.age);
            } else {
                self.flags |= Flags::DONE;
            }
        } else if settings.last_animation + self.clock.lifetime.unwrap_or(-1.0) < self.clock.age {
            self.flags |= Flags::DONE;
        }
        !self.flags.contains(Flags::DONE)
    }

    /// Its behavior graph gave an event.
    pub fn hear(&mut self, event: &str) {
        if event.eq_ignore_ascii_case(END_EVENT) {
            self.flags |= Flags::DONE;
        }
    }

    /// The player is seen with other eyes now.
    pub fn look_from(&mut self, is_third_person: bool, stage: &mut impl Stage) {
        if is_third_person != self.flags.contains(Flags::THIRD_PERSON) && self.flags.contains(Flags::ATTACHED) {
            stage.change_body(is_third_person);
        }
        self.flags.set(Flags::THIRD_PERSON, is_third_person);
    }

    /// Puts the root of the model where it has to be in `parent`, the node that it hangs on.
    pub fn place(&self, root: &mut Transform, parent: &Transform, surroundings: &Surroundings) {
        let Surroundings { body, aim, camera } = surroundings;
        if let Some(body) = body
            && !self.flags.contains(Flags::ATTACHED)
        {
            root.translation = body.middle_of_effects(self.lead.as_ref().and_then(|lead| lead.place));
            root.rotation = body.rotation;
        }
        if let Some([from, to]) = aim {
            let back = maths::inverse(&parent.rotation).unwrap_or(Mat3::ZERO);
            root.rotation = back * facing(*to - *from);
        } else if let Some(Hold::Camera { turns }) = self.lead.as_ref().map(|lead| lead.hold) {
            let back = parent.rotation.transpose();
            root.translation = back * (camera.translation - parent.translation);
            root.rotation = if turns { back * camera.rotation } else { back };
        }
    }
}

/// What a model needs to know to find its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surroundings {
    /// The model of its target, if it is loaded.
    pub body: Option<Body>,
    /// Where its target aims from, and where that is which it faces, if it [faces something](Lead::facing).
    /// See [`aim_point`].
    pub aim: Option<[Vec3; 2]>,
    /// The camera.
    pub camera: Transform,
}

/// The model that an effect is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// Where its root is.
    pub place: Vec3,
    /// How its root is turned in its cell.
    pub rotation: Mat3,
    /// What it does.
    pub posture: Posture,
}

/// What the target of an effect does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Posture {
    /// It is a thing, or somebody who is well.
    Upright,
    /// It is a door, whose root is at its hinge. This is the middle of what one sees of it.
    Door(Vec3),
    /// Somebody is dead or unconscious.
    Lying {
        /// Whether the node for their center of mass has moved away from the root.
        has_moved: bool,
    },
}

impl Body {
    /// Where effects are on it that hang on nothing. `origin` is where the [lead](Lead::place) wants them.
    fn middle_of_effects(&self, origin: Option<Vec3>) -> Vec3 {
        /// How far the root of somebody who just fell down is above the ground.
        const ABOVE_GROUND: f32 = 64.0;
        match self.posture {
            Posture::Lying { has_moved: true } => self.place,
            Posture::Lying { has_moved: false } => self.place - Vec3::Z * ABOVE_GROUND,
            Posture::Upright => origin.unwrap_or(self.place),
            Posture::Door(middle) => origin.unwrap_or(middle.with_z(self.place.z)),
        }
    }
}

/// Somebody or something that an effect points at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aimed {
    /// Somebody alive with this height.
    Alive(f32),
    /// Somebody dead.
    Dead,
    /// A thing, with the middle of its model if that is loaded.
    Thing(Option<Vec3>),
}

/// The point that an effect points at or comes from, for somebody or something at `place`.
pub fn aim_point(place: Vec3, aimed: Aimed) -> Vec3 {
    match aimed {
        Aimed::Alive(height) => place + Vec3::Z * (height * 0.5),
        Aimed::Dead => place,
        Aimed::Thing(middle) => middle.unwrap_or(place),
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::*;

    /// A model with a graph that takes its last event, or without.
    struct Shown {
        takes_event: bool,
        motion: Motion,
    }

    impl Stage for Shown {
        fn is_loaded(&mut self) -> bool {
            true
        }
        fn start(&mut self, _: f32, _: f32) {}
        fn attach(&mut self) -> bool {
            true
        }
        fn change_body(&mut self, _: bool) {}
        fn animate(&mut self, _: f32) -> Motion {
            self.motion
        }
        fn stop_sequence(&mut self) {}
        fn finish(&mut self) -> bool {
            self.takes_event
        }
    }

    const THERE: Target = Target::There { has_model: true };

    fn model(lifetime: Option<f32>) -> Model<char> {
        Model::new(Lead::on_camera('a', Link::new(FormId(1)), false), lifetime, false)
    }

    #[test]
    fn a_graph_has_three_seconds_for_its_last_animation() {
        let settings = ModelSettings::default();
        let mut shown = Shown { takes_event: true, motion: Motion::Graph };
        let mut model = model(Some(1.0));
        let mut update = |model: &mut Model<_>, seconds| model.update(seconds, THERE, &settings, &mut shown);
        assert!(update(&mut model, 1.0) && !model.flags.contains(Flags::LAST_ANIMATION));
        assert!(update(&mut model, 0.5) && model.flags.contains(Flags::LAST_ANIMATION));
        assert!(update(&mut model, 3.0));
        assert!(!update(&mut model.clone(), 0.5));
        model.hear("endanim");
        assert!(!update(&mut model, 0.0));
    }

    #[test]
    fn without_a_graph_it_is_gone_at_once() {
        let settings = ModelSettings::default();
        let mut shown = Shown { takes_event: false, motion: Motion::Repeats };
        let mut endless = model(None);
        assert!(endless.update(1e6, THERE, &settings, &mut shown));
        endless.lead = None;
        assert!(!endless.update(0.0, THERE, &settings, &mut shown));
        assert!(!model(None).update(0.0, THERE, &settings, &mut Shown { motion: Motion::Ends, ..shown }));
    }

    #[test]
    fn models_are_on_the_ground_below_somebody_who_fell() {
        let mut body = Body { place: Vec3::Z * 100.0, rotation: Mat3::IDENTITY, posture: Posture::Upright };
        assert_eq!(body.middle_of_effects(Some(Vec3::X)), Vec3::X);
        body.posture = Posture::Lying { has_moved: false };
        assert_eq!(body.middle_of_effects(Some(Vec3::X)), Vec3::Z * 36.0);
        body.posture = Posture::Door(Vec3::new(5.0, 6.0, 7.0));
        assert_eq!(body.middle_of_effects(None), Vec3::new(5.0, 6.0, 100.0));
    }
}
