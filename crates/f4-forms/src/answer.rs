//! What is said about a topic.

use f4_formats::plugin::Tag;

use crate::{
    FormType, Forms, Link,
    camera::CameraPath,
    condition::Conditions,
    dialogue::Topic,
    global::Global,
    idle::Idle,
    keyword::Keyword,
    keyword::KeywordKind,
    person::Person,
    record::Field,
    scene::Scene,
    sound::{Sound, SoundOutput},
};

/// Something that can be said about a [`Topic`], or a group of such.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// The topic that it belongs to.
    pub topic: Option<Link<Topic>>,
    /// Where its record puts it in [`Topic::answers`].
    pub place: Place,
    /// Bits such as [`HAS_OUTPUT`](Self::HAS_OUTPUT).
    pub flags: u16,
    /// A number for the time after which it can be said again, or 0.
    pub reset_time: u16,
    /// A variable for that time.
    pub reset_global: Option<Link<Global>>,
    /// Another one, whose responses are said instead.
    pub same_as: Option<Link<Answer>>,
    /// When it can be said.
    pub conditions: Conditions,
    /// How important its subtitles are.
    pub subtitle_priority: u8,
    /// What is said, one after the other.
    pub responses: Vec<Response>,
    /// Who says it, by their number in the quest.
    pub forced_alias: Option<u32>,
    /// Who says it.
    pub speaker: Option<Link<Person>>,
    /// How hard it is to persuade somebody with it, or 0.
    pub challenge: u32,
    /// How near somebody must be to be greeted with it, or 0.
    pub greet_distance: u32,
    /// The scene that it starts.
    pub scene: Option<Link<Scene>>,
    /// The part of that scene.
    pub scene_phase: u32,
    /// The group that it is in.
    pub group: Option<Link<Answer>>,
    /// What the player chooses to say it. Without one, that of the [group](Self::group) counts.
    pub prompt: Option<String>,
    /// The start of the names of its sound files, if they are not named after its number.
    pub file_name: Option<String>,
    /// How it sounds. This only counts with the flag [`HAS_OUTPUT`](Self::HAS_OUTPUT).
    pub output: Option<Link<SoundOutput>>,
    /// The stages that the quest gets when it begins and when it ends, or [`NO_STAGE`](Self::NO_STAGE).
    pub quest_stages: [u16; 2],
}

/// Where a record puts an [`Answer`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Place {
    /// Behind all others.
    #[default]
    Last,
    /// Before all others.
    First,
    /// Behind this one, or before all others if the topic does not have it.
    After(Link<Answer>),
}

/// Something that is said without a break.
#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    /// The text.
    pub text: String,
    /// Its number, by which its sound file is named.
    pub number: u8,
    /// A percentage. The original calls it that of interrupting.
    pub percentage: u16,
    /// Whether the face shows a feeling.
    pub shows_emotion: bool,
    /// The kind of face.
    pub face: Option<Link<Keyword>>,
    /// A sound to play with it.
    pub sound: Option<Link<Sound>>,
    /// What the speaker does.
    pub speaker_idle: Option<Link<Idle>>,
    /// What the listener does.
    pub listener_idle: Option<Link<Idle>>,
    /// How the camera moves.
    pub camera_path: Option<Link<CameraPath>>,
    /// Whom the camera looks at, by their number in the quest.
    pub camera_target: Option<u32>,
    /// Where the camera is, by a number in the quest.
    pub camera_location: Option<u32>,
    /// Whether it stops when the scene ends.
    pub stops_with_scene: bool,
}

impl Answer {
    /// The flag of answers that have an [`output`](Self::output).
    pub const HAS_OUTPUT: u16 = 0x2000;
    /// The flag of answers of which one is chosen by chance.
    const IS_RANDOM: u16 = 0x2;
    /// The flag of answers that only the player can ask for.
    const NEEDS_ACTIVATION: u16 = 0x8;
    /// The flag of the last one of those that are chosen by chance.
    const IS_LAST_RANDOM: u16 = 0x20;
    /// The flag of groups whose answers keep their own time.
    const KEEPS_TIMES: u16 = 0x100;
    /// The flag of groups of which one answer is chosen by chance.
    const IS_CHOSEN_BY_CHANCE: u16 = 0x200;

    /// The number for no stage.
    pub const NO_STAGE: u16 = u16::MAX;

    /// The flag of records for groups.
    pub(crate) const IS_GROUP: u32 = 0x40;
}

impl Answer {
    /// Takes what an answer has from its group.
    pub(crate) fn take_from(&mut self, group: &Self) {
        if group.flags & Self::KEEPS_TIMES == 0 {
            // The original makes hours of it, and then the same number again. That can make it one less.
            self.reset_time = (f32::from(group.reset_time) * (1.0 / 65535.0) * 65535.0) as u16;
            self.reset_global = group.reset_global;
        }
        if group.flags & Self::IS_CHOSEN_BY_CHANCE != 0 {
            self.flags = self.flags & !Self::IS_LAST_RANDOM | Self::IS_RANDOM;
        }
        self.flags |= group.flags & Self::NEEDS_ACTIVATION;
    }
}

impl Default for Answer {
    fn default() -> Self {
        Self {
            topic: None,
            place: Place::Last,
            flags: 0,
            reset_time: 0,
            reset_global: None,
            same_as: None,
            conditions: Conditions::default(),
            subtitle_priority: 1,
            responses: Vec::new(),
            forced_alias: None,
            speaker: None,
            challenge: 0,
            greet_distance: 0,
            scene: None,
            scene_phase: 0,
            group: None,
            prompt: None,
            file_name: None,
            output: None,
            quest_stages: [Self::NO_STAGE; 2],
        }
    }
}

impl Response {
    fn read(field: &mut Field<'_>) -> Self {
        let face = if field.version >= 0x56 {
            let (number, face) = field.number_and_form();
            face.link().filter(|_| number != u32::MAX)
        } else {
            let _: Option<[u32; 2]> = field.number();
            None
        };
        if field.version < 0x77 {
            let _: Option<u32> = field.number();
        }
        let mut response = Self {
            text: String::new(),
            number: field.number().unwrap_or(0),
            percentage: 0,
            shows_emotion: false,
            face,
            sound: field.link(),
            speaker_idle: None,
            listener_idle: None,
            camera_path: None,
            camera_target: None,
            camera_location: None,
            stops_with_scene: false,
        };
        response.shows_emotion = field.number::<u8>().unwrap_or(0) != 0;
        field.set(&mut response.percentage);
        if field.version >= 0x74 {
            response.camera_target = alias(field);
            response.camera_location = alias(field);
        }
        response
    }
}

/// Reads a number of somebody or something in a quest.
fn alias(field: &mut Field<'_>) -> Option<u32> {
    field.number().filter(|&alias| alias != u32::MAX)
}

impl FormType for Answer {
    const TAG: Tag = Tag(*b"INFO");

    /// The original forgets the flag, but not what it stands for.
    fn again(&self) -> Self {
        Self { topic: self.topic, output: self.output, ..Self::default() }
    }

    fn read(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"PNAM" => self.place = field.link().map_or(Place::First, Place::After),
            b"ENAM" => {
                field.set(&mut self.flags);
                field.set(&mut self.reset_time);
            }
            b"MODQ" => self.reset_global = field.link(),
            b"DNAM" => self.same_as = field.link(),
            b"CTDA" | b"CIS1" | b"CIS2" => self.conditions.read(field),
            b"INAM" => self.subtitle_priority = field.number::<u32>().unwrap_or(0) as u8,
            b"TRDA" => self.responses.push(Response::read(field)),
            b"ALFA" => self.forced_alias = alias(field),
            b"ANAM" => self.speaker = field.link(),
            b"INCC" => self.challenge = field.number().unwrap_or(0),
            b"GREE" => self.greet_distance = field.number().unwrap_or(0),
            b"TSCE" => {
                self.scene = field.link();
                if self.scene.is_none() {
                    self.scene_phase = 0;
                }
            }
            b"INTV" => self.scene_phase = field.number().unwrap_or(0),
            b"GNAM" => self.group = field.link(),
            b"RNAM" => self.prompt = Some(field.translated()),
            b"IOVR" => self.file_name = Some(field.text()).filter(|name| !name.is_empty()).or(self.file_name.take()),
            b"ONAM" => {
                self.output = field.link();
                self.flags &= !Self::HAS_OUTPUT;
                if self.output.is_some() {
                    self.flags |= Self::HAS_OUTPUT;
                }
            }
            b"TIQS" => self.quest_stages.iter_mut().for_each(|stage| field.set(stage)),
            // Notes for the editor.
            b"NAM0" | b"NAM2" | b"NAM3" | b"NAM4" | b"NAM9" => field.skip(),
            _ => {
                if let Some(response) = self.responses.last_mut() {
                    response.read_more(field);
                }
            }
        }
    }

    fn finish(&mut self, record_flags: u32) {
        self.flags &= !0x4000;
        if record_flags & Self::IS_GROUP == 0 {
            if self.flags & 0x200 != 0 {
                self.subtitle_priority = 3;
            }
        } else if self.reset_global.is_none() && self.reset_time == 0 {
            self.flags |= 0x100;
        }
    }

    fn link(&mut self, forms: &Forms) {
        if self.output.is_some_and(|output| !forms.has(output)) {
            self.flags &= !Self::HAS_OUTPUT;
            self.output = None;
        }
        if self.scene.is_some_and(|scene| !forms.has(scene)) {
            self.scene = None;
            self.scene_phase = 0;
        }
        let quest = self.topic.and_then(|topic| forms.get(topic)).and_then(|topic| topic.data.quest);
        let quest = quest.and_then(|quest| forms.get(quest));
        let is_alias =
            |&alias: &u32| quest.is_some_and(|quest| quest.data.aliases.iter().any(|other| other.number == alias));
        for response in &mut self.responses {
            forms.link_sound(&mut response.sound);
            forms.link_label(&mut response.face, KeywordKind::AnimFaceArchetype);
            response.camera_target = response.camera_target.filter(is_alias);
            response.camera_location = response.camera_location.filter(is_alias);
            if response.percentage > 100 {
                response.percentage = 0;
            }
        }
    }
}

impl Response {
    /// Reads one of the fields behind the first one.
    fn read_more(&mut self, field: &mut Field<'_>) {
        match &field.tag.0 {
            b"NAM1" => self.text = field.speech(),
            b"SNAM" => self.speaker_idle = field.link(),
            b"LNAM" => self.listener_idle = field.link(),
            b"SRAF" => self.camera_path = field.link(),
            b"TNAM" => self.percentage = field.number().unwrap_or(0),
            b"WZMD" => {
                field.skip();
                self.stops_with_scene = true;
            }
            _ => {}
        }
    }
}
