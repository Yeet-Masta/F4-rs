//! What one sees and hears once the model of an explosion is there.

use f4_forms::explosion::Explosion as Record;
use glam::Vec3;

use super::{Event, Explosion, Model, Moment, State};

impl Explosion {
    /// Lets it appear as soon as its model is loaded, and gives whether one sees it by now.
    pub(super) fn appear(&mut self, moment: &mut Moment<'_>) -> bool {
        if !self.state.contains(State::KNOWS_WATER) {
            let is_under_water = self.state.contains(State::UNDER_WATER) || self.is_under_water(moment);
            self.state.set(State::UNDER_WATER, is_under_water);
            self.state |= State::KNOWS_WATER;
        }
        if self.state.contains(State::SHOWN) {
            return true;
        }
        let Model::Ready { blast_radius, seconds, reaches_at } = moment.surroundings.model(self) else { return false };
        self.state |= State::SHOWN;
        let rules = &moment.rules.explosions;

        let vats_camera = moment.surroundings.vats_camera();
        let viewer = vats_camera.unwrap_or_else(|| moment.surroundings.player().1);
        let is_hidden = self.power(viewer.distance(self.place)) > rules.image_swap_power
            && !self.state.contains(State::SPARES_IMAGE);
        if is_hidden {
            moment.events.push(Event::FilledImage);
        }
        let fitting = blast_radius.map_or(1.0, |radius| self.outer_radius / radius);
        if let Some(seconds) = seconds.filter(|&seconds| self.seen_for < seconds) {
            self.seen_for = seconds;
        }
        moment.events.push(Event::Appeared { scale: (fitting * self.scale).abs(), is_hidden });
        // On slow computers, the original does without.
        if let Some(light) = self.design.light.filter(|_| moment.seconds < rules.longest_frame_with_light)
            && self.age < self.seen_for
        {
            self.is_lit = true;
            moment.events.push(Event::Lit(light));
        }
        self.reaches_at = reaches_at;

        moment.events.push(Event::Noticed);
        if self.sound(moment) && vats_camera.is_none() {
            moment.events.push(Event::Shook(rules.shake_per_radius * self.outer_radius));
        }
        if self.state.contains(State::UNDER_WATER) {
            let level = moment.surroundings.water_level(self.place);
            moment.events.push(Event::Splashed {
                place: self.place.with_z(level.unwrap_or(self.place.z)),
                scale: self.outer_radius / rules.splash_radius,
                angle: moment.random.angle(),
            });
        }
        moment.events.push(Event::ThrewDebris { lift: rules.lift });
        if rules.is_reflected {
            moment.events.push(Event::Reflected);
        }
        true
    }

    /// Plays its sounds, and below water those of the explosion for that as well. Gives whether one can be heard.
    fn sound(&mut self, moment: &mut Moment<'_>) -> bool {
        let under_water = self.state.contains(State::UNDER_WATER).then(|| moment.surroundings.sounds_under_water());
        let sounds = self.design.sounds.into_iter().chain(under_water.into_iter().flatten()).flatten();
        let mut is_heard = false;
        for sound in sounds {
            is_heard |= moment.surroundings.play(self, sound);
        }
        is_heard
    }

    /// Whether most of it is below water: that of the cell, or an object that is water.
    fn is_under_water(&self, moment: &Moment<'_>) -> bool {
        /// The flag of records that are the same below water.
        const IGNORES_WATER: u32 = 1 << 10;
        if self.is_distant || self.design.is(IGNORES_WATER) {
            return false;
        }
        let top = self.place.z + moment.rules.explosions.water_part * self.outer_radius;
        let is_below = |level: f32| top < level;
        moment.surroundings.water_level(self.place).is_some_and(is_below)
            || moment.surroundings.water_objects(self.place).iter().any(|place: &Vec3| is_below(place.z))
    }
}

const _: () = assert!(Record::PERMANENT == 1 << 9, "the flag after it says that water does not count");
