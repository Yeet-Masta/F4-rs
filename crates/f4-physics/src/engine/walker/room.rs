//! Whether somebody is in something, or would be elsewhere.

use glam::Vec3;

use super::actor::Actor;
use crate::{
    BodyKey, CharacterKey, METER, Pose,
    character::Kind,
    engine::Engine,
    query::{Hit, Near, Sought},
};

/// What may not be where somebody is put.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hindrances {
    /// Traps, gas and places that send actors away.
    pub dangers: bool,
    /// Other actors, alive or dead.
    pub actors: bool,
    /// What counts as ground in the editor.
    pub ground: bool,
    /// Walls, trees, and everything else that is built.
    pub buildings: bool,
}

/// The layers of some numbers, one bit for each.
const fn layers(numbers: &[u8]) -> u64 {
    let (mut bits, mut place) = (0, 0);
    while place < numbers.len() {
        bits |= 1 << numbers[place];
        place += 1;
    }
    bits
}

/// Nobody is stuck in loose things, in triggers and in what one only sees or hears.
const NOT_SOLID: u64 = layers(&[4, 5, 6, 7, 10, 11, 12, 16, 17, 22, 23, 24, 29]);

impl Hindrances {
    const DANGERS: u64 = layers(&[12, 14, 16, 22, 23, 24]);
    const ACTORS: u64 = layers(&[8, 30, 32, 33]);
    const GROUND: u64 = layers(&[17]);
    const BUILDINGS: u64 = layers(&[1, 2, 3, 9, 13, 26, 27, 28, 31]);

    fn layers(self) -> u64 {
        let all = [
            (self.dangers, Self::DANGERS),
            (self.actors, Self::ACTORS),
            (self.ground, Self::GROUND),
            (self.buildings, Self::BUILDINGS),
        ];
        all.into_iter().filter(|(counts, _)| *counts).map(|(_, layers)| layers).sum()
    }
}

impl Engine {
    /// Whether somebody is in something solid, such as a wall. For a real body, it is enough to touch it, or
    /// to be touched by somebody who is a shape.
    pub fn is_stuck(&self, character: CharacterKey) -> bool {
        let Some(actor) = self.actor(character) else { return false };
        if actor.character().kind == Kind::Body {
            let is_touched = |other: &Actor| other.touches().iter().any(|touch| touch.body == actor.body());
            return actor.footfalls().iter().filter_map(|footfall| self.layer(footfall.body?)).any(is_solid)
                || self.actors().any(is_touched);
        }
        let collides = self.world.layers().collides;
        let own = collides.get(usize::from(actor.filter().layer)).copied().unwrap_or_default();
        // Things without a group are found in any case, so they have to be looked at here.
        self.near(actor, actor.place_of(self), 0.0, own).filter_map(|body| self.layer(body)).any(is_solid)
    }

    /// Whether there is room for somebody if their feet were elsewhere. They may reach into something a little.
    pub fn has_room(&self, character: CharacterKey, feet: Vec3, hindrances: Hindrances) -> bool {
        /// How deep they may be in something at most, in meters: `fGoodPosCheckDepth`.
        const DEPTH: f32 = 0.1;
        /// The same, as a part of how wide they are.
        const PART: f32 = 0.9;

        let Some(actor) = self.actor(character) else { return true };
        let place = actor.place_of(self);
        let from_feet = place.position - actor.course().feet * METER;
        let depth = (actor.character().figure.radius / METER * PART).min(DEPTH);
        let pose = Pose { position: feet + from_feet, ..place };
        self.near(actor, pose, -depth * METER, hindrances.layers()).next().is_none()
    }

    /// What is in some layers and not farther away than `distance`, if somebody is at a place. It is below 0 for how deep they
    /// have to be in it.
    fn near(&self, actor: &Actor, pose: Pose, distance: f32, layers: u64) -> impl Iterator<Item = BodyKey> {
        let sought = Sought { filter: actor.filter(), layers: Some(layers) };
        let mut hits = Vec::new();
        self.world.closest(&Near { shape: &actor.character().figure.shape, pose, distance: 0.0, sought }, &mut hits);
        let (own, triggers) = (actor.body(), &self.triggers);
        let counts = move |hit: &Hit| hit.body != own && !triggers.contains(&hit.body) && hit.distance <= distance;
        hits.into_iter().filter(counts).map(|hit| hit.body)
    }
}

fn is_solid(layer: u8) -> bool {
    NOT_SOLID & 1_u64.checked_shl(layer.into()).unwrap_or_default() == 0
}
