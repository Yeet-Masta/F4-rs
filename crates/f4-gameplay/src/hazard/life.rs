//! What hazards do in each frame.

use f4_core::formulas::magic::Taper;
use f4_forms::{Any, Forms, Link, explosion::Hazard as Record};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Cast, Event, Hazard, HazardKey, Hazards, Rules, State, Surroundings};

impl Hazards {
    /// Lets time pass for all of them. `handle` gets what each does.
    ///
    /// The last one takes the place of one that is gone, so that the order changes.
    pub fn update(
        &mut self,
        seconds: f32,
        forms: &Forms,
        rules: &Rules,
        surroundings: &mut dyn Surroundings,
        mut handle: impl FnMut(HazardKey, Event),
    ) {
        let mut index = 0;
        while let Some(&key) = self.order.get(index) {
            let Some(hazard) = self.hazards.get_mut(key) else {
                self.order.swap_remove(index);
                continue;
            };
            let Some(record) = forms.get(hazard.record).map(|form| &form.data) else {
                index += 1;
                continue;
            };
            let mut frame =
                Frame { key, seconds, record, rules, surroundings: &mut *surroundings, handle: &mut handle };
            let before = hazard.state;
            let stays = hazard.update(&mut frame);
            let new = hazard.state.difference(before);
            self.waiting
                .extend([State::APPEARS, State::ENDS].into_iter().filter(|&it| new.contains(it)).map(|it| (key, it)));
            if stays {
                index += 1;
            } else {
                self.hazards.remove(key);
                self.order.swap_remove(index);
                handle(key, Event::Ended);
            }
        }
        for (key, what) in std::mem::take(&mut self.waiting) {
            let Some(hazard) = self.hazards.get_mut(key) else { continue };
            let Some(record) = forms.get(hazard.record).map(|form| &form.data) else { continue };
            let mut frame =
                Frame { key, seconds, record, rules, surroundings: &mut *surroundings, handle: &mut handle };
            if what == State::ENDS { hazard.stop(&mut frame) } else { hazard.appear(&mut frame) }
        }
    }
}

/// What one hazard needs to live through a frame.
struct Frame<'a> {
    key: HazardKey,
    seconds: f32,
    record: &'a Record,
    rules: &'a Rules,
    surroundings: &'a mut dyn Surroundings,
    handle: &'a mut dyn FnMut(HazardKey, Event),
}

impl Frame<'_> {
    fn tell(&mut self, event: Event) {
        (self.handle)(self.key, event);
    }
}

impl Hazard {
    /// Lets time pass, and gives whether it is still there.
    fn update(&mut self, frame: &mut Frame<'_>) -> bool {
        let presence = frame.surroundings.presence(frame.key, self);
        if presence.is_loading || !presence.is_cell_loaded {
            return true;
        }
        if !self.state.contains(State::SHOWN) {
            if presence.has_model {
                self.state |= State::APPEARS;
            }
            return true;
        }
        if self.state.contains(State::IS_OVER) {
            return false;
        }
        let is_stopping = self.state.contains(State::STOPS);
        if frame.record.light.is_some() {
            frame.tell(if is_stopping { Event::Faded(frame.seconds) } else { Event::Flickered(frame.seconds) });
        }
        if is_stopping {
            self.age += frame.seconds;
            self.state.set(State::IS_OVER, self.age > self.lifetime);
            return true;
        }
        if self.lifetime > 0.0 && self.lifetime < self.age {
            self.state |= State::ENDS;
        }
        self.age += frame.seconds;
        self.timer += frame.seconds;
        if self.timer >= frame.record.interval && presence.is_cell_ready {
            self.timer = 0.0;
            self.harm(frame);
        }
        true
    }

    /// Lets one see and hear it.
    fn appear(&mut self, frame: &mut Frame<'_>) {
        /// How far above its place the line to the ground begins.
        const ABOVE: f32 = 32.0;

        self.state |= State::SHOWN;
        if !frame.surroundings.presence(frame.key, self).has_model {
            return;
        }
        if frame.record.flags & Record::FALLS != 0 {
            let from = self.place.with_z(self.place.z + ABOVE);
            let to = self.place.with_z(self.place.z - frame.rules.longest_fall);
            self.place = frame.surroundings.ground(from, to).unwrap_or(self.place);
        }
        frame.tell(Event::Appeared(self.place));
        if let Some(light) = frame.record.light {
            frame.tell(Event::Lit(light));
        }
        if let Some(sound) = frame.record.sound {
            frame.tell(Event::Sounded(sound));
        }
    }

    /// Lets its model stop, if it has an animation for that. Otherwise it is over.
    fn stop(&mut self, frame: &mut Frame<'_>) {
        if self.state.intersects(State::STOPS | State::IS_OVER) {
            return;
        }
        frame.tell(Event::Silenced);
        if frame.surroundings.stops_slowly(frame.key, self) {
            self.state |= State::STOPS;
            self.age = 0.0;
            self.lifetime = frame.rules.seconds_to_stop;
        } else {
            self.state |= State::IS_OVER;
        }
    }

    /// Lets its spell work on everybody in its radius.
    fn harm(&self, frame: &mut Frame<'_>) {
        let Some(spell) = frame.record.spell else { return };
        let others =
            if frame.record.flags & Record::PLAYER_ONLY == 0 { frame.surroundings.people() } else { Vec::new() };
        for (who, place) in others.into_iter().chain(frame.surroundings.player()) {
            self.harm_one(who, place, spell, frame);
        }
    }

    fn harm_one(&self, who: ReferenceKey, place: Vec3, spell: Link<Any>, frame: &mut Frame<'_>) {
        let units = frame.rules.units_per_foot;
        let radius = units * self.radius;
        let is_spared = self.owner.is_some_and(|owner| owner == who || !frame.surroundings.is_enemy(who, owner));
        let distance_squared = self.place.distance_squared(place);
        if is_spared || distance_squared > radius * radius || frame.surroundings.is_affected(who, spell) {
            return;
        }
        let record = frame.record;
        let effectiveness = if record.flags & Record::TAPERS != 0 {
            let taper = Taper {
                duration: radius - record.full_radius * units,
                weight: record.taper_weight,
                curve: record.taper_curve,
            };
            taper.magnitude(1.0, radius - distance_squared.sqrt())
        } else {
            1.0
        };
        frame.tell(Event::Cast(Cast { spell, who, caster: self.owner, effectiveness, magnitude: self.magnitude }));
    }
}
