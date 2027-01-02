//! Clips: animations that play, and the events at their times.

mod pose;

use self::pose::{Echo, Way};
use super::{
    Graph,
    family::Source,
    node::{Clip, ClipFlags, ClipSettings, Play, Signal, Trigger},
    read::EventFlags,
    running::{Home, NodeId},
    sync::{Mark, Point, Sync},
    variables::whole,
};

/// The state of a clip that plays.
#[derive(Clone, Debug)]
pub(super) struct ClipState {
    pub settings: ClipSettings,
    /// How much of the animation was left out at each side when it began, which still counts for some of its times.
    began_cropped: [f32; 2],
    /// Whether it begins where it was told to, and not at its start.
    pub keeps_time: bool,
    /// Where in the animation it is, in seconds.
    pub time: f32,
    /// For how many seconds of the animation it has played, over all rounds.
    passed: f32,
    previous_part: f32,
    is_at_end: bool,
    is_backwards: bool,
    /// Those of the file and those of the animation.
    triggers: Vec<Trigger>,
    /// Where the character moves along in this step.
    way: Option<Way>,
    /// Where it was before it began again.
    echoes: Vec<Echo>,
}

/// A step from one time to another. It can come round to the start several times.
#[derive(Clone, Copy, Debug)]
struct Step {
    from: f32,
    to: f32,
    /// Negative if it goes back.
    rounds: i32,
    ends: bool,
    /// Whether it would go on behind the end.
    goes_beyond: bool,
}

impl ClipSettings {
    /// How long the part of an animation is that a clip plays.
    fn length(&self, source: &Source) -> f32 {
        (source.duration - (self.cropped[1] + self.cropped[0])).max(0.0)
    }
}

impl Trigger {
    /// The time of a trigger in something of a length.
    fn time_in(&self, duration: f32) -> f32 {
        if self.is_once {
            return self.time;
        }
        let time = if self.is_from_end { duration + self.time } else { self.time };
        super::variables::limit(time, 0.0, duration)
    }
}

impl ClipState {
    pub fn new(clip: &Clip) -> Self {
        Self {
            settings: clip.settings,
            began_cropped: clip.settings.cropped,
            keeps_time: false,
            time: 0.0,
            passed: 0.0,
            previous_part: 0.0,
            is_at_end: false,
            is_backwards: false,
            triggers: Vec::new(),
            way: None,
            echoes: Vec::new(),
        }
    }

    /// How many seconds of the animation pass in one.
    fn speed(&self, clip: &Clip, duration: f32) -> f32 {
        let enforced = self.settings.enforced_duration;
        let ratio = if duration > 0.0 && enforced > 0.0 { duration / enforced } else { 1.0 };
        let speed = ratio * self.settings.speed;
        if clip.play == Play::ThereAndBack && self.is_backwards { -speed } else { speed }
    }

    /// Where the file wants it to start.
    fn start(&self, duration: f32) -> f32 {
        let ClipSettings { start_time, enforced_duration, .. } = self.settings;
        let start = if enforced_duration > 0.0 { start_time / enforced_duration * duration } else { start_time };
        if start > duration { duration } else { start }
    }

    /// Goes back to the start.
    fn restart(&mut self, clip: &Clip, source: &Source) {
        let duration = self.settings.length(source);
        self.began_cropped = self.settings.cropped;
        let [cropped, _] = self.settings.cropped;
        if clip.play == Play::ByUser {
            self.time = duration * self.settings.user_part + cropped;
        } else {
            if !self.keeps_time {
                self.time = self.start(duration) + cropped;
            }
            let mut time = self.time - cropped;
            if self.settings.speed < 0.0 {
                if time == 0.0 {
                    time = duration;
                }
            } else if time == duration {
                time = 0.0;
            }
            self.time = cropped + time;
        }
        (self.is_at_end, self.is_backwards) = (false, false);
        self.passed = 0.0;
        self.way = None;
        self.previous_part = self.settings.user_part;
        let enforced = self.settings.enforced_duration;
        let total = if enforced > 0.0 { enforced } else { duration };
        self.triggers.sort_by(|one, other| one.time_in(total).total_cmp(&other.time_in(total)));
    }

    /// The time after a step, and how often it came round. It never does so more than twice at once.
    fn time_after(&self, source: &Source, step: f32) -> (f32, i32) {
        const MOST_ROUNDS: i32 = 2;
        let [cropped, end_cropped] = self.began_cropped;
        // In this order, as it is rounded like this.
        let duration = source.duration - end_cropped - cropped;
        if duration <= 0.0 {
            return (self.time.max(0.0), 0);
        }
        let time = self.time - cropped + step;
        let (time, rounds) = if time > duration {
            match whole(time / duration) {
                0..MOST_ROUNDS => (time - duration, 1),
                _ => (duration, MOST_ROUNDS - 1),
            }
        } else if time < 0.0 {
            let rounds = whole(time / duration).saturating_sub(1);
            if rounds >= -MOST_ROUNDS { (time - rounds as f32 * duration, rounds) } else { (0.0, MOST_ROUNDS) }
        } else {
            (time, 0)
        };
        ((time + cropped).max(0.0), rounds)
    }

    /// Where the next step leads.
    fn step(&self, clip: &Clip, source: &Source, seconds: f32) -> Step {
        let duration = self.settings.length(source);
        let [cropped, _] = self.settings.cropped;
        if clip.play == Play::ByUser {
            let place = |part: f32| duration * part + cropped;
            let (from, to) = (place(self.previous_part), place(self.settings.user_part));
            return Step { from, to, rounds: 0, ends: self.is_at_end, goes_beyond: false };
        }
        let from = self.time;
        let step = seconds * self.speed(clip, duration);
        let (to, rounds) = self.time_after(source, step);
        let [began, _] = self.began_cropped;
        let end = duration + began;
        let (after_end, before_start) = (from + step - end, began - (from + step));
        let last = |to, beyond| Step { from, to, rounds: 0, ends: true, goes_beyond: beyond > 0.0 };
        let on = |to| Step { from, to, rounds, ends: false, goes_beyond: false };
        match clip.play {
            Play::Once if after_end >= 0.0 => last(end, after_end),
            Play::Once if before_start >= 0.0 => last(began, before_start),
            Play::ThereAndBack if rounds % 2 != 0 => on(2.0 * began + (duration - to)),
            Play::Once | Play::Repeat | Play::ByUser | Play::ThereAndBack => on(to),
        }
    }

    /// Lets time pass, and gives the events that come.
    fn advance(&mut self, clip: &Clip, source: &Source, seconds: f32) -> Vec<Signal> {
        const LEAST_SPEED: f32 = 0.001;
        let duration = self.settings.length(source);
        if self.settings.speed.is_nan() || self.settings.speed.abs() < LEAST_SPEED {
            self.settings.speed = if self.settings.speed > 0.0 { LEAST_SPEED } else { -LEAST_SPEED };
        }
        if self.is_at_end && clip.play != Play::Once {
            self.restart(clip, source);
        }
        if clip.play == Play::ByUser {
            self.settings.user_part = super::variables::limit(self.settings.user_part, 0.0, 1.0);
        }
        let speed = self.speed(clip, duration);
        if self.is_at_end {
            // It goes on if it was turned round meanwhile.
            self.is_at_end = if self.time <= self.began_cropped[0] { speed <= 0.0 } else { speed >= 0.0 };
        }
        let mut events = Vec::new();
        let step = (!self.is_at_end).then(|| self.step(clip, source, seconds));
        self.way = self.find_way(clip, source, step, seconds);
        if let Some(step) = step {
            self.time = step.to;
            self.is_at_end = step.ends;
            if seconds != 0.0 {
                self.repeated_events(clip, duration, step, &mut events);
            }
            if step.rounds % 2 != 0 {
                self.is_backwards = !self.is_backwards;
            }
        }
        if clip.play != Play::ByUser {
            let step = seconds * speed;
            if seconds != 0.0 {
                let end = self.passed + step;
                let is_now = |trigger: &&Trigger| trigger.is_once && trigger.time >= self.passed && trigger.time < end;
                events.extend(self.triggers.iter().filter(is_now).map(|trigger| trigger.signal.clone()));
            }
            self.passed += step;
            self.fade_echoes(seconds);
        }
        self.previous_part = self.settings.user_part;
        events
    }

    /// The events of a step that come in every round.
    fn repeated_events(&self, clip: &Clip, duration: f32, step: Step, events: &mut Vec<Signal>) {
        if step.rounds == 0 {
            self.events_between(duration, [step.from, step.to], self.is_at_end, events);
            return;
        }
        let start = self.began_cropped[0];
        let end = duration + start;
        let mut is_forwards = self.speed(clip, duration) > 0.0;
        let turns = clip.play == Play::ThereAndBack;
        self.events_between(duration, [step.from, if is_forwards { end } else { start }], true, events);
        for _ in 1..step.rounds.unsigned_abs() {
            is_forwards ^= turns;
            self.events_between(duration, [start, end], true, events);
        }
        is_forwards ^= turns;
        self.events_between(duration, [if is_forwards { start } else { end }, step.to], self.is_at_end, events);
    }

    /// The events between two times. Those at the later one only count if it `includes_last`.
    fn events_between(&self, duration: f32, [from, to]: [f32; 2], includes_last: bool, events: &mut Vec<Signal>) {
        let [cropped, _] = self.settings.cropped;
        let [began, _] = self.began_cropped;
        let enforced = self.settings.enforced_duration;
        let scale = if enforced > 0.0 { enforced / duration } else { 1.0 };
        let (low, high) = if from > to { (to, from) } else { (from, to) };
        let (low, high) = ((low - began) * scale, (high - began) * scale);
        for trigger in self.triggers.iter().filter(|trigger| !trigger.is_once) {
            // There and back again, as this rounds the time like those that it is compared with.
            let time = (trigger.time_in(duration) * scale + cropped) - cropped;
            if low <= time && (high > time || includes_last && high >= time) {
                events.push(trigger.signal.clone());
            }
        }
    }

    /// Jumps to a time in seconds, as if it had played since its start.
    fn jump(&mut self, clip: &Clip, source: &Source, seconds: f32) {
        let mut duration = self.settings.length(source);
        let turns = clip.play == Play::ThereAndBack && !clip.flags.contains(ClipFlags::HALF_IS_WHOLE);
        let mut time = self.speed(clip, duration).abs() * seconds + self.start(duration);
        self.is_backwards = false;
        if turns {
            duration *= 2.0;
        }
        if time > duration {
            time -= (time / duration).floor() * duration;
        }
        time = time.max(0.0);
        if turns && time > duration * 0.5 {
            self.is_backwards = true;
            time = duration - time;
        }
        if self.settings.speed < 0.0 {
            time = duration - time;
        }
        self.began_cropped = self.settings.cropped;
        self.time = time + self.settings.cropped[0];
        self.keeps_time = true;
    }

    /// What others need to keep step with it. Events get their numbers in the character, and their flags, by `find`.
    fn sync(&self, clip: &Clip, source: &Source, before: Sync, find: impl Fn(&Trigger) -> Option<Mark>) -> Sync {
        let duration = self.settings.length(source);
        let speed = self.speed(clip, duration);
        let mut sync = before;
        sync.clear_points();
        sync.speed = 1.0;
        sync.is_cyclic = clip.play == Play::Repeat;
        if speed == 0.0 {
            sync.duration = 0.0;
        } else {
            let slowness = 1.0 / speed.abs();
            let mut total = slowness * duration;
            if total == 0.0 {
                sync.give_up();
                sync.time = 0.0;
                return sync;
            }
            let mut time = (self.time - self.began_cropped[0] - self.start(duration)) * slowness;
            if time < 0.0 {
                time += total;
            }
            if clip.play == Play::ThereAndBack && !clip.flags.contains(ClipFlags::HALF_IS_WHOLE) {
                total *= 2.0;
            }
            if speed < 0.0 {
                time = total - time;
            }
            sync.duration = total;
            sync.time = super::variables::limit(time, 0.0, total);
            let scale = 1.0 / self.settings.speed.abs();
            for trigger in &self.triggers {
                if let Some(mark) = find(trigger) {
                    sync.add_point(Point { mark, time: trigger.time_in(duration) * scale });
                }
            }
        }
        sync.is_additive = source.is_additive;
        sync
    }
}

impl Graph {
    /// Does something with a clip that plays.
    fn with_clip<T>(
        &mut self,
        node: NodeId,
        act: impl FnOnce(&mut ClipState, &Clip, &Source) -> T,
    ) -> Option<(Home, T)> {
        let home = self.nodes.get(node)?.home.clone();
        let (clip, source) = home.clip()?;
        let result = act(self.nodes.clip_mut(node)?, clip, source);
        Some((home, result))
    }

    pub(super) fn activate_clip(&mut self, node: NodeId) {
        let Some(home) = self.home(node) else { return };
        self.with_clip(node, |state, clip, source| {
            state.triggers = clip.triggers.to_vec();
            if !clip.flags.contains(ClipFlags::IGNORES_ANNOTATIONS) {
                let duration = state.settings.length(source);
                for (time, event, payload) in &source.notes {
                    let time = time - state.settings.cropped[0];
                    if (0.0..=duration).contains(&time) && home.event_flags(*event).is_some() {
                        let signal = Signal { event: Some(*event), payload: payload.clone() };
                        state.triggers.push(Trigger { time, signal, is_from_end: false, is_once: false });
                    }
                }
            }
            state.restart(clip, source);
        });
    }

    /// Lets a clip that plays go back to its start, if it is one. Where it was before fades away in some seconds.
    pub(super) fn restart_clip(&mut self, node: NodeId, fade: f32) {
        self.with_clip(node, |state, clip, source| {
            if clip.play == Play::ByUser {
                return;
            }
            let start = state.start(state.settings.length(source)) + state.began_cropped[0];
            let mut offset = state.time - start;
            if offset < 0.0 {
                offset += source.duration;
            }
            state.keeps_time = false;
            state.restart(clip, source);
            if fade == 0.0 {
                state.echoes.clear();
            } else {
                state.add_echo(clip, source, offset, fade);
            }
        });
    }

    pub(super) fn update_clip(&mut self, node: NodeId, seconds: f32) {
        let Some((home, events)) = self.with_clip(node, |state, clip, source| state.advance(clip, source, seconds))
        else {
            return;
        };
        for signal in events {
            let flags = signal.event.and_then(|event| home.event_flags(event));
            if !flags.is_some_and(|flags| flags.contains(EventFlags::IS_SILENT)) {
                self.emit(&home, &signal);
            }
        }
    }

    pub(super) fn set_clip_time(&mut self, node: NodeId, seconds: f32) {
        self.with_clip(node, |state, clip, source| state.jump(clip, source, seconds));
    }

    pub(super) fn sync_clip(&mut self, node: NodeId) {
        let Some(running) = self.nodes.get(node) else { return };
        let (home, before) = (running.home.clone(), running.sync);
        let Some(part) = self.parts.get(home.part) else { return };
        let Some((clip, source)) = home.clip() else { return };
        let super::running::State::Clip(state) = &running.state else { return };
        let mut sync = state.sync(clip, source, before, |trigger| {
            let event = trigger.signal.event?;
            let is_mark = home.event_flags(event)?.contains(EventFlags::IS_MARK);
            is_mark.then(|| part.event(event).map(Mark::Event)).flatten()
        });
        if clip.flags.contains(ClipFlags::IS_MIRRORED) {
            sync.map_points(|event| self.mirrored.get(event.0 as usize).copied().unwrap_or(event));
        }
        self.set_sync(node, sync);
    }
}

#[cfg(test)]
mod tests {
    use super::{super::names::LocalEvent, *};

    fn source() -> Source {
        Source { duration: 2.0, ..Source::default() }
    }

    fn trigger(event: u32, time: f32, is_from_end: bool, is_once: bool) -> Trigger {
        Trigger { time, signal: Signal { event: Some(LocalEvent(event)), payload: None }, is_from_end, is_once }
    }

    /// A clip that is at its start, with an event after half a second, one at its end, and one after three seconds.
    fn start(play: Play, change: impl Fn(&mut ClipSettings)) -> (Clip, ClipState) {
        let mut settings =
            ClipSettings { start_time: 0.0, speed: 1.0, enforced_duration: 0.0, user_part: 0.0, cropped: [0.0; 2] };
        change(&mut settings);
        let clip = Clip {
            animation: "Walk.hkt".into(),
            is_chosen_outside: false,
            settings,
            play,
            flags: ClipFlags::empty(),
            triggers: [trigger(2, 0.0, true, false), trigger(1, 0.5, false, false), trigger(3, 3.0, false, true)]
                .into(),
        };
        let mut state = ClipState::new(&clip);
        state.triggers = clip.triggers.to_vec();
        state.restart(&clip, &source());
        (clip, state)
    }

    /// The time after each step, and the events that came.
    fn run(play: Play, change: impl Fn(&mut ClipSettings), steps: &[f32]) -> Vec<(f32, Vec<u32>)> {
        let (clip, mut state) = start(play, change);
        let mut step = |seconds: &f32| {
            let events = state.advance(&clip, &source(), *seconds);
            (state.time, events.iter().filter_map(|signal| Some(signal.event?.0)).collect())
        };
        steps.iter().map(&mut step).collect()
    }

    #[test]
    fn clips_go_round_or_end() {
        let steps = [0.5, 0.25, 1.5, 1.0];
        let round = [(0.5, vec![]), (0.75, vec![1]), (0.25, vec![2]), (1.25, vec![1, 3])];
        assert_eq!(run(Play::Repeat, |_| (), &steps), round);
        let once = [(0.5, vec![]), (0.75, vec![1]), (2.0, vec![2]), (2.0, vec![3])];
        assert_eq!(run(Play::Once, |_| (), &steps), once);
        let there_and_back = [(0.5, vec![]), (0.75, vec![1]), (1.75, vec![2]), (0.75, vec![])];
        assert_eq!(run(Play::ThereAndBack, |_| (), &steps), there_and_back);
    }

    #[test]
    fn speed_and_length_change_how_time_passes() {
        assert_eq!(run(Play::Repeat, |settings| settings.speed = 2.0, &[0.5])[0].0, 1.0);
        assert_eq!(run(Play::Repeat, |settings| settings.enforced_duration = 4.0, &[1.0])[0].0, 0.5);
        // Backwards from the end.
        assert_eq!(run(Play::Repeat, |settings| settings.speed = -1.0, &[0.5])[0].0, 1.5);
        assert_eq!(run(Play::Repeat, |settings| settings.start_time = 1.0, &[0.5])[0].0, 1.5);
        assert_eq!(run(Play::ByUser, |settings| settings.user_part = 0.25, &[0.5])[0].0, 0.5);
    }

    #[test]
    fn what_is_cropped_is_left_out() {
        let times: Vec<_> = run(Play::Repeat, |settings| settings.cropped = [0.5, 0.5], &[0.75, 0.5]);
        // The event at the end comes where the cropped clip ends.
        assert_eq!(times, [(1.25, vec![1]), (0.75, vec![2])]);
    }

    #[test]
    fn jumps_count_from_the_start() {
        let (clip, mut state) = start(Play::Repeat, |settings| settings.start_time = 0.5);
        state.jump(&clip, &source(), 2.0);
        assert_eq!(state.time, 0.5);
        let (clip, mut state) = start(Play::ThereAndBack, |_| ());
        state.jump(&clip, &source(), 3.0);
        assert_eq!((state.time, state.is_backwards), (1.0, true));
    }
}
