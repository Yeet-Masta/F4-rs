//! Modifiers that set variables and send events, and how all modifiers run. Those that move bones are in [`super::aim`].

use super::{
    Graph,
    active::Direction,
    aim::Surroundings,
    blend::Output,
    names::LocalEvent,
    node::{Assigned, Assignment, Kind, Member, Modifier, Range, SendMode, Signal},
    random::Dice,
    running::{Home, NodeId, State},
    variables::{Slot, limit},
};

/// What a modifier remembers from one step to the next.
#[derive(Clone, Debug, Default)]
pub(super) enum Memory {
    #[default]
    Nothing,
    /// How many events came since the last one that was sent, and how many have to come.
    Counted { seen: u32, wanted: u32 },
    /// How many seconds passed, or are left.
    Time(f32),
    /// The sum of all differences so far, and the last one.
    Differences { sum: f32, last: f32 },
    /// What was true in the last step.
    WereTrue(Box<[bool]>),
    /// For each expression, whether its event was sent, and whether it was true in the last step.
    Sent(Box<[[bool; 2]]>),
}

impl Modifier {
    /// A number that a variable is bound to.
    pub fn slot(&mut self, member: Member) -> Option<Slot<'_>> {
        fn pair<T>(pair: &mut Assigned<T>, is_value: bool) -> &mut T {
            if is_value { &mut pair.value } else { &mut pair.variable }
        }
        Some(match (self, member) {
            (Self::Assign { reals, .. }, Member::AssignedReal(index)) => Slot::Real(pair(reals.get_mut(index)?, false)),
            (Self::Assign { reals, .. }, Member::RealToAssign(index)) => Slot::Real(pair(reals.get_mut(index)?, true)),
            (Self::Assign { integers, .. }, Member::AssignedInteger(index)) => {
                Slot::Integer(pair(integers.get_mut(index)?, false))
            }
            (Self::Assign { integers, .. }, Member::IntegerToAssign(index)) => {
                Slot::Integer(pair(integers.get_mut(index)?, true))
            }
            (Self::EveryNth { count, .. }, Member::EventsBeforeSend) => Slot::Byte(count),
            (Self::EveryNth { least, .. }, Member::LeastEventsBeforeSend) => Slot::Byte(least),
            (Self::OnTrue(all), Member::Tested(index)) => Slot::Bool(&mut all.get_mut(index)?.tested),
            (Self::OnTrue(all), Member::IsSendingOnTrue(index)) => Slot::Bool(&mut all.get_mut(index)?.is_on),
            (Self::TimeStep { seconds }, Member::Output) => Slot::Real(seconds),
            (Self::Approach { from, .. }, Member::Input) => Slot::Real(from),
            (Self::Approach { to, .. }, Member::Goal) => Slot::Real(to),
            (Self::Approach { gain, .. }, Member::Gain) => Slot::Real(gain),
            (Self::Approach { result, .. }, Member::Output) => Slot::Real(result),
            (Self::IsActive { values, .. }, Member::IsActive(index)) => Slot::Bool(values.get_mut(index)?),
            (Self::IsActive { are_inverted, .. }, Member::IsInverted(index)) => {
                Slot::Bool(are_inverted.get_mut(index)?)
            }
            (Self::Alarm { after, .. }, Member::Seconds) => Slot::Real(after),
            (Self::RandomAlarm { least, .. }, Member::LeastSeconds) => Slot::Real(least),
            (Self::RandomAlarm { most, .. }, Member::MostSeconds) => Slot::Real(most),
            (Self::SpeedSampler { state, .. }, Member::SpeedState) => Slot::Integer(state),
            (Self::SpeedSampler { direction, .. }, Member::Direction) => Slot::Real(direction),
            (Self::SpeedSampler { goal, .. }, Member::GoalSpeed) => Slot::Real(goal),
            (Self::SpeedSampler { result, .. }, Member::Output) => Slot::Real(result),
            (Self::Damping { gains, .. }, Member::Proportional) => Slot::Real(&mut gains[0]),
            (Self::Damping { gains, .. }, Member::Integral) => Slot::Real(&mut gains[1]),
            (Self::Damping { gains, .. }, Member::Derivative) => Slot::Real(&mut gains[2]),
            (Self::Damping { input, .. } | Self::Ranges { input, .. }, Member::Input) => Slot::Real(input),
            (Self::Damping { output, .. }, Member::Output) => Slot::Real(output),
            (Self::Bones(bones), Member::OfBones(setting)) => return bones.slot(setting),
            (Self::Ragdoll(ragdoll), Member::OfRagdoll(setting)) => return ragdoll.slot(setting),
            _ => return None,
        })
    }

    /// Whether it does something when time passes. Others wait for events, or work on what was played.
    fn updates(&self) -> bool {
        !matches!(self, Self::EveryNth { .. } | Self::AtEnd { .. } | Self::Damping { .. })
    }

    /// Whether it is looked at again after everything has played.
    fn changes_what_played(&self) -> bool {
        match self {
            Self::Assign { .. }
            | Self::Damping { .. }
            | Self::Ranges { .. }
            | Self::Bones(_)
            | Self::Ragdoll(_) => true,
            Self::Alarm { ends_when_off, .. } => *ends_when_off,
            Self::EveryNth { .. }
            | Self::AtEnd { .. }
            | Self::OnTrue(_)
            | Self::TimeStep { .. }
            | Self::Approach { .. }
            | Self::IsActive { .. }
            | Self::RandomAlarm { .. }
            | Self::SpeedSampler { .. }
            | Self::Expressions(_) => false,
        }
    }

    /// Begins, and gives what it remembers.
    fn activate(&mut self, is_enabled: bool, dice: &mut Dice) -> Memory {
        match self {
            Self::Assign { reals, integers } if is_enabled => {
                reals.iter_mut().for_each(|real| real.variable = real.value);
                integers.iter_mut().for_each(|integer| integer.variable = integer.value);
                Memory::Nothing
            }
            Self::EveryNth { count, least, period, .. } => {
                Memory::Counted { seen: 0, wanted: period.map_or_else(|| throw_count(*count, *least, dice), u32::from) }
            }
            Self::OnTrue(all) => Memory::WereTrue([false].repeat(all.len()).into()),
            Self::IsActive { values, are_inverted } if is_enabled => {
                *values = are_inverted.map(|is_inverted| !is_inverted);
                Memory::Nothing
            }
            Self::Alarm { .. } => Memory::Time(0.0),
            Self::RandomAlarm { least, most, .. } => Memory::Time(throw_time(*least, *most, dice)),
            Self::Damping { output, .. } => {
                *output = 0.0;
                Memory::Differences { sum: 0.0, last: 0.0 }
            }
            Self::Expressions(assignments) => Memory::Sent([[false; 2]].repeat(assignments.len()).into()),
            Self::Ranges { ranges, .. } => Memory::WereTrue([false].repeat(ranges.len()).into()),
            Self::Assign { .. }
            | Self::AtEnd { .. }
            | Self::TimeStep { .. }
            | Self::Approach { .. }
            | Self::IsActive { .. }
            | Self::SpeedSampler { .. }
            | Self::Bones(_) => Memory::Nothing,
            Self::Ragdoll(ragdoll) => {
                ragdoll.activate();
                Memory::Nothing
            }
        }
    }

    /// Lets time pass, and gives the events that come. Expressions need the whole graph.
    fn update(&mut self, memory: &mut Memory, is_enabled: bool, seconds: f32, dice: &mut Dice) -> Vec<Signal> {
        let mut events = Vec::new();
        match (self, memory) {
            (Self::OnTrue(all), Memory::WereTrue(were_true)) => {
                for (on_true, was_true) in all.iter().zip(were_true) {
                    let is_true = on_true.is_on && on_true.tested;
                    let was_true = std::mem::replace(was_true, is_true);
                    if is_true && !was_true {
                        events.push(on_true.sent.clone());
                    }
                }
            }
            (Self::TimeStep { seconds: output }, _) => *output = seconds,
            (Self::Approach { from, to, gain, result }, _) => *result = gain_in(*gain, seconds) * (*to - *from) + *from,
            (Self::IsActive { values, are_inverted }, _) if is_enabled => {
                *values = are_inverted.map(|is_inverted| !is_inverted);
            }
            (Self::Alarm { after, sent, repeats, .. }, Memory::Time(passed)) => {
                let before = std::mem::replace(passed, *passed + seconds);
                if before <= *after && *passed > *after {
                    events.push(sent.clone());
                    if *repeats {
                        *passed = 0.0;
                    }
                }
            }
            (Self::RandomAlarm { least, most, sent, repeats }, Memory::Time(left)) => {
                let was_over = *left < 0.0;
                *left -= seconds;
                if *left < 0.0 && !was_over {
                    events.push(sent.clone());
                    if *repeats {
                        *left = throw_time(*least, *most, dice);
                    }
                }
            }
            (Self::SpeedSampler { goal, result, .. }, _) => *result = *goal,
            (Self::Ragdoll(ragdoll), _) => events.extend(ragdoll.update(seconds)),
            (Self::Ranges { input, lowest, ranges }, Memory::WereTrue(were_true)) => {
                events.extend(find_range(*input, *lowest, ranges, were_true));
            }
            _ => {}
        }
        events
    }

    /// Works on what was played.
    fn modify(&mut self, memory: &mut Memory) {
        if let (
            Self::Damping { gains: [proportional, integral, derivative], is_on: true, input, output },
            Memory::Differences { sum, last },
        ) = (self, memory)
        {
            let difference = *input - *output;
            *sum += difference;
            let change = difference - std::mem::replace(last, difference);
            *output += (*integral * *sum) + (*proportional * difference) + (*derivative * change);
        }
    }
}

/// Finds the range that a number is in, and gives its event if it is time for it.
fn find_range(input: f32, lowest: f32, ranges: &[Range], were_true: &mut [bool]) -> Option<Signal> {
    let found = ranges.iter().position(|range| range.highest >= input).filter(|_| lowest <= input);
    let mut event = None;
    for (index, (range, was_true)) in ranges.iter().zip(were_true).enumerate() {
        let was_true = std::mem::replace(was_true, found == Some(index));
        if found == Some(index) && (range.repeats || !was_true) {
            event = Some(range.sent.clone());
        }
    }
    event
}

/// How much of the way goes by in a step, if `gain` is that of a thirtieth of a second.
pub(super) fn gain_in(gain: f32, seconds: f32) -> f32 {
    const STEPS_PER_SECOND: f32 = 30.0;
    if gain == 1.0 { 1.0 } else { limit(gain * seconds * STEPS_PER_SECOND, 0.0, 1.0) }
}

/// After how many events the next one is sent.
fn throw_count(most: i8, least: i8, dice: &mut Dice) -> u32 {
    match (u32::try_from(least), u32::try_from(most)) {
        (Ok(least @ 1..), Ok(most)) if least <= most => dice.below(most - least + 1) + least,
        _ => 1,
    }
}

fn throw_time(least: f32, most: f32, dice: &mut Dice) -> f32 {
    if least >= 0.0 && most >= 0.0 && least <= most { dice.between(least, most) } else { 1.0 }
}

impl Assignment {
    /// Whether the event is sent for a value, and then what is remembered.
    fn sends(&self, value: f32, [was_sent, was_true]: &mut [bool; 2]) -> bool {
        let is_true = value > 0.0;
        let sends = match self.mode {
            SendMode::Once => !*was_sent && is_true,
            SendMode::WhileTrue => is_true,
            SendMode::OnTrue => !*was_true && is_true,
            SendMode::Forever => *was_sent || is_true,
        };
        *was_sent |= sends && self.event.is_some();
        *was_true = is_true;
        sends
    }
}

impl Graph {
    pub(super) fn activate_modifier(&mut self, node: NodeId) {
        if let Some((is_enabled, modifier, memory)) = self.nodes.modifier_mut(node) {
            if let Modifier::Bones(bones) = modifier {
                bones.activate(&Surroundings::new(&self.body, &self.around, is_enabled));
            }
            *memory = modifier.activate(is_enabled, &mut self.dice);
        }
    }

    pub(super) fn deactivate_modifier(&mut self, node: NodeId) {
        let Some(home) = self.home(node) else { return };
        let Some((is_enabled, modifier, _)) = self.nodes.modifier_mut(node) else { return };
        match modifier {
            Modifier::AtEnd { sent } => {
                let sent = sent.clone();
                self.emit(&home, &sent);
            }
            Modifier::IsActive { values, are_inverted } if is_enabled => *values = *are_inverted,
            Modifier::Bones(bones) => bones.deactivate(),
            _ => {}
        }
    }

    /// Whether something does its work when time passes.
    pub(super) fn updates(&self, node: NodeId) -> bool {
        let Some(running) = self.nodes.get(node) else { return false };
        match &running.state {
            State::Holder { .. } => false,
            State::Modifier { modifier, .. } => modifier.updates(),
            _ => !matches!(running.home.kind(), Some(Kind::Modified { .. })),
        }
    }

    /// Lets time pass for a modifier that is on, and ends one that is not any more.
    pub(super) fn update_modifier(&mut self, node: NodeId, seconds: f32) {
        let has_output = self.bind(node, Direction::ToNode);
        // One that tells variables nothing only pauses here: an alarm that rang does not ring again once it is back on. Only
        // an event, or the work on what was played, ends it.
        let pauses = !has_output && self.nodes.get(node).is_some_and(|running| !running.is_enabled());
        if pauses || !self.keep_working(node, has_output) {
            return;
        }
        let Some(home) = self.home(node) else { return };
        let Some((is_enabled, modifier, memory)) = self.nodes.modifier_mut(node) else { return };
        let assignments =
            if let Modifier::Expressions(assignments) = modifier { Some(assignments.clone()) } else { None };
        if let Modifier::Bones(bones) = modifier {
            bones.update(seconds, &Surroundings::new(&self.body, &self.around, is_enabled));
        }
        let events = modifier.update(memory, is_enabled, seconds, &mut self.dice);
        for event in events {
            self.emit(&home, &event);
        }
        if let Some(assignments) = assignments {
            self.evaluate(node, &home, &assignments);
        }
        if has_output {
            self.bind(node, Direction::FromNode);
        }
    }

    /// Says whether a modifier is on. One that was just turned off ends, and is ready to begin again.
    fn keep_working(&mut self, node: NodeId, has_output: bool) -> bool {
        let Some(running) = self.nodes.get_mut(node) else { return false };
        let is_enabled = running.is_enabled();
        let did_work = std::mem::replace(&mut running.works, is_enabled);
        if did_work && !is_enabled {
            self.deactivate(node);
            self.activate(node);
            if has_output {
                self.bind(node, Direction::FromNode);
            }
        }
        is_enabled
    }

    /// Works out the expressions of a modifier, each of which can use what the one before has set.
    fn evaluate(&mut self, node: NodeId, home: &Home, assignments: &[Assignment]) {
        for (index, assignment) in assignments.iter().enumerate() {
            let Some(expression) = &assignment.expression else { continue };
            let value = self.value_of(home, expression);
            if let Some((variable, kind)) = assignment.variable
                && let Some(bits) = kind.bits(value)
                && let Some(place) = self.parts.get(home.part).and_then(|part| part.variable(variable))
            {
                self.values.set(place, bits);
            }
            let Some((_, _, Memory::Sent(sent))) = self.nodes.modifier_mut(node) else { continue };
            if sent.get_mut(index).is_some_and(|sent| assignment.sends(value, sent)) {
                self.emit(home, &Signal { event: assignment.event, payload: None });
            }
        }
    }

    pub(super) fn event_in_modifier(&mut self, node: NodeId, home: &Home, event: LocalEvent) {
        if !self.keep_working(node, false) {
            return;
        }
        if let Some(Kind::Driven(driven)) = home.kind() {
            self.event_in_driven(node, *driven, event);
            return;
        }
        if let Some((_, Modifier::Bones(bones), _)) = self.nodes.modifier_mut(node) {
            self.response.has_changed |= bones.hear(event);
            return;
        }
        let Some((_, Modifier::EveryNth { wanted, sent, count, least, period }, memory)) =
            self.nodes.modifier_mut(node)
        else {
            return;
        };
        if *wanted != Some(event) {
            return;
        }
        let Memory::Counted { seen, wanted } = memory else { return };
        *seen = (*seen + 1).checked_rem(*wanted).unwrap_or_default();
        if *seen == 0 {
            let sent = sent.clone();
            if period.is_none() {
                *wanted = throw_count(*count, *least, &mut self.dice);
            }
            self.emit(home, &sent);
        }
    }

    fn event_in_driven(&mut self, node: NodeId, driven: super::node::Driven, event: LocalEvent) {
        let Some(State::Holder { is_on, .. }) = self.nodes.get_mut(node).map(|running| &mut running.state) else {
            return;
        };
        let turns_on = if *is_on && driven.modifier.is_some() {
            if driven.off != Some(event) {
                return;
            }
            false
        } else if driven.on == Some(event) {
            true
        } else {
            return;
        };
        *is_on = turns_on;
        self.request_update(node);
        self.response.has_changed = true;
    }

    /// Lets a modifier, and those in it, work on what was played, which takes `played` seconds. Without an output only
    /// variables change, and events come.
    pub(super) fn modify(&mut self, node: NodeId, mut output: Option<&mut Output>, played: f32) {
        let Some(running) = self.nodes.get(node).filter(|running| running.is_activated) else { return };
        let home = running.home.clone();
        let changes_what_played = match &running.state {
            State::Modifier { modifier, .. } => modifier.changes_what_played(),
            _ => !matches!(home.kind(), Some(Kind::Once { .. })),
        };
        if !changes_what_played {
            return;
        }
        let has_output = self.bind(node, Direction::ToNode);
        if !self.keep_working(node, has_output) {
            return;
        }
        match home.kind() {
            Some(Kind::Modifiers { modifiers, .. }) => {
                for modifier in modifiers {
                    self.modify(home.node(*modifier), output.as_deref_mut(), played);
                }
            }
            Some(Kind::Driven(driven)) => {
                let is_on = self
                    .nodes
                    .get(node)
                    .is_some_and(|running| matches!(running.state, State::Holder { is_on: true, .. }));
                if let Some(modifier) = driven.modifier.filter(|_| is_on) {
                    self.modify(home.node(modifier), output, played);
                }
            }
            _ => {
                let event = match self.nodes.modifier_mut(node) {
                    Some((is_enabled, Modifier::Bones(bones), _)) => {
                        let surroundings = Surroundings::new(&self.body, &self.around, is_enabled);
                        bones.modify(output, &Surroundings { played, ..surroundings })
                    }
                    Some((_, Modifier::Ragdoll(ragdoll), _)) => {
                        // What is said about a ragdoll is for one that there is.
                        if let (Some(output), Some(bodies)) = (output, &self.bodies) {
                            let part = self.parts.get(home.part);
                            let weights = ragdoll.mask().map_or(&[][..], |mask| mask.weights(part, &self.properties));
                            let weights = weights.to_vec();
                            ragdoll.modify(output, &self.body.skeleton, bodies, &self.around.place, &weights);
                        }
                        None
                    }
                    Some((_, modifier, memory)) => {
                        modifier.modify(memory);
                        None
                    }
                    None => None,
                };
                if let Some(event) = event {
                    self.emit(&home, &event);
                }
            }
        }
        if has_output {
            self.bind(node, Direction::FromNode);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{super::node::OnTrue, *};

    fn signal(event: u32) -> Signal {
        Signal { event: Some(LocalEvent(event)), payload: None }
    }

    fn run(modifier: &mut Modifier, steps: &[f32]) -> Vec<Vec<u32>> {
        let mut dice = Dice::new(1);
        let mut memory = modifier.activate(true, &mut dice);
        let mut numbers = |seconds: &f32| {
            let events = modifier.update(&mut memory, true, *seconds, &mut dice);
            events.iter().filter_map(|signal| Some(signal.event?.0)).collect()
        };
        steps.iter().map(&mut numbers).collect()
    }

    #[test]
    fn alarms_ring_after_their_time() {
        let mut once = Modifier::Alarm { after: 1.0, sent: signal(7), repeats: false, ends_when_off: true };
        assert_eq!(run(&mut once, &[0.5, 0.5, 0.25, 1.0]), [vec![], vec![], vec![7], vec![]]);
        let mut again = Modifier::Alarm { after: 1.0, sent: signal(7), repeats: true, ends_when_off: false };
        assert_eq!(run(&mut again, &[1.5, 0.5, 0.75, 1.0]), [vec![7], vec![], vec![7], vec![]]);
        let mut random = Modifier::RandomAlarm { least: 1.0, most: 1.0, sent: signal(3), repeats: false };
        assert_eq!(run(&mut random, &[0.5, 0.5, 0.5, 0.5]), [vec![], vec![], vec![3], vec![]]);
    }

    #[test]
    fn what_becomes_true_is_told_once() {
        let on_true = |event, tested| OnTrue { is_on: event != 3, tested, sent: signal(event) };
        let mut modifier = Modifier::OnTrue([on_true(1, true), on_true(2, false), on_true(3, true)]);
        let mut dice = Dice::new(1);
        let mut memory = modifier.activate(true, &mut dice);
        let mut events = |tested: [bool; 3]| {
            let Modifier::OnTrue(all) = &mut modifier else { unreachable!("it was made above") };
            all.iter_mut().zip(tested).for_each(|(on_true, tested)| on_true.tested = tested);
            let events = modifier.update(&mut memory, true, 0.1, &mut dice);
            events.iter().filter_map(|signal| Some(signal.event?.0)).collect::<Vec<_>>()
        };
        // The third one is turned off.
        assert_eq!(events([true, false, true]), [1]);
        assert_eq!(events([true, true, true]), [2]);
        assert!(events([false, true, true]).is_empty());
        assert_eq!(events([true, true, true]), [1]);
    }

    #[test]
    fn ranges_send_when_a_number_comes_in() {
        let range = |highest, event, repeats| Range { highest, sent: signal(event), repeats };
        let ranges = [range(1.0, 1, false), range(2.0, 2, true)];
        let mut were_true = [false; 2];
        let mut find = |input| find_range(input, 0.0, &ranges, &mut were_true).and_then(|signal| Some(signal.event?.0));
        assert_eq!(
            [0.5, 1.0, 1.5, 2.0, 3.0, 0.5, -1.0].map(&mut find),
            [Some(1), None, Some(2), Some(2), None, Some(1), None]
        );
    }

    #[test]
    fn expressions_send_by_their_mode() {
        let values = [0.0, 1.0, 1.0, 0.0, 1.0];
        let sent = |mode| {
            let assignment = Assignment { expression: None, variable: None, event: Some(LocalEvent(0)), mode };
            let mut memory = [false; 2];
            values.map(|value| assignment.sends(value, &mut memory))
        };
        assert_eq!(sent(SendMode::Once), [false, true, false, false, false]);
        assert_eq!(sent(SendMode::WhileTrue), [false, true, true, false, true]);
        assert_eq!(sent(SendMode::OnTrue), [false, true, false, false, true]);
        assert_eq!(sent(SendMode::Forever), [false, true, true, true, true]);
    }

    #[test]
    fn numbers_are_approached_as_fast_at_any_frame_rate() {
        assert_eq!(gain_in(0.5, 1.0 / 30.0), 0.5);
        assert_eq!(gain_in(0.5, 1.0 / 60.0), 0.25);
        assert_eq!(gain_in(1.0, 0.0), 1.0);
        assert_eq!(gain_in(0.5, 1.0), 1.0);
    }

    #[test]
    fn counts_are_thrown_between_their_limits() {
        let mut dice = Dice::new(1);
        assert!((0..100).map(|_| throw_count(5, 3, &mut dice)).all(|count| (3..=5).contains(&count)));
        assert_eq!([(3, 5), (5, 0), (-1, -5)].map(|(most, least)| throw_count(most, least, &mut dice)), [1; 3]);
    }
}
