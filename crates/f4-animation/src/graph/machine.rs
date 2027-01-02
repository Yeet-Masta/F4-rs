//! State machines: which state they are in, and how events lead to another one.

use super::{
    Graph,
    active::most_transitions,
    expression,
    names::LocalEvent,
    node::{Condition, Kind, Machine, Restart, Start, State, Tag, Way, WayFlags, Window},
    running::{Home, NodeId},
    sync::Sync,
};

/// The state of a state machine.
#[derive(Clone, Debug, Default)]
pub(super) struct MachineState {
    /// The state to start in, which can follow a variable.
    pub start_state: i32,
    pub is_running: bool,
    /// The number of the state by which transitions name it.
    pub current: i32,
    /// Its place in the list of states.
    index: usize,
    /// Whether its events for entering were sent, so that those for leaving have to follow.
    has_entered: bool,
    previous: i32,
    /// For how many seconds it has been in this state.
    pub time: f32,
    /// The time of what plays when it was last looked at.
    last_time: f32,
    /// The state that a transition from outside wants it to start in.
    pub next_start: Option<usize>,
    /// Whether the state or a transition changed since the last update.
    has_changed: bool,
    /// Whether it is to start again, as something led to it while it runs.
    pub restarts: bool,
    /// Transitions that go on, the newest one last.
    pub transitions: Vec<Going>,
    waiting: Vec<Waiting>,
    /// Which times are now for the transitions of the state, and for those from any state.
    windows: Vec<Open>,
    wildcard_windows: Vec<Open>,
}

/// A transition that goes on.
#[derive(Clone, Copy, Debug)]
pub(super) struct Going {
    pub effect: NodeId,
    way: Candidate,
    to: i32,
    is_return: bool,
}

/// A transition that waits until it may begin.
#[derive(Clone, Copy, Debug)]
struct Waiting {
    prospect: Prospect,
    is_return: bool,
    was_near_end: bool,
    /// For how many seconds.
    time: f32,
}

/// Which of the windows of a transition are open.
#[derive(Clone, Copy, Debug, Default)]
struct Open {
    trigger: bool,
    begin: bool,
}

/// Where a transition is listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    State(usize),
    Any,
}

/// A transition with what is asked about it often.
#[derive(Clone, Copy, Debug)]
struct Candidate {
    /// The machine whose list it is in. That of another machine leads through this one.
    owner: NodeId,
    is_foreign: bool,
    origin: Origin,
    number: usize,
    event: Option<LocalEvent>,
    effect: Option<NodeId>,
    /// How long the transition takes, as far as its file says it.
    duration: f32,
    to: i32,
    to_nested: i32,
    priority: i16,
    flags: WayFlags,
}

/// A transition that can be taken.
#[derive(Clone, Copy, Debug)]
pub(super) struct Prospect {
    way: Candidate,
    /// The one that says what it looks like.
    look: Candidate,
    to: i32,
}

/// What a transition is looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    /// One that an event leads to.
    Event(LocalEvent),
    /// One to a state.
    State(i32),
}

impl Candidate {
    fn is_same(&self, other: &Self) -> bool {
        (self.owner, self.origin, self.number) == (other.owner, other.origin, other.number)
    }
}

impl MachineState {
    pub fn new(machine: &Machine) -> Self {
        let start = machine.start_state;
        let index = machine.states.iter().position(|state| state.id == start).unwrap_or_default();
        Self { start_state: start, current: start, previous: start, index, ..Self::default() }
    }

    fn open(&self, candidate: &Candidate) -> Option<Open> {
        let windows = match candidate.origin {
            _ if candidate.is_foreign => return None,
            Origin::State(_) => &self.windows,
            Origin::Any => &self.wildcard_windows,
        };
        windows.get(candidate.number).copied()
    }

    /// Whether a transition has to wait, because its time to begin is later or at an end.
    fn has_to_wait(&self, candidate: &Candidate) -> bool {
        let is_closed = candidate.flags.contains(WayFlags::HAS_BEGIN_WINDOW)
            && self.open(candidate).is_some_and(|open| !open.begin);
        is_closed || candidate.flags.contains(WayFlags::BEGINS_AT_END)
    }

    fn can_begin(&self, candidate: &Candidate) -> bool {
        !candidate.flags.contains(WayFlags::HAS_BEGIN_WINDOW) || self.open(candidate).is_some_and(|open| open.begin)
    }

    /// Whether the present transitions allow another one.
    fn allows_transition(&self) -> bool {
        let is_busy = self.transitions.last().is_some_and(|going| going.way.flags.contains(WayFlags::LASTS));
        !is_busy && !self.waiting.iter().any(|waiting| waiting.prospect.way.flags.contains(WayFlags::WAITS))
    }
}

impl Machine {
    /// The transitions that lead away from a state.
    fn ways(&self, state: usize) -> &[Way] {
        self.states.get(state).map_or(&[], |state| &state.ways)
    }
}

impl Window {
    fn is_by_time(&self) -> bool {
        self.enter_event.is_none() && self.exit_event.is_none()
    }

    fn is_open_at_first(&self) -> bool {
        self.enter_event.is_none() && (self.exit_event.is_some() || self.enter_time <= 0.0)
    }

    fn is_open_at(&self, time: f32, step: f32) -> bool {
        time + step >= self.enter_time && (self.exit_time <= 0.0 || time <= self.exit_time)
    }
}

/// Changes the windows of transitions, of which not all have any.
fn change_windows(ways: &[Way], windows: &mut [Open], change: impl Fn(&Window, &mut bool)) {
    for (way, open) in ways.iter().zip(windows) {
        if way.flags.contains(WayFlags::HAS_BEGIN_WINDOW) {
            change(&way.begin, &mut open.begin);
        }
        if way.flags.contains(WayFlags::HAS_TRIGGER_WINDOW) {
            change(&way.trigger, &mut open.trigger);
        }
    }
}

fn first_windows(ways: &[Way], windows: &mut Vec<Open>) {
    windows.clear();
    windows.resize(ways.len(), Open::default());
    change_windows(ways, windows, |window, is_open| *is_open = window.is_open_at_first());
}

/// Whether what plays is so near its end that a transition just fits.
fn is_near_end(sync: &Sync, transition: f32) -> bool {
    sync.duration == 0.0 || sync.duration - transition <= sync.time
}

impl Graph {
    /// How many states a machine has. Each added graph is a state of its own machine.
    fn count_states(&self, home: &Home) -> usize {
        match home.kind() {
            Some(Kind::Machine(machine)) => machine.states.len(),
            Some(Kind::Added { .. }) => self.parts.len(),
            _ => 0,
        }
    }

    fn state_id(&self, home: &Home, index: usize) -> Option<i32> {
        match home.kind()? {
            Kind::Machine(machine) => Some(machine.states.get(index)?.id),
            Kind::Added { .. } => (index < self.parts.len()).then_some(index as i32),
            _ => None,
        }
    }

    /// The place of a state in its list.
    pub(super) fn state_index(&self, home: &Home, id: i32) -> Option<usize> {
        match home.kind()? {
            // If two have the same number, the last one counts.
            Kind::Machine(machine) => machine.states.iter().rposition(|state| state.id == id),
            Kind::Added { .. } => usize::try_from(id).ok().filter(|&index| index < self.parts.len()),
            _ => None,
        }
    }

    /// What plays in a state.
    fn state_generator(&self, home: &Home, index: usize) -> Option<NodeId> {
        match home.kind()? {
            Kind::Machine(machine) => Some(home.node(machine.states.get(index)?.generator?)),
            Kind::Added { rest } if index == 0 => Some(home.node(*rest)),
            Kind::Added { .. } => self.parts.get(index).map(|part| part.node(part.family.root)),
            _ => None,
        }
    }

    /// The name of the state that a machine is in.
    pub(super) fn state_name(&self, node: NodeId) -> Option<String> {
        let (home, state) = (self.home(node)?, self.nodes.machine(node)?);
        match home.kind()? {
            Kind::Machine(machine) => Some(machine.states.get(state.index)?.name.to_string()),
            _ if state.index == 0 => Some(String::new()),
            _ => {
                let part = self.parts.get(state.index)?;
                Some(self.home(part.node(part.family.root))?.definition()?.name.to_string())
            }
        }
    }

    /// What plays in the present state, without a transition.
    pub(super) fn playing_state(&self, node: NodeId) -> Option<NodeId> {
        self.state_generator(&self.home(node)?, self.nodes.machine(node)?.index)
    }

    /// What plays in a machine: the newest transition, or its state.
    pub(super) fn playing_in(&self, node: NodeId) -> Option<NodeId> {
        let newest = self.nodes.machine(node)?.transitions.last();
        newest.map(|going| going.effect).or_else(|| self.playing_state(node))
    }

    pub(super) fn activate_machine(&mut self, node: NodeId) {
        let Some(home) = self.home(node) else { return };
        if self.nodes.machine(node).is_none_or(|state| state.is_running) {
            return;
        }
        let Some(start) = self.find_start(node, &home) else { return };
        self.set_state_now(node, start, true);
        self.tell_variable(node, start);
        if let Some(state) = self.nodes.machine_mut(node) {
            (state.is_running, state.restarts) = (true, false);
        }
    }

    pub(super) fn deactivate_machine(&mut self, node: NodeId) {
        let Some(state) = self.nodes.machine(node).filter(|state| state.is_running) else { return };
        if let Some(last) = state.transitions.len().checked_sub(1) {
            self.end_transition(node, last, false);
        }
        self.exit_state(node);
        if let Some(state) = self.nodes.machine_mut(node) {
            state.waiting.clear();
            state.is_running = false;
        }
    }

    /// The state that a machine starts in.
    fn find_start(&mut self, node: NodeId, home: &Home) -> Option<i32> {
        let state = self.nodes.machine_mut(node)?;
        let (next, default) = (state.next_start.take(), state.start_state);
        let machine = home.machine();
        let wanted = if let Some(next) = next {
            self.state_id(home, next)?
        } else {
            match machine.map_or(Start::Default, |machine| machine.start) {
                Start::Default => default,
                Start::Variable => {
                    let variable = machine.and_then(|machine| machine.state_variable);
                    let place = variable.and_then(|variable| self.parts.get(home.part)?.variable(variable));
                    let id = place.map(|place| self.values.get(place));
                    id.filter(|&id| self.state_index(home, id).is_some()).unwrap_or(default)
                }
                Start::Random => {
                    let states = &machine?.states;
                    let enabled = states.iter().filter(|state| state.is_enabled).collect::<Vec<_>>();
                    enabled
                        .get(self.throw(&enabled))
                        .map_or_else(|| Some(states.first()?.id), |state| Some(state.id))?
                }
            }
        };
        let is_enabled = |index: usize| {
            machine.is_none_or(|machine| machine.states.get(index).is_some_and(|state| state.is_enabled))
        };
        if self.state_index(home, wanted).is_some_and(is_enabled) {
            return Some(wanted);
        }
        let first = (0..self.count_states(home)).find(|&index| is_enabled(index)).unwrap_or_default();
        self.state_id(home, first)
    }

    /// Takes one of some states at random, by their probabilities.
    fn throw(&mut self, states: &[&State]) -> usize {
        let total: f32 = states.iter().map(|state| state.probability).sum();
        let thrown = self.dice.part();
        let mut reached = 0.0;
        for (index, state) in states.iter().enumerate() {
            reached += 1.0 / total * state.probability;
            if thrown <= reached {
                return index;
            }
        }
        states.len().saturating_sub(1)
    }

    /// Goes into a state at once.
    fn set_state_now(&mut self, node: NodeId, id: i32, is_return: bool) {
        let Some(home) = self.home(node) else { return };
        let Some(index) = self.state_index(&home, id) else { return };
        let Some(state) = self.nodes.machine_mut(node) else { return };
        if let Some(machine) = home.machine() {
            first_windows(machine.ways(index), &mut state.windows);
            first_windows(&machine.wildcards, &mut state.wildcard_windows);
        }
        if state.is_running {
            self.exit_state(node);
        }
        let Some(state) = self.nodes.machine_mut(node) else { return };
        state.previous = if is_return { id } else { state.current };
        (state.current, state.index, state.has_entered, state.time) = (id, index, false, 0.0);
        self.enter_state(node);
    }

    /// Sends the events for entering the present state, if that was not done yet.
    pub(super) fn enter_state(&mut self, node: NodeId) {
        let Some(state) = self.nodes.machine_mut(node) else { return };
        if !std::mem::replace(&mut state.has_entered, true) {
            self.tell_state(node, true);
        }
    }

    /// Sends the events for leaving the present state, if those for entering were sent.
    pub(super) fn exit_state(&mut self, node: NodeId) {
        let Some(state) = self.nodes.machine_mut(node) else { return };
        if std::mem::take(&mut state.has_entered) {
            self.tell_state(node, false);
        }
    }

    fn tell_state(&mut self, node: NodeId, enters: bool) {
        let Some(home) = self.home(node) else { return };
        let Some(index) = self.nodes.machine(node).map(|state| state.index) else { return };
        let Some(state) = home.machine().and_then(|machine| machine.states.get(index)) else { return };
        for signal in if enters { &state.enter } else { &state.exit } {
            self.emit(&home, signal);
        }
        match state.tag {
            Some(tag) if enters => self.add_tag(node, tag),
            Some(tag) => self.remove_tag(node, tag),
            None => {}
        }
    }

    /// Lets a state count as the state of the whole character, if nothing with a higher priority does.
    fn add_tag(&mut self, node: NodeId, tag: Tag) {
        let before = self.tags.first().map_or(0, |(tag, _)| tag.state);
        // The original searches by halves, and goes before the first one with the same priority that it meets.
        let place = self.tags.binary_search_by(|(other, _)| tag.priority.cmp(&other.priority));
        self.tags.insert(place.unwrap_or_else(|place| place), (tag, node));
        if self.tags.len() == 1 || self.tags[0].0.state != before {
            self.tell_tag();
        }
    }

    fn remove_tag(&mut self, node: NodeId, tag: Tag) {
        let before = self.tags.first().map(|(tag, _)| tag.state);
        if let Some(place) = self.tags.iter().position(|other| *other == (tag, node)) {
            self.tags.remove(place);
        }
        if before.is_some() && self.tags.first().map(|(tag, _)| tag.state) != before {
            self.tell_tag();
        }
    }

    fn tell_tag(&mut self) {
        /// The variable with the state of the whole character, which the game's own code reads.
        const VARIABLE: &str = "iState";
        let state = self.tags.first().map_or(0, |(tag, _)| tag.state);
        self.set_integer(VARIABLE, state);
    }

    /// Lets the variable of a machine have the number of its state.
    fn tell_variable(&mut self, node: NodeId, id: i32) {
        let Some(home) = self.home(node) else { return };
        let Some(variable) = home.machine().and_then(|machine| machine.state_variable) else { return };
        if let Some(place) = self.parts.get(home.part).and_then(|part| part.variable(variable)) {
            self.values.set(place, id);
        }
    }

    pub(super) fn update_machine(&mut self, node: NodeId, seconds: f32) {
        let Some(home) = self.home(node) else { return };
        let Some(state) = self.nodes.machine_mut(node).filter(|state| state.is_running) else { return };
        if let Some(machine) = home.machine() {
            let time = state.time;
            let pass = |window: &Window, is_open: &mut bool| {
                if window.is_by_time() {
                    *is_open = window.is_open_at(time, seconds);
                }
            };
            change_windows(machine.ways(state.index), &mut state.windows, pass);
            change_windows(&machine.wildcards, &mut state.wildcard_windows, pass);
        }
        state.time += seconds;
        self.end_finished(node);
        let is_time = self.is_time_for_waiting(node, seconds);
        self.follow_ways(node, &home, None, is_time);
        if self.nodes.machine_mut(node).is_some_and(|state| std::mem::take(&mut state.has_changed))
            && let Some(machine) = home.machine()
        {
            self.emit(&home, &machine.changed);
        }
    }

    pub(super) fn event_in_machine(&mut self, node: NodeId, home: &Home, event: Option<LocalEvent>) {
        if let (Some(event), Some(machine)) = (event, home.machine())
            && let Some(state) = self.nodes.machine_mut(node)
        {
            let pass = |window: &Window, is_open: &mut bool| {
                *is_open |= window.enter_event == Some(event);
                *is_open &= window.exit_event != Some(event);
            };
            change_windows(machine.ways(state.index), &mut state.windows, pass);
            change_windows(&machine.wildcards, &mut state.wildcard_windows, pass);
        }
        self.follow_ways(node, home, event, false);
    }

    /// Ends the newest transition that is done, with all before it.
    fn end_finished(&mut self, node: NodeId) {
        let Some(state) = self.nodes.machine(node) else { return };
        let effects: Vec<_> = state.transitions.iter().map(|going| going.effect).collect();
        let is_over = |index: usize| {
            let effect = effects[index];
            let is_done = self.nodes.transition(effect).is_none_or(|transition| transition.is_done());
            // A newer one that does not need this one any more has interrupted it.
            let is_left = effects.get(index + 1).and_then(|next| self.nodes.transition(*next));
            !self.nodes.is_active(effect)
                || is_done
                || is_left.is_some_and(|next| !next.children().iter().any(|child| child.node == effect))
        };
        if let Some(index) = (0..effects.len()).rev().find(|&index| is_over(index)) {
            self.end_transition(node, index, true);
        }
    }

    /// Whether a transition that waits for the end of what plays may begin. It is the first one then.
    fn is_time_for_waiting(&mut self, node: NodeId, seconds: f32) -> bool {
        let Some(sync) = self.nodes.get(node).map(|running| running.sync) else { return false };
        let Some(state) = self.nodes.machine_mut(node) else { return false };
        let has_looped = sync.time < state.last_time;
        state.last_time = sync.time;
        for index in 0..state.waiting.len() {
            let waiting = &mut state.waiting[index];
            if !waiting.prospect.way.flags.contains(WayFlags::BEGINS_AT_END) {
                continue;
            }
            let is_near = is_near_end(&sync, waiting.prospect.look.duration);
            let is_due = sync.duration == 0.0
                || (!waiting.was_near_end && (is_near || has_looped))
                || (has_looped && is_near)
                || waiting.time > sync.duration;
            if is_due {
                state.waiting.swap(0, index);
                return true;
            }
            waiting.time += seconds;
            waiting.was_near_end = is_near;
        }
        false
    }

    /// Takes the transitions that wait and may begin now, or those for an event.
    fn follow_ways(&mut self, node: NodeId, home: &Home, event: Option<LocalEvent>, begins_waiting: bool) {
        let Some(state) = self.nodes.machine_mut(node) else { return };
        if event.is_none() && std::mem::take(&mut state.restarts) {
            let restart = home.machine().map_or(Restart::Stays, |machine| machine.restart);
            if let Some(start) = self.find_start(node, home)
                && self.nodes.machine(node).is_some_and(|state| state.current != start)
                && restart != Restart::Stays
            {
                self.go_to(node, home, start, restart == Restart::Forced);
            }
        }
        let Some(state) = self.nodes.machine_mut(node) else { return };
        let ready = state.waiting.iter().find(|waiting| {
            let way = &waiting.prospect.way;
            begins_waiting || !way.is_foreign && state.open(way).is_some_and(|open| open.begin)
        });
        if let Some(&Waiting { prospect, is_return, .. }) = ready {
            self.begin(node, prospect, is_return, false);
            if let Some(state) = self.nodes.machine_mut(node) {
                state.waiting.clear();
            }
        }
        // Transitions without an event are only taken if they count everywhere, which the graph sees to.
        let (Some(wanted), Some(machine)) = (event, home.machine()) else { return };
        let Some(state) = self.nodes.machine(node) else { return };
        if machine.higher_event == event || machine.lower_event == event {
            if let Some(next) = next_state(machine, state.current, machine.higher_event == event) {
                self.go_to(node, home, next, true);
            }
        } else if state.allows_transition() {
            let prospects = self.find_ways(node, home, Wanted::Event(wanted));
            if !prospects.is_empty() {
                self.request(node, home, prospects, event, None, false);
            }
        }
    }

    /// Goes to a state, by a transition if there is one. Without one it only goes there if it `is_forced`.
    fn go_to(&mut self, node: NodeId, home: &Home, id: i32, is_forced: bool) {
        let Some(state) = self.nodes.machine(node) else { return };
        let last = state.transitions.len().checked_sub(1);
        if state.is_running {
            if state.allows_transition() {
                let prospects = self.find_ways(node, home, Wanted::State(id));
                if !prospects.is_empty() {
                    self.request(node, home, prospects, None, Some(false), false);
                    return;
                }
            }
            if !is_forced {
                return;
            }
        }
        if let Some(last) = last {
            self.end_transition(node, last, true);
        }
        if let Some(state) = self.nodes.machine_mut(node) {
            (state.time, state.has_changed) = (0.0, true);
        }
        self.set_state_now(node, id, false);
        self.tell_variable(node, id);
        self.request_update(node);
        self.response.has_transition = true;
    }

    fn candidate(
        &self,
        node: NodeId,
        owner: NodeId,
        is_foreign: bool,
        origin: Origin,
        number: usize,
    ) -> Option<Candidate> {
        let home = self.home(owner)?;
        let machine = home.machine()?;
        let way = match origin {
            Origin::State(state) => machine.states.get(state)?.ways.get(number)?,
            Origin::Any => machine.wildcards.get(number)?,
        };
        debug_assert!(is_foreign || node == owner, "ways of other machines are foreign");
        let effect = way.effect.map(|effect| home.node(effect));
        Some(Candidate {
            owner,
            is_foreign,
            origin,
            number,
            event: way.event,
            effect,
            duration: effect.map_or(0.0, |effect| self.length_of(effect)),
            to: way.to,
            to_nested: way.to_nested,
            priority: way.priority,
            flags: way.flags,
        })
    }

    /// Whether a condition is true now. Throws the dice if it has some.
    fn is_true(&mut self, home: &Home, condition: &Condition) -> bool {
        condition.0.as_ref().is_some_and(|expression| self.value_of(home, expression) != 0.0)
    }

    /// The value of an expression in the graph of a part.
    pub(super) fn value_of(&mut self, home: &Home, expression: &expression::Expression) -> f32 {
        let Some(part) = self.parts.get(home.part) else { return 0.0 };
        let read = |source| match source {
            expression::Source::Variable(variable, kind) => {
                part.variable(variable).map_or(0.0, |place| kind.real(self.values.get(place)))
            }
            expression::Source::Property(property, kind) => part.property(property).map_or(0.0, |bits| kind.real(bits)),
        };
        expression.value(read, &mut self.dice)
    }

    /// The state of the first machine within the present state.
    fn nested_state(&self, node: NodeId) -> Option<i32> {
        let index = self.nodes.machine(node)?.index;
        let nested = self.machines.place(node)?.nested.get(index).copied().flatten()?;
        Some(self.nodes.machine(self.machines.all.get(nested)?.node)?.current)
    }

    /// Whether a transition can be taken now.
    fn is_possible(
        &mut self,
        node: NodeId,
        home: &Home,
        origin: Origin,
        number: usize,
        way: &Way,
        wanted: Wanted,
    ) -> bool {
        let Some(machine) = home.machine() else { return false };
        let Some(state) = self.nodes.machine(node) else { return false };
        let is_wanted = match wanted {
            Wanted::State(id) => way.to == id,
            Wanted::Event(event) => {
                let event = Some(event);
                let returns = event == machine.return_event && is_return(state, way.to, way.flags);
                let is_thrown = event == machine.random_event && !way.flags.contains(WayFlags::IS_NEVER_RANDOM);
                way.event == event || returns || is_thrown
            }
        };
        if !is_wanted || way.flags.contains(WayFlags::IS_DISABLED) {
            return false;
        }
        if origin == Origin::Any {
            let leads_to_self = way.to == state.current && !way.flags.contains(WayFlags::LEADS_TO_SELF);
            if !way.flags.contains(WayFlags::IS_LOCAL) || leads_to_self {
                return false;
            }
        }
        let windows = if origin == Origin::Any { &state.wildcard_windows } else { &state.windows };
        if way.flags.contains(WayFlags::HAS_TRIGGER_WINDOW) && windows.get(number).is_some_and(|open| !open.trigger) {
            return false;
        }
        if way.flags.contains(WayFlags::HAS_FROM_NESTED) && self.nested_state(node) != Some(way.from_nested) {
            return false;
        }
        let is_enabled = self
            .state_index(home, way.to)
            .is_some_and(|index| machine.states.get(index).is_some_and(|state| state.is_enabled));
        is_enabled
            && (way.flags.contains(WayFlags::IGNORES_CONDITION)
                || way.condition.as_ref().is_none_or(|condition| self.is_true(home, condition)))
    }

    /// The possible transitions of a list with the highest priority: one that can begin at once, or several that wait.
    fn best_ways(&mut self, node: NodeId, home: &Home, origin: Origin, wanted: Wanted) -> Vec<Candidate> {
        let Some(machine) = home.machine() else { return Vec::new() };
        let ways = match origin {
            Origin::State(state) => machine.ways(state),
            Origin::Any => &machine.wildcards,
        };
        let mut best = Vec::<Candidate>::new();
        for (number, way) in ways.iter().enumerate() {
            if !self.is_possible(node, home, origin, number, way, wanted) {
                continue;
            }
            let Some(candidate) = self.candidate(node, node, false, origin, number) else { continue };
            let Some(state) = self.nodes.machine(node) else { continue };
            if let Some(first) = best.first() {
                if candidate.priority < first.priority {
                    continue;
                }
                if candidate.priority == first.priority {
                    if !state.has_to_wait(first) {
                        continue;
                    }
                    if !state.has_to_wait(&candidate) {
                        best.clear();
                    }
                } else {
                    best.clear();
                }
            }
            best.push(candidate);
        }
        best
    }

    /// The transitions to take: one that can begin at once, or several that wait.
    fn find_ways(&mut self, node: NodeId, home: &Home, wanted: Wanted) -> Vec<Prospect> {
        let Some(machine) = home.machine() else { return Vec::new() };
        let Some(index) = self.nodes.machine(node).map(|state| state.index) else { return Vec::new() };
        let prospect = |way: Candidate| Prospect { way, look: way, to: way.to };
        if matches!(wanted, Wanted::Event(event) if machine.random_event == Some(event)) {
            return self.find_random_way(node, home, index, wanted).map(prospect).into_iter().collect();
        }
        let own = self.best_ways(node, home, Origin::State(index), wanted);
        let from_any = self.best_ways(node, home, Origin::Any, wanted);
        let Some(state) = self.nodes.machine(node) else { return Vec::new() };
        let ready = |ways: &[Candidate]| ways.first().filter(|way| state.can_begin(way)).copied();
        match (ready(&own), ready(&from_any)) {
            (Some(own), Some(from_any)) if own.priority < from_any.priority => vec![prospect(from_any)],
            (Some(ready), _) | (None, Some(ready)) => vec![prospect(ready)],
            (None, None) => {
                let takes_own = match (own.first(), from_any.first()) {
                    (Some(own), Some(from_any)) => own.priority >= from_any.priority,
                    (own, _) => own.is_some(),
                };
                if takes_own { own } else { from_any }.into_iter().map(prospect).collect()
            }
        }
    }

    fn find_random_way(&mut self, node: NodeId, home: &Home, index: usize, wanted: Wanted) -> Option<Candidate> {
        let machine = home.machine()?;
        let lists = [(Origin::State(index), machine.ways(index)), (Origin::Any, &machine.wildcards)];
        let mut possible = Vec::new();
        for (origin, ways) in lists {
            for (number, way) in ways.iter().enumerate() {
                if self.is_possible(node, home, origin, number, way, wanted) {
                    possible.extend(self.candidate(node, node, false, origin, number));
                }
            }
        }
        let states = possible.iter().filter_map(|way| machine.states.get(self.state_index(home, way.to)?));
        let states: Vec<_> = states.collect();
        possible.get(self.throw(&states)).copied()
    }

    /// Begins one of some transitions, or lets them wait. `is_return` says whether the state before is forgotten, and
    /// without it the event decides.
    fn request(
        &mut self,
        node: NodeId,
        home: &Home,
        mut prospects: Vec<Prospect>,
        event: Option<LocalEvent>,
        is_return: Option<bool>,
        is_global: bool,
    ) {
        let Some(running) = self.nodes.get(node) else { return };
        let sync = running.sync;
        let Some(state) = self.nodes.machine(node) else { return };
        let Some(first) = prospects.first().copied() else { return };
        let return_event = home.machine().and_then(|machine| machine.return_event);
        let returns = |state: &MachineState, way: &Candidate| {
            let is_event = event.is_some() && event == return_event;
            is_return.unwrap_or_else(|| is_event && self::is_return(state, way.to, way.flags))
        };
        if !state.is_running {
            let returns = returns(state, &first.way);
            self.set_state_now(node, first.to, returns);
            return;
        }
        if let Some(waiting) = state.waiting.first() {
            if waiting.prospect.way.priority > first.way.priority
                || state.waiting.iter().any(|waiting| waiting.prospect.way.flags.contains(WayFlags::WAITS))
            {
                return;
            }
            prospects.retain(|new| !state.waiting.iter().any(|waiting| waiting.prospect.way.is_same(&new.way)));
            if prospects.is_empty() {
                return;
            }
        } else if let Some(going) = state.transitions.last()
            && (going.way.flags.contains(WayFlags::LASTS) || going.way.priority > first.way.priority)
        {
            return;
        }
        let may_begin = |prospect: &&Prospect| {
            let is_closed = prospect.way.flags.contains(WayFlags::HAS_BEGIN_WINDOW)
                && state.open(&prospect.way).is_some_and(|open| !open.begin);
            let is_early = prospect.way.flags.contains(WayFlags::BEGINS_AT_END)
                && (sync.is_cyclic || !is_near_end(&sync, prospect.look.duration));
            !is_closed && !is_early
        };
        if let Some(&prospect) = prospects.iter().find(may_begin) {
            let returns = returns(state, &prospect.way);
            if let Some(state) = self.nodes.machine_mut(node) {
                state.waiting.clear();
            }
            self.begin(node, prospect, returns, is_global);
            return;
        }
        let waiting = prospects.into_iter().map(|prospect| {
            let is_return = returns(state, &prospect.way);
            Waiting { prospect, is_return, was_near_end: true, time: 0.0 }
        });
        let waiting = waiting.collect();
        if let Some(state) = self.nodes.machine_mut(node) {
            state.waiting = waiting;
        }
        self.response.has_transition = true;
    }

    /// Begins a transition.
    fn begin(&mut self, node: NodeId, prospect: Prospect, is_return: bool, is_global: bool) {
        let Some(home) = self.home(node) else { return };
        if prospect.way.flags.contains(WayFlags::HAS_TO_NESTED) {
            self.choose_nested_start(node, &home, &prospect);
        }
        if !is_global && self.nodes.machine(node).is_some_and(|state| state.is_running) {
            self.tell_states(node, false);
        }
        self.tell_variable(node, prospect.to);
        let last = self.nodes.machine(node).and_then(|state| state.transitions.len().checked_sub(1));
        if let Some(effect) = prospect.look.effect {
            if last.is_some_and(|last| last + 1 == most_transitions(home.machine())) {
                self.end_transition(node, 0, true);
            }
            let from = self.playing_in(node);
            let to = self.state_index(&home, prospect.to).and_then(|index| self.state_generator(&home, index));
            if let Some(effect) = self.copy_transition(effect, from, to)
                && let Some(state) = self.nodes.machine_mut(node)
            {
                state.transitions.push(Going { effect, way: prospect.way, to: prospect.to, is_return });
            }
            if !prospect.way.flags.contains(WayFlags::CHANGES_LATE) {
                self.set_state_now(node, prospect.to, is_return);
            }
        } else {
            if let Some(last) = last {
                self.end_transition(node, last, true);
            }
            self.set_state_now(node, prospect.to, is_return);
        }
        if let Some(state) = self.nodes.machine_mut(node) {
            state.waiting.clear();
            state.has_changed = true;
        }
        self.request_update(node);
        if !is_global {
            self.tell_states(node, true);
        }
        self.response.has_transition = true;
    }

    /// Lets the machine within the next state start in the state that a transition names.
    fn choose_nested_start(&mut self, node: NodeId, home: &Home, prospect: &Prospect) {
        let (owner, index) = if prospect.way.is_foreign {
            let state = self.nodes.machine(prospect.way.owner).and_then(|state| state.next_start);
            (prospect.way.owner, state)
        } else {
            (node, self.state_index(home, prospect.to))
        };
        let nested = index.and_then(|index| *self.machines.place(owner)?.nested.get(index)?);
        let Some(nested) = nested.and_then(|nested| self.machines.all.get(nested)).map(|place| place.node) else {
            return;
        };
        let Some(nested_home) = self.home(nested) else { return };
        let start = self.state_index(&nested_home, prospect.way.to_nested);
        if self.nodes.get(nested).is_none() {
            self.orphans.push(nested);
        }
        self.prepare(nested);
        if let Some(state) = self.nodes.machine_mut(nested) {
            state.next_start = start;
        }
    }

    /// Ends a transition with all before it.
    fn end_transition(&mut self, node: NodeId, mut index: usize, requests_update: bool) {
        let Some(home) = self.home(node) else { return };
        let Some(state) = self.nodes.machine(node) else { return };
        let Some(&first) = state.transitions.get(index) else { return };
        while state.transitions.get(index + 1).is_some_and(|next| next.to == first.to) {
            index += 1;
        }
        let Some(&Going { way, to, is_return, .. }) = state.transitions.get(index) else { return };
        let next = state.transitions.get(index + 1).map(|next| next.effect);
        if let Some(next) = next {
            let from = self.state_index(&home, to).and_then(|index| self.state_generator(&home, index));
            if let Some(next) = self.nodes.transition_mut(next) {
                next.from = from;
            }
        } else if way.flags.contains(WayFlags::CHANGES_LATE) {
            self.set_state_now(node, to, is_return);
        }
        let Some(state) = self.nodes.machine_mut(node) else { return };
        let ended: Vec<_> = state.transitions.drain(..=index).map(|going| going.effect).collect();
        state.has_changed = true;
        for effect in ended {
            self.release(effect);
        }
        if requests_update {
            let oldest = self.nodes.machine(node).and_then(|state| state.transitions.first());
            let changed = oldest.map_or(node, |oldest| oldest.effect);
            self.request_update(changed);
        }
    }

    /// Takes the transitions whose events count although their machine may not be active.
    pub(super) fn follow_global(&mut self, machine: usize, number: usize) -> bool {
        let Some(node) = self.machines.all.get(machine).map(|place| place.node) else { return false };
        let Some(home) = self.home(node) else { return false };
        let Some(way) = home.machine().and_then(|machine| machine.wildcards.get(number)) else { return false };
        if let Some(condition) = &way.condition
            && !self.is_true(&home, condition)
        {
            return false;
        }
        // From the machine with the transition outwards: each has to be in the state that the one before it is in.
        let mut chain = Vec::new();
        let mut next = Some((machine, self.state_index(&home, way.to)));
        while let Some((machine, state)) = next {
            let Some(place) = self.machines.all.get(machine) else { break };
            chain.push((place.node, state));
            next = place.parent.map(|(parent, state)| (parent, Some(state)));
        }
        let mut outermost = node;
        for &(machine, index) in &chain {
            let Some(home) = self.home(machine) else { continue };
            let wanted = index.and_then(|index| self.state_id(&home, index));
            let is_there = self.nodes.machine(machine).is_some_and(|state| Some(state.current) == wanted);
            if is_there && self.nodes.is_active(machine) {
                continue;
            }
            if self.nodes.get(machine).is_none() {
                self.orphans.push(machine);
            }
            self.prepare(machine);
            if let Some(state) = self.nodes.machine_mut(machine) {
                state.next_start = index;
            }
            if self.nodes.is_active(machine) && machine != node {
                outermost = machine;
            }
        }
        self.tell_states(outermost, false);
        let Some(foreign) = self.candidate(node, node, true, Origin::Any, number) else { return false };
        let mut has_begun = false;
        for &(machine, index) in &chain {
            if !self.nodes.is_active(machine) {
                continue;
            }
            let to = if machine == node {
                way.to
            } else {
                let id = self.home(machine).and_then(|home| self.state_id(&home, index?));
                id.unwrap_or(way.to)
            };
            if self.nodes.machine(machine).is_some_and(|state| state.current != to) {
                self.begin_global(machine, foreign, to);
                has_begun = true;
            }
        }
        if !has_begun && way.flags.contains(WayFlags::LEADS_TO_SELF) && self.nodes.is_active(node) {
            self.begin_global(node, foreign, way.to);
        }
        self.tell_states(outermost, true);
        true
    }

    /// Takes a transition of a machine further in. If this one has a transition of its own to the state that is more
    /// important, it looks like that.
    fn begin_global(&mut self, node: NodeId, way: Candidate, to: i32) {
        let Some(home) = self.home(node) else { return };
        let Some(index) = self.nodes.machine(node).map(|state| state.index) else { return };
        let own = self.best_ways(node, &home, Origin::State(index), Wanted::State(to)).first().copied();
        let from_any = self.best_ways(node, &home, Origin::Any, Wanted::State(to)).first().copied();
        let best = match (own, from_any) {
            (Some(own), Some(from_any)) if from_any.priority <= own.priority => Some(own),
            (own, from_any) => from_any.or(own),
        };
        let look = best.filter(|best| best.priority > way.priority).unwrap_or(way);
        self.request(node, &home, vec![Prospect { way, look, to }], way.event, None, true);
    }
}

/// Whether a transition leads back to the state before this one.
fn is_return(state: &MachineState, to: i32, flags: WayFlags) -> bool {
    to == state.previous && state.previous != state.current && !flags.contains(WayFlags::IS_NO_RETURN)
}

/// The state with the next higher or lower number.
fn next_state(machine: &Machine, current: i32, goes_up: bool) -> Option<i32> {
    let ids = || machine.states.iter().map(|state| state.id);
    if machine.states.len() < 2 {
        return None;
    }
    let next = if goes_up { ids().filter(|&id| id > current).min() } else { ids().filter(|&id| id < current).max() };
    next.or_else(|| machine.wraps_around.then(|| if goes_up { ids().min() } else { ids().max() })?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(events: [Option<u32>; 2], enter_time: f32, exit_time: f32) -> Window {
        let [enter_event, exit_event] = events.map(|event| event.map(LocalEvent));
        Window { enter_event, exit_event, enter_time, exit_time }
    }

    #[test]
    fn windows_open_by_time_or_by_events() {
        let by_time = window([None, None], 1.0, 2.0);
        assert!(by_time.is_by_time() && !by_time.is_open_at_first());
        assert!(by_time.is_open_at(0.75, 0.25) && by_time.is_open_at(2.0, 0.25));
        assert!(!by_time.is_open_at(0.5, 0.25) && !by_time.is_open_at(2.25, 0.25));
        assert!(window([None, None], 0.0, 0.0).is_open_at(1000.0, 0.1));
        assert!(window([None, Some(1)], 1.0, 0.0).is_open_at_first());
        assert!(!window([Some(1), None], 0.0, 0.0).is_open_at_first());
    }
}
