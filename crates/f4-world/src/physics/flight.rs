//! What is known of a body until it comes to rest.

use f4_forms::FormId;
use f4_physics::{BodyKey, Change, Physics};

use super::CellPhysics;

/// Who threw a body, and what was changed about it for that. Of each, the first counts until the body rests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flight {
    /// Magic has thrown it, and this is how much it hurts.
    pub magic: Option<f32>,
    /// The player has thrown it with their hands.
    pub is_by_player: bool,
    /// Somebody has thrown it whom it does not hurt.
    pub spares: Option<FormId>,
    /// What it weighs by itself, in kilograms, if it has another mass for now.
    mass: Option<f32>,
}

impl CellPhysics {
    /// What is known of a body that somebody has thrown.
    pub fn flight(&self, body: BodyKey) -> Flight {
        self.flights.get(body).copied().unwrap_or_default()
    }

    /// Remembers that magic has thrown a body, and how much it hurts.
    pub fn throw_by_magic(&mut self, body: BodyKey, damage: f32) {
        self.note(body, |flight| flight.magic = flight.magic.or(Some(damage)));
    }

    /// Remembers that the player has thrown a body.
    pub fn throw_by_player(&mut self, body: BodyKey) {
        self.note(body, |flight| flight.is_by_player = true);
    }

    /// Remembers who has thrown a body, and is not hurt by it.
    pub fn spare(&mut self, body: BodyKey, who: FormId) {
        self.note(body, |flight| flight.spares = flight.spares.or(Some(who)));
    }

    /// Gives a body another mass until it rests, in kilograms. It keeps the first one that it gets.
    pub fn weigh_for_now(&mut self, body: BodyKey, kilograms: f32) {
        let Some(own) = self.engine.body(body).map(|state| state.kilograms) else { return };
        if self.flight(body).mass.is_none() {
            self.note(body, |flight| flight.mass = Some(own));
            self.engine.change(body, Change::Mass(kilograms));
        }
    }

    /// Forgets who threw a body, and gives it back its mass, as it lies still.
    pub fn calm(&mut self, body: BodyKey) {
        if let Some(Flight { mass: Some(mass), .. }) = self.flights.remove(body) {
            self.engine.change(body, Change::Mass(mass));
        }
    }

    fn note(&mut self, body: BodyKey, change: impl FnOnce(&mut Flight)) {
        if let Some(entry) = self.flights.entry(body) {
            change(entry.or_default());
        }
    }
}
