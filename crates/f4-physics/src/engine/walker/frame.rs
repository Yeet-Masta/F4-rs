//! All who walk in a world, and the order in which a step calls them.
//!
//! First all [shapes](crate::character::Kind::Shape) look and go, and only then they push what was in their way, so that
//! nobody sees what others have done in the same step. After that, contacts are found. Then real bodies look at theirs, and
//! the solver moves them.

use std::collections::BTreeSet;

use slotmap::SlotMap;

use super::{
    Extra, Footfall, Notice,
    actor::{Actor, Report, Tempers},
    footing::Encounter,
};
use crate::{
    BodyKey, CharacterKey, METER, Physics, Pose,
    character::{Character, CharacterState, Steering},
    engine::{Engine, contact::PieceKey},
    event::Event,
};

/// All who walk in a world.
#[derive(Debug, Default)]
pub struct Crowd {
    actors: SlotMap<CharacterKey, Actor>,
    /// The numbers of the surfaces that are stairs.
    stairs: BTreeSet<u32>,
}

impl Crowd {
    fn tempers(&self) -> Tempers {
        self.actors.values().map(|actor| (actor.body(), actor.temper())).collect()
    }

    fn with_body(&self, body: BodyKey) -> Option<CharacterKey> {
        self.actors.iter().find(|(_, actor)| actor.body() == body).map(|(key, _)| key)
    }

    /// Lets shapes walk.
    fn go(&mut self, engine: &mut Engine, seconds: f32, events: &mut Vec<Event>) {
        let tempers = self.tempers();
        let mut reports = Vec::new();
        for (key, actor) in &mut self.actors {
            actor.begin(engine, seconds);
            if !actor.is_solid() {
                let mut report = Report::default();
                actor.go(engine, seconds, (&tempers, &self.stairs), &mut report);
                reports.push((key, report));
            }
        }
        for actor in self.actors.values_mut() {
            actor.settle(engine);
        }
        self.tell(reports, events);
    }

    /// Lets real bodies walk.
    fn walk(&mut self, engine: &mut Engine, seconds: f32, extra: &mut Extra, events: &mut Vec<Event>) {
        let tempers = self.tempers();
        let mut reports = Vec::new();
        for (key, actor) in self.actors.iter_mut().filter(|(_, actor)| actor.is_solid()) {
            let mut report = Report::default();
            actor.walk(engine, seconds, extra, (&tempers, &self.stairs), &mut report);
            reports.push((key, report));
        }
        self.tell(reports, events);
    }

    /// Lets everybody feel who walked into them, and tells all that happened.
    fn tell(&mut self, reports: Vec<(CharacterKey, Report)>, events: &mut Vec<Event>) {
        let whole = PieceKey { part: None, piece: 0 };
        for (character, Report { encounters, notices, changes }) in reports {
            events.extend(changes.into_iter().map(|[from, to]| Event::Changed { character, from, to }));
            let mut known = BTreeSet::new();
            for encounter in encounters {
                match encounter {
                    Encounter::Person(met) => {
                        let Some(other) = self.with_body(met.body) else { continue };
                        if known.insert(other) {
                            events.push(Event::Met { character, other });
                        }
                        let [Some(one), Some(another)] = [character, other].map(|key| self.actors.get(key)) else {
                            continue;
                        };
                        let (impact, body) = (one.pushes(another, &met), one.body());
                        let is_shape = !one.is_solid();
                        let Some(another) = self.actors.get_mut(other) else { continue };
                        if let Some(impact) = impact {
                            another.take(&impact);
                        }
                        if is_shape {
                            let footfall = Footfall {
                                body: Some(body),
                                point: met.point,
                                normal: met.normal,
                                distance: 0.0,
                                carries: 0.0,
                                own_piece: whole,
                                piece: whole,
                                is_wall: false,
                            };
                            another.bump(&met, body, footfall);
                        }
                    }
                    Encounter::Obstacle(touch) => {
                        events.push(Event::Bumped { character, body: touch.body, point: touch.point * METER });
                    }
                    // Only animals that are far away lean with what they walked on.
                    Encounter::Ground(_) => {}
                }
            }
            let Some(body) = self.actors.get(character).map(Actor::body) else { continue };
            events.extend(notices.into_iter().filter_map(|notice| match notice {
                Notice::Entered(trigger) => Some(Event::Entered { trigger, body }),
                Notice::Exited(trigger) => Some(Event::Left { trigger, body }),
                Notice::Touched(_) | Notice::Left(_) | Notice::Met(_) => None,
            }));
        }
    }
}

impl Engine {
    /// Somebody who walks, with all that is known of them.
    pub fn actor(&self, character: CharacterKey) -> Option<&Actor> {
        self.crowd.actors.get(character)
    }

    /// Everybody who walks.
    pub fn actors(&self) -> impl Iterator<Item = &Actor> {
        self.crowd.actors.values()
    }

    /// The same as [`actor`](Self::actor), to change what they do at once.
    pub fn actor_mut(&mut self, character: CharacterKey) -> Option<&mut Actor> {
        self.crowd.actors.get_mut(character)
    }

    /// Says which [surfaces](crate::shape::Material::surface) are stairs, which everybody can go up. `MATT` records have a flag
    /// for it.
    pub fn set_stairs(&mut self, surfaces: impl IntoIterator<Item = u32>) {
        self.crowd.stairs = surfaces.into_iter().collect();
    }

    pub(in crate::engine) fn add_actor(&mut self, character: &Character, pose: Pose) -> CharacterKey {
        let actor = Actor::new(self, character, pose);
        // A body that was just added is there. If it was not, the key would stand for nobody.
        actor.map_or_else(CharacterKey::default, |actor| self.crowd.actors.insert(actor))
    }

    pub(in crate::engine) fn remove_actor(&mut self, character: CharacterKey) {
        if let Some(actor) = self.crowd.actors.remove(character) {
            self.remove(actor.system());
        }
    }

    pub(in crate::engine) fn actor_state(&self, character: CharacterKey) -> Option<CharacterState> {
        self.crowd.actors.get(character).map(Actor::state)
    }

    pub(in crate::engine) fn steer_actor(&mut self, character: CharacterKey, steering: &Steering) {
        if let Some(actor) = self.crowd.actors.get_mut(character) {
            actor.steer(steering);
        }
    }

    /// Puts somebody elsewhere, or makes them anew if they have become another.
    pub(in crate::engine) fn replace_actor(&mut self, character: CharacterKey, settings: &Character, pose: Pose) {
        let mut crowd = std::mem::take(&mut self.crowd);
        if let Some(actor) = crowd.actors.get_mut(character) {
            if actor.character() == settings {
                actor.put(self, pose);
            } else {
                self.remove(actor.system());
                if let Some(new) = Actor::new(self, settings, pose) {
                    *actor = new;
                }
            }
        }
        self.crowd = crowd;
    }

    /// A whole step with everybody who walks.
    pub(in crate::engine) fn step_with_actors(&mut self, seconds: f32, events: &mut Vec<Event>) {
        let mut crowd = std::mem::take(&mut self.crowd);
        crowd.go(self, seconds, events);
        self.begin_step(seconds, events);
        let mut extra = Extra::default();
        crowd.walk(self, seconds, &mut extra, events);
        self.solve(&mut extra);
        self.finish();
        for actor in crowd.actors.values_mut() {
            actor.end(self);
        }
        self.crowd = crowd;
    }
}
