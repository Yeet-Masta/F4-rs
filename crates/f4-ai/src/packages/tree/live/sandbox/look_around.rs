//! What people find in a sandbox that they could do something with.

use f4_core::formulas::activities::Pastime;
use f4_forms::{
    Any, Forms, Link,
    keyword::Keyword,
    list::FormList,
    package::{PackageTarget, TargetChoice},
};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Chance, Sandbox, Stage, WaysIn};
use crate::packages::{
    places::{Area, Kind},
    range::Moment,
    tree::live::{Deed, Habits, Purpose, Resident},
};

impl Chance {
    fn new(pastime: Pastime) -> Self {
        Self { object: None, pastime: Some(pastime), weight: 1, furniture: None, score: 0 }
    }
}

impl<P: Clone + PartialEq, U, S> Sandbox<P, U, S> {
    /// Looks for everything that the person could do. Somebody who `is_beginning` does not have to wait for their turn.
    pub(super) fn look_around<R: Resident<Path = P>>(
        &mut self,
        is_beginning: bool,
        forms: &Forms,
        person: &mut R,
        habits: &Habits,
    ) {
        self.chances.clear();
        self.furniture.clear();
        person.act(Deed::ForgetSearches);
        self.searches = 0;
        (self.knows_seat, self.knows_bed) = (false, false);
        if self.stage == Stage::SeekingWays {
            self.stage = Stage::Ending;
        }

        let allowed = self.options.pastimes;
        if let Some(area) = &mut self.area
            && (is_beginning || person.may_look_around())
        {
            let position = area.find_position(person).unwrap_or(Vec3::MAX);
            let (area, radius) = (*area, search_radius(area, person, habits));
            person.count_look();
            let wait = person.random().between(habits.sandbox.least_rescan, habits.sandbox.most_rescan);
            self.look_at = Moment::after(person.now(), wait);
            let options = self.options;
            let is_usable = |person: &R, &object: &ReferenceKey| options.allow(object, &area, forms, person);
            if allowed.idle_markers {
                let mut markers = person.objects_near(position, radius, Kind::IdleMarker);
                markers.retain(|marker| is_usable(person, marker));
                markers.into_iter().for_each(|marker| self.consider_marker(marker, person));
            }
            // Who only eats finds no chair, unless they look for other furniture as well.
            if allowed.sitting || allowed.sleeping || allowed.special_furniture {
                let mut furniture = person.objects_near(position, radius, Kind::Furniture);
                furniture.retain(|furniture| is_usable(person, furniture));
                furniture.into_iter().for_each(|furniture| self.consider_furniture(furniture, person));
            }
        }
        if allowed.eating {
            self.add(Chance::new(Pastime::EatStanding));
        }
        if allowed.strolling {
            self.add(Chance::new(Pastime::Wandering));
        }
    }

    fn add(&mut self, chance: Chance) {
        let is_same = |other: &Chance| (other.object, other.pastime) == (chance.object, chance.pastime);
        if !self.chances.iter().any(is_same) {
            self.chances.push(chance);
        }
    }

    fn consider_marker(&mut self, marker: ReferenceKey, person: &impl Resident) {
        let changes_manner =
            person.idle_marker(marker).is_some_and(|record| record.archetype.or(record.flavor).is_some());
        if person.may_use(marker, false) && (person.has_idle_for(marker) || changes_manner) {
            self.add(Chance { object: Some(marker), ..Chance::new(Pastime::IdleMarker) });
        }
    }

    fn consider_furniture(&mut self, furniture: ReferenceKey, person: &impl Resident) {
        let Some(purpose) = person.purpose(furniture) else { return };
        if person.is_locked(furniture) || !person.may_use(furniture, false) || !person.can_use(furniture) {
            return;
        }
        let allowed = self.options.pastimes;
        let place = self.furniture.len() as u32;
        let chance = |pastime| Chance { object: Some(furniture), furniture: Some(place), ..Chance::new(pastime) };
        match purpose {
            Purpose::Bed if allowed.sleeping => {
                self.add(chance(Pastime::Sleeping));
                self.knows_bed = true;
            }
            Purpose::Special if allowed.special_furniture => self.add(chance(Pastime::Furniture)),
            Purpose::Seat => {
                if allowed.sitting {
                    self.add(chance(Pastime::Sitting));
                }
                if allowed.eating {
                    self.add(chance(Pastime::EatSitting));
                }
                self.knows_seat |= allowed.sitting || allowed.eating;
            }
            Purpose::Bed | Purpose::Special => {}
        }
        let has_walking_entry =
            person.ways_in(furniture).iter().flat_map(|place| &place.entries).any(|entry| has_steps(&entry.steps));
        self.furniture.push(WaysIn { tried: Some(0), path: None, entry: None, chance: 0, has_walking_entry });
    }
}

/// Whether people can get into furniture with this animation while they walk, as their steps fit to it.
pub(super) fn has_steps(steps: &f4_world::furniture::Steps) -> bool {
    steps.left.is_some() || steps.right.is_some()
}

/// How far around the middle of an area people look.
pub(super) fn search_radius(area: &Area, person: &impl Resident, habits: &Habits) -> f32 {
    let radius = area.outer_radius(person);
    if radius > 0.0 { radius } else { habits.sandbox.search_radius }
}

impl super::Options {
    /// Whether the person can have an object at all.
    fn allow(&self, object: ReferenceKey, area: &Area, forms: &Forms, person: &impl Resident) -> bool {
        let Some(presence) = person.presence(object) else { return false };
        let is_in_area = if area.is_round() {
            // The search has looked at the distance already.
            let middle = area.spot(person).map_or(f32::MAX, |spot| spot.position.z);
            self.has_level(presence.position.z - middle)
        } else {
            area.contains(object, person)
        };
        (!self.only_owned || person.may_use(object, true))
            && !presence.is_absent
            && person.is_offered(object)
            && is_in_area
            && self.usable.is_none_or(|usable| is_usable(&usable, object, presence.base, forms, person))
    }
}

/// Whether an object is what a package says that people can use.
fn is_usable(
    usable: &PackageTarget,
    object: ReferenceKey,
    base: Option<Link<Any>>,
    forms: &Forms,
    person: &impl Resident,
) -> bool {
    match usable.who {
        TargetChoice::Object(Some(wanted)) => {
            let is_wanted = |wanted: Link<Any>| {
                let keyword = Link::<Keyword>::new(wanted.id);
                base == Some(wanted) || forms.get(keyword).is_some() && person.has_keyword(object, keyword)
            };
            match forms.get(Link::<FormList>::new(wanted.id)) {
                Some(list) => list.data.forms.iter().flatten().copied().any(is_wanted),
                None => is_wanted(wanted),
            }
        }
        // The original looks at what kind of object the reference itself is, and not at what it is one of. So nothing is
        // of any kind but 0.
        TargetChoice::Kind(kind) => kind == 0,
        TargetChoice::Myself => object == person.me(),
        TargetChoice::Reference(_) | TargetChoice::Linked(_) | TargetChoice::Alias(_) | TargetChoice::Aliases(_) => {
            person.stands_for(usable) == Some(object)
        }
        TargetChoice::Object(None) | TargetChoice::Interrupt(_) | TargetChoice::Keyword(_) | TargetChoice::Nobody => {
            true
        }
    }
}
