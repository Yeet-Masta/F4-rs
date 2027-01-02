//! Transitions: how one thing that plays turns into another one.

use super::{
    Graph,
    curve::Curve,
    node::{FadeEnd, FadeFlags, Kind, Listens, Member, ToSelf, TransitionKind},
    running::{Child, NodeId},
    sync::{self, Partner, Sync},
    variables::Slot,
};
use crate::pose::Pose;

/// The state of a transition that runs.
#[derive(Clone, Debug)]
pub(super) struct TransitionState {
    /// What it leads away from, which can be a transition too.
    pub from: Option<NodeId>,
    pub to: Option<NodeId>,
    /// Whether the one that made it still needs it.
    pub is_held: bool,
    to_self: ToSelf,
    listens: Listens,
    /// For how many seconds it has been going on.
    passed: f32,
    pub way: Way,
}

/// What is special about each kind of transition.
#[derive(Clone, Debug)]
pub(super) enum Way {
    Fade(Fade),
    Through(Through),
}

#[derive(Clone, Debug)]
pub(super) struct Fade {
    duration: f32,
    start_part: f32,
    flags: FadeFlags,
    end: FadeEnd,
    curve: Curve,
    /// How many seconds are left.
    left: f32,
    again: Again,
    lying: Lying,
}

/// How an actor lies that a [`Fade`] leads away from, where joints pulled the ragdoll before and bodies follow now. The
/// fade begins there, and not in the animation that the ragdoll had not reached.
#[derive(Clone, Debug, Default)]
enum Lying {
    /// It leads to something else.
    #[default]
    NotAtAll,
    /// It begins where the actor was last.
    Begins,
    Kept(Pose),
}

/// Something that plays between the two others.
#[derive(Clone, Debug)]
pub(super) struct Through {
    generator: Option<NodeId>,
    /// How long it fades in and out, as the file says.
    fades: [f32; 2],
    /// The same, for the speed at which it really plays.
    real_fades: [f32; 2],
    keeps_step: bool,
    duration: f32,
    stage: Stage,
    next: Next,
    again: Again,
    has_begun: bool,
    /// Whether what plays between begins again if it plays already.
    restarts: bool,
    has_changed: bool,
}

/// What happens to something that plays already when a transition leads to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Again {
    /// It goes on.
    Continues,
    /// It goes on, but the state machines in it go back to their first states.
    RestartsMachines,
    Restarts,
    /// The same, with a fade from where it was.
    Blends,
}

/// What plays during a [`Through`]. It never goes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    FadesIn,
    Plays,
    FadesOut,
}

/// How far what comes after a [`Through`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Waits,
    IsDue,
    Begins,
    Plays,
}

impl Through {
    /// How long it fades in and out if it has to fit into its length.
    fn fitting_fades(&self) -> [f32; 2] {
        let [fade_in, fade_out] = self.real_fades;
        if fade_in + fade_out > self.duration {
            let fade_in = self.duration / (fade_in + fade_out) * fade_in;
            [fade_in, self.duration - fade_in]
        } else {
            [fade_in, fade_out]
        }
    }

    /// Whether nothing is left of what it leads away from, and nothing yet of what it leads to.
    pub fn plays_alone(&self) -> bool {
        self.stage == Stage::Plays
    }

    fn find_stage(&mut self, passed: f32) {
        if self.duration == 0.0 {
            self.stage = if self.fades[0] == 0.0 { Stage::Plays } else { Stage::FadesIn };
            return;
        }
        let [fade_in, fade_out] = self.fitting_fades();
        let stage = if passed < fade_in {
            Stage::FadesIn
        } else if fade_out > self.duration - passed {
            Stage::FadesOut
        } else {
            Stage::Plays
        };
        self.stage = self.stage.max(stage);
    }
}

impl TransitionState {
    pub fn new(
        way: &TransitionKind,
        to_self: ToSelf,
        listens: Listens,
        from: Option<NodeId>,
        to: Option<NodeId>,
        through: Option<NodeId>,
    ) -> Self {
        let again = Again::Continues;
        let way = match *way {
            TransitionKind::Fade { duration, start_part, flags, end, curve } => {
                Way::Fade(Fade { duration, start_part, flags, end, curve, left: 0.0, again, lying: Lying::NotAtAll })
            }
            TransitionKind::Through { fade_in, fade_out, keeps_step, .. } => Way::Through(Through {
                generator: through,
                fades: [fade_in, fade_out],
                real_fades: [fade_in, fade_out],
                keeps_step,
                duration: 0.0,
                stage: Stage::FadesIn,
                next: Next::Waits,
                again,
                has_begun: false,
                restarts: false,
                has_changed: false,
            }),
        };
        Self { from, to, is_held: true, to_self, listens, passed: 0.0, way }
    }

    pub fn slot(&mut self, member: Member) -> Option<Slot<'_>> {
        match (&mut self.way, member) {
            (Way::Fade(fade), Member::Duration) => Some(Slot::Real(&mut fade.duration)),
            (Way::Fade(fade), Member::StartPart) => Some(Slot::Real(&mut fade.start_part)),
            _ => None,
        }
    }

    /// What plays now.
    pub fn children(&self) -> Vec<Child> {
        let ignores_old = self.listens == Listens::IgnoresOld;
        let ignores_new = self.listens == Listens::IgnoresNew;
        let child =
            |node: Option<NodeId>, ignores_events: bool| node.map(|node| Child { ignores_events, ..Child::new(node) });
        let children = match &self.way {
            Way::Fade(fade) => {
                let follows_parent = fade.flags.contains(FadeFlags::KEEPS_STEP);
                let is_same = self.from == self.to;
                let to = child(self.to, ignores_new && !is_same);
                let to = to.map(|to| Child { is_reset: fade.again == Again::Restarts, ..to });
                let from = child(self.from, ignores_old).filter(|_| !is_same);
                [to, from, None].map(|child| child.map(|child| Child { follows_parent, ..child }))
            }
            Way::Through(through) => {
                let waiting = child(self.to, false).map(|to| Child { is_stopped: true, ..to });
                match through.stage {
                    Stage::FadesIn => [child(self.from, ignores_old), child(through.generator, false), waiting],
                    Stage::Plays => [child(through.generator, false), waiting, None],
                    Stage::FadesOut => {
                        let is_reset = self.begins_again(through) && through.again != Again::Continues;
                        let to = child(self.to, ignores_new).map(|to| Child { is_reset, ..to });
                        [to, child(through.generator, ignores_old), None]
                    }
                }
            }
        };
        children.into_iter().flatten().collect()
    }

    /// Whether what comes after something between is to begin again as a whole now.
    fn begins_again(&self, through: &Through) -> bool {
        through.stage == Stage::FadesOut && through.next == Next::Begins && self.to_self == ToSelf::Reset
    }

    /// What comes after something between begins again only once.
    pub fn children_are_found(&mut self) {
        if matches!(&self.way, Way::Through(through) if self.begins_again(through))
            && let Way::Through(through) = &mut self.way
        {
            through.next = Next::Plays;
        }
    }

    pub fn is_done(&self) -> bool {
        self.passed > 0.0
            && match &self.way {
                Way::Fade(fade) => self.from == self.to || fade.left <= 0.0,
                Way::Through(through) => through.duration - self.passed <= 0.0 && through.next == Next::Plays,
            }
    }

    pub fn deactivate(&mut self) {
        match &mut self.way {
            Way::Fade(fade) => (fade.left, fade.lying) = (0.0, Lying::NotAtAll),
            Way::Through(through) => self.passed = through.duration,
        }
    }

    /// How much of what it leads to there is, and how much of its movement. The rest is of what it leads away from.
    pub fn parts(&self) -> [f32; 2] {
        let Way::Fade(fade) = &self.way else { return [0.0; 2] };
        let total = self.passed + fade.left;
        let time = if total == 0.0 { 0.0 } else { super::variables::limit(self.passed / total, 0.0, 1.0) };
        let part = fade.curve.at(time);
        let motion = if fade.flags.contains(FadeFlags::IGNORES_OLD_MOTION) {
            1.0
        } else if fade.flags.contains(FadeFlags::IGNORES_NEW_MOTION) {
            0.0
        } else {
            part
        };
        [part, motion]
    }

    /// How much of something between there is, compared with what it leads away from or to at the moment.
    pub fn part_between(&self, through: &Through) -> f32 {
        let [fade_in, fade_out] = through.fitting_fades();
        match through.stage {
            Stage::FadesIn if fade_in != 0.0 => (self.passed / fade_in).min(1.0),
            Stage::FadesOut if fade_out != 0.0 => ((through.duration - self.passed).max(0.0) / fade_out).max(0.0),
            Stage::FadesIn | Stage::Plays | Stage::FadesOut => 1.0,
        }
    }

    /// For how many seconds what it leads to fades in.
    fn fade_to_next(&self) -> f32 {
        match &self.way {
            Way::Fade(fade) => fade.duration,
            Way::Through(through) => through.real_fades[1],
        }
    }
}

impl Fade {
    /// Hears that the actor gets up from a ragdoll.
    pub fn gets_up(&mut self) {
        if matches!(self.lying, Lying::NotAtAll) {
            self.lying = Lying::Begins;
        }
    }

    /// How the actor lay when it began to get up, if that is known.
    pub fn lying(&self) -> Option<&Pose> {
        if let Lying::Kept(pose) = &self.lying { Some(pose) } else { None }
    }

    /// Finds out how many seconds are left, which can depend on what it leads away from.
    fn find_left(&mut self, passed: f32, old: &Sync) {
        let left = self.duration - passed;
        self.left = match self.end {
            FadeEnd::AfterDuration => left,
            _ if old.duration == 0.0 => 0.0,
            FadeEnd::WithOld => old.duration - old.time,
            FadeEnd::AtLatestWithOld => left.min(old.duration - old.time),
        };
    }
}

impl Graph {
    /// How long the file says that a transition takes.
    pub(super) fn length_of(&self, effect: NodeId) -> f32 {
        let home = self.home(effect);
        match home.as_ref().and_then(|home| home.kind()) {
            Some(Kind::Transition(transition)) => match transition.way {
                TransitionKind::Fade { duration, .. } => duration,
                TransitionKind::Through { .. } => 0.0,
            },
            _ => 0.0,
        }
    }

    fn sync_of(&self, node: Option<NodeId>) -> Option<Sync> {
        Some(self.nodes.get(node?)?.sync)
    }

    /// Finds out what happens to something that a transition leads to, if it plays already.
    fn find_again(&self, to_self: ToSelf, to: Option<NodeId>) -> Again {
        let mut next = to;
        // What only has another one in it does not count. Files cannot have circles of these.
        while let Some(node) = next {
            let Some(home) = self.home(node) else { break };
            next = match home.kind() {
                Some(Kind::Modified { generator, .. }) => generator.map(|generator| home.node(generator)),
                Some(Kind::Reference { graph }) => graph.map(|graph| home.node(graph)),
                _ => {
                    return match (self.nodes.get(node).filter(|running| running.is_activated), to_self) {
                        (None, _) => Again::Continues,
                        (Some(running), ToSelf::IfCyclic) if !running.sync.is_cyclic => Again::Blends,
                        (Some(_), ToSelf::IfCyclic | ToSelf::Continue) => Again::RestartsMachines,
                        (Some(_), ToSelf::Reset) => Again::Restarts,
                        (Some(_), ToSelf::Blend) => Again::Blends,
                    };
                }
            };
        }
        Again::Continues
    }

    pub(super) fn activate_transition(&mut self, node: NodeId) {
        let Some(state) = self.nodes.transition(node) else { return };
        let (to_self, to) = (state.to_self, state.to);
        let again = self.find_again(to_self, to);
        let generator = if let Way::Through(through) = &state.way { through.generator } else { None };
        let restarts = self.find_again(to_self, generator) != Again::Continues;
        let Some(state) = self.nodes.transition_mut(node) else { return };
        match &mut state.way {
            Way::Fade(fade) => {
                if fade.left < f32::EPSILON {
                    state.passed = 0.0;
                    fade.left = fade.duration;
                    fade.again = again;
                }
            }
            Way::Through(through) => {
                state.passed = 0.0;
                through.duration = 0.0;
                through.next = Next::Waits;
                through.has_begun = true;
                through.restarts = restarts;
                through.again = again;
                through.real_fades = through.fades;
                through.find_stage(0.0);
            }
        }
    }

    pub(super) fn update_transition(&mut self, node: NodeId, seconds: f32) {
        let Some(running) = self.nodes.get_mut(node) else { return };
        let super::running::State::Transition(state) = &mut running.state else { return };
        state.passed += seconds;
        match &mut state.way {
            Way::Fade(fade) => {
                running.sync.pass(seconds);
                fade.left -= seconds;
                if let (Lying::Begins, Some(bodies)) = (&fade.lying, &self.bodies) {
                    fade.lying = Lying::Kept(bodies.actor.clone());
                }
            }
            Way::Through(through) => {
                let before = through.stage;
                self.move_on(node);
                let Some(state) = self.nodes.transition_mut(node) else { return };
                let passed = state.passed;
                let Way::Through(through) = &mut state.way else { return };
                through.find_stage(passed);
                if std::mem::take(&mut through.has_changed) || through.stage != before {
                    self.request_update(node);
                }
            }
        }
    }

    /// Lets what comes after something between begin when its time has come.
    fn move_on(&mut self, node: NodeId) {
        let Some(state) = self.nodes.transition_mut(node) else { return };
        let (to, to_self, passed) = (state.to, state.to_self, state.passed);
        let Way::Through(through) = &mut state.way else { return };
        match through.next {
            Next::Waits => {
                if through.duration - passed < through.fitting_fades()[1] {
                    (through.next, through.has_changed) = (Next::IsDue, true);
                }
            }
            Next::Begins if to_self != ToSelf::Reset => {
                (through.next, through.has_changed) = (Next::Plays, true);
                let again = through.again;
                self.play_again(node, to, again);
            }
            Next::IsDue | Next::Begins | Next::Plays => {}
        }
    }

    /// Lets something that plays already begin again, as far as the transition to it wants that.
    fn play_again(&mut self, node: NodeId, to: Option<NodeId>, again: Again) {
        let Some(to) = to else { return };
        let mut seen = Vec::new();
        let has_machine = match again {
            Again::Continues => return,
            Again::RestartsMachines => {
                // State machines that belong to what it leads away from too go on.
                let from = self.nodes.transition(node).and_then(|state| state.from);
                let old = from.and_then(|from| match self.nodes.transition(from) {
                    Some(before) => before.to,
                    None => Some(from),
                });
                self.list_below(old, &mut seen);
                self.restart_below(to, &mut seen, None)
            }
            Again::Restarts => self.restart_below(to, &mut seen, Some(0.0)),
            Again::Blends => {
                let fade = self.nodes.transition(node).map_or(0.0, TransitionState::fade_to_next);
                self.restart_below(to, &mut seen, Some(fade))
            }
        };
        self.response.restarts |= has_machine;
    }

    /// Lists everything that plays at and below a node.
    fn list_below(&self, node: Option<NodeId>, seen: &mut Vec<NodeId>) {
        let mut left: Vec<_> = node.into_iter().collect();
        while let Some(node) = left.pop() {
            if let Some(running) = self.nodes.get(node).filter(|_| !seen.contains(&node)) {
                seen.push(node);
                left.extend(running.children.iter().map(|child| child.node));
            }
        }
    }

    /// Lets all state machines at and below a node begin again, and says whether there was one. If clips are to begin again
    /// too, `fade` is for how long they still show where they were.
    fn restart_below(&mut self, node: NodeId, seen: &mut Vec<NodeId>, fade: Option<f32>) -> bool {
        let mut has_machine = false;
        let mut left = vec![node];
        while let Some(node) = left.pop() {
            let Some(running) = self.nodes.get(node).filter(|running| running.is_generator()) else { continue };
            if seen.contains(&node) {
                continue;
            }
            seen.push(node);
            left.extend(running.children.iter().map(|child| child.node));
            let starts_at_random =
                running.home.machine().is_some_and(|machine| machine.start == super::node::Start::Random);
            if let Some(machine) = self.nodes.machine_mut(node) {
                if fade.is_some() || !starts_at_random {
                    machine.restarts = true;
                    has_machine = true;
                }
            } else if let Some(fade) = fade {
                self.restart_clip(node, fade);
            }
        }
        has_machine
    }

    pub(super) fn sync_transition(&mut self, node: NodeId) {
        if matches!(self.nodes.transition(node), Some(TransitionState { way: Way::Fade(_), .. })) {
            self.sync_fade(node);
        } else {
            self.sync_through(node);
        }
    }

    /// Lets what a transition leads to begin at a part of its length.
    fn start_at_part(&mut self, to: Option<NodeId>, part: f32) {
        if part != 0.0
            && let (Some(to), Some(sync)) = (to, self.sync_of(to))
            && sync.duration != 0.0
        {
            self.set_time_of(to, sync.duration * part);
        }
    }

    fn sync_fade(&mut self, node: NodeId) {
        let Some(TransitionState { from, to, passed, way: Way::Fade(fade), .. }) = self.nodes.transition(node).cloned()
        else {
            return;
        };
        let keeps_step = fade.flags.contains(FadeFlags::KEEPS_STEP);
        if fade.again != Again::Continues && passed == 0.0 {
            self.play_again(node, to, fade.again);
            if fade.again != Again::RestartsMachines && !keeps_step {
                self.start_at_part(to, fade.start_part);
            }
            if let Some(TransitionState { way: Way::Fade(fade), .. }) = self.nodes.transition_mut(node) {
                fade.again = Again::Continues;
            }
        }
        let Some(old) = self.sync_of(from) else { return };
        let Some(new) = self.sync_of(to) else { return };
        let mut left_by = None;
        if from == to {
            self.set_sync(node, old);
        } else if keeps_step && old.duration != 0.0 && new.duration != 0.0 {
            self.keep_fade_in_step(node, passed, &fade, [old, new]);
        } else {
            if let Some(running) = self.nodes.get_mut(node) {
                running.sync.give_up();
            }
            if !keeps_step {
                if passed == 0.0 {
                    self.start_at_part(to, fade.start_part);
                }
                left_by = self.sync_of(from);
            }
        }
        let Some(sync) = left_by.or_else(|| self.sync_of(Some(node))) else { return };
        if let Some(TransitionState { passed, way: Way::Fade(fade), .. }) = self.nodes.transition_mut(node) {
            fade.find_left(*passed, &sync);
        }
    }

    fn keep_fade_in_step(&mut self, node: NodeId, passed: f32, fade: &Fade, [old, new]: [Sync; 2]) {
        let Some(TransitionState { from: Some(from), to: Some(to), .. }) = self.nodes.transition(node) else { return };
        let (from, to) = (*from, *to);
        let Some(running) = self.nodes.get_mut(node) else { return };
        running.sync.duration = fade.left + passed;
        running.sync.is_additive = old.is_additive && new.is_additive;
        let total = running.sync.duration;
        let part = if total == 0.0 { 0.0 } else { (passed / total).min(1.0) };
        let partners = vec![
            Partner { key: from, sync: old, weight: 1.0 - part, is_new: false },
            Partner { key: to, sync: new, weight: part, is_new: passed == 0.0 },
        ];
        self.keep_step(node, partners);
    }

    pub(super) fn set_sync(&mut self, node: NodeId, sync: Sync) {
        if let Some(running) = self.nodes.get_mut(node) {
            running.sync = sync;
        }
    }

    /// Lets the children of a node keep step, and describes the node by them.
    pub(super) fn keep_step(&mut self, node: NodeId, mut partners: Vec<Partner<NodeId>>) {
        let Some(mut blend) = self.sync_of(Some(node)) else { return };
        let new: Vec<_> = partners.iter().filter(|partner| partner.is_new).map(|partner| partner.key).collect();
        let lost = sync::keep_step(&mut partners, &mut blend);
        for partner in partners.iter().chain(&lost) {
            self.set_sync(partner.key, partner.sync);
        }
        self.set_sync(node, blend);
        for child in new {
            if let Some(sync) = self.sync_of(Some(child)).filter(|sync| sync.interval.part.is_some()) {
                self.set_time_of(child, sync.time);
            }
        }
    }

    /// Lets a node and everything below jump to a time.
    pub(super) fn set_time_of(&mut self, node: NodeId, time: f32) {
        self.jump_below(node, time, &mut Vec::new());
    }

    fn jump_below(&mut self, node: NodeId, time: f32, seen: &mut Vec<NodeId>) {
        let Some(running) = self.nodes.get_mut(node).filter(|_| !seen.contains(&node)) else { return };
        seen.push(node);
        running.sync.interval.part = None;
        running.sync.time = time;
        let own = running.sync;
        if own.duration != 0.0 {
            for child in running.children.clone() {
                let Some(below) = self.nodes.get_mut(child.node).filter(|below| below.is_generator()) else { continue };
                if below.sync.duration == 0.0 {
                    continue;
                }
                if !below.sync.follow(&own, true) {
                    below.sync.duration = 0.0;
                }
                let time = below.sync.time;
                self.jump_below(child.node, time, seen);
            }
        }
        let home = self.nodes.get(node).map(|running| running.home.clone());
        match home.as_ref().and_then(|home| home.kind()) {
            Some(Kind::Clip(_)) => self.set_clip_time(node, time),
            Some(Kind::Blend(blend)) => self.sync_blend(node, blend),
            Some(Kind::Layers(layers)) => self.sync_layers(node, layers),
            _ => {}
        }
    }

    fn sync_through(&mut self, node: NodeId) {
        let Some(state) = self.nodes.transition_mut(node) else { return };
        let Way::Through(through) = &state.way else { return };
        let generator = through.generator;
        let Some(between) = self.sync_of(generator) else { return };
        let Some(state) = self.nodes.transition_mut(node) else { return };
        let Way::Through(through) = &mut state.way else { return };
        if between.duration != 0.0 {
            let before = std::mem::replace(&mut through.duration, between.duration);
            if before != 0.0 && before != between.duration {
                let ratio = between.duration / before;
                state.passed *= ratio;
                through.real_fades = through.real_fades.map(|fade| fade * ratio);
            }
        }
        if std::mem::take(&mut through.has_begun) {
            let fade = through.duration - between.time;
            if through.restarts
                && let Some(generator) = generator
            {
                // This does not count as a state machine that begins again.
                self.restart_below(generator, &mut Vec::new(), Some(fade));
            }
            self.move_on(node);
        }
        self.begin_next(node);
        let Some(mut sync) = self.sync_of(generator) else { return };
        let Some(TransitionState { from, to, way: Way::Through(through), .. }) = self.nodes.transition(node) else {
            return;
        };
        let other = match through.stage {
            Stage::FadesIn => self.sync_of(*from),
            Stage::Plays => None,
            Stage::FadesOut => self.sync_of(*to),
        };
        sync.is_additive &= other.is_none_or(|other| other.is_additive);
        self.set_sync(node, sync);
    }

    /// Lets what comes after something between begin, if it is due.
    fn begin_next(&mut self, node: NodeId) {
        let Some(TransitionState { to, way: Way::Through(through), .. }) = self.nodes.transition(node) else { return };
        if through.next != Next::IsDue {
            return;
        }
        let [_, fade_out] = through.fitting_fades();
        let keeps_step = through.keeps_step;
        let mut next = Next::Begins;
        if fade_out > 0.0
            && let (Some(to), Some(sync)) = (*to, self.sync_of(*to))
            && sync.duration != 0.0
            && sync.is_cyclic
            && keeps_step
        {
            let time = (sync.duration - fade_out).max(0.0);
            if time != 0.0 {
                self.set_time_of(to, time);
                next = Next::Plays;
            }
        }
        if let Some(TransitionState { way: Way::Through(through), .. }) = self.nodes.transition_mut(node) {
            through.has_changed |= next == Next::Begins;
            through.next = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_plays_between_comes_and_goes() {
        let through = TransitionKind::Through { generator: None, fade_in: 0.5, fade_out: 0.25, keeps_step: false };
        let mut state = TransitionState::new(&through, ToSelf::Continue, Listens::Both, None, None, None);
        let mut part = |stage, passed| {
            state.passed = passed;
            let Way::Through(through) = &mut state.way else { unreachable!() };
            (through.duration, through.stage) = (2.0, stage);
            let Way::Through(through) = &state.way else { unreachable!() };
            state.part_between(through)
        };
        assert_eq!([0.125, 0.5].map(|passed| part(Stage::FadesIn, passed)), [0.25, 1.0]);
        assert_eq!(part(Stage::Plays, 1.0), 1.0);
        assert_eq!([1.75, 1.875, 2.5].map(|passed| part(Stage::FadesOut, passed)), [1.0, 0.5, 0.0]);
    }
}
