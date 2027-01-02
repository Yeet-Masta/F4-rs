//! An answer while somebody says it.

use f4_core::settings::settings;
use f4_forms::{
    Form, FormId, Forms, Link,
    answer::{Answer, Response},
    scene::Scene,
};
use f4_world::ReferenceKey;

use super::{
    Date, Memory,
    flags::{self, STARTS_SCENE_AT_END},
};

settings! {
    /// How long a response lasts, and what happens when in it.
    pub struct VoiceSettings {
        /// Seconds for each letter of a response without a sound.
        seconds_per_letter: f32 = Game("fAIDefaultSpeechMult", 0.05),
        /// Seconds before the lips move.
        delay: f32 = Game("fSpeechDelay", 0.1),
        /// How much of a response has to be over before one can interrupt it, from 0 to 1. Responses can have their
        /// own percentage.
        interruptible_after: f32 = Game("fDialogueDefaultInterruptPercent", 0.08),
        /// The part of a response that is left when its subtitle is shown at the latest, from 0 to 1.
        subtitle_at: f32 = Game("fDialoguePaddedAudioSubtitlePercent", 0.3),
        /// Seconds before the end at which a scene starts. The game calls it a percentage.
        scene_before_end: f32 = Game("fAIPercentSpokenRunStartSceneEnd", 0.5),
        /// Seconds before the end at which the answer counts as said. The game calls it a percentage.
        result_before_end: f32 = Game("fAIPercentSpokenRunEndResult", 0.3),
    }
}

/// What a response sounds like.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Voice {
    /// How long its sound is, in seconds, if it has one.
    pub sound: Option<f32>,
    /// How long the lips move, in seconds, if there is a file for them.
    pub lips: Option<f32>,
}

impl VoiceSettings {
    /// How long a response lasts, in seconds.
    ///
    /// Without a file for the lips, the original does not even look at the sound.
    pub fn length(&self, voice: Voice, response: &Response) -> f32 {
        let by_text = response.text.len() as f32 * self.seconds_per_letter;
        match voice.lips {
            None => by_text,
            Some(lips) if lips > 0.0 => self.delay + lips,
            Some(_) => self.delay + voice.sound.filter(|&sound| sound != 0.0).unwrap_or(by_text),
        }
    }
}

/// What an answer brings about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// Scripts are told, also the one that belongs to the answer, and the quest gets to a stage.
    Result {
        /// The answer.
        answer: Link<Answer>,
        /// Whether it begins or ends.
        moment: Moment,
        /// The stage, if there is one.
        stage: Option<u16>,
    },
    /// A scene starts, and the speaker leaves the one that they are in.
    StartScene {
        /// The scene.
        scene: Link<Scene>,
        /// The phase in which it begins.
        phase: u32,
        /// The number in the quest of the scene that the speaker gets.
        alias: Option<u32>,
    },
}

/// A point of an answer that scripts are told about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// It begins.
    Begin,
    /// It ends.
    End,
}

/// What happens with a [`Line`] as time goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    /// The subtitle has to be shown now, if it is not there yet.
    ShowSubtitle,
    /// The answer has this effect.
    Effect(Effect),
    /// The scene that the speaker is in ends, unless the answer belongs to it.
    EndScene,
    /// The response is over. The next one can be [said](Line::say), if there is one.
    ResponseIsOver,
}

/// An answer while somebody says it.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The answer.
    pub answer: Link<Answer>,
    /// Who says it.
    pub speaker: Option<ReferenceKey>,
    /// The place of the response that is said now.
    response: usize,
    /// How long that response lasts, in seconds.
    length: f32,
    /// How much of it is left, in seconds. 0 if nothing is said.
    left: f32,
    shows_subtitle: bool,
    started_scene: bool,
    is_finished: bool,
}

impl Line {
    /// An answer of which nothing is said yet.
    pub fn new(answer: Link<Answer>, speaker: Option<ReferenceKey>) -> Self {
        Self {
            answer,
            speaker,
            response: 0,
            length: 0.0,
            left: 0.0,
            shows_subtitle: false,
            started_scene: false,
            is_finished: false,
        }
    }

    /// What is said, one after the other. It can be that of another answer.
    pub fn responses<'a>(&self, forms: &'a Forms) -> &'a [Response] {
        let mut answer = self.answer;
        // The original never ends if answers lead back to each other.
        let mut seen = Vec::new();
        while let Some(form) = forms.get(answer) {
            match form.data.same_as.filter(|next| forms.get(*next).is_some() && !seen.contains(next)) {
                Some(next) => {
                    seen.push(answer);
                    answer = next;
                }
                None => return &form.data.responses,
            }
        }
        &[]
    }

    /// The response that is said now.
    pub fn response<'a>(&self, forms: &'a Forms) -> Option<&'a Response> {
        self.responses(forms).get(self.response)
    }

    /// Whether there is nothing behind the response that is said now.
    pub fn is_last(&self, forms: &Forms) -> bool {
        self.response + 1 >= self.responses(forms).len()
    }

    /// Whether the lips move.
    pub fn moves_lips(&self, forms: &Forms) -> bool {
        forms.get(self.answer).is_some_and(|form| form.data.flags & flags::HAS_NO_LIPS == 0)
    }

    /// Whether the name of the player has to be said before the responses.
    pub fn begins_with_name(&self, forms: &Forms) -> bool {
        forms.get(self.answer).is_some_and(|form| form.data.flags & flags::BEGINS_WITH_NAME != 0)
    }

    /// What happens when somebody begins to say it.
    pub fn begin(&self, forms: &Forms) -> Vec<Effect> {
        let mut effects = self.results(forms, Moment::Begin);
        effects.extend(self.scene(forms, Moment::Begin));
        effects
    }

    /// Begins with the current response, which lasts for some seconds.
    pub fn say(&mut self, seconds: f32) {
        (self.length, self.left) = (seconds, seconds);
        (self.started_scene, self.is_finished) = (false, false);
    }

    /// How much of the current response is over, from 0 to 1. The last one decides over what comes after the line.
    pub fn part_done(&self) -> f32 {
        if self.length > 0.0 { 1.0 - self.left / self.length } else { 1.0 }
    }

    /// Whether the player can interrupt the current response.
    pub fn is_interruptible(&self, forms: &Forms, settings: &VoiceSettings) -> bool {
        const PERCENT: f32 = 0.01;

        let own = self.response(forms).map(|response| response.percentage).filter(|&percentage| percentage != 0);
        let after = own.map_or(settings.interruptible_after, |percentage| f32::from(percentage) * PERCENT);
        let is_late_enough = self.left > 0.0 && self.left < self.length - self.length * after;
        is_late_enough && (own.is_some() || self.is_last(forms))
    }

    /// Lets time go on while a response is said, and tells what happens in it.
    pub fn advance(
        &mut self,
        forms: &Forms,
        memory: &mut Memory,
        settings: &VoiceSettings,
        seconds: f32,
        now: Date,
    ) -> Vec<Progress> {
        let mut progress = Vec::new();
        self.left -= seconds;
        if !self.shows_subtitle && self.left <= settings.subtitle_at * self.length {
            self.shows_subtitle = true;
            progress.push(Progress::ShowSubtitle);
        }
        let is_last = self.is_last(forms);
        if is_last && !self.started_scene && self.left < settings.scene_before_end {
            self.started_scene = true;
            progress.extend(self.scene(forms, Moment::End).map(Progress::Effect));
        }
        if is_last && !self.is_finished && self.left < settings.result_before_end {
            self.is_finished = true;
            progress.extend(self.finish(forms, memory, now).into_iter().map(Progress::Effect));
            if forms.get(self.answer).is_some_and(|form| form.data.flags & flags::ENDS_SCENE != 0) {
                progress.push(Progress::EndScene);
            }
        }
        if self.left <= 0.0 {
            (self.length, self.left) = (0.0, 0.0);
            self.response += 1;
            self.shows_subtitle = false;
            progress.push(Progress::ResponseIsOver);
        }
        progress
    }

    /// Ends it before its time. What its end brings about still happens, unless it already did.
    pub fn interrupt(&mut self, forms: &Forms, memory: &mut Memory, now: Date) -> Vec<Effect> {
        let mut effects = Vec::new();
        if !self.is_finished {
            self.is_finished = true;
            effects = self.finish(forms, memory, now);
        }
        if !self.started_scene {
            self.started_scene = true;
            effects.extend(self.scene(forms, Moment::End));
        }
        effects
    }

    fn finish(&self, forms: &Forms, memory: &mut Memory, now: Date) -> Vec<Effect> {
        memory.finish(forms, self.answer, now);
        self.results(forms, Moment::End)
    }

    /// What scripts are told about the answer, and about the one whose responses it has.
    fn results(&self, forms: &Forms, moment: Moment) -> Vec<Effect> {
        let result = |form: &Form<Answer>| {
            let [begin, end] = form.data.quest_stages;
            let stage = if moment == Moment::Begin { begin } else { end };
            let stage = Some(stage).filter(|&stage| stage != Answer::NO_STAGE);
            Effect::Result { answer: Link::new(form.id), moment, stage }
        };
        let Some(own) = forms.get(self.answer) else { return Vec::new() };
        let other = own.data.same_as.and_then(|other| forms.get(other));
        [Some(own), other].into_iter().flatten().map(result).collect()
    }

    /// The scene that starts when the answer begins or ends.
    fn scene(&self, forms: &Forms, moment: Moment) -> Option<Effect> {
        let answer = &forms.get(self.answer)?.data;
        let starts_at = if answer.flags & STARTS_SCENE_AT_END == 0 { Moment::Begin } else { Moment::End };
        let scene = answer.scene.filter(|_| starts_at == moment)?;
        Some(Effect::StartScene { scene, phase: answer.scene_phase, alias: answer.forced_alias })
    }
}

/// The file with the sound of a response.
#[derive(Clone, Debug, PartialEq)]
pub struct VoiceFile {
    /// The answer whose plugin the folder is named after.
    pub answer: FormId,
    /// The name of the file, without its ending.
    pub name: String,
}

impl VoiceFile {
    /// The file for a response of an answer. It belongs to the other answer if the two have the same responses.
    ///
    /// Only the next one is looked at, also if that has the responses of a third one.
    pub fn new(forms: &Forms, answer: Link<Answer>, response: &Response) -> Option<Self> {
        /// The highest bits of a number in a small plugin, and the bits that are its own.
        const SMALL: u32 = 0xfe;
        const OWN_IN_SMALL: u32 = 0xfff;
        const OWN: u32 = 0xff_ffff;

        let own = forms.get(answer)?;
        let form = own.data.same_as.and_then(|other| forms.get(other)).unwrap_or(own);
        let id = form.id.0;
        let number = response.number;
        let name = match &form.data.file_name {
            _ if number == 0 => "New Response".to_owned(),
            Some(name) => format!("{name}_{number}"),
            None => {
                let own_bits = if id >> 24 == SMALL { OWN_IN_SMALL } else { OWN };
                format!("{:08X}_{number}", id & own_bits)
            }
        };
        Some(Self { answer: form.id, name })
    }

    /// Where the file is, for somebody with a voice, by the editor's name of its type.
    pub fn path(&self, plugin: &str, voice_type: &str) -> String {
        format!("Data\\Sound\\Voice\\{plugin}\\{voice_type}\\{}.wav", self.name)
    }
}
