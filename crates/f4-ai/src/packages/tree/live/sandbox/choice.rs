//! What people in a sandbox do next.

use f4_core::formulas::activities::Pastime;
use f4_forms::{Link, world::World};

use super::{Chance, Food, PASTIMES, Sandbox, Stage, WaysIn, fits, look_around::search_radius, needs_furniture};
use crate::packages::{
    places::{Area, Kind, Presence, Space},
    tree::live::{Deed, Habits, Resident, between},
};

impl<P: Clone + PartialEq, U, S> Sandbox<P, U, S> {
    /// Chooses what the person does next, and begins with it. Returns the place of it in [`Sandbox::chances`].
    ///
    /// Without a `chance`, one is chosen. If that is other furniture than now, the person [seeks a
    /// way](Stage::SeekingWays) into some first, and does not begin yet. With `uses_way_in`, they take the way that was
    /// found.
    pub(super) fn choose<R: Resident<Path = P, Use = U, Stroll = S>>(
        &mut self,
        chance: Option<u32>,
        uses_way_in: bool,
        is_beginning: bool,
        food: Food<'_>,
        person: &mut R,
        habits: &Habits,
    ) -> Option<u32> {
        (self.has_begun, self.chooses_again) = (true, false);
        let chosen = chance.or_else(|| self.choose_by_chance(is_beginning, food, person, habits));
        if self.stage == Stage::SeekingWays {
            return chosen;
        }
        let chance = chosen.and_then(|chosen| self.chances.get(chosen as usize).copied());
        let has_changed = chance.is_some_and(|chance| self.change_to(chance, uses_way_in, person, habits));
        if chance.is_none() {
            self.pastime = None;
        }
        match self.pastime {
            None => self.chooses_again = true,
            Some(pastime) if !has_changed => {
                self.duration = habits.pastimes.duration(pastime, self.options.energy, person.random());
                self.since = person.hour();
            }
            Some(_) => {}
        }

        if let Some(wanted) = self.wanted_now(person.day(), person.hour())
            && self.pastime.is_none_or(|pastime| !fits(pastime, wanted))
        {
            // All of it is in use, or cannot be reached.
            match wanted {
                Pastime::Sleeping => self.knows_bed = false,
                _ => self.knows_seat = false,
            }
        }
        if std::mem::take(&mut self.was_taken) && (!has_changed || self.pastime.is_none()) {
            self.chooses_again = false;
            self.begin_doing(Pastime::Wandering, None, person, habits);
        }
        chosen
    }

    /// Does not do what did not work, but anything else. Returns whether there is something.
    pub(super) fn choose_anything_else<R: Resident<Path = P, Use = U, Stroll = S>>(
        &mut self,
        food: Food<'_>,
        person: &mut R,
        habits: &Habits,
    ) -> bool {
        if let Some(object) = self.object.filter(|&object| person.presence(object).is_some()) {
            self.chances.iter_mut().filter(|chance| chance.object == Some(object)).for_each(|chance| chance.weight = 0);
        }
        self.choose(None, false, false, food, person, habits).is_some()
    }

    fn choose_by_chance<R: Resident<Path = P>>(
        &mut self,
        is_beginning: bool,
        food: Food<'_>,
        person: &mut R,
        habits: &Habits,
    ) -> Option<u32> {
        self.appointments.plan(person.day(), person.hour(), &habits.routine, person.random());
        if is_beginning || self.look_at.seconds_left(person.now()) <= 0.0 {
            self.look_around(is_beginning, food.forms, person, habits);
        }
        person.act(Deed::ForgetSearches);
        for WaysIn { path, tried, .. } in &mut self.furniture {
            (*path, *tried) = (None, Some(0));
        }
        let chosen = self.pick(person, habits)?;
        let chance = self.chances.get(chosen as usize)?;
        let is_there = |object: &_| person.presence(*object).is_some();
        if self.object.filter(is_there) != chance.object.filter(is_there) && chance.pastime.is_some_and(needs_furniture)
        {
            self.stage = Stage::SeekingWays;
        }
        Some(chosen)
    }

    /// Begins with something, unless the person does it already. Returns whether they have begun.
    fn change_to<R: Resident<Path = P, Use = U, Stroll = S>>(
        &mut self,
        chance: Chance,
        uses_way_in: bool,
        person: &mut R,
        habits: &Habits,
    ) -> bool {
        let Some(pastime) = chance.pastime else { return false };
        let (new, old) = {
            let is_there = |object: &_| person.presence(*object).is_some();
            (chance.object.filter(is_there), self.object.filter(is_there))
        };
        let goes_on = match (self.pastime, pastime) {
            (Some(Pastime::EatStanding), Pastime::EatSitting) => new == old || old.is_none(),
            (Some(Pastime::EatSitting), Pastime::EatStanding) => new == old || new.is_none(),
            (now, then) => now == Some(then) && new == old,
        };
        if goes_on {
            return false;
        }

        person.act(Deed::LookAhead);
        person.act(Deed::BeginAnew);
        let place_before = self.place;
        self.previous = self.object;
        if let Some(old) = old {
            person.reserve(old, place_before.into(), false);
        }
        self.begin_doing(pastime, chance.object, person, habits);
        self.weights.iter_mut().for_each(|weight| *weight = weight.saturating_add(1));
        if uses_way_in {
            let way_in = chance.furniture.and_then(|place| self.furniture.get(place as usize)?.entry);
            if let (Some((place, entry)), Some(furniture)) = (way_in, chance.object) {
                self.place = place as u8;
                person.act(Deed::ChooseWayIn { furniture, place, entry });
            }
        } else {
            self.place = new.and_then(|object| person.reserve_free(object)).unwrap_or(0) as u8;
        }
        if let Some(weight) = PASTIMES.iter().position(|&other| other == pastime) {
            self.weights[weight] = 1;
        }
        if pastime == Pastime::EatStanding {
            self.eat_where_they_were(place_before, person);
        }
        person.act(Deed::Target(self.object));
        self.since = person.hour();
        self.stage = Stage::Ending;
        true
    }

    /// Who eats stays at what they had before, if nobody else has taken it. Otherwise they do not eat.
    fn eat_where_they_were(&mut self, place: u8, person: &impl Resident) {
        let is_free = |&object: &_| {
            person.presence(object).is_some()
                && person.user(object, place.into(), true).is_none_or(|user| user == person.me())
        };
        match self.previous.filter(is_free) {
            Some(previous) => (self.object, self.place) = (Some(previous), place),
            None => self.pastime = None,
        }
    }

    /// Picks one of all chances, by how likely they are.
    fn pick(&mut self, person: &mut impl Resident, habits: &Habits) -> Option<u32> {
        let likely = self.likely_pastimes(person.day(), person.hour());
        let area = self.area?;
        let object = self.object.filter(|&object| person.presence(object).is_some());
        let (mut here, mut elsewhere) = (0_i32, 0_i32);
        for place in 0..self.chances.len() {
            let chance = self.chances[place];
            let (score, counts) = match self.score(&chance, &likely, &area, person, habits) {
                Score::Counts(score) => (score, true),
                Score::Never => (0, false),
                Score::ElsewhereInWorld => (chance.weight, false),
            };
            self.chances[place].score = score;
            if counts {
                let is_here = object.is_some() && chance.object == object;
                let total = if is_here { &mut here } else { &mut elsewhere };
                *total = total.wrapping_add(score);
            }
        }
        if elsewhere > 0
            && self.stage != Stage::Approaching
            && let Some(object) = object
        {
            // They do not choose the same again. Who eats at a table can go on sitting there, but for the same place.
            let is_furniture = person.presence(object).is_some_and(|it| it.kind == Kind::Furniture);
            for chance in self.chances.iter_mut().filter(|chance| chance.object == Some(object) && chance.score > 0) {
                let is_same_place = || {
                    let way_in = chance.furniture.and_then(|place| self.furniture.get(place as usize)?.entry);
                    way_in.is_none_or(|(place, _)| place == u32::from(self.place))
                };
                if !is_furniture || is_same_place() && chance.pastime != Some(Pastime::EatSitting) {
                    elsewhere = elsewhere.wrapping_sub(chance.score);
                    chance.score = 0;
                }
            }
        }
        let total = here.wrapping_add(elsewhere);
        if total == 0 {
            return None;
        }
        let mut left = person.random().integer_between(0, total);
        let chosen = self.chances.iter().position(|chance| {
            left = left.wrapping_sub(chance.score);
            left < 0
        });
        chosen.map(|chosen| chosen as u32)
    }

    /// How likely each pastime is. For an appointment, one is nearly certain.
    fn likely_pastimes(&self, day: u32, hour: f32) -> [i32; PASTIMES.len()] {
        const CERTAIN: i32 = 100_000;
        const EAT_ANYWHERE: i32 = 100;

        let wanted = self.wanted_now(day, hour);
        let mut number = 0;
        PASTIMES.map(|pastime| {
            let weight = i32::from(self.weights[number]);
            number += 1;
            match (wanted, pastime) {
                (Some(wanted), _) if wanted == pastime => CERTAIN,
                (Some(Pastime::EatSitting), Pastime::EatStanding) => EAT_ANYWHERE,
                (Some(_), _) => 1,
                // Nobody goes to bed just like that.
                (None, Pastime::Sleeping) => 0,
                (None, _) => weight,
            }
        })
    }

    fn score(
        &self,
        chance: &Chance,
        likely: &[i32; PASTIMES.len()],
        area: &Area,
        person: &impl Resident,
        habits: &Habits,
    ) -> Score {
        /// Added for furniture that others wait to use together with the person.
        const COMPLETES_GROUP: i32 = 100_000;

        let Some(pastime) = chance.pastime else { return Score::Never };
        let number = PASTIMES.iter().position(|&other| other == pastime);
        let weight = number.map_or(0, |number| likely[number]);
        let mut score = weight.wrapping_mul(chance.weight).max(0);
        if pastime == Pastime::EatStanding && !self.can_eat_here(person) {
            return Score::Never;
        }
        let Some((object, presence)) = chance.object.and_then(|object| Some((object, person.presence(object)?))) else {
            return Score::Counts(score);
        };
        if !is_near_area(&presence, area, person) {
            return Score::ElsewhereInWorld;
        }
        let radius = search_radius(area, person, habits);
        // The ground in triggers has been looked for when the person looked around.
        let middle = { *area }.find_position(person).unwrap_or(glam::Vec3::MAX);
        if presence.position.distance_squared(middle) > radius * radius {
            return Score::Never;
        }
        if (self.pastime, pastime) == (Some(Pastime::IdleMarker), Pastime::IdleMarker) {
            let least = habits.sandbox.marker_distance;
            let way = between(person.me(), object, person);
            if way.is_some_and(|way| way.length_squared() < least * least) {
                return Score::Never;
            }
        }
        if self.object != Some(object) && person.free_place(object, true).is_none() {
            return Score::Never;
        }
        if presence.kind == Kind::Furniture && person.completes_group(object) {
            score = score.wrapping_add(COMPLETES_GROUP);
        }
        if self.options.fills_scene {
            let distance = between(object, person.player(), person).map_or(f32::MAX, glam::Vec3::length);
            let (near, far) = (habits.sandbox.scene_near, habits.sandbox.scene_far);
            if distance >= near && distance <= far {
                score = score.wrapping_add((far + near - distance) as i32);
            }
        }
        Score::Counts(score)
    }

    /// Whether the person can eat where they are. They cannot without an object, or at furniture, for which there is a
    /// [pastime](Pastime::EatSitting) of its own.
    fn can_eat_here(&self, person: &impl Resident) -> bool {
        let presence = self.object.and_then(|object| Some((object, person.presence(object)?)));
        presence.is_some_and(|(object, presence)| {
            presence.kind != Kind::Furniture
                && person.user(object, self.place.into(), true).is_none_or(|user| user == person.me())
        })
    }
}

/// How likely something is.
enum Score {
    Counts(i32),
    /// It is not possible now.
    Never,
    /// It is in another room or world. The original leaves the weight as its score, and does not add that to the sum: so
    /// it can still be chosen, and then whatever comes last cannot.
    ElsewhereInWorld,
}

/// Whether something is in the room of an area. Outdoors, the worlds have to be the same.
fn is_near_area(thing: &Presence, area: &Area, person: &impl Resident) -> bool {
    let world_of = |space: Option<Space>| -> Option<Link<World>> {
        match space? {
            Space::World(world) => Some(world),
            Space::Room(_) => None,
        }
    };
    let area_space = area.cell(person).and(area.spot(person)).and_then(|spot| spot.space);
    let (is_room, thing_is_room) =
        (matches!(area_space, Some(Space::Room(_))), matches!(thing.space, Some(Space::Room(_))));
    if area_space.is_some() && thing.cell.is_some() && (is_room || thing_is_room) {
        return area_space == thing.space;
    }
    // Without a cell, the world of the area is that of the person.
    let space = area_space.or_else(|| person.presence(person.me())?.space);
    world_of(space) == world_of(thing.space)
}
