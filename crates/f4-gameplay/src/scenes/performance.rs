//! A scene while it goes on.

use std::collections::BTreeMap;

use f4_core::{random::Random, settings::settings};
use f4_forms::{
    Forms, Link,
    quest::Quest,
    scene::{Action, ActionKind, NextScene, Scene, Timer},
};
use f4_world::ReferenceKey;

use super::{
    Cast, Deed, Doing, Plan, Presence,
    plan::{IS_FOR_WALK_AWAY, KEEPS_QUIET, is_in_phase, stage},
};
use crate::{dialogue::Talk, radio::Broadcast};

settings! {
    /// How far the player can be from a scene.
    pub struct SceneSettings {
        /// The distance for scenes that do not have their own.
        max_distance: f32 = Game("fAIInDialogueModeWithPlayerDistance", 250.0),
    }
}

/// Flags of actions.
mod flags {
    /// A scene that starts others does so when it is ended early as well.
    pub const ALSO_AT_EARLY_END: u32 = 0x1000;
    /// Other scenes only start if nothing else ends in the same phase.
    pub const ONLY_ALONE: u32 = 0x4000;
    /// Something is said again and again.
    pub const IS_LOOPING: u32 = 0x1_0000;
    /// The phase does not wait for its end.
    pub const LETS_PHASE_END: u32 = 0x8_0000;
}

/// Something that the rest of the game has to do, or to tell scripts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Something in the scene begins. Scripts are told, and the quest gets to a stage.
    Begins {
        /// What begins.
        part: Part,
        /// The stage, if there is one.
        stage: Option<u16>,
    },
    /// Something in the scene ends.
    Ends {
        /// What ends.
        part: Part,
        /// The stage, if there is one.
        stage: Option<u16>,
    },
    /// Another scene begins. All that was done in it before is forgotten.
    StartScene {
        /// The scene.
        scene: Link<Scene>,
        /// The phase in which it begins.
        phase: u16,
    },
    /// The quest ends with the scene.
    StopQuest(Link<Quest>),
}

/// A part of a scene that can have scripts.
///
/// The scene only goes on when these have run: [`Performance::scripts_are_over`] has to be called for each
/// [`Event::Begins`] and [`Event::Ends`], also if there are none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// The whole scene.
    Scene,
    /// The phase in this place.
    Phase(usize),
    /// The action with this number.
    Action(u32),
}

/// What can pause or end a scene for an actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disturbance {
    /// The actor died. This only ends scenes, and never pauses them.
    Death,
    /// The actor fights.
    Combat,
    /// The player talks to the actor.
    Dialogue,
    /// The actor watches others fight.
    WatchedCombat,
}

impl Disturbance {
    const ALL_THAT_PAUSE: [Self; 3] = [Self::Combat, Self::Dialogue, Self::WatchedCombat];
}

/// What a performance needs to go on.
#[derive(Debug)]
pub struct Director<'a, C> {
    /// What the plugins say.
    pub forms: &'a Forms,
    /// What chance depends on.
    pub dice: &'a mut Random,
    /// Those who take part.
    pub cast: &'a mut C,
    /// How far the player can be away.
    pub settings: &'a SceneSettings,
    /// What the rest of the game has to do afterwards.
    pub events: &'a mut Vec<Event>,
}

/// A phase of a performance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct PhaseState {
    pub(super) is_active: bool,
    /// Whether scripts for its beginning or end were asked for.
    pub(super) asked_scripts: bool,
    /// Whether these are over.
    pub(super) scripts_are_over: bool,
}

/// An action of a performance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct ActionState {
    pub(super) is_active: bool,
    pub(super) is_complete: bool,
    pub(super) deed: Deed,
    pub(super) timer: TimerState,
    /// How long it takes until something is said again, in seconds.
    pub(super) pause: f32,
    /// The scene that was found last to come next, with its first phase. This only matters for saves.
    pub(super) next: Option<(Link<Scene>, u16)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct TimerState {
    pub(super) elapsed: f32,
    pub(super) limit: f32,
    pub(super) asked_scripts: bool,
    pub(super) scripts_are_over: bool,
}

/// A scene while it goes on.
#[derive(Clone, Debug, PartialEq)]
pub struct Performance {
    /// What is played.
    pub(super) plan: Plan,
    /// The place of the phase, or nothing before it begins. It can be behind the last one.
    pub(super) phase: Option<usize>,
    /// The phase to go to next.
    pub(super) next_phase: Option<usize>,
    pub(super) phases: Vec<PhaseState>,
    pub(super) actions: Vec<ActionState>,
    pub(super) is_active: bool,
    pub(super) is_paused: bool,
    /// What paused it.
    pub(super) disturbances: Vec<Disturbance>,
    /// Whether all is done that the phase waits for.
    pub(super) actions_are_done: bool,
    /// Whether the scripts for its beginning or end are over.
    pub(super) scripts_are_over: bool,
    /// Whether its end was told to scripts.
    pub(super) is_ending: bool,
    /// Whether it ends as soon as possible.
    pub(super) should_end: bool,
    pub(super) player_walked_away: bool,
    /// Whether it goes on as soon as all actors can.
    pub(super) asks_actors_again: bool,
    /// How long it stays at its end before it is over, in seconds.
    pub(super) lingers: Option<f32>,
    /// What is sent on the radio, by the place of the action.
    pub(super) broadcasts: BTreeMap<usize, Broadcast>,
    /// Whether the player could hear it on the radio.
    pub(super) was_heard: bool,
    /// Whether it still has what its template gave it. This only matters for saves.
    pub(super) knows_template: bool,
    /// Who spoke last, by their number in the quest. The camera looks at them.
    pub speaker: Option<u32>,
    /// To whom that was said.
    pub listener: Option<ReferenceKey>,
    /// Whether people turn to whom they look at, also if they have furniture that they need not leave for that.
    pub turns_to_targets: bool,
}

impl Performance {
    /// A scene that does not go on yet.
    pub fn new(plan: Plan) -> Self {
        Self {
            phase: None,
            next_phase: None,
            phases: vec![PhaseState::default(); plan.phases.len()],
            actions: vec![ActionState::default(); plan.actions.len()],
            plan,
            is_active: false,
            is_paused: false,
            disturbances: Vec::new(),
            actions_are_done: false,
            scripts_are_over: false,
            is_ending: false,
            should_end: false,
            player_walked_away: false,
            asks_actors_again: false,
            lingers: None,
            broadcasts: BTreeMap::new(),
            was_heard: false,
            knows_template: true,
            speaker: None,
            listener: None,
            turns_to_targets: false,
        }
    }

    /// What is played.
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// Whether it goes on, or begins as soon as the actors are ready.
    pub fn is_active(&self) -> bool {
        self.is_active
    }

    /// Pauses it, or lets it go on. The two people of a small talk let it go on when they have met.
    pub fn set_paused(&mut self, is_paused: bool) {
        self.is_paused = is_paused;
    }

    /// What an actor has done in the action in this place.
    pub(super) fn deed(&mut self, place: usize) -> &mut Deed {
        &mut self.actions[place].deed
    }

    /// The same, to look at it.
    pub(super) fn deed_at(&self, place: usize) -> &Deed {
        &self.actions[place].deed
    }

    /// Whether the action in this place goes on.
    pub(super) fn is_action_active(&self, place: usize) -> bool {
        self.actions[place].is_active
    }

    /// Whether the action in this place is complete.
    pub(super) fn is_action_complete(&self, place: usize) -> bool {
        self.actions[place].is_complete
    }

    /// Notes that the action in this place is complete, though it goes on.
    pub(super) fn complete(&mut self, place: usize) {
        self.actions[place].is_complete = true;
    }

    /// Whether the player has walked away.
    pub(super) fn has_lost_player(&self) -> bool {
        self.player_walked_away
    }

    /// Notes who speaks to whom, if the camera or the player follows that.
    pub(super) fn note_talk(&mut self, speaker: u32, listener: Option<ReferenceKey>) {
        if self.follows_talk() {
            (self.speaker, self.listener) = (Some(speaker), listener);
        }
    }

    /// Notes to whom something is said from now on.
    pub(super) fn note_listener(&mut self, listener: Option<ReferenceKey>) {
        if self.follows_talk() {
            self.listener = listener;
        }
    }

    /// Notes who begins it with a line, and to whom that is said. Somebody who is not in it is nobody.
    pub(super) fn note_first_talk(&mut self, speaker: Option<u32>, listener: Option<ReferenceKey>) {
        if self.follows_talk() {
            self.speaker = speaker;
            self.listener = listener.or(self.listener);
        }
    }

    /// What it sends on the radio in an action.
    pub(super) fn on_air(&mut self, place: usize) -> (&Plan, &mut Broadcast, &mut bool) {
        (&self.plan, self.broadcasts.entry(place).or_default(), &mut self.was_heard)
    }

    /// Lets it stay for some seconds when all phases are over.
    pub(super) fn linger(&mut self, seconds: f32) {
        self.lingers = Some(seconds);
    }

    /// Whether something is said again and again.
    pub(super) fn repeats(&self, place: usize) -> bool {
        is_looping(&self.plan.actions[place])
    }

    /// Lets the phase end before all is done in it, as far as scripts are told. Some phases keep quiet then.
    pub(super) fn end_phase_early(&mut self) -> Option<Event> {
        let phase = self.phase.filter(|&phase| phase < self.phases.len())?;
        (self.plan.phases[phase].flags & KEEPS_QUIET == 0).then(|| self.tell_end(phase))
    }

    fn follows_talk(&self) -> bool {
        self.plan.has_camera || self.plan.is_with_player
    }

    /// Whether it waits for the scripts of its end.
    pub fn is_ending(&self) -> bool {
        self.is_ending
    }

    /// Whether it is paused.
    pub fn is_paused(&self) -> bool {
        self.is_paused
    }

    /// The place of the phase that it is in.
    pub fn phase(&self) -> Option<usize> {
        self.phase
    }

    /// Lets it begin, if it does not go on already.
    pub fn start(&mut self) {
        self.should_end = false;
        self.is_active = true;
    }

    /// Lets it begin in a phase, because another scene wants that. All that was done in it before is forgotten.
    pub fn start_in(&mut self, phase: usize) {
        self.forget_actions();
        self.is_paused = false;
        self.start();
        self.next_phase = Some(phase);
    }

    /// Lets it go on in a phase, because of something that was said. What ends before that phase counts as done.
    pub fn go_to(&mut self, phase: usize) {
        for (action, state) in self.plan.actions.iter().zip(&mut self.actions) {
            if usize::from(action.last_phase) < phase {
                state.is_complete |= !is_looping(action);
                state.is_active = false;
            }
        }
        self.phase = None;
        self.start();
        self.next_phase = Some(phase);
    }

    /// Notes that the player has to go back to it, after they were taken away. It is paused until then.
    pub(super) fn wait_for_player(&mut self) {
        self.is_paused = true;
        self.asks_actors_again = true;
    }

    /// Whether it is about to end.
    pub fn is_about_to_end(&self) -> bool {
        self.should_end
    }

    /// Lets it end in the next frame.
    pub fn request_end(&mut self) {
        self.should_end = true;
    }

    /// Lets a scene that the player paused go on as soon as its actors can.
    pub fn ask_actors_again(&mut self) {
        self.asks_actors_again = true;
    }

    /// Notes that the scripts for a part are over.
    pub fn scripts_are_over(&mut self, part: Part) {
        match part {
            Part::Scene => self.scripts_are_over |= self.is_active,
            Part::Phase(phase) => {
                if let Some(state) = self.phases.get_mut(phase).filter(|_| self.is_active) {
                    state.scripts_are_over = true;
                }
            }
            Part::Action(number) => {
                let place = self.plan.actions.iter().position(|action| action.number == number);
                if let Some(state) = place.and_then(|place| self.actions.get_mut(place)) {
                    state.timer.scripts_are_over = true;
                }
            }
        }
    }

    /// Goes to the next phase for when the player has walked away. Without one, the scene ends.
    pub fn player_walks_away(&mut self) {
        self.player_walked_away = !self.plan.holds_player;
        let Some(phase) = self.phase else { return };
        let rest = self.plan.phases.iter().skip(phase);
        self.phase = Some(phase + rest.take_while(|phase| phase.flags & IS_FOR_WALK_AWAY == 0).count());
    }

    /// Notes that something keeps an actor from the scene, and tells whether that pauses it. What it means depends on
    /// the actor.
    ///
    /// The menu for talking has to close for that, which [`Company::disturb`](super::Company::disturb) does.
    pub fn disturb(&mut self, actor: u32, by: Disturbance) -> bool {
        let reaction = self.reaction(actor, by);
        match reaction {
            Some(Reaction::Pause) => self.pause(by),
            Some(Reaction::End) => self.should_end = true,
            None => {}
        }
        reaction == Some(Reaction::Pause)
    }

    /// Notes that a disturbance is over.
    pub fn calm<C: Cast>(&mut self, director: &mut Director<'_, C>, actor: u32, by: Disturbance) {
        if self.reaction(actor, by) != Some(Reaction::Pause) {
            return;
        }
        // This is how the original treats scenes that have ended meanwhile.
        if !self.is_active {
            return self.pause(by);
        }
        self.disturbances.retain(|&other| other != by);
        if self.disturbances.is_empty() && !self.plan.is_small_talk {
            self.is_paused = false;
            self.restart_actions(director);
        }
        if director.cast.can_begin(self, director.dice) {
            director.cast.gather(self);
        }
    }

    fn pause(&mut self, by: Disturbance) {
        self.is_paused = true;
        if Disturbance::ALL_THAT_PAUSE.contains(&by) && !self.disturbances.contains(&by) {
            self.disturbances.push(by);
        }
    }

    fn reaction(&self, actor: u32, by: Disturbance) -> Option<Reaction> {
        let bits = self.plan.actor(actor)?.progression >> (2 * by as u32);
        match bits & 3 {
            0 => None,
            2 => Some(Reaction::End),
            // The original looks for this one first.
            _ => Some(Reaction::Pause),
        }
    }

    /// Lets it begin, end, or go on after a pause.
    pub fn prepare<C: Cast>(&mut self, director: &mut Director<'_, C>) {
        if !self.is_active {
            return;
        }
        let quest_runs = self.plan.quest.is_none_or(|quest| director.cast.is_running(quest));
        if self.should_end || self.is_ending && self.scripts_are_over || !quest_runs {
            self.end(director);
        } else if self.phase.is_none() && !self.is_paused {
            self.begin(director);
        } else if self.scripts_are_over {
            self.is_paused &= !self.disturbances.is_empty() || self.plan.is_small_talk;
            self.scripts_are_over = false;
        } else if self.is_paused {
            self.try_to_go_on(director);
        }
    }

    fn begin<C: Cast>(&mut self, director: &mut Director<'_, C>) {
        if !director.cast.can_begin(self, director.dice) {
            return;
        }
        director.cast.gather(self);
        // What the actors do can keep it from that.
        if self.is_paused || !self.is_active {
            return;
        }
        director.events.push(Event::Begins { part: Part::Scene, stage: self.plan.quest_stages[0] });
        self.phase = Some(self.next_phase.take().unwrap_or(0));
        // With the player, nothing waits for the scripts.
        self.is_paused = !self.plan.is_with_player;
        director.cast.note_begin(self);
    }

    fn try_to_go_on<C: Cast>(&mut self, director: &mut Director<'_, C>) {
        let is_over = |by| self.disturbances.contains(&by) && !director.cast.is_disturbed(&self.plan, by);
        let has_others = |by| self.disturbances.iter().any(|&other| other != by);
        if is_over(Disturbance::Dialogue) {
            if !has_others(Disturbance::Dialogue)
                && !self.plan.is_small_talk
                && director.cast.can_begin(self, director.dice)
            {
                self.go_on_after(Disturbance::Dialogue);
                director.cast.gather(self);
                self.restart_actions(director);
            }
        } else if let Some(by) = [Disturbance::Combat, Disturbance::WatchedCombat].into_iter().find(|&by| is_over(by)) {
            self.go_on_after(by);
            self.restart_actions(director);
        } else if !director.cast.player_is_elsewhere(&self.plan)
            && self.asks_actors_again
            && director.cast.can_begin(self, director.dice)
        {
            self.is_paused = false;
            director.cast.gather(self);
        }
    }

    /// Goes on, also if something else paused it as well.
    fn go_on_after(&mut self, by: Disturbance) {
        self.is_paused = false;
        self.disturbances.retain(|&other| other != by);
    }

    /// Lets it end. It waits for the scripts of its end, and is called again until these are over.
    fn end<C: Cast>(&mut self, director: &mut Director<'_, C>) {
        self.should_end = false;
        self.phase = Some(self.phases.len());
        let waits = !director.cast.ends_at_once(self.plan.quest);
        if !self.is_ending {
            self.start_others_early(director);
            self.scripts_are_over = false;
            director.events.push(Event::Ends { part: Part::Scene, stage: self.plan.quest_stages[1] });
            self.is_ending = true;
            if waits {
                return;
            }
        } else if waits && !self.scripts_are_over {
            return;
        }
        self.stop_actions(director);
        director.cast.dismiss(self);
        self.stop();
        self.lingers = None;
        director.events.extend(self.plan.quest.filter(|_| self.plan.stops_quest).map(Event::StopQuest));
    }

    /// Lets it go on for some seconds.
    pub fn play<C: Cast>(&mut self, director: &mut Director<'_, C>, seconds: f32) {
        if !self.is_active || self.is_paused {
            return;
        }
        let Some(phase) = self.phase else { return };
        self.play_phase(director, phase, seconds);
        if self.is_active && self.plan.is_with_player {
            director.cast.heed_player(self);
        }
    }

    fn play_phase<C: Cast>(&mut self, director: &mut Director<'_, C>, mut phase: usize, seconds: f32) {
        if let Some(next) = self.next_phase.take() {
            phase = next;
            self.phase = Some(next);
        }
        let Some(&PhaseState { is_active, .. }) = self.phases.get(phase) else {
            return self.repeat_or_end(director, seconds);
        };
        let goes_on = if is_active {
            self.update_actions(director, phase, seconds);
            let is_over = self.end_phase(director, phase);
            self.actions_are_done &= !is_over;
            is_over
        } else {
            let is_for_walk_away = self.plan.phases[phase].flags & IS_FOR_WALK_AWAY != 0;
            is_for_walk_away != self.player_walked_away || !self.start_phase(director, phase)
        };
        if goes_on {
            // Walking away may have changed it.
            self.phase = self.phase.map(|phase| phase + 1);
        }
    }

    fn repeat_or_end<C: Cast>(&mut self, director: &mut Director<'_, C>, seconds: f32) {
        if let Some(left) = self.lingers.as_mut().filter(|left| **left > 0.0) {
            *left -= seconds;
            return;
        }
        self.lingers = None;
        let (cast, quest) = (&mut *director.cast, self.plan.quest);
        let can_repeat = |condition: &_| cast.is_true(condition, Talk::default(), quest);
        if self.plan.repeats && self.plan.conditions.hold(can_repeat) {
            self.phase = Some(0);
            self.actions_are_done = false;
            self.stop_actions(director);
        } else {
            self.end(director);
        }
    }

    /// Lets a phase begin, and tells whether it does or waits for its scripts. Otherwise it is left out.
    fn start_phase<C: Cast>(&mut self, director: &mut Director<'_, C>, phase: usize) -> bool {
        let (cast, quest) = (&mut *director.cast, self.plan.quest);
        let talk = Talk { speaker: cast.player(), listener: None };
        let can_start = self.plan.phases[phase].start.hold(|condition| cast.is_true(condition, talk, quest));
        let state = &mut self.phases[phase];
        if can_start && !state.asked_scripts {
            *state = PhaseState { is_active: false, asked_scripts: true, scripts_are_over: false };
            let stage = stage(self.plan.phases[phase].quest_stages[0]);
            director.events.push(Event::Begins { part: Part::Phase(phase), stage });
        } else if state.scripts_are_over {
            *state = PhaseState { is_active: true, asked_scripts: false, scripts_are_over: false };
            return true;
        }
        state.asked_scripts
    }

    /// Ends a phase if all is done in it, and tells whether its scripts are over as well.
    fn end_phase<C: Cast>(&mut self, director: &mut Director<'_, C>, phase: usize) -> bool {
        let (cast, quest) = (&mut *director.cast, self.plan.quest);
        let talk = Talk { speaker: cast.player(), listener: None };
        let conditions = &self.plan.phases[phase].completion;
        // With conditions, it does not matter what the actors do.
        let is_done = if conditions.0.is_empty() {
            self.actions_are_done
        } else {
            conditions.hold(|condition| cast.is_true(condition, talk, quest))
        };
        if is_done && !self.phases[phase].asked_scripts {
            self.ask_end_scripts(director, phase);
            return false;
        }
        let is_over = self.phases[phase].scripts_are_over;
        if is_over {
            self.phases[phase] = PhaseState::default();
        }
        is_over
    }

    fn ask_end_scripts<C>(&mut self, director: &mut Director<'_, C>, phase: usize) {
        let event = self.tell_end(phase);
        director.events.push(event);
    }

    /// Notes that scripts are told of the end of a phase.
    fn tell_end(&mut self, phase: usize) -> Event {
        let state = &mut self.phases[phase];
        (state.asked_scripts, state.scripts_are_over) = (true, false);
        let stage = stage(self.plan.phases[phase].quest_stages[1]);
        // If the player has just walked away, the original already takes the place of the next phase.
        let part = Part::Phase(self.phase.unwrap_or(phase));
        Event::Ends { part, stage }
    }

    /// Lets actions begin, go on and end, and finds out whether the phase has to wait for any.
    fn update_actions<C: Cast>(&mut self, director: &mut Director<'_, C>, phase: usize, seconds: f32) {
        self.actions_are_done = true;
        for place in 0..self.actions.len() {
            if !self.update_action(director, place, phase, seconds) {
                break;
            }
        }
    }

    /// Lets an action begin, go on or end, and tells whether the next one has its turn in this frame.
    fn update_action<C: Cast>(
        &mut self,
        director: &mut Director<'_, C>,
        place: usize,
        phase: usize,
        seconds: f32,
    ) -> bool {
        let action = &self.plan.actions[place];
        let (actor, flags) = (action.actor, action.flags);
        let (is_now, is_next) = (is_in_phase(action, phase), is_in_phase(action, phase + 1));
        let waits_for_end = flags & flags::LETS_PHASE_END == 0 && !is_next && !is_looping(action);
        let starts_scene = matches!(action.kind, ActionKind::StartScenes { .. });
        let is_package = matches!(action.kind, ActionKind::Packages(_));
        let presence = director.cast.presence(&self.plan, actor);
        let is_unavailable = matches!(presence, Presence::Actor { is_unavailable: true, .. });
        let is_elsewhere =
            matches!(presence, Presence::Actor { is_elsewhere: true, .. } | Presence::Thing { is_elsewhere: true });

        let state = self.actions[place];
        if state.is_active && !is_now {
            self.end_action(director, place);
            self.leave_action(director, place);
        } else if !state.is_active && is_now && !state.is_complete {
            if is_unavailable || is_elsewhere {
                self.end_action(director, place);
            } else {
                self.start_action(director, place, seconds);
                self.actions_are_done &= !starts_scene;
            }
        }
        let state = self.actions[place];
        if !state.is_active {
            return true;
        }
        if is_unavailable {
            self.end_action(director, place);
        } else if self.loses_player(director.cast, actor, presence) {
            director.cast.lose_player(self);
            self.player_walks_away();
        } else if !state.is_complete {
            self.actions_are_done &= !waits_for_end;
            let doing = self.go_on_with_action(director, place, seconds);
            // A scene that repeats can begin anew while it still waits for the scripts of its end.
            return doing != Doing::BeginsSceneAnew && !self.is_ending;
        } else if is_package {
            return self.go_on_with_action(director, place, seconds) != Doing::BeginsSceneAnew;
        }
        true
    }

    /// Whether somebody is so far away that the conversation with the player is over.
    fn loses_player<C: Cast>(&self, cast: &C, actor: u32, presence: Presence) -> bool {
        self.plan.is_with_player
            && !self.plan.holds_player
            && !self.player_walked_away
            && presence != Presence::Nobody
            && !cast.is_optional(&self.plan, actor)
            && self.plan.quest.is_some_and(|quest| cast.is_out_of_reach(quest, actor))
    }

    fn start_action<C: Cast>(&mut self, director: &mut Director<'_, C>, place: usize, seconds: f32) {
        let action = &self.plan.actions[place];
        let state = &mut self.actions[place];
        match &action.kind {
            ActionKind::Timer(Timer { max_seconds, min_seconds, .. }) => {
                state.is_active = true;
                state.timer.limit = director.dice.between_any_order(*min_seconds, *max_seconds);
            }
            ActionKind::StartScenes { .. } => self.start_others(director, place),
            kind => {
                if is_looping(action) && state.pause > 0.0 {
                    state.pause -= seconds;
                    return;
                }
                state.is_active = true;
                let pause = match kind {
                    ActionKind::Speech(speech) if is_looping(action) => {
                        Some([speech.min_loop_time, speech.max_loop_time])
                    }
                    _ => None,
                };
                let doing = director.cast.start(self, place, director.dice);
                if matches!(doing, Doing::IsOver | Doing::IsImpossible) {
                    self.end_action(director, place);
                }
                if let Some([min, max]) = pause.filter(|_| doing != Doing::IsImpossible) {
                    self.actions[place].pause = director.dice.between(min, max);
                }
            }
        }
    }

    fn go_on_with_action<C: Cast>(&mut self, director: &mut Director<'_, C>, place: usize, seconds: f32) -> Doing {
        let action = &self.plan.actions[place];
        let doing = match &action.kind {
            ActionKind::Timer(_) => {
                let timer = &mut self.actions[place].timer;
                timer.elapsed += seconds;
                if timer.elapsed >= timer.limit { Doing::IsOver } else { Doing::GoesOn }
            }
            ActionKind::StartScenes { .. } => Doing::GoesOn,
            _ => director.cast.update(self, place, director.dice),
        };
        match doing {
            Doing::GoesOn | Doing::BeginsSceneAnew => {}
            Doing::IsComplete => self.actions[place].is_complete = !self.repeats(place),
            Doing::IsOver | Doing::IsImpossible => self.end_action(director, place),
            Doing::BeginsAgain => {
                self.actions[place].is_complete = false;
                self.start_action(director, place, seconds);
            }
        }
        // What is said again and again begins anew as soon as nobody speaks.
        if is_looping(&self.plan.actions[place])
            && doing != Doing::IsImpossible
            && !director.cast.is_talking(self, place)
        {
            self.start_action(director, place, seconds);
        }
        doing
    }

    /// Ends an action. A timer waits for its scripts.
    fn end_action<C: Cast>(&mut self, director: &mut Director<'_, C>, place: usize) {
        let action = &self.plan.actions[place];
        let state = &mut self.actions[place];
        match &action.kind {
            ActionKind::Timer(timer) if !state.timer.scripts_are_over => {
                if !state.timer.asked_scripts {
                    state.timer.asked_scripts = true;
                    let part = Part::Action(action.number);
                    director.events.push(Event::Ends { part, stage: stage(timer.quest_stage) });
                }
                return;
            }
            ActionKind::Timer(_) => (state.timer.asked_scripts, state.timer.scripts_are_over) = (false, false),
            ActionKind::StartScenes { .. } => state.next = None,
            ActionKind::Packages(_) => {
                director.cast.end(self, place, director.dice);
                // Actors keep to it until the phase is over.
                self.actions[place].is_complete = true;
                return;
            }
            _ => return self.end_talk(director.cast, place, director.dice),
        }
        self.finish_action(place);
    }

    /// Lets somebody end what they say or send in an action, unless they have to go on.
    pub(super) fn end_talk<C: Cast>(&mut self, cast: &mut C, place: usize, dice: &mut Random) {
        if cast.end(self, place, dice) {
            self.finish_action(place);
        }
    }

    fn finish_action(&mut self, place: usize) {
        let is_looping = self.repeats(place);
        let state = &mut self.actions[place];
        state.is_active = false;
        state.is_complete |= !is_looping;
    }

    /// Lets an actor begin again with all that they do now, as somebody else took the part. `seconds` is for
    /// pauses between lines that are said again and again, as the original lets these pass here too.
    pub fn restart_actor<C: Cast>(&mut self, director: &mut Director<'_, C>, actor: u32, seconds: f32) {
        if self.plan.quest.and_then(|quest| director.cast.reference(quest, actor)).is_none() {
            return;
        }
        director.cast.gather(self);
        for place in 0..self.actions.len() {
            let action = &self.plan.actions[place];
            let is_now = self.phase.is_some_and(|phase| is_in_phase(action, phase));
            if action.actor == actor && (self.actions[place].is_active || is_now) {
                self.start_action(director, place, seconds);
                self.actions[place].is_complete = false;
            }
        }
        self.actions_are_done = false;
    }

    /// Lets an actor go from packages. Other actions need nothing of the kind.
    fn leave_action<C: Cast>(&mut self, director: &mut Director<'_, C>, place: usize) {
        let action = &self.plan.actions[place];
        if matches!(action.kind, ActionKind::Packages(_)) {
            self.actions[place].is_active = false;
            director.cast.leave(self, place);
        }
    }

    /// Lets the first scene begin that can, and ends this one.
    fn start_others<C: Cast>(&mut self, director: &mut Director<'_, C>, place: usize) {
        if self.plan.actions[place].flags & flags::ONLY_ALONE != 0 && !self.is_alone(place) {
            return;
        }
        let state = &mut self.actions[place];
        (state.is_active, state.is_complete) = (false, true);
        director.events.extend(self.end_phase_early());
        let action = &self.plan.actions[place];
        let ActionKind::StartScenes { scenes, greets_after } = &action.kind else { return };
        if *greets_after {
            self.should_end = true;
            if let Some(quest) = self.plan.quest
                && matches!(director.cast.presence(&self.plan, action.actor), Presence::Actor { .. } | Presence::Player)
            {
                director.cast.greet(quest, action.actor);
            }
            return;
        }
        let found = next_scene(director, action, scenes);
        self.actions[place].next = found;
        let Some((scene, first_phase)) = found else { return };
        if !self.is_near(director, scene) {
            return;
        }
        if scene == self.plan.scene {
            for place in 0..self.actions.len() {
                director.cast.forget(self, place);
            }
            self.start_in(usize::from(first_phase));
            // A save has the scene from now on, but without the phase.
            self.actions[place].next = Some((scene, 0));
        } else {
            self.should_end = true;
            director.events.push(Event::StartScene { scene, phase: first_phase });
        }
    }

    /// Whether the player is near enough for the next scene.
    fn is_near<C: Cast>(&self, director: &Director<'_, C>, scene: Link<Scene>) -> bool {
        let Some(next) = Plan::new(director.forms, scene) else { return false };
        let own = Some(self.plan.max_distance).filter(|&distance| distance != 0.0);
        let limit = (self.plan.actors.len() as f32 + 1.0) * own.unwrap_or(director.settings.max_distance);
        !(next.is_with_player && !next.holds_player && director.cast.distance(scene) > limit)
    }

    /// Whether nothing else that the phase waits for ends together with an action.
    fn is_alone(&self, place: usize) -> bool {
        let last_phase = self.plan.actions[place].last_phase;
        let others = self.plan.actions.iter().zip(&self.actions).enumerate().filter(|&(other, _)| other != place);
        others
            .filter(|(_, (action, state))| action.last_phase == last_phase && !state.is_complete)
            .all(|(_, (action, _))| action.flags & flags::LETS_PHASE_END != 0)
    }

    /// Lets other scenes begin that would have followed, if this one ends before their time.
    fn start_others_early<C: Cast>(&mut self, director: &mut Director<'_, C>) {
        for place in 0..self.actions.len() {
            let action = &self.plan.actions[place];
            let state = self.actions[place];
            let starts = matches!(action.kind, ActionKind::StartScenes { .. });
            if starts && !state.is_active && !state.is_complete && action.flags & flags::ALSO_AT_EARLY_END != 0 {
                self.start_others(director, place);
            }
        }
    }

    /// Begins again with what is not done, except for talking.
    fn restart_actions<C: Cast>(&mut self, director: &mut Director<'_, C>) {
        for place in 0..self.actions.len() {
            let state = self.actions[place];
            let talks = matches!(
                self.plan.actions[place].kind,
                ActionKind::Speech(_) | ActionKind::PlayerChoice { .. } | ActionKind::Replies(_)
            );
            if state.is_active && !state.is_complete && !talks {
                self.start_action(director, place, 0.0);
            }
        }
    }

    fn stop_actions<C: Cast>(&mut self, director: &mut Director<'_, C>) {
        for place in 0..self.actions.len() {
            if self.actions[place].is_active {
                // This lets things, unlike actors, say their line to its end when they speak on their own.
                let presence = director.cast.presence(&self.plan, self.plan.actions[place].actor);
                let is_actor = matches!(presence, Presence::Actor { .. } | Presence::Player);
                self.actions[place].is_complete |= !is_actor && !self.repeats(place);
                self.end_action(director, place);
            }
            let state = &mut self.actions[place];
            (state.is_active, state.is_complete) = (false, false);
            state.timer = TimerState { limit: state.timer.limit, ..TimerState::default() };
            self.leave_action(director, place);
        }
    }

    /// Forgets all that was done in it, as the original does when a line begins it, and when a save is loaded.
    ///
    /// It is an ordinary scene from then on, even if it was a small talk, which looks like a mistake.
    pub(super) fn forget(&mut self) {
        self.forget_actions();
        self.broadcasts.clear();
        self.was_heard = false;
        self.knows_template = false;
        self.plan.is_small_talk = false;
        (self.speaker, self.listener, self.turns_to_targets) = (None, None, false);
        self.asks_actors_again = false;
        // The phase that it was about to go to is the only thing that the original keeps.
        let next_phase = self.next_phase;
        self.stop();
        self.next_phase = next_phase;
    }

    /// Forgets how far it is, so that it does not go on any more.
    fn stop(&mut self) {
        self.phases.fill(PhaseState::default());
        self.phase = None;
        self.next_phase = None;
        self.actions_are_done = false;
        self.scripts_are_over = false;
        self.is_ending = false;
        self.should_end = false;
        self.is_active = false;
        self.is_paused = false;
        self.disturbances.clear();
        self.player_walked_away = false;
    }

    fn forget_actions(&mut self) {
        for state in &mut self.actions {
            // The original forgets to reset these.
            let Deed { head_target, until_turn, has_listened, told_challenge, .. } = state.deed;
            let deed = Deed { head_target, until_turn, has_listened, told_challenge, ..Deed::default() };
            *state = ActionState { deed, ..ActionState::default() };
        }
    }
}

/// What a disturbance does to a scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reaction {
    Pause,
    End,
}

/// The first of several scenes whose conditions hold for the actor, with its first phase. The actor is the one with
/// that number in the quest of that scene.
fn next_scene<C: Cast>(
    director: &mut Director<'_, C>,
    action: &Action,
    scenes: &[NextScene],
) -> Option<(Link<Scene>, u16)> {
    let found = scenes.iter().find(|next| {
        let Some(scene) = director.forms.get(next.scene) else { return false };
        let quest = scene.data.quest;
        let speaker = quest.and_then(|quest| director.cast.reference(quest, action.actor));
        let talk = Talk { speaker, listener: None };
        next.conditions.list.hold(|condition| director.cast.is_true(condition, talk, quest))
    });
    found.map(|next| (next.scene, next.first_phase))
}

/// Whether something is said again and again.
fn is_looping(action: &Action) -> bool {
    matches!(action.kind, ActionKind::Speech(_)) && action.flags & flags::IS_LOOPING != 0
}
