//! An answer while somebody says it.

use f4_forms::{
    Form, FormId, Forms, Link,
    answer::{Answer, Response},
    scene::Scene,
    sound::SoundOutput,
};
use f4_world::ReferenceKey;

use super::{
    Date, Memory,
    flags::{self, STARTS_SCENE_AT_END},
};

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

/// An answer while somebody says it, response by response. When that happens is up to a
/// [`Speaker`](crate::talking::Speaker).
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The answer.
    pub answer: Link<Answer>,
    /// Who says it.
    pub speaker: Option<ReferenceKey>,
    /// Whether the player can go on before the current response is over.
    pub can_be_skipped: bool,
    /// Whether nothing behind the current response is said.
    pub is_cut_short: bool,
    /// Whether the subtitle of the current response was shown.
    pub shows_subtitle: bool,
    /// The place of the current response. It can be behind the last one, and is nothing after the line was broken off.
    pub(crate) place: Option<usize>,
}

impl Line {
    /// An answer of which nothing is said yet.
    pub fn new(answer: Link<Answer>, speaker: Option<ReferenceKey>) -> Self {
        Self { answer, speaker, can_be_skipped: false, is_cut_short: false, shows_subtitle: false, place: Some(0) }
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
        self.responses(forms).get(self.place?)
    }

    /// Whether the last response is said now.
    pub fn is_last(&self, forms: &Forms) -> bool {
        self.place.is_some_and(|place| place + 1 == self.responses(forms).len())
    }

    /// Whether another response comes after this one.
    pub fn has_next(&self, forms: &Forms) -> bool {
        self.place.is_some_and(|place| place + 1 < self.responses(forms).len())
    }

    /// Goes on to the next response, or behind the last one.
    pub fn go_on(&mut self, forms: &Forms) {
        if self.response(forms).is_some() {
            self.place = self.place.map(|place| place + 1);
        }
    }

    /// Whether the lips move.
    pub fn moves_lips(&self, forms: &Forms) -> bool {
        self.has_flag(forms, flags::HAS_NO_LIPS).is_some_and(|has_none| !has_none)
    }

    /// Whether the name of the player has to be said before the responses.
    pub fn begins_with_name(&self, forms: &Forms) -> bool {
        self.has_flag(forms, flags::BEGINS_WITH_NAME).unwrap_or(false)
    }

    /// Whether the scene that the speaker is in ends with it.
    pub fn ends_scene(&self, forms: &Forms) -> bool {
        self.has_flag(forms, flags::ENDS_SCENE).unwrap_or(false)
    }

    fn has_flag(&self, forms: &Forms, flag: u16) -> Option<bool> {
        Some(forms.get(self.answer)?.data.flags & flag != 0)
    }

    /// How it sounds, if that is not up to the speaker.
    ///
    /// Only the next answer is looked at, also if that has the responses of a third one.
    pub fn output(&self, forms: &Forms) -> Option<Link<SoundOutput>> {
        let output = |answer: &Answer| answer.output.filter(|_| answer.flags & Answer::HAS_OUTPUT != 0);
        let own = &forms.get(self.answer)?.data;
        output(own).or_else(|| output(&forms.get(own.same_as?)?.data))
    }

    /// The file of the current response.
    pub fn file(&self, forms: &Forms) -> Option<VoiceFile> {
        VoiceFile::new(forms, self.answer, self.response(forms)?)
    }

    /// What happens when somebody begins to say it.
    pub fn begin(&self, forms: &Forms) -> Vec<Effect> {
        let mut effects = self.results(forms, Moment::Begin);
        effects.extend(self.scene(forms, Moment::Begin));
        effects
    }

    /// Notes that it was said, and tells what comes of it.
    pub fn end(&self, forms: &Forms, memory: &mut Memory, now: Date) -> Vec<Effect> {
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
    pub fn scene(&self, forms: &Forms, moment: Moment) -> Option<Effect> {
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
