//! What the steps to talk are told by the inputs of their package.

use f4_forms::package::{Procedure, TopicChoice};
use f4_world::ReferenceKey;

use super::SeekTalk;
use crate::packages::{
    inputs::{Inputs, Value},
    places::{Area, Around, Finder, Surroundings},
};

/// What somebody is told to say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SayOrders {
    /// What.
    pub wanted: Option<TopicChoice>,
    /// To whom.
    pub listener: Option<ReferenceKey>,
    /// Whether the package goes on only when they have said it.
    pub waits: bool,
    /// Whether who listens looks at them.
    pub looks: bool,
    /// Whether the subtitle is shown in any case.
    pub shows_subtitle: bool,
}

/// The inputs of a step, by their places.
struct Given<'a, W> {
    procedure: &'a Procedure,
    inputs: &'a Inputs,
    finder: &'a Finder<'a, W>,
}

impl<W: Surroundings> Given<'_, W> {
    fn number(&self, place: usize) -> Option<u8> {
        self.procedure.inputs.get(place).copied().flatten()
    }

    fn topic(&self, place: usize) -> Option<TopicChoice> {
        self.inputs.topic(self.number(place)?)
    }

    fn area(&self, place: usize) -> Option<Area> {
        self.inputs.area(self.number(place)?, self.finder)
    }

    fn is_on(&self, place: usize) -> Option<bool> {
        self.inputs.bool(self.number(place)?)
    }

    fn reference(&self, place: usize) -> Option<ReferenceKey> {
        match self.inputs.get(self.number(place)?)? {
            Value::Reference(target) => self.finder.target(target),
            _ => None,
        }
    }
}

impl SayOrders {
    /// Reads them from the inputs of a step `Say`.
    pub fn new(procedure: &Procedure, inputs: &Inputs, finder: &Finder<'_, impl Surroundings>) -> Self {
        let given = Given { procedure, inputs, finder };
        Self {
            wanted: given.topic(0),
            listener: given.reference(1),
            waits: given.is_on(2).unwrap_or(true),
            looks: given.is_on(3).unwrap_or(true),
            shows_subtitle: given.is_on(4).unwrap_or(false),
        }
    }
}

impl SeekTalk {
    /// Somebody begins to go to the player, as a step `ForceGreet` says it.
    pub fn with_player(
        procedure: &Procedure,
        inputs: &Inputs,
        finder: &Finder<'_, impl Surroundings>,
        player: ReferenceKey,
    ) -> Self {
        let given = Given { procedure, inputs, finder };
        Self {
            with: Some(player),
            place: given.area(1),
            trigger: given.area(2),
            wanted: given.topic(0).unwrap_or_default(),
            looks: true,
            ..Self::default()
        }
    }

    /// Somebody begins to go to another one, as a step `DialogueActivate` says it. Nobody else than `is_actor` says so
    /// for can be talked to.
    pub fn with_somebody(
        procedure: &Procedure,
        inputs: &Inputs,
        finder: &Finder<'_, impl Surroundings>,
        is_actor: impl FnOnce(ReferenceKey) -> bool,
    ) -> Self {
        let given = Given { procedure, inputs, finder };
        let Some(target) = given.reference(0) else { return Self::default() };
        let place = given.area(1).filter(|place| place.is_valid(finder.world));
        Self {
            with: Some(target).filter(|&target| is_actor(target)),
            place: place.or_else(|| near(target, finder)),
            looks: given.is_on(2).unwrap_or(false),
            ..Self::default()
        }
    }
}

/// Where somebody waits beside another one whose package names no place. Nowhere if that one is gone.
fn near(target: ReferenceKey, finder: &Finder<'_, impl Surroundings>) -> Option<Area> {
    const RADIUS: f32 = 128.0;

    let kind = finder.world.presence(target)?.kind;
    Some(Area::Around(Around::new(target, kind, RADIUS, finder.nearness)))
}
