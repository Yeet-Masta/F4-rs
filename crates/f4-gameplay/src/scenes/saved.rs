//! What a save has of scenes.

use f4_forms::{FormId, Link, scene::ActionKind};
use f4_save::{
    LongList,
    player::{self, SpokenLines},
    quest::SharedQuests,
    scene::{self, SceneProgress},
};
use f4_world::ReferenceKey;

use super::{Disturbance, Performance, Persuading, SmallTalk, performance::PhaseState};

/// What a save has in the place of no number.
const NONE: u32 = u32::MAX;

/// What the game notes about a scene, by its bits in a save.
mod flags {
    pub const IS_ACTIVE: u32 = 1;
    pub const ACTIONS_ARE_DONE: u32 = 1 << 1;
    pub const IS_PAUSED: u32 = 1 << 2;
    pub const SCRIPTS_ARE_OVER: u32 = 1 << 3;
    pub const IS_ENDING: u32 = 1 << 4;
    pub const IS_SMALL_TALK: u32 = 1 << 5;
    pub const IN_COMBAT: u32 = 1 << 6;
    pub const IN_DIALOGUE: u32 = 1 << 7;
    pub const WATCHES_COMBAT: u32 = 1 << 8;
    pub const PLAYER_WALKED_AWAY: u32 = 1 << 9;
    pub const KNOWS_TEMPLATE: u32 = 1 << 11;
    pub const SHOULD_END: u32 = 1 << 20;
    pub const ASKS_ACTORS_AGAIN: u32 = 1 << 22;
}

/// The disturbances that pause a scene, with their bits.
const DISTURBANCES: [(Disturbance, u32); 3] = [
    (Disturbance::Combat, flags::IN_COMBAT),
    (Disturbance::Dialogue, flags::IN_DIALOGUE),
    (Disturbance::WatchedCombat, flags::WATCHES_COMBAT),
];

fn id<T>(link: Option<Link<T>>) -> FormId {
    link.map_or(FormId(0), |link| link.id)
}

fn link<T>(id: FormId) -> Option<Link<T>> {
    (id.0 != 0).then(|| Link::new(id))
}

impl Performance {
    /// What a save has of it. Saves only have those that are [active](Self::is_active).
    ///
    /// `form` gives the number of a reference, and `input_layer` that of what the action in a place forbids the player,
    /// if it does.
    pub fn save(
        &self,
        form: impl FnOnce(ReferenceKey) -> FormId,
        input_layer: impl Fn(usize) -> Option<u32>,
    ) -> SceneProgress {
        let actions = (0..self.actions.len()).map(|place| self.save_action(place, &input_layer));
        let phases = self.phases.iter().map(|phase| scene::Phase {
            is_end_reached: phase.scripts_are_over,
            is_script_done: phase.asked_scripts,
            is_active: phase.is_active,
        });
        SceneProgress {
            phase: self.phase().and_then(|phase| u32::try_from(phase).ok()).unwrap_or(NONE),
            actions: LongList(actions.collect()),
            phases: LongList(phases.collect()),
            flags: self.flags(),
            speaker: self.speaker.unwrap_or(NONE),
            target: self.listener.map_or(FormId(0), form),
            stays_turned: self.turns_to_targets,
        }
    }

    fn flags(&self) -> u32 {
        let bits = [
            (self.is_active, flags::IS_ACTIVE),
            (self.actions_are_done, flags::ACTIONS_ARE_DONE),
            (self.is_paused, flags::IS_PAUSED),
            (self.scripts_are_over, flags::SCRIPTS_ARE_OVER),
            (self.is_ending, flags::IS_ENDING),
            (self.plan.is_small_talk, flags::IS_SMALL_TALK),
            (self.player_walked_away, flags::PLAYER_WALKED_AWAY),
            (self.knows_template, flags::KNOWS_TEMPLATE),
            (self.should_end, flags::SHOULD_END),
            (self.asks_actors_again, flags::ASKS_ACTORS_AGAIN),
        ];
        let disturbances = DISTURBANCES.map(|(by, bit)| (self.disturbances.contains(&by), bit));
        bits.into_iter().chain(disturbances).filter(|(is_set, _)| *is_set).map(|(_, bit)| bit).sum()
    }

    fn save_action(&self, place: usize, input_layer: &impl Fn(usize) -> Option<u32>) -> scene::Action {
        let state = &self.actions[place];
        let kind = match &self.plan.actions[place].kind {
            ActionKind::Speech(_) => scene::ActionKind::Dialogue(scene::Dialogue {
                loop_timer: state.pause,
                input_layer: Some(place).filter(|_| state.deed.forbids_fighting).and_then(input_layer).unwrap_or(NONE),
            }),
            ActionKind::Packages(_) => scene::ActionKind::Packages(u32::try_from(state.deed.package).unwrap_or(NONE)),
            ActionKind::Timer(_) => scene::ActionKind::Timer(scene::Timer {
                elapsed: state.timer.elapsed,
                is_end_reached: state.timer.scripts_are_over,
                is_script_done: state.timer.asked_scripts,
                length: state.timer.limit,
            }),
            ActionKind::PlayerChoice { .. } => scene::ActionKind::PlayerDialogue(id(state.deed.topic)),
            ActionKind::StartScenes { greets_after, .. } => scene::ActionKind::StartScene(scene::StartScene {
                scene: id(state.next.map(|(scene, _)| scene)),
                phase: state.next.map_or(0, |(_, phase)| phase),
                ends_with_greeting: *greets_after,
            }),
            ActionKind::Replies(_) => scene::ActionKind::Answer,
            ActionKind::Radio(_) => {
                let broadcast = self.broadcasts.get(&place).cloned().unwrap_or_default();
                scene::ActionKind::Radio(scene::RadioAction {
                    sound: id(broadcast.playing),
                    length: broadcast.left.unwrap_or(-1.0),
                    is_done: broadcast.is_music_over,
                    // Sounds begin anew when a save is loaded.
                    playing: NONE,
                    topic: id(broadcast.topic),
                })
            }
        };
        scene::Action { kind, is_active: state.is_active, is_done: state.is_complete }
    }

    /// Goes on where a save has it, and forgets all else. `reference` finds a reference by its number.
    ///
    /// If the scene has other actions or fewer phases than when it was saved, it begins with its first phase. What the
    /// save has of the first actions still counts then, as far as these are of the same kinds.
    pub fn load(&mut self, saved: &SceneProgress, reference: impl FnOnce(FormId) -> Option<ReferenceKey>) {
        self.forget();
        let mut is_same = saved.actions.0.len() == self.actions.len();
        for (place, action) in saved.actions.0.iter().enumerate() {
            is_same = is_same && self.load_action(place, action);
        }
        is_same &= saved.phases.0.len() <= self.phases.len();
        for (state, phase) in self.phases.iter_mut().zip(&saved.phases.0) {
            *state = PhaseState {
                is_active: phase.is_active,
                asked_scripts: phase.is_script_done,
                scripts_are_over: phase.is_end_reached,
            };
        }
        self.phase = usize::try_from(saved.phase).ok().filter(|_| is_same && saved.phase != NONE);

        let is = |bit: u32| saved.flags & bit != 0;
        self.is_active = is(flags::IS_ACTIVE);
        self.actions_are_done = is(flags::ACTIONS_ARE_DONE);
        self.is_paused = is(flags::IS_PAUSED);
        self.scripts_are_over = is(flags::SCRIPTS_ARE_OVER);
        self.is_ending = is(flags::IS_ENDING);
        self.plan.is_small_talk = is(flags::IS_SMALL_TALK);
        self.player_walked_away = is(flags::PLAYER_WALKED_AWAY) && !self.plan.holds_player;
        self.knows_template = is(flags::KNOWS_TEMPLATE);
        self.should_end = is(flags::SHOULD_END);
        self.asks_actors_again = is(flags::ASKS_ACTORS_AGAIN);
        self.disturbances = DISTURBANCES.iter().filter(|(_, bit)| is(*bit)).map(|(by, _)| *by).collect();
        self.speaker = Some(saved.speaker).filter(|&speaker| speaker != NONE);
        self.listener = Some(saved.target).filter(|target| target.0 != 0).and_then(reference);
        self.turns_to_targets = saved.stays_turned;
    }

    /// Takes over what a save has of an action, and tells whether it is of the same kind.
    fn load_action(&mut self, place: usize, saved: &scene::Action) -> bool {
        let state = &mut self.actions[place];
        match (&self.plan.actions[place].kind, &saved.kind) {
            (ActionKind::Speech(_), scene::ActionKind::Dialogue(dialogue)) => {
                state.pause = dialogue.loop_timer;
                state.deed.forbids_fighting = dialogue.input_layer != NONE;
            }
            (ActionKind::Packages(packages), &scene::ActionKind::Packages(package)) => {
                // Without any packages, the original gets a number here that stands for none.
                let place = usize::try_from(package).ok().filter(|&place| place < packages.len());
                state.deed.package = place.or(packages.len().checked_sub(1)).unwrap_or(usize::MAX);
            }
            (ActionKind::Timer(_), scene::ActionKind::Timer(timer)) => {
                state.timer.elapsed = timer.elapsed;
                state.timer.limit = timer.length;
                state.timer.asked_scripts = timer.is_script_done;
                state.timer.scripts_are_over = timer.is_end_reached;
            }
            (ActionKind::PlayerChoice { .. }, &scene::ActionKind::PlayerDialogue(topic)) => {
                state.deed.topic = link(topic);
            }
            (ActionKind::StartScenes { .. }, scene::ActionKind::StartScene(next)) => {
                state.next = link(next.scene).map(|scene| (scene, next.phase));
            }
            (ActionKind::Replies(_), scene::ActionKind::Answer) => {}
            (ActionKind::Radio(_), scene::ActionKind::Radio(radio)) => {
                let broadcast = self.broadcasts.entry(place).or_default();
                broadcast.playing = link(radio.sound);
                broadcast.left = Some(radio.length).filter(|&left| left != -1.0);
                broadcast.is_music_over = radio.is_done;
                broadcast.topic = link(radio.topic);
            }
            _ => return false,
        }
        (state.is_active, state.is_complete) = (saved.is_active, saved.is_done);
        true
    }
}

impl SmallTalk {
    /// Writes it to where a save has it.
    pub fn save(&self, shared: &mut SharedQuests) {
        shared.is_random_scene_playing = self.is_running;
        shared.random_scene_timer = self.until_next;
    }
}

impl From<&SharedQuests> for SmallTalk {
    fn from(shared: &SharedQuests) -> Self {
        Self { is_running: shared.is_random_scene_playing, until_next: shared.random_scene_timer }
    }
}

impl Persuading {
    /// What a save has of it, sorted by the numbers of the lines.
    pub fn save(&self) -> SpokenLines {
        let mut persuasions: Vec<_> = self
            .results()
            .map(|(line, has_worked)| player::Persuasion { line: line.id, result: i32::from(has_worked) })
            .collect();
        persuasions.sort_unstable_by_key(|persuasion| persuasion.line);
        SpokenLines { persuasions }
    }

    /// Takes over what a save has of it. Which lines can be tried again on another day belongs to what it has of the
    /// player.
    pub fn load(&mut self, saved: &SpokenLines) {
        self.set_results(saved.persuasions.iter().filter_map(|persuasion| {
            let has_worked = match persuasion.result {
                0 => false,
                1 => true,
                _ => return None,
            };
            Some((link(persuasion.line)?, has_worked))
        }));
    }
}
