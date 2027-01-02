//! Who knows what about whom, and when each pair is looked at.

use std::collections::{BTreeMap, HashMap};

use f4_formats::Result;
use f4_forms::FormId;
use f4_save::{Reader, Writer};
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;
use slotmap::{SecondaryMap, SlotMap};

use super::{
    awareness::{Awareness, Cause, Look, Memory},
    queue::{self, Priority, Queue},
};

slotmap::new_key_type! {
    /// Holds on to what one observer knows of one target.
    pub struct KnowledgeKey;
}

/// Somebody, and whom they may notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pair {
    /// Who sees and hears.
    pub observer: ActorKey,
    /// Who may be noticed.
    pub target: ActorKey,
}

/// What somebody thinks of somebody else when it comes to a fight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FightReaction {
    /// Nothing.
    #[default]
    Neutral,
    /// They fight them.
    Enemy,
    /// They help them.
    Ally,
    /// They help them, and forgive them more.
    Friend,
}

impl FightReaction {
    /// Whether the two are on the same side.
    pub fn is_friendly(self) -> bool {
        match self {
            Self::Ally | Self::Friend => true,
            Self::Neutral | Self::Enemy => false,
        }
    }
}

/// What one observer knows of one target, and who wants to hear of it. `L` names a listener.
#[derive(Clone, Debug)]
pub struct Knowledge<L> {
    pair: Pair,
    /// What the observer thinks of the target, as far as it was worked out.
    pub reaction: FightReaction,
    /// The damage that the observer does to the target in each second, as far as it was worked out.
    pub damage_per_second: Option<f32>,
    awareness: Option<Awareness>,
    listeners: Vec<L>,
    due: Option<TimeStamp>,
    is_over: bool,
    /// Whether the observer still has it. Otherwise it only waits for its listeners to hear that it is over.
    is_kept: bool,
}

impl<L: Copy + PartialEq> Knowledge<L> {
    fn new(pair: Pair) -> Self {
        Self {
            pair,
            reaction: FightReaction::default(),
            damage_per_second: None,
            awareness: None,
            listeners: Vec::new(),
            due: None,
            is_over: false,
            is_kept: true,
        }
    }

    /// Whom it is about.
    pub fn pair(&self) -> Pair {
        self.pair
    }

    /// What the observer remembers, however old it is.
    pub fn awareness(&self) -> Option<&Awareness> {
        self.awareness.as_ref()
    }

    /// Who hears of changes, in the order in which they do.
    pub fn listeners(&self) -> &[L] {
        &self.listeners
    }

    /// When the pair is looked at next.
    pub fn due(&self) -> Option<TimeStamp> {
        self.due
    }

    /// Whether one of the two was gone at some time. All listeners leave then.
    pub fn is_over(&self) -> bool {
        self.is_over
    }
}

/// What a listener does when something happens to knowledge that they listen to.
pub trait Hearers<L> {
    /// The pair was looked at. Gives how soon the listener wants to hear again, or nothing to hear no more.
    fn hear(&mut self, listener: L, knowledge: &Knowledge<L>) -> Option<Priority>;

    /// The listener began to listen. This comes before the first [`hear`](Self::hear).
    fn joined(&mut self, _listener: L, _pair: Pair) {}

    /// The listener does not listen any more.
    fn left(&mut self, _listener: L, _pair: Pair) {}
}

/// What looking at a pair gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glance {
    /// One of the two is gone, or the observer is disabled. That ends the knowledge for its listeners.
    Gone,
    /// They are too far from each other or from the player, or detection is turned off.
    Skipped,
    /// The observer looked.
    Looked(Look),
}

/// What everybody knows of everybody else. `L` names a listener.
#[derive(Clone, Debug)]
pub struct Detection<L> {
    knowledge: SlotMap<KnowledgeKey, Knowledge<L>>,
    keys: HashMap<Pair, KnowledgeKey>,
    /// In the order of the targets' numbers, in which the original goes through them.
    of_observer: SecondaryMap<ActorKey, BTreeMap<FormId, KnowledgeKey>>,
    queue: Queue,
    changed: Vec<KnowledgeKey>,
    unlit: Vec<ActorKey>,
}

impl<L> Default for Detection<L> {
    fn default() -> Self {
        Self {
            knowledge: SlotMap::with_key(),
            keys: HashMap::new(),
            of_observer: SecondaryMap::new(),
            queue: Queue::default(),
            changed: Vec::new(),
            unlit: Vec::new(),
        }
    }
}

impl<L: Copy + PartialEq> Detection<L> {
    /// What the observer knows of the target, if they ever had to do with each other.
    pub fn find(&self, pair: Pair) -> Option<KnowledgeKey> {
        self.keys.get(&pair).copied()
    }

    /// What the observer knows of the target. Starts with nothing if there is none, where `target` is the target's
    /// number. Nobody knows anything of themselves.
    pub fn know(&mut self, pair: Pair, target: FormId) -> Option<KnowledgeKey> {
        if pair.observer == pair.target {
            return None;
        }
        if let Some(key) = self.find(pair) {
            return Some(key);
        }
        // Nothing if the observer is gone: there is a newer key in the same place.
        let known = self.of_observer.entry(pair.observer)?.or_default();
        let key = self.knowledge.insert(Knowledge::new(pair));
        self.keys.insert(pair, key);
        if let Some(former) = known.insert(target, key) {
            self.abandon(former);
        }
        Some(key)
    }

    /// The knowledge, if it is still there.
    pub fn get(&self, key: KnowledgeKey) -> Option<&Knowledge<L>> {
        self.knowledge.get(key)
    }

    /// The knowledge to change, if it is still there.
    pub fn get_mut(&mut self, key: KnowledgeKey) -> Option<&mut Knowledge<L>> {
        self.knowledge.get_mut(key)
    }

    /// All that an observer knows, in the order of the targets' numbers.
    pub fn known_by(&self, observer: ActorKey) -> impl Iterator<Item = &Knowledge<L>> {
        self.of_observer.get(observer).into_iter().flat_map(BTreeMap::values).filter_map(|&key| self.get(key))
    }

    /// What the observer knows now, if it is not too old for `priority`. Another look is asked for if it is, and also if
    /// it soon will be.
    pub fn request(&mut self, key: KnowledgeKey, priority: Priority, clock: Clock) -> Option<Awareness> {
        let knowledge = self.knowledge.get(key)?;
        let mut awareness = knowledge.awareness;
        if let Some(known) = awareness {
            let age = known.looked_at.elapsed(clock);
            if knowledge.due.is_some() {
                return awareness;
            }
            if age > priority.longest() {
                awareness = None;
            } else if age <= priority.interval() {
                return awareness;
            }
        }
        self.look_at(key, TimeStamp::now(clock));
        awareness
    }

    /// Whether the observer knows where the target is now. For somebody whose group fights the target, the level of the
    /// group counts instead.
    pub fn notices(&mut self, key: KnowledgeKey, clock: Clock) -> bool {
        self.request(key, Priority::Low, clock).is_some_and(|known| known.levels.highest() > 0)
    }

    /// Asks for a look at some time. The sooner one counts if somebody else has asked too.
    pub fn look_at(&mut self, key: KnowledgeKey, due: TimeStamp) {
        let Some(knowledge) = self.knowledge.get_mut(key) else { return };
        match knowledge.due {
            None => {
                knowledge.due = Some(due);
                self.queue.add(due, key);
                self.unlit.push(knowledge.pair.target);
            }
            Some(before) if queue::is_later(before, due) => {
                knowledge.due = Some(due);
                self.queue.hurry(due, key);
            }
            Some(_) => {}
        }
    }

    /// Lets a listener hear of every look from now on. With a `priority` they hear at once what is known, if it is not
    /// too old for that.
    pub fn listen(
        &mut self,
        key: KnowledgeKey,
        listener: L,
        priority: Option<Priority>,
        clock: Clock,
        hearers: &mut impl Hearers<L>,
    ) {
        let Some(knowledge) = self.knowledge.get_mut(key) else { return };
        hearers.joined(listener, knowledge.pair);
        let is_recent = |priority: Priority| {
            knowledge.awareness.is_some_and(|known| known.looked_at.elapsed(clock) < priority.longest())
        };
        let due = if priority.is_some_and(is_recent) {
            let Some(next) = hearers.hear(listener, knowledge) else {
                hearers.left(listener, knowledge.pair);
                return;
            };
            TimeStamp::from_now(next.interval(), clock)
        } else {
            TimeStamp::now(clock)
        };
        if !knowledge.listeners.contains(&listener) {
            knowledge.listeners.push(listener);
        }
        self.look_at(key, due);
    }

    /// Lets a listener hear no more.
    pub fn stop_listening(&mut self, key: KnowledgeKey, listener: L, hearers: &mut impl Hearers<L>) {
        let Some(knowledge) = self.knowledge.get_mut(key) else { return };
        if let Some(place) = knowledge.listeners.iter().position(|&other| other == listener) {
            hearers.left(listener, knowledge.pair);
            // The last one takes the place, as in the original.
            knowledge.listeners.swap_remove(place);
        }
    }

    /// Lets somebody look around at those who are `near`: the `listener` of the observer hears of each of whom they
    /// have a reason to.
    ///
    /// The player does not do this. They come last in the list of the others.
    pub fn look_around(
        &mut self,
        observer: ActorKey,
        near: impl IntoIterator<Item = Near>,
        listener: L,
        clock: Clock,
        hearers: &mut impl Hearers<L>,
    ) {
        for Near { target, id, matters } in near {
            let pair = Pair { observer, target };
            if matters {
                let Some(key) = self.know(pair, id) else { continue };
                if self.get(key).is_some_and(|knowledge| !knowledge.listeners.contains(&listener)) {
                    self.listen(key, listener, Some(Priority::Normal), clock, hearers);
                }
            } else if let Some(key) = self.find(pair) {
                self.stop_listening(key, listener, hearers);
            }
        }
    }

    /// Makes an observer forget everybody who is gone, and what is too old of everybody else.
    pub fn forget_old(
        &mut self,
        observer: ActorKey,
        memory: &Memory,
        clock: Clock,
        is_there: impl Fn(ActorKey) -> bool,
    ) {
        let Some(known) = self.of_observer.get_mut(observer) else { return };
        let mut gone = Vec::new();
        known.retain(|_, &mut key| {
            let Some(knowledge) = self.knowledge.get_mut(key) else { return false };
            if !is_there(knowledge.pair.target) {
                gone.push(key);
                return false;
            }
            let is_old = |known: &Awareness| known.looked_at.elapsed(clock) > memory.forget_after;
            if knowledge.awareness.as_ref().is_some_and(is_old) {
                knowledge.awareness = None;
            }
            true
        });
        gone.into_iter().for_each(|key| self.abandon(key));
    }

    /// Makes an observer forget what they remember of all others. Who listens still does.
    pub fn forget_all(&mut self, observer: ActorKey) {
        for key in self.of_observer.get(observer).into_iter().flat_map(BTreeMap::values) {
            if let Some(knowledge) = self.knowledge.get_mut(*key) {
                knowledge.awareness = None;
            }
        }
    }

    /// Takes away all that an observer knew, as they are gone or too far away to notice anything.
    pub fn remove(&mut self, observer: ActorKey) {
        for key in self.of_observer.remove(observer).into_iter().flat_map(BTreeMap::into_values) {
            self.abandon(key);
        }
    }

    /// Forgets all knowledge, without a word to those who listen: another game begins.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Looks at the pairs whose time has come.
    ///
    /// `spent` says how many milliseconds this took so far. If there is time left, pairs that are due soon come early. If
    /// there is none, the rest waits for the next frame.
    pub fn run(&mut self, clock: Clock, mut spent: impl FnMut() -> f32, mut look: impl FnMut(Pair) -> Glance) {
        /// Milliseconds for everybody together.
        const BUDGET: f32 = 2.0;
        /// Milliseconds from which on nobody comes early. Somebody who is due in some seconds has that much less: the
        /// original takes the one from the other.
        const TIME_FOR_EARLY: f32 = 0.5;

        while let Some((due, _)) = self.queue.first() {
            let wait = queue::wait(due, clock);
            if wait > 0.0 && spent() > TIME_FOR_EARLY - wait {
                break;
            }
            let Some(key) = self.queue.pop() else { break };
            self.look(key, clock, &mut look);
            if spent() > BUDGET {
                break;
            }
        }
    }

    fn look(&mut self, key: KnowledgeKey, clock: Clock, look: impl FnOnce(Pair) -> Glance) {
        let Some(knowledge) = self.knowledge.get_mut(key) else { return };
        knowledge.due = None;
        let before = knowledge.awareness;
        // It is not if the pair was looked at in this moment, or if the observer was made to notice the target.
        if before.is_none_or(|known| known.looked_at.elapsed(clock) > 0.0) {
            let glance = if knowledge.is_kept { look(knowledge.pair) } else { Glance::Gone };
            let result = match glance {
                Glance::Looked(result) => result,
                Glance::Skipped => Look::NOTHING,
                Glance::Gone => {
                    knowledge.is_over = true;
                    Look::NOTHING
                }
            };
            knowledge.awareness = Some(before.unwrap_or_default().after(&result, clock));
        }
        self.report(key);
    }

    /// Lets everybody who listens hear what has changed, and asks for the looks that they want next.
    pub fn tell(&mut self, clock: Clock, hearers: &mut impl Hearers<L>) {
        for key in std::mem::take(&mut self.changed) {
            let Some(knowledge) = self.knowledge.get_mut(key) else { continue };
            let mut soonest = None;
            let mut place = 0;
            while let Some(&listener) = knowledge.listeners.get(place) {
                match hearers.hear(listener, knowledge) {
                    Some(priority) if !knowledge.is_over => {
                        soonest = soonest.max(Some(priority));
                        place += 1;
                    }
                    _ => {
                        hearers.left(listener, knowledge.pair);
                        knowledge.listeners.remove(place);
                    }
                }
            }
            if let Some(priority) = soonest {
                self.look_at(key, TimeStamp::from_now(priority.interval(), clock));
            }
            self.drop_unused(key);
        }
    }

    /// Makes the observer know where the target is for some seconds, whatever they see. See [`Awareness::force`].
    pub fn force(&mut self, key: KnowledgeKey, target: Vec3, head: Vec3, in_sight: bool, seconds: f32, clock: Clock) {
        if let Some(knowledge) = self.knowledge.get_mut(key) {
            knowledge.awareness.get_or_insert_default().force(target, head, in_sight, seconds, clock);
            self.report(key);
        }
    }

    /// Makes the observer notice something at `place`, unless they notice more already.
    pub fn force_hint(&mut self, key: KnowledgeKey, cause: Cause, place: Vec3, clock: Clock) {
        let Some(knowledge) = self.knowledge.get_mut(key) else { return };
        if knowledge.awareness.is_none_or(|known| known.levels.highest() < 0) {
            knowledge.awareness.get_or_insert_default().force_hint(cause, place, clock);
            self.report(key);
        }
    }

    /// The targets for whom a first look was asked for since the last call. The light on them has to be worked out.
    pub fn take_unlit(&mut self) -> Vec<ActorKey> {
        std::mem::take(&mut self.unlit)
    }

    /// What a save has of some knowledge. `own` is the listener that observers have for themselves.
    pub fn saved(&self, key: KnowledgeKey, own: L, id: impl Fn(ActorKey) -> FormId) -> Option<SavedKnowledge> {
        let knowledge = self.get(key)?;
        Some(SavedKnowledge {
            observer: id(knowledge.pair.observer),
            target: id(knowledge.pair.target),
            is_over: knowledge.is_over,
            is_heard: knowledge.listeners.contains(&own),
            due: knowledge.due,
            awareness: knowledge.awareness,
        })
    }

    /// Takes in what a save had, for a pair of which nothing is known yet.
    pub fn restore(&mut self, pair: Pair, saved: &SavedKnowledge, own: L) -> Option<KnowledgeKey> {
        let key = self.know(pair, saved.target)?;
        let knowledge = self.knowledge.get_mut(key)?;
        knowledge.is_over = saved.is_over;
        knowledge.awareness = saved.awareness;
        if saved.is_heard {
            knowledge.listeners.push(own);
        }
        if let Some(due) = saved.due {
            self.look_at(key, due);
        }
        Some(key)
    }

    /// Notes that the listeners have to hear of it.
    fn report(&mut self, key: KnowledgeKey) {
        let is_heard = self.get(key).is_some_and(|knowledge| !knowledge.listeners.is_empty());
        if is_heard && !self.changed.contains(&key) {
            self.changed.push(key);
        }
        self.drop_unused(key);
    }

    /// Takes knowledge away from its observer. If somebody listens, they hear at the next look that it is over.
    fn abandon(&mut self, key: KnowledgeKey) {
        let Some(knowledge) = self.knowledge.get_mut(key) else { return };
        knowledge.is_kept = false;
        if self.keys.get(&knowledge.pair) == Some(&key) {
            self.keys.remove(&knowledge.pair);
        }
        self.drop_unused(key);
    }

    fn drop_unused(&mut self, key: KnowledgeKey) {
        if self.get(key).is_some_and(|it| !it.is_kept && it.due.is_none() && !self.changed.contains(&key)) {
            self.knowledge.remove(key);
        }
    }
}

/// Somebody around an observer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Near {
    /// Who it is.
    pub target: ActorKey,
    /// Their number.
    pub id: FormId,
    /// Whether the observer would do something if they noticed them: see [`reactions`](super::reactions).
    pub matters: bool,
}

/// What a save has of the knowledge about one pair.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedKnowledge {
    /// The number of the observer.
    pub observer: FormId,
    /// The number of the target.
    pub target: FormId,
    /// See [`Knowledge::is_over`].
    pub is_over: bool,
    /// Whether the observer's own listener heard of it. All others have to come back by themselves.
    pub is_heard: bool,
    /// See [`Knowledge::due`].
    pub due: Option<TimeStamp>,
    /// What the observer remembers.
    pub awareness: Option<Awareness>,
}

impl SavedKnowledge {
    const OVER: u32 = 1;
    const HEARD: u32 = 1 << 1;

    /// Writes it in the order that the original's files have.
    pub fn save(&self, writer: &mut Writer<'_>, clock: Clock) {
        writer.form(self.observer);
        writer.form(self.target);
        let flag = |is_set, flag| if is_set { flag } else { 0 };
        let flags = flag(self.is_over, Self::OVER) | flag(self.is_heard, Self::HEARD);
        writer.bytes(flags.to_le_bytes());
        self.due.unwrap_or(TimeStamp::NEVER).save(writer, clock);
        writer.bytes([u8::from(self.awareness.is_some())]);
        if let Some(awareness) = &self.awareness {
            awareness.save(writer, clock);
        }
    }

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If there is not enough data left, or a form is not in the file's list.
    pub fn load(reader: &mut Reader<'_>, clock: Clock) -> Result<Self> {
        let observer = reader.form()?;
        let target = reader.form()?;
        let flags: u32 = reader.read()?;
        let due = TimeStamp::load(reader, clock)?;
        let is_known = reader.read::<u8>()? != 0;
        Ok(Self {
            observer,
            target,
            is_over: flags & Self::OVER != 0,
            is_heard: flags & Self::HEARD != 0,
            due: (due != TimeStamp::NEVER).then_some(due),
            awareness: is_known.then(|| Awareness::load(reader, clock)).transpose()?,
        })
    }
}
