//! Somebody guards something, or keeps an eye on others.

use f4_core::settings;
use f4_forms::{
    Any, Forms, Link,
    package::{PackageTarget, TargetChoice},
};
use f4_world::{ReferenceKey, time::Clock};

use super::{
    Deed, Doer, Given, is_in_same_space,
    suspicion::{Attention, Search, Strangers, Suspicion},
    there,
};
use crate::{
    detection::Awareness,
    packages::{
        choose::Closeness,
        inputs::{Value, kept},
        places::{Area, Kind, Surroundings},
        tree::Outcome,
    },
};

settings! {
    /// How guards watch.
    pub struct Vigilance {
        /// For how many seconds a guard remembers somebody whom they do not notice any more.
        memory: f32 = Game("fWarningTimer", 5.0),
    }
}

/// Somebody who watches others.
pub trait Watcher: Doer {
    /// Everybody of whom they know, in the order in which they got to know them.
    fn known(&self) -> Vec<ReferenceKey>;

    /// Asks for a look at somebody with [`Priority::High`](crate::detection::Priority::High), and gives what they know
    /// of them, if they know them at all.
    fn notice(&mut self, person: ReferenceKey) -> Option<Awareness>;

    /// Whether they would attack somebody who does not leave.
    fn is_enemy(&mut self, person: ReferenceKey) -> bool;

    /// Whether they [count](Deed::SuspectPlayer) as a guard who suspects the player.
    fn suspects_player(&self) -> bool;
}

/// What a guard is like in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sentry {
    /// How closely the game looks at them.
    pub closeness: Closeness,
    /// Whether there is so much to do in the scene that guards have to wait.
    pub is_scene_busy: bool,
    /// The time now.
    pub clock: Clock,
}

/// Somebody guards a thing or an area. Who comes too close is warned to leave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Guard {
    /// Where they only warn somebody.
    pub warned_area: Option<Area>,
    /// What they guard. Here they attack who does not leave.
    pub guarded_area: Option<Area>,
    /// Where they attack at once.
    pub attacked_area: Option<Area>,
    /// From where they warn, if that is not what they guard.
    pub warning_place: Option<Area>,
}

/// Somebody has to be warned.
#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    /// Who.
    pub person: ReferenceKey,
    /// What the area is about that they came into.
    pub thing: Option<ReferenceKey>,
    /// Whom the guard suspects, if not everybody.
    pub suspects: Option<PackageTarget>,
    /// The areas.
    pub guard: Guard,
}

/// The places of the inputs that both ways to guard have.
mod input {
    pub(super) const GUARDED: usize = 0;
    pub(super) const SUSPECTS: usize = 1;
    pub(super) const WARNED: usize = 2;
    pub(super) const ATTACKED: usize = 3;
    pub(super) const WARNING_PLACE: usize = 4;
}

impl Guard {
    /// Guards something for a frame. This never ends, unless there is nothing to guard.
    ///
    /// The package says how far around it the guard warns somebody, and how far around it they attack at once.
    pub fn go_on(
        &mut self,
        given: &Given<'_, impl Strangers>,
        sentry: &Sentry,
        vigilance: &Vigilance,
        forms: &Forms,
        watcher: &mut impl Watcher,
    ) -> Outcome {
        if sentry.is_scene_busy {
            return Outcome::Continues;
        }
        if !self.look_up_thing(given) {
            return Outcome::Failed;
        }
        self.watch(given, sentry, vigilance, forms, watcher);
        Outcome::Continues
    }

    /// Guards areas for a frame, which the package names one by one. This never ends.
    pub fn go_on_in_areas(
        &mut self,
        given: &Given<'_, impl Strangers>,
        sentry: &Sentry,
        vigilance: &Vigilance,
        forms: &Forms,
        watcher: &mut impl Watcher,
    ) -> Outcome {
        if !sentry.is_scene_busy {
            self.look_up_areas(given);
            self.watch(given, sentry, vigilance, forms, watcher);
        }
        Outcome::Continues
    }

    fn is_valid(&self, world: &impl Surroundings) -> bool {
        self.guarded_area.is_some_and(|area| area.is_valid(world))
    }

    /// Looks up the areas around a thing, if it is not known or has gone. Returns whether the package has any thing.
    fn look_up_thing(&mut self, given: &Given<'_, impl Strangers>) -> bool {
        let world = given.finder.world;
        if self.is_valid(world) {
            return true;
        }
        self.guarded_area = given.area(input::GUARDED);
        let Some(guarded) = self.guarded_area else { return false };
        let reaching = |radius| {
            let mut area = kept(&guarded, given.finder);
            area.set_radius(radius);
            Some(area)
        };
        self.warned_area = reaching(given.float(input::WARNED).unwrap_or_else(|| guarded.outer_radius(world)));
        self.attacked_area = reaching(given.float(input::ATTACKED).unwrap_or(0.0));
        self.warning_place = given.area(input::WARNING_PLACE);
        true
    }

    /// The same for areas that the package names.
    fn look_up_areas(&mut self, given: &Given<'_, impl Strangers>) {
        if !self.is_valid(given.finder.world) {
            *self = Self {
                guarded_area: given.area(input::GUARDED),
                warned_area: given.area(input::WARNED),
                attacked_area: given.area(input::ATTACKED),
                warning_place: given.area(input::WARNING_PLACE),
            };
        }
    }

    fn watch<W: Strangers>(
        &self,
        given: &Given<'_, W>,
        sentry: &Sentry,
        vigilance: &Vigilance,
        forms: &Forms,
        watcher: &mut impl Watcher,
    ) {
        let (world, me) = (given.finder.world, given.finder.person);
        let Some(area) = self.guarded_area.filter(|area| area.is_valid(world)) else { return };
        if sentry.closeness != Closeness::High || !is_in_same_space(&area, me, world) {
            return;
        }
        let suspects = match given.value(input::SUSPECTS) {
            Some(&Value::Target(target)) => Some(target),
            _ => None,
        };
        let suspicion = Suspicion { of: suspects.filter(|who| says_whom(who, me, world)), finder: given.finder, forms };
        let thing = there(area.reference(), world).map(|(thing, _)| thing);
        let mut guarded = thing;
        if let Some(thing) = thing {
            let holder = there(world.holder(thing), world).map(|(holder, _)| holder);
            if let Some(holder) = holder {
                guarded = Some(holder);
                watcher.act(Deed::TakeTarget(holder));
            }
            watcher.act(Deed::GuardThing(holder.unwrap_or(thing)));
        }
        let search = Search {
            suspicion: &suspicion,
            guarded,
            warned_area: self.warned_area,
            guarded_area: Some(area),
            warned: None,
            attention: Attention { seconds: vigilance.memory, clock: sentry.clock },
        };
        let found = search.find(watcher);
        if !watcher.suspects_player() && suspicion.is_about(world.player()) {
            watcher.act(Deed::SuspectPlayer(true));
        }
        if let Some(person) = found {
            let suspects = suspicion.of;
            watcher.act(Deed::Warn(Warning { person, thing, suspects, guard: self.clone() }));
        }
    }

    /// Whether what they guard is one of these forms: the thing, what it is one of, or the cell of a place without a
    /// thing. The game asks this for the condition `GetIsWarningAbout`.
    pub fn guards_any(&mut self, given: &Given<'_, impl Strangers>, forms: &[Link<Any>]) -> bool {
        self.look_up_thing(given);
        self.is_around_any(forms, given.finder.world)
    }

    /// The same for who guards areas.
    pub fn guards_any_in_areas(&mut self, given: &Given<'_, impl Strangers>, forms: &[Link<Any>]) -> bool {
        self.look_up_areas(given);
        self.is_around_any(forms, given.finder.world)
    }

    fn is_around_any(&self, forms: &[Link<Any>], world: &impl Surroundings) -> bool {
        let Some(area) = self.guarded_area else { return false };
        if let Some((thing, presence)) = there(area.reference(), world) {
            let is_it = |form: &Link<Any>| Some(form.id) == world.id(thing) || Some(*form) == presence.base;
            forms.iter().any(is_it)
        } else {
            area.cell(world).is_some_and(|cell| forms.iter().any(|form| form.id == cell.id))
        }
    }

    /// Ends it.
    pub fn stop(self, doer: &mut impl Doer) {
        doer.act(Deed::SuspectPlayer(false));
    }
}

/// Whether the package says at all whom guards suspect. If not, they suspect everybody.
///
/// A kind that the game does not know should be the same, but lets them suspect nobody, as in the original.
fn says_whom(target: &PackageTarget, me: ReferenceKey, world: &impl Surroundings) -> bool {
    match target.who {
        TargetChoice::Object(None) | TargetChoice::Kind(0) => false,
        TargetChoice::Linked(keyword) => world.linked(me, keyword.map(|keyword| Link::new(keyword.id))).is_some(),
        TargetChoice::Reference(_)
        | TargetChoice::Object(Some(_))
        | TargetChoice::Kind(_)
        | TargetChoice::Alias(_)
        | TargetChoice::Interrupt(_)
        | TargetChoice::Myself
        | TargetChoice::Keyword(_)
        | TargetChoice::Aliases(_)
        | TargetChoice::Nobody => true,
    }
}

/// Somebody keeps an eye on others: who comes into an area is followed and watched.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeepAnEyeOn {
    /// Where they begin to follow somebody.
    pub observed_area: Option<Area>,
    /// Where they stop.
    pub final_area: Option<Area>,
}

impl KeepAnEyeOn {
    /// The places of the inputs.
    const TARGETS: usize = 0;
    const OBSERVED: usize = 1;
    const FINAL: usize = 2;

    /// Goes on for a frame. This never ends, unless there is no area to observe.
    pub fn go_on(
        &mut self,
        given: &Given<'_, impl Strangers>,
        closeness: Closeness,
        watcher: &mut impl Watcher,
    ) -> Outcome {
        let (world, me) = (given.finder.world, given.finder.person);
        if !self.observed_area.is_some_and(|area| area.is_valid(world)) {
            self.observed_area = given.area(Self::OBSERVED);
            self.final_area = given.area(Self::FINAL);
        }
        let Some(observed) = self.observed_area.filter(|area| area.is_valid(world)) else { return Outcome::Failed };
        let is_absent = given.person().is_none_or(|person| person.is_absent);
        if closeness != Closeness::High || is_absent {
            return Outcome::Continues;
        }
        let target = given.everybody(Self::TARGETS).into_iter().find(|&target| {
            target != me
                && there(Some(target), world).is_some_and(|(_, presence)| presence.kind == Kind::Actor)
                && world.bearing(target).matters()
                && observed.contains(target, world)
                && !self.final_area.is_some_and(|area| area.contains(target, world))
                && watcher.notice(target).is_some_and(|awareness| is_lost_from_sight(&awareness))
        });
        if let Some(target) = target {
            let [while_in, until_in] = [Self::OBSERVED, Self::FINAL].map(|place| given.value(place).cloned());
            watcher.act(Deed::Watch { target, while_in, until_in });
        }
        Outcome::Continues
    }
}

/// Whether somebody was noticed some time, but something is between them now.
fn is_lost_from_sight(awareness: &Awareness) -> bool {
    // Since the clock began: what was never noticed has a time below zero.
    let noticed_at = awareness.noticed_at.saved(Clock::default());
    noticed_at > 0.0 && !awareness.unobstructed
}
