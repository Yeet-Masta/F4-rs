//! What somebody says, or is about to say.

use f4_forms::FormId;

use crate::fields::{Text, fields, kinds};

fields! {
    /// A line with its answers, as it was chosen.
    pub struct ChosenLine {
        /// What is said, one after the other.
        pub responses: Vec<Response>,
        /// Which of them is said, or -1.
        pub current: i16,
        /// The line.
        pub info: FormId,
        /// Its topic.
        pub topic: FormId,
        /// Its quest.
        pub quest: FormId,
        /// Who says it.
        pub speaker: FormId,
        /// Whether what is said now ended.
        pub has_ended: bool,
    }

    /// Something that is said.
    pub struct Response {
        /// The text.
        pub text: Text,
        /// The file with the voice.
        pub voice: Text,
        /// Whether the face shows a feeling.
        pub shows_emotion: bool,
        /// The idle of who speaks.
        pub speaker_idle: FormId,
        /// The idle of who listens.
        pub listener_idle: FormId,
        /// A sound in place of the voice.
        pub sound: FormId,
        /// Whether the lips follow the sound.
        pub moves_lips: bool,
        /// How strong the feeling is, in percent.
        pub emotion_strength: u16,
        /// How the face moves.
        pub face: FormId,
        /// Whether it ends with the scene.
        pub ends_with_scene: bool,
    }

    /// Something that somebody is asked to say, and that waits.
    pub struct QueuedTalk {
        /// What it is for, by the numbers of the original.
        pub kind: u32,
        /// The subtype of the topic, by the numbers of the original.
        pub subtype: u32,
        /// The topic.
        pub topic: FormId,
        /// The line.
        pub info: FormId,
        /// To whom it is said.
        pub target: FormId,
    }
}

kinds! {
    /// What somebody is to speak about.
    pub enum TopicChoice: u32 {
        /// A topic.
        Topic(FormId) = 0,
        /// Any topic of a subtype, by the numbers of the original.
        Subtype(u32) = 1,
    }
}
