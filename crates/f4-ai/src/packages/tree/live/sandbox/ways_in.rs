//! Ways into furniture that one can walk without a stop.

use std::f32::consts::{PI, TAU};

use f4_core::maths;
use f4_navigation::{PathPoint, Spline};
use f4_world::{ReferenceKey, furniture::Entry};
use glam::Vec3;

use super::{Chance, Doing, Food, Preferences, Sandbox, Stage, WaysIn, look_around::has_steps, needs_furniture};
use crate::packages::tree::live::{Animation, Deed, FoundPath, Habits, Resident, Walk, WalkManner};

impl Chance {
    /// What it is about, if that is still there. Otherwise it is forgotten.
    fn object_there(&mut self, person: &impl Resident) -> Option<ReferenceKey> {
        self.object = self.object.filter(|&object| person.presence(object).is_some());
        self.object
    }
}

impl<P: Clone + PartialEq, U, S> Sandbox<P, U, S> {
    /// Looks for a smooth way into any furniture. The first one is taken. Returns whether the person gives up their way.
    pub(super) fn seek_ways<R: Resident<Path = P, Use = U, Stroll = S>>(
        &mut self,
        food: Food<'_>,
        person: &mut R,
        habits: &Habits,
    ) -> bool {
        /// How many ways are looked for at once, and how few are left when more are added.
        const MOST_SEARCHES: u32 = 5;
        const FEW_SEARCHES: u32 = 2;

        if self.searches <= FEW_SEARCHES {
            for _ in self.searches..MOST_SEARCHES {
                self.seek_way(person, habits);
            }
        }
        if self.searches == 0 {
            return self.enter_from_standing(food, person, habits);
        }
        while let Some(answer) = person.next_answer() {
            self.searches = self.searches.saturating_sub(1);
            let asked = self.furniture.iter_mut().find(|furniture| furniture.path.as_ref() == Some(&answer.path));
            let Some(asked) = asked else { continue };
            let chance = asked.chance;
            let object = self.chances.get_mut(chance as usize).and_then(|chance| chance.object_there(person));
            let can_go = object.is_some()
                && asked.entry.zip(answer.found).is_some_and(|((_, entry), found)| {
                    is_smooth(&found, entry.heading, person.occupied_furniture().is_some(), &habits.sandbox)
                });
            if !can_go {
                asked.path = None;
                continue;
            }
            self.stage = Stage::Approaching;
            self.choose(Some(chance), true, false, food, person, habits);
            person.act(Deed::ForgetSearches);
            self.searches = 0;
            if !self.pastime.is_some_and(needs_furniture) {
                return true;
            }
            self.path = Some(answer.path.clone());
            person.act(Deed::TakePath(answer.path.clone()));
            if let Some(Doing::Rest(rest)) = &mut self.doing {
                rest.follow(answer.path, person);
            }
            return false;
        }
        false
    }

    /// Chooses furniture without a way, as none was found. The person gets into it from standing beside it.
    fn enter_from_standing<R: Resident<Path = P, Use = U, Stroll = S>>(
        &mut self,
        food: Food<'_>,
        person: &mut R,
        habits: &Habits,
    ) -> bool {
        self.stage = Stage::Approaching;
        let Some(chosen) = self.choose(None, false, false, food, person, habits) else { return false };
        let Some(&Chance { object, pastime, furniture, .. }) = self.chances.get(chosen as usize) else { return false };
        let uses_furniture = pastime.is_some_and(needs_furniture);
        if object == person.occupied_furniture() || !uses_furniture {
            if uses_furniture {
                self.stage = Stage::Busy;
            }
            self.choose(Some(chosen), false, false, food, person, habits);
            return false;
        }

        self.stage = Stage::Approaching;
        let places = object.filter(|&object| person.presence(object).is_some()).map(|object| person.ways_in(object));
        let entry = places.into_iter().flatten().find_map(|place| {
            let entry = place.entries.iter().find(|entry| !has_steps(&entry.steps)).copied()?;
            Some((place.marker as u32, entry))
        });
        let ways_in = furniture.and_then(|place| self.furniture.get_mut(place as usize));
        let (Some(entry), Some(ways_in)) = (entry, ways_in) else { return true };
        ways_in.entry = Some(entry);
        self.choose(Some(chosen), true, false, food, person, habits);
        false
    }

    /// Looks for a way into some furniture, by chance. Each time that it is about the same, another way in is tried.
    fn seek_way(&mut self, person: &mut impl Resident<Path = P>, habits: &Habits) {
        let scores: Vec<u32> = self.chances.iter().map(|chance| self.search_score(chance, habits)).collect();
        let total = scores.iter().fold(0_u32, |total, &score| total.wrapping_add(score));
        if total == 0 {
            return;
        }
        let mut left = person.random().below(total) as i32;
        let chosen = scores.iter().position(|&score| {
            left = left.wrapping_sub(score as i32);
            left < 0
        });
        let Some(chosen) = chosen else { return };
        let object = self.chances[chosen].object_there(person);
        let furniture = self.chances[chosen].furniture;
        let Some(furniture) = furniture.and_then(|place| self.furniture.get_mut(place as usize)) else { return };
        let Some(object) = object else {
            furniture.tried = None;
            return;
        };

        let entries = reachable_entries(object, furniture.has_walking_entry, person, &habits.sandbox);
        let count = entries.len() as u32;
        // After a place that somebody uses, the original passes over the next one as well.
        let others = entries.into_iter().skip(furniture.tried.unwrap_or(0) as usize).step_by(2);
        for OpenEntry { number, place, entry } in others {
            // Places count by their order here, and not by their own number, as in the original.
            if person.user(object, number, false).is_some_and(|user| user != person.me()) {
                continue;
            }
            let path = person.search(&Walk {
                position: entry.position,
                space: person.presence(object).and_then(|presence| presence.space),
                radius: habits.arrival.marker,
                is_area: false,
                facing: Some((entry.heading, habits.nearness.furniture_angle.to_radians())),
                manner: WalkManner::IntoFurniture { keeps_walking: has_steps(&entry.steps) },
            });
            *furniture = WaysIn {
                tried: furniture.tried.map(|tried| tried + 1).filter(|&tried| tried < count),
                path: Some(path),
                entry: Some((place, entry)),
                chance: chosen as u32,
                has_walking_entry: furniture.has_walking_entry,
            };
            self.searches += 1;
            return;
        }
        furniture.tried = None;
    }

    /// How likely a way into some furniture is looked for next.
    fn search_score(&self, chance: &Chance, habits: &Habits) -> u32 {
        let furniture = chance.furniture.and_then(|place| self.furniture.get(place as usize));
        let Some(furniture) = furniture.filter(|_| chance.object != self.object) else { return 0 };
        if furniture.path.is_some() || furniture.tried.is_none() {
            0
        } else if furniture.has_walking_entry {
            chance.score as u32
        } else {
            (chance.score as f32 * habits.sandbox.standing_entry).ceil() as i64 as u32
        }
    }
}

/// A way into furniture that one can try.
struct OpenEntry {
    /// The order of its place among all that are free.
    number: u32,
    /// The place.
    place: u32,
    entry: Entry<Animation>,
}

/// The ways into furniture, the nearest first. Those that are too near to walk there do not count, and if one can get
/// in while walking, those for which one has to stand do not count either.
fn reachable_entries(
    furniture: ReferenceKey,
    only_walking: bool,
    person: &impl Resident,
    preferences: &Preferences,
) -> Vec<OpenEntry> {
    let position = person.presence(person.me()).map_or(Vec3::ZERO, |presence| presence.position);
    let distance = |entry: &Entry<_>| position.distance_squared(entry.position);
    let least = preferences.shortest_way * preferences.shortest_way;
    let mut entries: Vec<OpenEntry> = (0..)
        .zip(person.ways_in(furniture))
        .flat_map(|(number, place)| {
            let marker = place.marker as u32;
            place.entries.into_iter().map(move |entry| OpenEntry { number, place: marker, entry })
        })
        .filter(|OpenEntry { entry, .. }| (has_steps(&entry.steps) || !only_walking) && distance(entry) > least)
        .collect();
    entries.sort_by(|one, other| distance(&one.entry).total_cmp(&distance(&other.entry)));
    entries
}

/// Whether somebody can walk a way and go over into an animation at its end, where they have to look at `heading`,
/// without a turn or a stop. `is_seated` says whether they come out of furniture, which can lead them in one direction.
pub fn is_smooth(found: &FoundPath, heading: f32, is_seated: bool, preferences: &Preferences) -> bool {
    /// How far off the direction can be at the goal and at the start, in radians.
    const END_TOLERANCE: f32 = 0.18;
    const START_TOLERANCE: f32 = 0.7;
    /// Which part of the last curve is before the place where the direction is looked at, and of the first one.
    const NEARLY_THERE: f32 = 0.95;
    const JUST_BEGUN: f32 = 0.1;

    let points = &found.points[..];
    let [first, second, ..] = points else { return true };
    let [.., before, last] = points else { return true };
    let turn = |way: Vec3, heading: f32| maths::heading(way).map(|actual| turn_between(heading, actual));
    let Some(end_turn) = turn(last.position - Spline::new(before, last).point(NEARLY_THERE), heading) else {
        return true;
    };
    if end_turn >= END_TOLERANCE {
        return false;
    }

    let mut is_led = false;
    if is_seated {
        let led = found.starts.iter().filter_map(|&(position, heading)| Some((position, heading?)));
        is_led = led.clone().next().is_some();
        if is_led {
            let Some((_, heading)) = led.into_iter().find(|(position, _)| is_beside(*position, first)) else {
                return false;
            };
            let way = Spline::new(first, second).point(JUST_BEGUN) - first.position;
            if turn(way, heading).is_some_and(|turn| turn >= START_TOLERANCE) {
                return false;
            }
        }
    }
    let least = preferences.shortest_way + if is_led { 0.0 } else { preferences.start_walking };
    let length: f32 = points.windows(2).map(|ends| ends[1].position.distance(ends[0].position)).sum();
    length >= least
}

/// How far one turns from one heading to another, the shorter way around. Headings that are more than a full turn apart
/// count as further apart than they are, as in the original.
fn turn_between(from: f32, to: f32) -> f32 {
    let turn = (to - from).abs();
    if turn > PI { (TAU - turn).abs() } else { turn }
}

/// Whether a way begins at a position, as seen from above.
fn is_beside(position: Vec3, first: &PathPoint) -> bool {
    let way = (position - first.position).abs();
    way.x < 1.0 && way.y < 1.0
}
