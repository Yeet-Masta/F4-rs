//! Changes that belong together and have a name, such as the opening of a door.

use f4_core::name::Name;
use f4_formats::nif::object::TextKey;

use super::mixing::Mixer;

mod beats;

/// Changes of a mesh that run together.
#[derive(Clone, Debug)]
pub struct Sequence {
    /// What it is called.
    pub name: Name,
    /// Texts at points in time, such as `start`, `end` and `Sound: ...`.
    pub texts: Vec<TextKey>,
    /// Whether it starts again after its end.
    pub repeats: bool,
    /// How fast its time runs.
    pub frequency: f32,
    /// Its time at the start.
    pub start: f32,
    /// Its time at the end.
    pub end: f32,
    pub(super) items: Vec<Item>,
    pub(super) weight: f32,
    pub(super) state: State,
    fade: Fade,
    /// What to add to the time of the world. Without one, it starts at the next look.
    offset: Option<f32>,
    /// What stands in for the time while it goes over into another sequence.
    held: Option<f32>,
    /// The time of the last look, with the offset.
    last: Option<f32>,
    /// How much of its own time has passed.
    passed: f32,
    /// Its time at the last look and at the one before, between its start and its end.
    now: f32,
    before: f32,
    /// The number of another sequence to whose beats it keeps, see [`Sequence::can_join`].
    pub(super) leader: Option<usize>,
    /// Whether it only holds a pose, to go over from that into a sequence.
    pub(super) is_pose: bool,
}

/// One thing that a sequence changes.
#[derive(Clone, Debug)]
pub(super) struct Item {
    /// The number of its source.
    pub source: usize,
    /// The number of the mixer that takes it in.
    pub mixer: usize,
    /// Which one wins if several change the same. Without one, whoever starts the sequence says so.
    pub priority: Option<i8>,
    /// Its place in the mixer while the sequence runs.
    pub place: Option<usize>,
}

/// What a sequence is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Nothing.
    #[default]
    Stopped,
    /// It runs.
    Playing,
    /// It runs, and counts more and more.
    EasingIn,
    /// It counts less and less, and then it stops.
    EasingOut,
    /// It takes over from another one.
    TakingOver,
    /// It gives way to another one.
    GivingWay,
    /// It gives way from the next look on, to one that joins in at the same beat.
    Joining,
}

/// How far a sequence has come with a look.
pub(super) struct Step {
    /// The time of the world, which does not go back to before the start of a fade.
    now: f32,
    share: f32,
    ease: f32,
}

impl Step {
    /// The time of the world.
    pub(super) fn now(&self) -> f32 {
        self.now
    }
}

/// A time in which something comes or goes.
#[derive(Clone, Copy, Debug, Default)]
struct Fade {
    duration: f32,
    /// When it starts and ends. That is the next look if it is not known yet.
    span: Option<(f32, f32)>,
}

impl Fade {
    /// How much of it is over, or nothing after its end. Time does not go back to before its start.
    fn part(&mut self, now: &mut f32) -> Option<f32> {
        let (start, end) = *self.span.get_or_insert((*now, *now + self.duration));
        if *now >= end {
            return None;
        }
        *now = now.max(start);
        Some((*now - start) / (end - start))
    }

    /// How much of it is left, or nothing after its end.
    fn rest(&mut self, now: &mut f32) -> Option<f32> {
        self.part(now)?;
        let (start, end) = self.span?;
        Some((end - *now) / (end - start))
    }
}

/// How to start a sequence.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    /// Whether to start from its beginning. Otherwise it goes on where it was.
    pub from_beginning: bool,
    /// How much it counts among others that change the same.
    pub weight: f32,
    /// How long it takes until it counts fully.
    pub ease_in: f32,
    /// The priority of everything in it that has none of its own. None of the game's own files has one.
    pub priority: i8,
}

impl Default for Start {
    fn default() -> Self {
        Self { from_beginning: true, weight: 1.0, ease_in: 0.0, priority: 0 }
    }
}

impl Sequence {
    pub(super) fn new(block: &f4_formats::nif::animation::Sequence, texts: &[TextKey], items: Vec<Item>) -> Self {
        /// See [`Sequence::repeats`]. All others stay at the end, also those that should go back and forth.
        const LOOP: u32 = 0;
        Self {
            name: block.name,
            texts: texts.to_vec(),
            repeats: block.cycle == LOOP,
            frequency: block.frequency,
            start: block.start,
            end: block.end,
            items,
            weight: block.weight,
            state: State::Stopped,
            fade: Fade::default(),
            offset: None,
            held: None,
            last: None,
            passed: 0.0,
            now: 0.0,
            before: 0.0,
            leader: None,
            is_pose: false,
        }
    }

    /// What it is doing.
    pub fn state(&self) -> State {
        self.state
    }

    /// Its time at the last look, between its start and its end.
    pub fn now(&self) -> f32 {
        self.now
    }

    /// How long it takes from its start to its end, in seconds.
    pub fn duration(&self) -> f32 {
        (self.end - self.start) / self.frequency
    }

    /// Starts it, unless it is running. `takes_over` is for going over from another one.
    pub(super) fn begin(&mut self, start: &Start, takes_over: bool, mixers: &mut [Mixer]) -> bool {
        if self.state != State::Stopped {
            return false;
        }
        self.leader = None;
        self.weight = start.weight;
        for item in &mut self.items {
            let priority = item.priority.unwrap_or(start.priority);
            item.place = mixers.get_mut(item.mixer).map(|mixer| mixer.add(item.source, start.weight, priority));
        }
        self.state = match (start.ease_in > 0.0, takes_over) {
            (false, _) => State::Playing,
            (true, false) => State::EasingIn,
            (true, true) => State::TakingOver,
        };
        self.fade = Fade { duration: start.ease_in, span: None };
        if start.from_beginning {
            self.offset = None;
        }
        (self.last, self.now, self.before) = (None, 0.0, 0.0);
        true
    }

    /// Lets it start at the next look, whatever it did before.
    pub(super) fn rewind(&mut self) {
        self.offset = None;
    }

    /// Lets it begin later, by this many seconds of the time of the world.
    pub(super) fn set_phase(&mut self, phase: f32) {
        self.offset = Some(phase + self.start);
    }

    /// What stands in for its time, in its own time, until it has taken over or given way.
    pub(super) fn hold(&mut self, time: f32) {
        self.held = Some(time / self.frequency);
    }

    /// Lets it count less and less, and then stop.
    pub(super) fn fade_out(&mut self, duration: f32, gives_way: bool) {
        if self.state != State::Stopped {
            self.fade = Fade { duration, span: None };
            self.state = if gives_way { State::GivingWay } else { State::EasingOut };
        }
    }

    /// Stops it at once. What it has changed stays as it is.
    pub(super) fn stop(&mut self, mixers: &mut [Mixer]) {
        if self.state == State::Stopped {
            return;
        }
        if let (Some(offset), Some(last)) = (&mut self.offset, self.last) {
            *offset += self.passed / self.frequency - last;
        }
        self.held = None;
        self.leader = None;
        self.state = State::Stopped;
        for item in &mut self.items {
            if let (Some(place), Some(mixer)) = (item.place.take(), mixers.get_mut(item.mixer)) {
                mixer.remove(place);
            }
        }
    }

    /// Lets time go on. Nothing if it has come to its end by fading out. Then it has to be stopped.
    pub(super) fn step(&mut self, now: f32) -> Option<Step> {
        let mut now = now;
        self.offset.get_or_insert(-now);
        let (mut share, mut ease) = (1.0, 1.0);
        match self.state {
            State::Stopped => {}
            State::Playing => self.before = self.now,
            State::EasingIn => match self.fade.part(&mut now) {
                Some(part) => ease = part,
                None => self.play(),
            },
            State::TakingOver => match self.fade.part(&mut now) {
                Some(part) => share = part,
                None => {
                    if let Some(held) = self.held.take() {
                        self.offset = Some(held - now);
                    }
                    self.play();
                }
            },
            State::EasingOut => ease = self.fade.rest(&mut now)?,
            State::GivingWay | State::Joining => share = self.fade.rest(&mut now)?,
        }
        Some(Step { now, share, ease })
    }

    /// Lets what it changes know about a step. `led` is the time that its leader gives it, if it has one.
    pub(super) fn apply(&mut self, step: &Step, led: Option<f32>, mixers: &mut [Mixer]) {
        let time = self.held.or(led).unwrap_or(self.time_at(step.now));
        self.now = self.own_time(time);
        for item in &self.items {
            if let (Some(place), Some(mixer)) = (item.place, mixers.get_mut(item.mixer)) {
                mixer.set(place, self.weight * step.share, step.ease, self.now);
            }
        }
    }

    /// From now on it counts fully.
    fn play(&mut self) {
        self.state = State::Playing;
        self.before = 0.0;
    }

    /// The time of the world with its offset. It is far before everything if it has never run.
    pub(super) fn time_at(&self, now: f32) -> f32 {
        self.offset.unwrap_or(f32::MIN) + now
    }

    /// Lets its own time go on, and gives it.
    fn own_time(&mut self, time: f32) -> f32 {
        self.passed = self.passed_at(time);
        self.last = Some(time);
        self.within(self.passed)
    }

    /// How much of its own time has passed at a time.
    fn passed_at(&self, time: f32) -> f32 {
        let (passed, step) = self.last.map_or((0.0, time), |last| (self.passed, time - last));
        passed + step * self.frequency
    }

    /// Its time between its start and its end.
    fn within(&self, time: f32) -> f32 {
        let duration = self.end - self.start;
        let time = match time - self.start {
            _ if !self.repeats => time,
            _ if duration == 0.0 => self.start,
            // Exactly at the end, it has not started again yet.
            since if since == duration => self.end,
            since => {
                let time = since % duration + self.start;
                if time < self.start { time + duration } else { time }
            }
        };
        if time > self.end { self.end } else { time.max(self.start) }
    }

    /// The texts that it has come past with the last step, if it is running, with their numbers.
    pub(super) fn passed_texts(&self) -> impl Iterator<Item = (usize, &TextKey)> {
        let (before, now) = (self.before, self.now);
        let is_passed = move |time: f32| match before > now {
            _ if before == now => false,
            false => before <= time && time < now,
            // It has started again.
            true => time > before || time <= now,
        };
        let is_playing = self.state == State::Playing;
        self.texts.iter().enumerate().filter(move |(_, text)| is_playing && is_passed(text.time))
    }

    /// Whether it runs and is at its end for good.
    pub(super) fn is_over(&self) -> bool {
        self.state == State::Playing && !self.repeats && self.offset.is_some() && self.now >= self.end
    }
}
