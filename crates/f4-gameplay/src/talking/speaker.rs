//! Somebody's voice, with what it says and what waits to be said.

use std::collections::VecDeque;

use f4_forms::{
    Link,
    answer::{Answer, Response},
    dialogue::Topic,
    keyword::Keyword,
    sound::SoundOutput,
};
use f4_formats::plugin::Tag;
use f4_world::ReferenceKey;

use super::{Cue, Gesture, Lips, Performer, Playing, Stage};
use crate::dialogue::{Effect, Line, Moment, Occasion};

/// How long the eyes stay on the listener if a response is a sound, in seconds.
const EYES_HOLD_FOR_SOUND: f32 = 3.5;

/// Something that a speaker wants to say once they are done with what they say now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waiting {
    /// What it is.
    pub what: What,
    /// To whom it is said.
    pub listener: Option<ReferenceKey>,
}

/// What somebody wants to say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// Something about a topic.
    Topic {
        /// The topic.
        topic: Link<Topic>,
        /// The answer that was chosen when it began to wait. Without one, it is chosen when it is said.
        answer: Option<Link<Answer>>,
    },
    /// Anything for an occasion, which the player is meant to hear.
    On(Occasion),
}

/// What comes next for a voice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    /// Nothing, until the response is over.
    #[default]
    None,
    /// The response is over.
    GoOn,
    /// The response of somebody who talks with the player is over.
    GoOnWithPlayer,
    /// A sound was asked for, and the response begins once it is there.
    Begin,
}

/// An order of a package or a script to say something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Order {
    /// There is none.
    #[default]
    None,
    /// It was given, and the voice has not begun yet.
    Given,
    /// It is being followed.
    Followed,
}

/// Somebody who can say something.
///
/// The times of a line are those of its sounds. A response begins when its sound is there, which can take some frames.
#[derive(Clone, Debug, PartialEq)]
pub struct Speaker {
    line: Option<Line>,
    waiting: VecDeque<Waiting>,
    /// What the last line was about. Actions of a scene know by it that they are over, as it stays until the scene ends.
    topic: Option<Link<Topic>>,
    step: Step,
    /// How many seconds of the response are left. Below 0, none is said.
    left: f32,
    /// How many seconds the response has.
    length: f32,
    /// Whether nothing is heard in the place of a voice.
    is_sound_over: bool,
    /// Whether nothing is said.
    is_line_over: bool,
    /// Whether a response was given to the voice, and is not over.
    is_given: bool,
    /// Whether it was told that the line is over.
    told_end: bool,
    /// Whether the line has started its scene.
    started_scene: bool,
    /// Whether the voice was made to fade.
    is_fading: bool,
    /// Whether the speaker talks with the player.
    is_with_player: bool,
    /// Whether it takes a while until they can say hello again.
    is_small_talk: bool,
    /// Seconds until they can say hello again.
    until_hello: f32,
    order: Order,
    /// The kind of face of the last response.
    face: Option<Link<Keyword>>,
    animated: Animated,
    /// Seconds until they try again to move while they talk, if they do.
    until_gesture: Option<f32>,
    gesture_tries: u16,
}

/// What an animation does that was recorded with the voice.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Animated {
    /// Whether it still has to say when the voice begins.
    is_awaited: bool,
    /// How long it has been awaited, in seconds, if it has.
    awaited: Option<f32>,
    /// Whether it speaks the line.
    speaks: bool,
    /// Whether it could not be played.
    has_failed: bool,
}

impl Default for Speaker {
    fn default() -> Self {
        Self {
            line: None,
            waiting: VecDeque::new(),
            topic: None,
            step: Step::None,
            left: -1.0,
            length: 0.0,
            is_sound_over: true,
            is_line_over: true,
            is_given: false,
            told_end: false,
            started_scene: false,
            is_fading: false,
            is_with_player: false,
            is_small_talk: false,
            until_hello: 0.0,
            order: Order::None,
            face: None,
            animated: Animated::default(),
            until_gesture: None,
            gesture_tries: 0,
        }
    }
}

/// An occasion that the game knows, by its four letters.
const fn known(letters: [u8; 4]) -> Occasion {
    Occasion::Known(Tag(letters))
}

/// Somebody is ready to trade.
const TRADES: Occasion = known(*b"TRAD");
/// Somebody becomes impatient, and what they say has no subtitles.
const IMPATIENT: [Occasion; 4] = [known(*b"IMPT"), known(*b"IMNG"), known(*b"IMNU"), known(*b"IMQU")];

impl Speaker {
    /// What is being said.
    pub fn line(&self) -> Option<&Line> {
        self.line.as_ref()
    }

    /// What the speaker said last, which a scene waits for.
    pub fn topic(&self) -> Option<Link<Topic>> {
        self.topic
    }

    /// Forgets what was said last.
    pub fn forget_topic(&mut self) {
        self.topic = None;
    }

    /// Whether something is being said.
    pub fn is_talking(&self) -> bool {
        !(self.is_line_over && self.is_sound_over && self.left <= 0.0)
    }

    /// Whether a response was given to the voice. It may still wait for its sound.
    pub fn is_given(&self) -> bool {
        self.is_given
    }

    /// Whether the speaker follows an order of a package or a script to say something.
    pub fn has_order(&self) -> bool {
        self.order != Order::None
    }

    /// Whether the speaker can say hello again.
    pub fn can_say_hello(&self) -> bool {
        self.until_hello <= 0.0
    }

    /// Notes that what comes next is small talk, after which it takes a while until they can say hello again.
    pub fn make_small_talk(&mut self) {
        self.is_small_talk = true;
    }

    /// Notes whether the speaker talks with the player.
    pub fn set_with_player(&mut self, is_with_player: bool) {
        self.is_with_player = is_with_player;
    }

    /// How much of the response is over, in percent, or 0 if nothing is said.
    pub fn percent_done(&self) -> f32 {
        if self.length > 0.0 && self.left > 0.0 && self.left < self.length {
            (self.length - self.left) / self.length * 100.0
        } else {
            0.0
        }
    }

    /// Whether the player can interrupt the current response.
    ///
    /// Without a percentage of its own, only the last one of a line can be interrupted. What the player has already
    /// heard can always be.
    pub fn is_interruptible<P>(&self, stage: &Stage<'_, P>) -> bool {
        const PERCENT: f32 = 0.01;

        let line = self.line.as_ref();
        let response = line.and_then(|line| line.response(stage.forms));
        let own = response.map(|response| response.percentage).filter(|&percentage| percentage != 0);
        let after = own.map_or(stage.settings.interruptible_after, |percentage| f32::from(percentage) * PERCENT);
        let is_late_enough = self.left > 0.0 && self.left < self.length - self.length * after;
        line.is_some_and(|line| line.can_be_skipped)
            || is_late_enough && (own.is_some() || line.is_some_and(|line| line.is_last(stage.forms)))
    }

    /// Begins with an answer, and tells whether that was possible. Without one there is nothing to say.
    ///
    /// Whoever already talks goes on with that, which counts as possible as well. `is_order` is for packages and
    /// scripts, which can ask with [`has_order`](Self::has_order) whether it is done.
    pub fn say<P: Performer>(
        &mut self,
        stage: &mut Stage<'_, P>,
        answer: Option<Link<Answer>>,
        speaker: Option<ReferenceKey>,
        is_order: bool,
    ) -> bool {
        self.started_scene = false;
        let line = answer.map(|answer| Line {
            can_be_skipped: stage.memory.is_heard(answer),
            ..Line::new(answer, speaker)
        });
        if !stage.body.is_near {
            return self.skip(stage, line);
        }
        if self.animated.is_awaited {
            return true;
        }
        if is_order {
            self.order = Order::Given;
        }
        if !Self::can_begin(stage) || self.is_talking() {
            return true;
        }
        if line.is_none() {
            if is_order {
                self.order = Order::None;
                self.forget_line();
            } else {
                self.step = Step::GoOn;
            }
            return false;
        }
        self.line = line;
        self.perform(stage);
        true
    }

    /// Does what a line of somebody who is far away brings about, without saying it.
    fn skip<P: Performer>(&mut self, stage: &mut Stage<'_, P>, line: Option<Line>) -> bool {
        let is_possible = line.is_some();
        if let Some(line) = line.filter(|line| line.response(stage.forms).is_some()) {
            self.topic = stage.forms.get(line.answer).and_then(|answer| answer.data.topic);
            let begin = line.begin(stage.forms);
            stage.tell(begin);
            stage.tell_end(&line);
            stage.tell(line.scene(stage.forms, Moment::End));
        }
        self.step = Step::GoOn;
        self.take_step(stage, true);
        is_possible
    }

    /// Lets something be said once the speaker is done with what they say now. If they say nothing, it is given back.
    pub fn say_later(&mut self, waiting: Waiting) -> Option<Waiting> {
        if !self.is_talking() {
            return Some(waiting);
        }
        self.waiting.push_back(waiting);
        None
    }

    /// Lets a frame go by. Gives something that has waited, for which the caller has to choose the answer and
    /// [say](Self::say) it now.
    pub fn update<P: Performer>(&mut self, stage: &mut Stage<'_, P>) -> Option<Waiting> {
        self.let_time_pass(stage, false);
        self.take_step(stage, true);
        if self.is_given {
            return self.go_on(stage);
        }
        if self.is_talking() { None } else { self.waiting.pop_front() }
    }

    /// Whether nothing is being loaded that the speaker waits for.
    fn can_begin<P: Performer>(stage: &Stage<'_, P>) -> bool {
        let waits_for_sound = stage.performer.sound().is_some_and(|sound| sound.is_there && !sound.is_ready);
        stage.performer.lips() != Lips::Loading && !waits_for_sound
    }

    /// Goes on with the next response, or with one whose lips are there by now.
    fn go_on<P: Performer>(&mut self, stage: &mut Stage<'_, P>) -> Option<Waiting> {
        if !stage.body.is_near {
            self.step = Step::GoOn;
            self.take_step(stage, true);
            return None;
        }
        if self.animated.is_awaited || !Self::can_begin(stage) || self.is_talking() {
            return None;
        }
        let has_response =
            self.line.as_ref().is_some_and(|line| !line.is_cut_short && line.response(stage.forms).is_some());
        if !has_response && stage.performer.lips() == Lips::None {
            return self.waiting.pop_front();
        }
        if self.line.is_some() {
            self.perform(stage);
        } else {
            self.step = Step::GoOn;
        }
        None
    }

    /// Gives the current response to the voice.
    fn perform<P: Performer>(&mut self, stage: &mut Stage<'_, P>) {
        let forms = stage.forms;
        let Some(line) = &self.line else { return };
        let Some(response) = line.response(forms) else { return };
        if response.sound.is_some() {
            self.play_sound(stage, response);
        } else if self.is_sound_over {
            self.topic = forms.get(line.answer).and_then(|answer| answer.data.topic);
            let output = line.output(forms);
            self.speak(stage, response, output, false);
            self.is_given = true;
            if stage.performer.lips() != Lips::Loading {
                stage.performer.cue(Cue::HoldEyes(stage.settings.eyes_hold));
                self.is_line_over = false;
                self.follow_order();
            }
        }
    }

    fn follow_order(&mut self) {
        if self.order == Order::Given {
            self.order = Order::Followed;
        }
    }

    /// Plays the sound that a response has in the place of a voice.
    fn play_sound<P: Performer>(&mut self, stage: &mut Stage<'_, P>, response: &Response) {
        let moves_lips = self.line.as_ref().is_some_and(|line| line.moves_lips(stage.forms));
        if moves_lips && !matches!(stage.performer.lips(), Lips::Loading | Lips::Ready) {
            self.load_lips(stage, true);
            self.is_given = true;
        }
        if moves_lips && stage.performer.lips() == Lips::Loading {
            return;
        }
        self.is_sound_over = false;
        stage.performer.cue(Cue::HoldEyes(EYES_HOLD_FOR_SOUND));
        stage.performer.cue(Cue::StopIdle { also_of_place: true });
        if let Some(sound) = response.sound {
            stage.performer.cue(Cue::PlaySound(sound));
        }
        self.move_with(stage, Some(response));
        if stage.performer.lips() != Lips::None {
            stage.performer.cue(Cue::MoveLips);
        }
        self.is_given = true;
        self.step = Step::Begin;
        self.follow_order();
    }

    /// Loads the file for the lips, for which the speaker can wait unless it is the player.
    fn load_lips<P: Performer>(&self, stage: &mut Stage<'_, P>, can_wait: bool) {
        let file = self.line.as_ref().filter(|_| stage.body.has_voice).and_then(|line| line.file(stage.forms));
        if let Some(file) = file {
            let is_later = can_wait && stage.settings.loads_lips_later && !stage.body.is_player;
            stage.performer.cue(Cue::LoadLips { file, is_later });
        }
    }

    /// Lets the voice begin with a response, or the animation that was recorded with it.
    fn speak<P: Performer>(
        &mut self,
        stage: &mut Stage<'_, P>,
        response: &Response,
        output: Option<Link<SoundOutput>>,
        is_from_animation: bool,
    ) {
        stage.performer.cue(Cue::HideSubtitle);
        self.is_fading = false;
        if !is_from_animation && !self.animated.has_failed {
            if self.line.as_ref().is_some_and(|line| line.place == Some(0)) {
                self.gesture_tries = 0;
            }
            if self.move_with(stage, Some(response)) {
                self.animated.is_awaited = true;
                return;
            }
        }
        self.told_end = false;
        (self.left, self.length) = (-1.0, -1.0);
        if self.face != response.face {
            self.face = response.face;
            if response.face.is_none() {
                stage.performer.cue(Cue::ChangeFace(None));
            }
        }
        if stage.body.is_eating {
            stage.performer.cue(Cue::StopIdle { also_of_place: true });
        }
        if self.is_unheard(stage, output) {
            self.stop(stage, false);
            return;
        }
        if !stage.body.has_model || !stage.body.has_voice || !stage.body.has_head {
            return;
        }
        if stage.performer.lips() != Lips::Loading && !stage.body.is_simple {
            let moves_lips = self.line.as_ref().is_some_and(|line| line.moves_lips(stage.forms));
            if moves_lips && stage.performer.lips() != Lips::Failed {
                // An animation does not wait for the lips.
                self.load_lips(stage, !is_from_animation);
            }
            match stage.performer.lips() {
                Lips::Failed => stage.performer.cue(Cue::ForgetLips),
                Lips::Loading => return,
                Lips::None | Lips::Ready => {}
            }
        }
        let Some(file) = self.line.as_ref().and_then(|line| line.file(stage.forms)) else { return };
        let has_lips = stage.performer.lips() == Lips::Ready;
        stage.performer.cue(Cue::PlayVoice { file, output, is_late: !has_lips });
        if has_lips {
            self.length = stage.settings.delay;
            stage.performer.cue(Cue::MoveLips);
        }
        self.step = Step::Begin;
        if let Some(face) = response.face {
            stage.performer.cue(Cue::Express(face));
        }
    }

    /// Whether a response is not worth saying, as nobody would hear it. Scenes that cannot be interrupted go on.
    fn is_unheard<P: Performer>(&self, stage: &Stage<'_, P>, output: Option<Link<SoundOutput>>) -> bool {
        let is_impossible = !stage.body.has_voice || !stage.body.has_head;
        !stage.around.is_silent
            && stage.body.scene.is_none_or(|scene| scene.is_interruptible)
            && (is_impossible || !self.is_with_player && !stage.performer.is_in_earshot(output))
    }

    /// Moves while talking, and tells whether an animation speaks the response itself.
    fn move_with<P: Performer>(&mut self, stage: &mut Stage<'_, P>, response: Option<&Response>) -> bool {
        self.animated.speaks = false;
        if stage.body.is_busy {
            return false;
        }
        stage.performer.cue(Cue::ChooseIdle);
        if let Some(idle) = response.and_then(|response| response.speaker_idle) {
            stage.performer.gesture(Gesture::Of(idle));
            // The original does this also if the voice begins at once. Nothing else can be said until then.
            self.animated.is_awaited |= !self.is_talking();
            return false;
        }
        let file = self.line.as_ref().filter(|_| response.is_some()).and_then(|line| line.file(stage.forms));
        let Some(file) = file.filter(|_| stage.body.has_recorded_gestures && stage.body.has_voice) else {
            return false;
        };
        if stage.body.is_in_power_armor {
            stage.performer.gesture(Gesture::InPowerArmor);
            return false;
        }
        self.animated.speaks = stage.performer.gesture(Gesture::Recorded(file));
        if !self.animated.speaks {
            if stage.performer.chooses_idle() && !stage.body.is_in_flavor {
                stage.performer.gesture(Gesture::Any);
            }
            let can_try = i32::from(self.gesture_tries) <= stage.settings.gesture_tries;
            self.until_gesture = can_try.then_some(stage.settings.gesture_again);
            self.animated.has_failed = true;
        }
        self.animated.speaks
    }

    /// Lets the voice begin, as the animation says so that was recorded with it.
    pub fn start_voice<P: Performer>(&mut self, stage: &mut Stage<'_, P>) {
        if self.left <= 0.0 && self.line.as_ref().is_some_and(|line| line.response(stage.forms).is_some()) {
            stage.performer.cue(Cue::StopSound);
            self.speak_without_animation(stage);
        }
        self.animated.has_failed = false;
        self.animated.is_awaited = false;
    }

    /// Lets time go by for somebody whose body moves, and no longer waits for an animation that does not say when the
    /// voice begins.
    pub fn wait_for_voice<P: Performer>(&mut self, stage: &mut Stage<'_, P>) {
        /// How long an animation has for it, in seconds.
        const PATIENCE: f32 = 2.0;

        if !self.animated.is_awaited {
            return;
        }
        let awaited = self.animated.awaited.unwrap_or(0.0) + stage.around.seconds;
        self.animated.awaited = Some(awaited);
        if awaited >= PATIENCE && !self.is_talking() {
            self.speak_without_animation(stage);
            self.animated.is_awaited = false;
            self.animated.awaited = None;
        }
    }

    fn speak_without_animation<P: Performer>(&mut self, stage: &mut Stage<'_, P>) {
        let forms = stage.forms;
        if let Some(line) = &self.line
            && let Some(response) = line.response(forms)
        {
            let output = line.output(forms);
            self.speak(stage, response, output, true);
        }
    }

    /// Lets the time of a response go by, and does what has to happen before it is over.
    fn let_time_pass<P: Performer>(&mut self, stage: &mut Stage<'_, P>, is_forced: bool) {
        let seconds = stage.around.seconds;
        if !self.is_line_over && self.left == -1.0 && self.step != Step::Begin {
            self.is_line_over = true;
            return;
        }
        let sound = stage.performer.sound();
        let is_heard = sound.is_none_or(|sound| !sound.is_there || sound.is_playing);
        let goes_on = !self.is_sound_over && stage.performer.chooses_idle()
            || self.left != -1.0 && self.left != 0.0 && is_heard
            || is_forced;
        if goes_on {
            self.left -= seconds;
            self.show_late_subtitle(stage);
            self.try_to_move(stage);
            self.tell_before_end(stage);
            if self.left <= 0.0 || is_forced {
                self.end_response(stage);
            }
        }
        self.until_hello -= seconds;
    }

    fn show_late_subtitle<P: Performer>(&mut self, stage: &mut Stage<'_, P>) {
        let is_late = self.left <= stage.settings.subtitle_at * self.length;
        if is_late && self.line.as_ref().is_some_and(|line| !line.shows_subtitle) {
            self.show_subtitle(stage);
        }
    }

    fn show_subtitle<P: Performer>(&mut self, stage: &mut Stage<'_, P>) {
        /// Subtitles that are shown to everybody.
        const IMPORTANT: u8 = 3;

        let occasion = self.occasion(stage);
        let Some(line) = &mut self.line else { return };
        line.shows_subtitle = true;
        if let Some(answer) = stage.forms.get(line.answer)
            && !occasion.is_some_and(|occasion| IMPATIENT.contains(&occasion))
        {
            let is_important = answer.data.subtitle_priority == IMPORTANT;
            stage.performer.cue(Cue::ShowSubtitle { is_important });
        }
    }

    /// Tries again to move, if the animation that was recorded with the voice could not be played.
    fn try_to_move<P: Performer>(&mut self, stage: &mut Stage<'_, P>) {
        let moves_lips = self.line.as_ref().is_some_and(|line| line.moves_lips(stage.forms));
        let Some(until) = self.until_gesture.as_mut().filter(|_| !stage.body.is_player && moves_lips) else { return };
        *until -= stage.around.seconds;
        if *until <= 0.0 && !self.animated.speaks && stage.performer.chooses_idle() && !stage.body.is_in_flavor {
            self.move_with(stage, None);
            self.gesture_tries += 1;
        }
    }

    /// Starts the scene of a line, and tells that it is over, shortly before that.
    fn tell_before_end<P: Performer>(&mut self, stage: &mut Stage<'_, P>) {
        let Some(line) = self.line.as_ref().filter(|line| !line.has_next(stage.forms)) else { return };
        if !self.started_scene && self.left < stage.settings.scene_before_end {
            self.started_scene = true;
            stage.tell(line.scene(stage.forms, Moment::End));
        }
        let settings = stage.settings;
        let before_end =
            if self.animated.speaks { settings.animated_result_before_end } else { settings.result_before_end };
        if !self.told_end && self.left < before_end {
            self.told_end = true;
            stage.tell_end(line);
            let starts = stage.forms.get(line.answer).and_then(|answer| answer.data.scene);
            if stage.body.scene.is_some_and(|scene| starts != Some(scene.scene)) && line.ends_scene(stage.forms) {
                stage.performer.cue(Cue::EndScene);
                if let Some(line) = &mut self.line {
                    line.is_cut_short = true;
                }
            }
            stage.performer.cue(Cue::FinishInScene);
        }
    }

    fn end_response<P: Performer>(&mut self, stage: &mut Stage<'_, P>) {
        stage.performer.cue(Cue::HideSubtitle);
        self.is_fading = false;
        if let Some(line) = &mut self.line
            && line.response(stage.forms).is_some_and(|response| response.sound.is_some())
        {
            line.is_cut_short = true;
        }
        stage.performer.cue(Cue::LeaveSound);
        (self.left, self.length) = (0.0, 0.0);
        self.step = if self.is_with_player { Step::GoOnWithPlayer } else { Step::GoOn };
        self.told_end = false;
        self.started_scene = false;
        self.is_sound_over = true;
    }

    /// Does what comes after a response, or before it. `ends_action` is whether an action of a scene ends with it.
    fn take_step<P: Performer>(&mut self, stage: &mut Stage<'_, P>, ends_action: bool) {
        let sound = stage.performer.sound();
        match self.step {
            Step::GoOn => {
                let _ = ends_action;
                self.finish_response(stage);
            }
            Step::GoOnWithPlayer => self.finish_with_player(stage),
            Step::Begin => self.begin_response(stage, sound),
            Step::None => {}
        }
    }

    fn finish_response<P: Performer>(&mut self, stage: &mut Stage<'_, P>) {
        self.step = Step::None;
        (self.is_sound_over, self.is_line_over) = (true, true);
        self.animated.speaks = false;
        self.is_given = false;
        if stage.body.is_player {
            stage.performer.cue(Cue::PlayerHasSpoken);
        }
        if self.line.is_some() && self.occasion(stage) == Some(TRADES) {
            stage.performer.cue(Cue::OpenBarter);
        }
        if let Some(line) = &mut self.line {
            line.go_on(stage.forms);
            if line.response(stage.forms).is_some() {
                stage.performer.cue(Cue::HideSubtitle);
                stage.performer.cue(Cue::ForgetLips);
                self.go_on(stage);
                return;
            }
        }
        if !stage.around.is_menu_open && stage.body.scene.is_some_and(|scene| scene.is_paused) {
            stage.performer.cue(Cue::CalmScene);
            self.waiting.clear();
        }
        stage.performer.cue(Cue::LetGo { ends_dialogue: true });
        self.finish_line(stage);
        stage.performer.cue(Cue::HideSubtitle);
        stage.performer.cue(Cue::ForgetLips);
        self.left = -1.0;
    }

    fn finish_with_player<P: Performer>(&mut self, stage: &mut Stage<'_, P>) {
        self.step = Step::None;
        self.animated.speaks = false;
        let mut goes_on = false;
        if let Some(line) = &mut self.line {
            line.go_on(stage.forms);
            goes_on = !line.is_cut_short && line.response(stage.forms).is_some();
            if !goes_on {
                self.finish_line(stage);
            }
        }
        (self.is_sound_over, self.is_line_over) = (true, true);
        if stage.body.is_player {
            stage.performer.cue(Cue::PlayerHasSpoken);
        }
        stage.performer.cue(Cue::ForgetLips);
        stage.performer.cue(Cue::HideSubtitle);
        self.left = -1.0;
        if stage.body.scene.is_none() {
            self.topic = None;
        }
        if goes_on {
            self.go_on(stage);
        }
    }

    /// Forgets a line that was said to its end.
    fn finish_line<P>(&mut self, stage: &Stage<'_, P>) {
        self.forget_line();
        if self.is_small_talk {
            self.until_hello = stage.settings.hello_again;
            self.is_small_talk = false;
        }
        self.order = Order::None;
        if stage.body.scene.is_none() {
            self.topic = None;
        }
    }

    fn forget_line(&mut self) {
        self.line = None;
        self.is_given = false;
        self.until_gesture = None;
        self.gesture_tries = 0;
    }

    /// Begins with a response as soon as its sound is there, which says how long it lasts.
    fn begin_response<P: Performer>(&mut self, stage: &mut Stage<'_, P>, sound: Option<Playing>) {
        const SECONDS: f32 = 0.001;
        /// How many letters a response without a sound has at least.
        const MIN_LETTERS: usize = 20;

        let Some(sound) = sound else { return };
        let is_heard = !stage.around.is_silent && sound.is_there;
        if is_heard && (!sound.is_ready || self.left != -1.0) {
            return;
        }
        let forms = stage.forms;
        if is_heard {
            self.left = sound.milliseconds as f32 * SECONDS;
            if self.length > 0.0 {
                self.left += self.length;
            }
        }
        if let Some(line) = &self.line {
            stage.tell(line.begin(forms));
        }
        let response = self.line.as_ref().and_then(|line| line.response(forms));
        let letters = response.map_or(0, |response| response.text.len());
        if sound.milliseconds == 0 {
            self.left = letters.max(MIN_LETTERS) as f32 * stage.settings.seconds_per_letter;
        }
        self.length = self.left;
        self.step = Step::None;
        if !self.is_given {
            return;
        }
        stage.performer.cue(Cue::CalmFace(0.0));
        if !self.animated.speaks && response.is_some() {
            self.move_with(stage, response);
        }
        let padded = stage.settings.padded_length;
        let by_text = letters as f32 * stage.settings.seconds_per_letter * padded;
        let can_wait = stage.body.is_player && self.length > padded && by_text <= self.length;
        if response.is_some() && !can_wait {
            self.show_subtitle(stage);
        }
    }

    /// Ends what is said at once. What its end brings about still happens.
    ///
    /// If it is not forced, nothing happens to somebody who does not talk.
    pub fn stop<P: Performer>(&mut self, stage: &mut Stage<'_, P>, is_forced: bool) {
        let is_there = stage.performer.sound().is_some_and(|sound| sound.is_there);
        if is_there || self.left > 0.0 || is_forced {
            self.break_off(stage, is_forced);
        }
        stage.performer.cue(Cue::ForgetLips);
        self.animated.has_failed = false;
        (self.is_sound_over, self.is_line_over) = (true, true);
        (self.told_end, self.started_scene) = (false, false);
        (self.left, self.length) = (-1.0, 0.0);
    }

    fn break_off<P: Performer>(&mut self, stage: &mut Stage<'_, P>, is_forced: bool) {
        /// Seconds after which the face has forgotten what it felt.
        const CALM: f32 = 0.75;

        self.order = Order::None;
        stage.performer.cue(Cue::StopSound);
        self.is_given = false;
        stage.performer.cue(Cue::ForgetLips);
        if self.is_with_player {
            stage.performer.cue(Cue::HideSubtitle);
        }
        if let Some(line) = self.line.as_mut().filter(|_| !stage.around.is_loading) {
            if !self.told_end {
                stage.tell_end(line);
            }
            stage.tell(line.scene(stage.forms, Moment::End));
            line.go_on(stage.forms);
        }
        if self.is_with_player {
            if self.line.take().is_some() {
                stage.performer.cue(Cue::FinishInScene);
            }
        } else {
            if self.line.as_ref().is_none_or(|line| line.response(stage.forms).is_none()) {
                stage.performer.cue(Cue::FinishInScene);
                stage.performer.cue(Cue::LetGo { ends_dialogue: false });
                self.forget_line();
            }
            stage.performer.cue(if is_forced { Cue::HideAllSubtitles } else { Cue::HideSubtitle });
        }
        if stage.body.has_model {
            stage.performer.cue(Cue::CalmFace(CALM));
        }
    }

    /// Lets the voice become more quiet and end, as the player interrupts it. The rest of the line is left out.
    pub fn fade<P: Performer>(&mut self, stage: &mut Stage<'_, P>) {
        const SECONDS: f32 = 0.001;

        let is_there = stage.performer.sound().is_some_and(|sound| sound.is_playing || sound.is_paused);
        if !is_there && !stage.around.is_silent {
            return;
        }
        stage.performer.cue(Cue::StopIdle { also_of_place: false });
        stage.performer.cue(Cue::ForgetLips);
        let milliseconds = stage.settings.fade_out;
        stage.performer.cue(Cue::FadeSound(milliseconds as u16));
        self.left = self.left.min(milliseconds as f32 * SECONDS);
        self.is_fading = true;
        if let Some(line) = self.line.as_mut().filter(|line| line.is_last(stage.forms)) {
            line.place = None;
            stage.performer.cue(Cue::FinishInScene);
        }
    }

    fn occasion<P>(&self, stage: &Stage<'_, P>) -> Option<Occasion> {
        let answer = stage.forms.get(self.line.as_ref()?.answer)?;
        Some(Occasion::Known(stage.forms.get(answer.data.topic?)?.data.occasion))
    }
}

impl<P: Performer> Stage<'_, P> {
    fn tell(&mut self, effects: impl IntoIterator<Item = Effect>) {
        effects.into_iter().for_each(|effect| self.performer.cue(Cue::Effect(effect)));
    }

    fn tell_end(&mut self, line: &Line) {
        let effects = line.end(self.forms, self.memory, self.around.now);
        self.tell(effects);
    }
}
