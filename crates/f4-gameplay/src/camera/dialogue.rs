//! Which shots a dialogue shows, and when the next one comes.
//!
//! One of the two who talk is the one whom the shots are about: the player, if they are one of them. Shots of action
//! [`SPEAKER`] are for when that one speaks, those of [`LISTENER`] for when the other one does.

use f4_core::{maths::direction, random::Random, settings::settings};
use f4_forms::{
    FormId, Link,
    camera::{CameraPath, CameraShot},
    condition::Conditions,
    store::Forms,
};
use f4_world::ReferenceKey;
use glam::{Vec2, Vec3};

use super::{
    path::CameraPaths,
    shot::{Anchor, Cast, ForDialogue, Part, Recorded, Scenery, ShotSettings, Shots},
    staged::Staged,
    walls::Walls,
};

settings! {
    /// The camera in dialogues.
    pub struct DialogueSettings {
        /// Whether a dialogue begins with shots that show where it is.
        plays_opening: bool = Ini("bDialogueCaemraPlayerShootCameras:Dialogue", false),
        /// Whether the camera shows the player while two others talk.
        skips_others: bool = Ini("bDialogueCameraSkipNPCtoNPCCamera:Dialogue", false),
        /// For how long the camera waits for the next scene before it lets go, in seconds.
        scene_delay: f32 = Ini("fDialogueCameraNextSceneDelay:Dialogue", 0.75),
        /// How long somebody has to go on speaking for a new shot of them, in seconds.
        rest_of_voice: f32 = Ini("fDialogueCameraCutVoiceLength:Dialogue", 1.2),
        /// After a new shot, the next line of the same one does not bring another for so many seconds.
        short_lines: f32 = Ini("fDialogueCameraSkipShortLineCameraTimer:Dialogue", 7.0),
        /// Whether these seconds begin again with such a line.
        restarts_short_lines: bool = Ini("bDialogueCameraSkipShortLineResetTimer:Dialogue", false),
        /// How much of the picture's border does not count as shown.
        border: f32 = Ini("fDialogueCameraOffscreenBorder:Dialogue", 0.1),
        /// How fast the camera turns back to somebody who is not shown.
        border_spring: f32 = Ini("fDialogueCameraOffscreenSpring:Dialogue", 1.0),
        /// How many seconds pass before the camera shows the player, who has to choose what to say.
        choice_delay: f32 = Ini("fDialogueCameraPlayerForceResponseDelay:Dialogue", 1.0),
        /// The player has to be farther away from the other one than this.
        too_close: f32 = Ini("fDialogueCameraPlayerTooCloseDist:Dialogue", 65.0),
        /// How far away the player is put in that case.
        distance: f32 = Ini("fDialogueCameraPlayerDesiredDist:Dialogue", 80.0),
        /// Whether the player walks away if there is no free place for that.
        walks_away: bool = Ini("bDialogueCameraPlayerTooClose2ndWay:Dialogue", true),
        /// How far the player walks then.
        walk_distance: f32 = Ini("fDialogueCameraPlayerDesiredDist2ndWay:Dialogue", 50.0),
        /// After how many seconds the player can move.
        controls_delay: f32 = Ini("fDialogueCameraPlayerControlsDelay:Dialogue", 0.133_333_34),
        /// How fast the player turns the camera.
        turn_speed: f32 = Ini("fFreeRotationDialogueSpeed:Camera", 0.1),
        /// How many seconds it takes until the camera has turned back, in theory. In truth it is much faster.
        turn_back_time: f32 = Ini("fDialogueCameraPlayerRotBlendOutTime:Dialogue", 70.0),
        /// How far the camera can be turned before it lets go, in degrees.
        most_turn: f32 = Ini("fDialogueCameraPlayerRotDeltaExit:Dialogue", 8.0),
        /// How far the player can walk before it lets go.
        most_way: f32 = Ini("fDialogueCameraPlayerPosDeltaExit:Dialogue", 60.0),
        /// How many seconds the player has to walk before it lets go.
        walk_time: f32 = Ini("fDialogueCameraPlayerControlsTimer:Dialogue", 0.6),
        /// The same for turning the camera with a stick.
        stick_time: f32 = Ini("fDialogueCameraPlayerControlsRightStickTimer:Dialogue", 1.5),
        /// How far a stick has to be moved to walk.
        stick_walks: f32 = Ini("fDialogueCameraLeftThumbstickExit:Dialogue", 0.5),
        /// How far the mouse has to be moved at once so that the camera lets go.
        mouse_lets_go: f32 = Ini("fDialogueCameraMouseMoveExit:Dialogue", 80.0),
    }
}

/// The action of the shots that open a dialogue.
pub const OPENING: u32 = 0;
/// The action of the shots for when the one speaks whom the dialogue is about.
pub const SPEAKER: u32 = 1;
/// The action of the shots for when the other one speaks.
pub const LISTENER: u32 = 2;

/// The flag of a shot for which the game changes to the first person.
const IN_FIRST_PERSON: u32 = 1 << 3;

/// A scene that the player takes part in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene<'a> {
    /// Its form.
    pub id: FormId,
    /// The quest that it belongs to.
    pub quest: Option<FormId>,
    /// Whether it is paused.
    pub is_paused: bool,
    /// Whether it wants a camera for its dialogue.
    pub allows_camera: bool,
    /// Who spoke last.
    pub speaker: Option<ReferenceKey>,
    /// Whom they spoke to.
    pub listener: Option<ReferenceKey>,
    /// All who take part, in the order of the scene.
    pub actors: &'a [ReferenceKey],
}

/// The menu in which the player chooses what to say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TopicMenu {
    /// Whether it is open.
    pub is_open: bool,
    /// Whether the player can choose now.
    pub takes_input: bool,
    /// Whom the player talks to.
    pub speaker: Option<ReferenceKey>,
}

/// What somebody says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Voice {
    /// Whether they say nothing.
    pub is_silent: bool,
    /// For how many seconds they go on.
    pub time: f32,
    /// What they say: any number that tells a line from the next one. Without, they are in no dialogue.
    pub line: Option<u64>,
}

/// What is around a dialogue.
pub trait Surroundings: Scenery {
    /// What somebody says. Things that talk have none.
    fn voice(&self, person: ReferenceKey) -> Option<Voice>;

    /// Whether these conditions are true for the two in a shot.
    fn holds(&self, conditions: &Conditions, cast: Cast) -> bool;

    /// What the model of a shot says at a time in seconds, or [`None`] if there is no such model.
    fn recorded(&self, shot: Link<CameraShot>, time: f32) -> Option<Recorded>;
}

/// A frame of a dialogue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Talk<'a> {
    /// How much time has passed, in seconds. It does not go by more slowly with the world.
    pub seconds: f32,
    /// The scene of the player, or the one that waits for them.
    pub scene: Option<Scene<'a>>,
    /// The menu of the player.
    pub menu: TopicMenu,
    /// The player.
    pub player: ReferenceKey,
    /// Where the player stands.
    pub player_position: Vec3,
    /// Whether the player sits or lies.
    pub is_player_seated: bool,
    /// Whether the player moves by their own will, and no animation moves them.
    pub walks_freely: bool,
    /// How mouse or stick are moved to look around.
    pub look: Vec2,
    /// Whether the button that switches the view is held down.
    pub is_toggle_held: bool,
    /// Whether the player always turns to where the camera looks.
    pub pivots_to_face_camera: bool,
}

/// What others have to do for a dialogue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cue {
    /// A new shot begins. It may change the whole picture, and nothing of the last picture must be seen in the next.
    Shot(Link<CameraShot>),
    /// The camera changes to the first person for a shot.
    FirstPerson,
    /// The menu of the player is now about this one.
    TalkTo(ReferenceKey),
    /// The player turns to this one.
    TurnTo(ReferenceKey),
    /// The player has to step back from this one: see [`step_back`].
    StepBack(ReferenceKey),
    /// The player can move again.
    ReleasePlayer,
    /// The camera lets go.
    Stop {
        /// Whether it may come back soon.
        resumes: bool,
    },
}

/// Chooses the shots of a dialogue.
#[derive(Clone, Debug)]
pub struct Director {
    /// The springs and anchors of the shot.
    pub shots: Shots,
    /// The path that is used whatever its conditions and those of others say.
    pub forced_path: Option<Link<CameraPath>>,
    path: Option<Link<CameraPath>>,
    shot: Option<Link<CameraShot>>,
    /// The shot whose model is there. If the original forgets to free it, the next shot has the same model.
    film: Option<Link<CameraShot>>,
    /// The time of the dialogue when the shot began, if its movement begins there.
    shot_start: f32,
    /// How far the movement of the model is. It stands still if the shot does not move along with anybody.
    film_time: f32,
    /// For how long the shot goes on at most and at least. 0 is for ever, and over.
    shot_time: [f32; 2],
    /// The last shot for each action.
    last: [Option<Link<CameraShot>>; 4],
    action: u32,
    next_action: u32,
    /// Whether others talk now, so that a new shot is needed even if it is for the same action.
    has_new_people: bool,
    /// The one whom the shots are about, and the other one.
    cast: Cast,
    speaker: Option<ReferenceKey>,
    listener: Option<ReferenceKey>,
    /// Whom a shot that the scene asked for is at, and whom it looks at.
    event: Option<(ReferenceKey, Option<ReferenceKey>)>,
    shows_event: bool,
    /// For how long the dialogue goes on.
    time: f32,
    /// When to stop waiting for the next scene, while it does wait.
    patience: Option<f32>,
    last_scene: Option<(FormId, Option<FormId>)>,
    line: Option<u64>,
    short_lines: f32,
    /// How long the player still has before the camera shows them, or [`None`] if they do not have to choose.
    choice: Option<f32>,
    plays_opening: bool,
    openings: u32,
    openings_shown: u32,
    start: Vec3,
    is_player_free: bool,
    /// How the player has turned the camera: to the side and down.
    turn: Vec2,
    /// For how long the camera still turns back.
    turning_back: f32,
    /// For how long the player has moved, and whether they did since the last frame.
    input_time: f32,
    has_input: bool,
}

/// How the player gets away from somebody who is too close for the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StepBack {
    /// They are put to a place, and turned to the other one.
    To(Vec3),
    /// They walk straight towards the other one or away until they are this far apart, and turn to them.
    Walk(f32),
}

/// How the player gets away from somebody who is too close, if they can. `is_good_place` says whether one can stand
/// somewhere. Call [`Director::start_from`] with where the player is afterwards.
pub fn step_back(
    settings: &DialogueSettings,
    player: Vec3,
    eye_height: f32,
    other: Vec3,
    walls: &dyn Walls,
    is_good_place: impl FnOnce(Vec3) -> bool,
) -> Option<StepBack> {
    const RADIUS: f32 = 5.0;
    let way = (player - other).with_z(0.0);
    let goal = player + direction(way) * (settings.distance - way.length());
    let eyes = Vec3::Z * eye_height;
    let is_free = walls.sweep(player + eyes, goal + eyes, RADIUS).stop.is_none_or(|stop| stop == goal + eyes);
    if is_free && is_good_place(goal) {
        return Some(StepBack::To(goal));
    }
    settings.walks_away.then_some(StepBack::Walk(settings.walk_distance))
}

/// What the director works with.
pub struct Set<'a> {
    /// All forms.
    pub forms: &'a Forms,
    /// All camera paths.
    pub paths: &'a CameraPaths,
    /// How the camera follows people in shots.
    pub shots: &'a ShotSettings,
    /// Everybody.
    pub around: &'a dyn Surroundings,
    /// Random numbers.
    pub random: &'a mut Random,
    /// What others have to do. This only adds to it.
    pub cues: &'a mut Vec<Cue>,
}

impl Director {
    /// One without a dialogue.
    pub fn new(settings: &DialogueSettings) -> Self {
        Self {
            shots: Shots::new(),
            forced_path: None,
            path: None,
            shot: None,
            film: None,
            shot_start: 0.0,
            film_time: 0.0,
            shot_time: [0.0; 2],
            last: [None; 4],
            action: OPENING,
            next_action: OPENING,
            has_new_people: false,
            cast: Cast::default(),
            speaker: None,
            listener: None,
            event: None,
            shows_event: false,
            time: 0.0,
            patience: None,
            last_scene: None,
            line: None,
            short_lines: 0.0,
            choice: None,
            plays_opening: settings.plays_opening,
            openings: 0,
            openings_shown: 0,
            start: Vec3::ZERO,
            is_player_free: false,
            turn: Vec2::ZERO,
            turning_back: 0.0,
            input_time: 0.0,
            has_input: false,
        }
    }

    /// A dialogue begins, or goes on after the camera had let go.
    pub fn begin(&mut self, settings: &DialogueSettings, player_position: Vec3, resumes: bool) {
        if settings.plays_opening {
            self.plays_opening = !resumes;
        }
        self.event = None;
        self.time = 0.0;
        self.start = player_position;
        self.turn = Vec2::ZERO;
        self.shots.forget();
        if !self.plays_opening {
            (self.action, self.next_action) = (SPEAKER, SPEAKER);
        }
        self.last = [None; 4];
    }

    /// Forgets the dialogue after its end.
    pub fn end(&mut self, settings: &DialogueSettings) {
        self.drop_shot();
        *self = Self {
            shots: self.shots.clone(),
            film: self.film,
            shot_start: self.shot_start,
            film_time: self.film_time,
            last: self.last,
            last_scene: self.last_scene,
            line: self.line,
            short_lines: self.short_lines,
            choice: self.choice,
            start: self.start,
            turn: self.turn,
            turning_back: self.turning_back,
            ..Self::new(settings)
        };
    }

    /// The player was moved to a place from which they can walk away.
    pub fn start_from(&mut self, position: Vec3) {
        self.start = position;
    }

    /// How far to the side the player has turned the camera.
    pub fn turned_aside(&self) -> f32 {
        self.turn.x
    }

    /// The shot that is shown.
    pub fn shot(&self) -> Option<Link<CameraShot>> {
        self.shot
    }

    /// The shot whose model is used now. It has to stay there until this changes.
    pub fn film(&self) -> Option<Link<CameraShot>> {
        self.film
    }

    /// The scene asks for a shot at one reference that looks at another.
    pub fn play(&mut self, forms: &Forms, shot: Link<CameraShot>, at: ReferenceKey, looks_at: Option<ReferenceKey>) {
        self.event = Some((at, looks_at));
        self.drop_shot();
        self.shot = Some(shot);
        self.path = None;
        self.action = forms.get(shot).map_or(OPENING, |shot| shot.data.action);
        self.next_action = self.action;
        self.has_new_people = false;
    }

    /// The same with the first of some shots that is for the one who speaks now.
    pub fn play_one_of(
        &mut self,
        settings: &DialogueSettings,
        talk: &Talk<'_>,
        set: &mut Set<'_>,
        shots: &[Link<CameraShot>],
        [at, looks_at]: [Option<ReferenceKey>; 2],
    ) {
        let (Some(scene), Some(at)) = (talk.scene, at) else { return };
        self.update_people(settings, talk, &scene, set);
        let fits =
            |shot: &&Link<CameraShot>| set.forms.get(**shot).is_some_and(|shot| shot.data.action == self.next_action);
        if let Some(&shot) = shots.iter().find(fits) {
            self.play(set.forms, shot, at, looks_at);
        }
    }

    /// Lets a frame pass, and gives how the camera shows it. Without that, it stays as it is.
    pub fn update(&mut self, settings: &DialogueSettings, talk: &Talk<'_>, set: &mut Set<'_>) -> Option<Staged> {
        if !self.has_input && self.input_time > 0.0 {
            self.input_time = 0.0;
        }
        self.has_input = false;
        self.time += talk.seconds;
        let mut stops = self.update_scene(settings, talk, set);

        if self.cast.target.is_none() && self.speaker != self.listener {
            if self.cast.attacker == self.listener && self.speaker.is_some() {
                self.cast.target = self.speaker;
            } else if self.cast.attacker == self.speaker && self.listener.is_some() {
                self.cast.target = self.listener;
            }
        }
        let is_over = self.update_shot_time(settings, talk, set);
        if self.event.is_none() && (self.path.is_none() || is_over) {
            self.choose_people(settings, talk, set);
            if self.path.is_some() || self.find_path(set) {
                self.has_new_people = false;
                if self.choose_shot(set, is_over) {
                    self.action = self.next_action;
                }
            }
        }

        if self.shot.is_some() {
            if !self.is_ready(set.forms) {
                self.turn = Vec2::ZERO;
                self.short_lines = settings.short_lines;
                self.begin_shot(settings, set);
                if self.shot.is_some() && !self.is_ready(set.forms) {
                    self.next_shot(set, true);
                }
            }
            if self.is_player_free {
                if !talk.is_toggle_held {
                    self.turn.x *= if talk.pivots_to_face_camera { 0.0 } else { 1.0 };
                    self.turn += Vec2::new(talk.look.x, -talk.look.y) * settings.turn_speed * talk.seconds;
                }
                if talk.scene.is_some() {
                    self.patience = None;
                } else if self.speaker.is_some_and(|speaker| speaker != talk.player) {
                    stops = self.runs_out_of_patience(settings);
                }
            } else if talk.walks_freely && settings.controls_delay < self.time {
                set.cues.push(Cue::ReleasePlayer);
                self.is_player_free = true;
            }
        }
        let mut staged = self.stage(talk, set, !stops);
        if stops || talk.scene.is_some_and(|scene| !scene.allows_camera) {
            set.cues.push(Cue::Stop { resumes: false });
            staged = None;
        }
        let staged = staged.map(|staged| Staged { is_steered: self.is_player_free && !talk.is_toggle_held, ..staged });
        self.turn_back(settings, talk.seconds);
        staged
    }

    /// Looks at the scene, and says whether the camera has to let go.
    fn update_scene(&mut self, settings: &DialogueSettings, talk: &Talk<'_>, set: &mut Set<'_>) -> bool {
        let Some(scene) = talk.scene else { return self.runs_out_of_patience(settings) };
        if scene.is_paused {
            return true;
        }
        if talk.menu.is_open
            && talk.menu.speaker.is_some()
            && talk.menu.speaker != scene.speaker
            && scene.speaker != Some(talk.player)
        {
            set.cues.extend(scene.speaker.map(Cue::TalkTo));
            return false;
        }
        self.short_lines = (self.short_lines - talk.seconds).max(0.0);
        let mut stops = false;
        if self.last_scene.is_none_or(|(id, _)| id != scene.id) {
            if let Some((_, quest)) = self.last_scene
                && quest != scene.quest
            {
                // The dialogue goes on if the same two talk in the next scene.
                let takes_part = |person: Option<ReferenceKey>| {
                    person.is_some_and(|person| person == talk.player || scene.actors.contains(&person))
                };
                stops = !takes_part(self.speaker) || !takes_part(self.listener);
            }
            self.last_scene = Some((scene.id, scene.quest));
        }
        self.update_people(settings, talk, &scene, set);
        stops
    }

    /// Waits for the next scene. Gives whether that took too long.
    fn runs_out_of_patience(&mut self, settings: &DialogueSettings) -> bool {
        *self.patience.get_or_insert(settings.scene_delay + self.time) < self.time
    }

    /// Finds out who speaks to whom, and which shots that needs.
    fn update_people(&mut self, settings: &DialogueSettings, talk: &Talk<'_>, scene: &Scene<'_>, set: &mut Set<'_>) {
        let player = talk.player;
        let Some(mut speaker) = (if talk.menu.takes_input { talk.menu.speaker } else { scene.speaker }) else { return };
        let mut is_new = self.speaker != Some(speaker);
        self.speaker = Some(speaker);

        let mut listener = scene.listener;
        if listener == Some(speaker) {
            listener = if speaker == player { self.cast.target } else { Some(player) };
        }
        if settings.skips_others && speaker != player && listener.is_some() {
            listener = Some(player);
        }
        let (mut listener, is_another) = self.settle_listener(listener, speaker, player);
        is_new |= is_another;

        let mut is_swapped = false;
        let waits =
            speaker != player && talk.menu.is_open && set.around.voice(speaker).is_some_and(|voice| voice.is_silent);
        if !waits {
            self.choice = None;
        } else if let Some(choice) = &mut self.choice {
            if *choice > 0.0 {
                *choice -= talk.seconds;
            }
            if *choice <= 0.0 {
                *choice = 0.0;
                if listener != player {
                    listener = player;
                    if self.cast.attacker != Some(player) {
                        self.cast.attacker = Some(player);
                        self.has_new_people = true;
                    }
                }
                (speaker, listener) = (listener, speaker);
                (self.speaker, self.listener) = (Some(speaker), Some(listener));
                (is_new, is_swapped) = (true, true);
            }
        } else {
            self.choice = Some(settings.choice_delay);
            set.cues.push(Cue::TurnTo(speaker));
        }
        if !is_new {
            return;
        }

        self.settle_cast(settings, scene, [speaker, listener], player);
        if !is_swapped && self.action == self.next_action && !self.plays_opening {
            self.has_new_people = true;
        }
    }

    /// Who listens, and whether that is somebody else than before.
    fn settle_listener(
        &mut self,
        listener: Option<ReferenceKey>,
        speaker: ReferenceKey,
        player: ReferenceKey,
    ) -> (ReferenceKey, bool) {
        let Some(listener) = listener else {
            let listener = self.listener.filter(|&before| before != speaker).unwrap_or(player);
            self.listener = Some(listener);
            return (listener, false);
        };
        let is_another = self.listener != Some(listener) && listener != speaker;
        if is_another {
            self.listener = Some(listener);
        }
        (listener, is_another)
    }

    /// Chooses who counts as the attacker in the shots, and so which of them come next.
    fn settle_cast(
        &mut self,
        settings: &DialogueSettings,
        scene: &Scene<'_>,
        [speaker, listener]: [ReferenceKey; 2],
        player: ReferenceKey,
    ) {
        let are_others = speaker != player && listener != player;
        if are_others {
            if let Some(&first) = scene.actors.iter().find(|actor| [speaker, listener].contains(actor))
                && self.cast.attacker != Some(first)
            {
                if self.cast.target == Some(first) {
                    self.cast.target = Some(if first == listener { speaker } else { listener });
                }
                self.cast.attacker = Some(first);
            }
            if settings.plays_opening {
                self.plays_opening = false;
            }
        } else {
            self.cast.attacker = Some(player);
        }
        if speaker == player {
            self.next_action = SPEAKER;
        } else if !self.plays_opening {
            let is_first = are_others && self.cast.attacker == Some(speaker);
            self.next_action = if is_first { SPEAKER } else { LISTENER };
        }
    }

    /// Lets time pass for the shot, and says whether it is time for another one.
    fn update_shot_time(&mut self, settings: &DialogueSettings, talk: &Talk<'_>, set: &mut Set<'_>) -> bool {
        if self.shot.is_none() || !self.is_ready(set.forms) {
            return false;
        }
        let mut is_over = false;
        if self.shot_time[0] > 0.0 {
            self.shot_time[0] -= talk.seconds;
            if self.shot_time[0] < 0.0 {
                self.shot_time[0] = 0.0;
                if self.event.take().is_some() {
                    self.drop_shot();
                    self.path = None;
                    self.shows_event = false;
                    is_over = true;
                }
            }
        }
        if self.shot_time[1] > 0.0 {
            self.shot_time[1] = (self.shot_time[1] - talk.seconds).max(0.0);
        }
        if self.shot_time[1] != 0.0 {
            return is_over;
        }

        let voice = self.speaker.and_then(|speaker| set.around.voice(speaker));
        if let Some(voice) = voice.filter(|_| self.speaker != Some(talk.player)) {
            if voice.line.is_some() && voice.line != self.line {
                if self.shows_event {
                    self.has_new_people = false;
                } else if self.line.is_some() {
                    if self.short_lines == 0.0 {
                        is_over = true;
                    } else if settings.restarts_short_lines {
                        self.short_lines = settings.short_lines;
                    }
                }
            }
            self.line = voice.line;
        }
        if self.has_new_people {
            self.drop_shot();
            self.path = None;
            is_over = true;
            self.end_opening(settings);
            self.has_new_people = false;
        } else if self.action != self.next_action {
            if self.next_action < self.action {
                self.drop_shot();
            }
            is_over = true;
            self.end_opening(settings);
            self.shot_time[0] = 0.0;
        } else if self.shot_time[0] == 0.0
            && (self.plays_opening || voice.is_none_or(|voice| settings.rest_of_voice < voice.time))
            && (self.action != OPENING || self.plays_opening)
        {
            is_over = true;
        }
        if is_over && self.shows_event {
            self.cast.target = self.event.take().and_then(|(_, looks_at)| looks_at);
            self.shows_event = false;
        }
        is_over
    }

    fn end_opening(&mut self, settings: &DialogueSettings) {
        if settings.plays_opening {
            self.plays_opening = false;
        }
    }

    /// Settles who the two in the next shots are, and whether the player is too close to the other one.
    fn choose_people(&mut self, settings: &DialogueSettings, talk: &Talk<'_>, set: &mut Set<'_>) {
        if self.listener != self.speaker {
            self.cast.target = if self.cast.attacker == self.speaker { self.listener } else { self.speaker };
        }
        let (Some(speaker), Some(target)) = (self.speaker, self.cast.target) else { return };
        let is_paired = |person| set.around.person(person).is_some_and(|person| person.is_in_paired_animation);
        if (speaker == talk.player && target == talk.player)
            || talk.is_player_seated
            || is_paired(speaker)
            || is_paired(target)
        {
            return;
        }
        let other = if speaker == talk.player { target } else { speaker };
        let Some(person) = set.around.person(other) else { return };
        let way = (talk.player_position - person.position).truncate();
        if way.length_squared() <= settings.too_close * settings.too_close {
            set.cues.push(Cue::StepBack(other));
        }
    }

    /// Finds the path for the two who talk.
    fn find_path(&mut self, set: &mut Set<'_>) -> bool {
        let cast = self.cast;
        self.path = self.forced_path.or_else(|| {
            cast.attacker?;
            set.paths.choose(set.forms, set.random, |conditions| set.around.holds(conditions, cast))
        });
        self.path.is_some()
    }

    /// Takes the next shot for what goes on now. Gives whether there is one.
    fn choose_shot(&mut self, set: &mut Set<'_>, is_over: bool) -> bool {
        let mut is_found;
        if !is_over {
            is_found = self.next_shot(set, true);
            self.shot_time[1] = self.shot.and_then(|shot| set.forms.get(shot)).map_or(0.0, |shot| shot.data.time[1]);
        } else if self.next_action == OPENING {
            return self.next_shot(set, true);
        } else {
            if self.shot.is_none() {
                self.shot_time = [0.0; 2];
                self.next_shot(set, true);
            }
            is_found = self.action != self.next_action || self.next_shot(set, true) || {
                self.drop_shot();
                self.next_shot(set, true)
            };
        }
        // The original tries for ever. Nothing changes after all shots were tried once.
        let count = self.list(set.forms).len();
        for _ in 0..=count {
            let action = self.shot.and_then(|shot| set.forms.get(shot)).map(|shot| shot.data.action);
            if !is_found || action == Some(self.next_action) {
                break;
            }
            is_found = self.next_shot(set, true);
        }
        if !is_over && self.plays_opening {
            let is_opening =
                |shot: &&Link<CameraShot>| set.forms.get(**shot).is_some_and(|shot| shot.data.action == OPENING);
            self.openings = self.list(set.forms).iter().filter(is_opening).count() as u32;
        }
        is_found
    }

    fn list<'a>(&self, forms: &'a Forms) -> &'a [Link<CameraShot>] {
        self.path.and_then(|path| forms.get(path)).map_or(&[], |path| &path.data.shots)
    }

    /// Takes the shot after the last one for the same action, or the first one that fits. Gives whether there is one.
    fn next_shot(&mut self, set: &mut Set<'_>, may_fall_back: bool) -> bool {
        let cast = self.cast;
        if let Some(path) = self.path.and_then(|path| set.forms.get(path))
            && !set.around.holds(&path.data.conditions, cast)
        {
            self.find_path(set);
        }
        let action = self.next_action;
        let data = |shot: Link<CameraShot>| set.forms.get(shot).map(|shot| &shot.data);
        let is_for = |shot: Link<CameraShot>| data(shot).is_some_and(|shot| shot.action == action);
        let fits = |shot: &Link<CameraShot>| {
            data(*shot).is_some_and(|shot| shot.action == action && set.around.holds(&shot.conditions, cast))
        };
        let last = self.last.get(action as usize).copied().flatten();
        let list = self.list(set.forms);

        // Where to go on, and the shot there. The list goes round, but the original leaves its first shot out then.
        let mut place = 0;
        let mut next = None;
        if let Some(last) = last {
            if let Some(found) = list.iter().position(|&shot| shot == last) {
                place = if found + 1 < list.len() { found + 1 } else { 1 };
                next = list.get(place).copied();
                // Shots are in the order of their actions.
                if next.and_then(data).is_some_and(|next| next.action > action) {
                    (place, next) = (0, None);
                }
            } else {
                self.shot = None;
            }
        }
        while let Some(shot) = next
            && !fits(&shot)
        {
            place += 1;
            next = list.get(place).copied();
        }
        let start = if place < list.len() { place } else { 0 };
        let found = list[start..].iter().find(|shot| fits(shot)).copied().or(next.filter(|&next| is_for(next)));
        let mut is_found = found.is_some();
        if let Some(found) = found {
            self.free_shot();
            self.shot = Some(found);
            if let Some(shot) = data(found) {
                self.shot_time[1] = self.shot_time[1].max(shot.time[1]);
                if shot.flags & IN_FIRST_PERSON != 0 {
                    set.cues.push(Cue::FirstPerson);
                }
            }
        } else if list.is_empty() && self.path.is_none() && self.shot.is_some() && !self.is_ready(set.forms) {
            self.free_shot();
            self.shot = None;
        }

        if !self.shot.is_some_and(is_for) {
            let path = self.path.take();
            self.drop_shot();
            if may_fall_back && set.forms.get(Link::<CameraPath>::new(CameraPaths::FALLBACK)).is_some() {
                let mut holds = |conditions: &Conditions| set.around.holds(conditions, cast);
                self.path = set.paths.choose_part(set.forms, set.random, &mut holds, Link::new(CameraPaths::FALLBACK));
                if self.next_shot(set, false) {
                    self.free_shot();
                    self.path = path;
                    is_found = true;
                }
            }
        }
        if let Some(last) = self.last.get_mut(action as usize) {
            *last = self.shot;
        }
        is_found
    }

    /// Lets go of the model and the anchors of the shot, which can begin again after that.
    fn free_shot(&mut self) {
        if self.shot.is_some() {
            self.shots.end();
            self.film = None;
        }
    }

    fn drop_shot(&mut self) {
        self.free_shot();
        self.shot = None;
        self.shot_time = [0.0; 2];
    }

    /// Whether the shot has begun. One without a model always has.
    fn is_ready(&self, forms: &Forms) -> bool {
        const ZOOM: u32 = 3;
        let shot = self.shot.and_then(|shot| forms.get(shot));
        shot.is_some_and(|shot| shot.data.action != ZOOM && (shot.data.model.path.is_none() || self.film.is_some()))
    }

    /// Begins the shot that was chosen.
    fn begin_shot(&mut self, settings: &DialogueSettings, set: &mut Set<'_>) {
        const ZOOM: u32 = 3;
        let Some((link, shot)) = self.shot.and_then(|shot| Some((shot, &set.forms.get(shot)?.data))) else { return };
        let event = self.event.and_then(|(at, looks_at)| Some((at, looks_at?)));
        if self.action != shot.action && shot.action != ZOOM && event.is_none() {
            return;
        }
        self.shot_time[0] = shot.time[0];
        let cast = match event {
            Some((at, looks_at)) => {
                self.shot_time[1] = shot.time[1];
                self.cast.target = None;
                self.shows_event = true;
                Cast { attacker: Some(at), target: Some(looks_at) }
            }
            None => self.cast,
        };
        let dialogue = ForDialogue { border: settings.border, spring: settings.border_spring };
        self.shots.begin(shot, cast, Some(dialogue));
        self.shot_start = if shot.flags & CameraShot::FROM_START == 0 { 0.0 } else { self.time };
        self.film_time = self.time - self.shot_start;
        self.film = set.around.recorded(link, self.film_time).map(|_| link);
        self.place(shot, cast, set.around);
        set.cues.push(Cue::Shot(link));
        if self.action == OPENING {
            self.openings_shown += 1;
            if self.openings_shown >= self.openings {
                self.end_opening(settings);
            }
        }
    }

    /// Says what the shot is at and looks at: bodies and heads if there are any.
    fn place(&mut self, shot: &CameraShot, cast: Cast, around: &dyn Surroundings) {
        let part = |person: Option<ReferenceKey>, parts: &[Part]| {
            let owner = person?;
            let part = parts.iter().copied().find(|&part| around.part(owner, part).is_some())?;
            Some(Anchor::Part { owner, part })
        };
        let feet = |person: Option<ReferenceKey>| {
            person.and_then(|person| around.person(person)).map(|person| Anchor::Place(person.position))
        };
        let Cast { attacker, target } = cast;
        let is_thing = target.and_then(|target| around.person(target)).is_some_and(|it| it.eye_height.is_none());
        let heads: &[Part] = if is_thing {
            &[Part::LookAtNode, Part::Whole]
        } else {
            &[Part::Head, Part::Eye, Part::OtherHead, Part::LookAt, Part::Torso, Part::Whole]
        };
        match shot.location {
            CameraShot::ATTACKER => {
                let anchor = part(attacker, &[Part::Torso, Part::Whole]).or_else(|| feet(attacker));
                self.shots.stand_at(shot, anchor, around);
            }
            CameraShot::TARGET => {
                let body = if is_thing { Part::LookAtNode } else { Part::Torso };
                let anchor = part(target, &[body, Part::Whole])
                    .or_else(|| part(attacker, &[Part::Head, Part::Whole]))
                    .or_else(|| feet(attacker));
                self.shots.stand_at(shot, anchor, around);
            }
            _ => {}
        }
        match shot.target {
            CameraShot::ATTACKER => match part(attacker, &[Part::Head, Part::Whole]) {
                Some(anchor) => self.shots.look_at(shot, Some(anchor), around),
                // The original mixes the two up here.
                None => self.shots.stand_at(shot, feet(attacker), around),
            },
            CameraShot::TARGET => {
                let anchor = part(target, heads).or_else(|| feet(target)).or_else(|| feet(attacker));
                self.shots.look_at(shot, anchor, around);
            }
            _ => {}
        }
    }

    /// How the camera shows the shot now.
    fn stage(&mut self, talk: &Talk<'_>, set: &Set<'_>, goes_on: bool) -> Option<Staged> {
        let link = self.shot?;
        let shot = &set.forms.get(link)?.data;
        let moves = goes_on && self.is_ready(set.forms) && shot.flags & CameraShot::FOLLOWS_POSITION != 0;
        if moves {
            self.film_time = self.time - self.shot_start;
        }
        let recorded = self.film.and_then(|film| set.around.recorded(film, self.film_time));
        let staged = match recorded.filter(|_| moves) {
            Some(recorded) => self.shots.update(set.shots, shot, &recorded, set.around, None, talk.seconds),
            None => self.shots.still(shot, recorded.as_ref(), set.around),
        };
        let angles = staged.angles + Vec3::new(self.turn.y, 0.0, self.turn.x);
        Some(Staged { angles, is_event: self.event.is_some(), ..staged })
    }

    /// The camera turns back after the player has turned it.
    fn turn_back(&mut self, settings: &DialogueSettings, seconds: f32) {
        if self.turning_back != 0.0 {
            self.turning_back = (self.turning_back - seconds).clamp(0.0, settings.turn_back_time);
            self.turn *= 1.0 - (1.0 - self.turning_back / settings.turn_back_time);
        }
    }

    /// The player walks with the keys. Gives what the camera does.
    pub fn walk(&mut self, settings: &DialogueSettings, talk: &Talk<'_>) -> Option<Cue> {
        if !self.is_player_free {
            return None;
        }
        self.has_input = true;
        self.input_time += talk.seconds;
        if self.input_time > settings.walk_time {
            return Some(Cue::Stop { resumes: false });
        }
        self.lets_go(settings, talk)
    }

    /// The player walks with a stick. Gives what the camera does.
    pub fn walk_with_stick(&mut self, settings: &DialogueSettings, talk: &Talk<'_>, stick: Vec2) -> Option<Cue> {
        if !self.is_player_free {
            return None;
        }
        self.has_input = true;
        if stick.abs().max_element() > settings.stick_walks {
            self.input_time += talk.seconds;
            if self.input_time > settings.walk_time {
                return Some(Cue::Stop { resumes: false });
            }
        }
        None
    }

    /// The player looks around with a stick. Gives what the camera does.
    pub fn look_with_stick(&mut self, settings: &DialogueSettings, talk: &Talk<'_>) -> Option<Cue> {
        if !self.is_player_free {
            return None;
        }
        self.has_input = true;
        self.turning_back = settings.turn_back_time;
        let most = Vec2::splat(settings.most_turn.to_radians());
        if self.turn.abs().cmpgt(most).any() {
            self.turn = self.turn.clamp(-most, most);
            self.input_time += talk.seconds;
            if self.input_time > settings.stick_time {
                return Some(Cue::Stop { resumes: false });
            }
        }
        None
    }

    /// The player moves the mouse by so many points. Gives what the camera does.
    pub fn move_mouse(&mut self, settings: &DialogueSettings, talk: &Talk<'_>, way: [i32; 2]) -> Option<Cue> {
        if !self.is_player_free {
            return None;
        }
        if way.iter().any(|way| way.unsigned_abs() as f32 > settings.mouse_lets_go) {
            return Some(Cue::Stop { resumes: true });
        }
        self.lets_go(settings, talk)
    }

    /// Whether the player has gone or looked too far away.
    fn lets_go(&self, settings: &DialogueSettings, talk: &Talk<'_>) -> Option<Cue> {
        if (self.start - talk.player_position).length_squared() > settings.most_way * settings.most_way {
            return Some(Cue::Stop { resumes: false });
        }
        let has_turned = self.turn.abs().max_element() > settings.most_turn.to_radians();
        has_turned.then_some(Cue::Stop { resumes: !self.has_input })
    }
}
