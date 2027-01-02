//! Things that people notice and say something about, such as a work of art.
//!
//! Keywords make them attractive, and each keyword can have an [`AttractionRule`]. For some of them the observer has to
//! see the thing. That takes a line through the world, so [`Glimpses`] remembers the answers.

use std::collections::{HashMap, VecDeque};

use f4_core::{random::Random, settings};
use f4_forms::{
    Link,
    keyword::{AttractionRule, Keyword},
};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};

settings! {
    /// How things attract people.
    pub struct Attraction {
        /// Distance up to which things without a rule do.
        distance: f32 = Game("fDistanceforAttractionObject", 600.0),
        /// Seconds for which it is remembered that somebody sees a thing.
        remember_visible: f32 = Game("fAttractionObjectRememberVisible", 10.0),
        /// Seconds for which it is remembered that they do not.
        remember_hidden: f32 = Game("fAttractionObjectRememberOccluded", 1.0),
    }
}

/// What is remembered of a thing and somebody who may see it.
#[derive(Clone, Copy, Debug)]
struct Glimpse {
    is_visible: bool,
    until: TimeStamp,
    is_waiting: bool,
}

/// Who sees which things, as far as it was asked lately.
#[derive(Clone, Debug, Default)]
pub struct Glimpses {
    known: HashMap<(ActorKey, ReferenceKey), Glimpse>,
    waiting: VecDeque<(ActorKey, ReferenceKey)>,
}

impl Glimpses {
    /// Whether the observer sees a thing. If it is not known, or not any more, the answer is no, and the next
    /// [`run`](Self::run) finds it out.
    ///
    /// Ask only for things that are loaded, and for observers in loaded cells.
    pub fn sees(&mut self, observer: ActorKey, thing: ReferenceKey, clock: Clock) -> bool {
        let pair = (observer, thing);
        let new = Glimpse { is_visible: false, until: TimeStamp::NEVER, is_waiting: false };
        let glimpse = self.known.entry(pair).or_insert(new);
        if glimpse.until.elapsed(clock) < 0.0 {
            return glimpse.is_visible;
        }
        if !glimpse.is_waiting {
            glimpse.is_waiting = true;
            self.waiting.push_back(pair);
        }
        false
    }

    /// Finds out what was asked, the oldest question first. `look` gives nothing if one of the two is gone.
    ///
    /// `spent` says how many milliseconds this took so far. At least one question is answered.
    pub fn run(
        &mut self,
        settings: &Attraction,
        clock: Clock,
        mut spent: impl FnMut() -> f32,
        mut look: impl FnMut(ActorKey, ReferenceKey) -> Option<bool>,
    ) {
        const BUDGET: f32 = 0.5;

        while let Some(pair) = self.waiting.pop_front() {
            if let Some(is_visible) = look(pair.0, pair.1) {
                let seconds = if is_visible { settings.remember_visible } else { settings.remember_hidden };
                let until = TimeStamp::from_now(seconds, clock);
                self.known.insert(pair, Glimpse { is_visible, until, is_waiting: false });
            } else {
                self.known.remove(&pair);
            }
            if spent() > BUDGET {
                break;
            }
        }
    }

    /// Forgets everything.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// A thing near an observer that may attract them.
#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
    /// The thing. It is not disabled.
    pub thing: ReferenceKey,
    /// Its keyword that attracts this observer.
    pub keyword: Link<Keyword>,
    /// The rule of the keyword.
    pub rule: Option<&'a AttractionRule>,
    /// The square of the distance to the observer.
    pub distance_squared: f32,
}

/// When each keyword may attract somebody again. This holds for everybody together.
#[derive(Clone, Debug, Default)]
pub struct Pauses {
    until: HashMap<Link<Keyword>, TimeStamp>,
}

impl Pauses {
    /// Picks one of the things that attract an observer, each with the same chance. `sees` says whether the observer sees
    /// a thing. The keyword of the chosen one pauses afterwards, for as long as its rule says.
    pub fn choose(
        &mut self,
        settings: &Attraction,
        candidates: &[Candidate<'_>],
        clock: Clock,
        random: &mut Random,
        mut sees: impl FnMut(ReferenceKey) -> bool,
    ) -> Option<ReferenceKey> {
        let attractive: Vec<_> = candidates
            .iter()
            .filter(|candidate| self.attracts(settings, candidate, clock) && is_seen(candidate, &mut sees))
            .collect();
        // There are never that many things in one place.
        let count = u32::try_from(attractive.len()).ok().filter(|&count| count > 0)?;
        let chosen = attractive.get(random.below(count) as usize)?;
        if let Some(rule) = chosen.rule {
            let pause = random.between(rule.min_delay, rule.max_delay);
            self.until.insert(chosen.keyword, TimeStamp::from_now(pause, clock));
        }
        Some(chosen.thing)
    }

    fn attracts(&self, settings: &Attraction, candidate: &Candidate<'_>, clock: Clock) -> bool {
        let radius = candidate.rule.map_or(settings.distance, |rule| rule.radius);
        let is_for_fights = candidate.rule.is_some_and(|rule| rule.is_combat_target);
        let is_pausing = self.until.get(&candidate.keyword).is_some_and(|until| until.elapsed(clock) < 0.0);
        !is_for_fights && !is_pausing && candidate.distance_squared <= radius * radius
    }
}

fn is_seen(candidate: &Candidate<'_>, sees: impl FnOnce(ReferenceKey) -> bool) -> bool {
    !candidate.rule.is_some_and(|rule| rule.needs_sight) || sees(candidate.thing)
}
