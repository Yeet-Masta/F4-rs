//! Talking itself: how long somebody says something, what happens when in it, and what ends it.
//!
//! A [`Speaker`] is somebody's voice. It gets a line with [`say`](Speaker::say), goes on with it in each frame with
//! [`update`](Speaker::update), and can be told to [stop](Speaker::stop). Which line that is, is up to
//! [`dialogue`](crate::dialogue).
//!
//! Nothing here makes a sound, moves a face or shows a subtitle. What should happen comes out as [`Cue`]s, and the
//! [`Performer`] that gets them says how far sound and lips are.

mod speaker;
#[cfg(test)]
mod tests;

use f4_core::settings::settings;
use f4_forms::{
    Forms, Link,
    answer::Answer,
    idle::Idle,
    keyword::Keyword,
    scene::Scene,
    sound::{Sound, SoundOutput},
};

use crate::dialogue::{Date, Effect, Memory, VoiceFile};

pub use self::speaker::{Reason, Speaker, Waiting, What};

settings! {
    /// How long a response lasts, and what happens when in it.
    pub struct TalkSettings {
        /// Seconds for each letter of a response without a sound.
        seconds_per_letter: f32 = Game("fAIDefaultSpeechMult", 0.05),
        /// Seconds before the lips move, which make the response longer.
        delay: f32 = Game("fSpeechDelay", 0.1),
        /// Whether lips are loaded while the game goes on.
        loads_lips_later: bool = Ini("bBackgroundLoadLipFiles:BackgroundLoad", true),
        /// How much of a response has to be over before one can interrupt it, from 0 to 1. Responses can have their
        /// own percentage.
        interruptible_after: f32 = Game("fDialogueDefaultInterruptPercent", 0.08),
        /// The part of a response that is left when its subtitle is shown at the latest, from 0 to 1.
        subtitle_at: f32 = Game("fDialoguePaddedAudioSubtitlePercent", 0.3),
        /// A response of the player has to last longer than this, in seconds, for its subtitle to come later than
        /// the sound. It also has to last this many times as long as its text would.
        padded_length: f32 = Game("fDialoguePaddedAudioLengthMin", 2.5),
        /// Seconds before the end at which a scene starts. The game calls it a percentage.
        scene_before_end: f32 = Game("fAIPercentSpokenRunStartSceneEnd", 0.5),
        /// Seconds before the end at which the answer counts as said. The game calls it a percentage.
        result_before_end: f32 = Game("fAIPercentSpokenRunEndResult", 0.3),
        /// The same for lines that an animation speaks.
        animated_result_before_end: f32 = Game("fAIPercentPCapSpokenRunEndResult", 0.3),
        /// How long the sound takes to fade if somebody is interrupted, in milliseconds.
        fade_out: i32 = Game("iAIVoicefileFadeOut", 1000),
        /// How long the eyes stay on the listener when a response begins, in seconds.
        eyes_hold: f32 = Game("fEyeHoldTimeDuringSpeaking", 3.5),
        /// Seconds until somebody tries again to move while they talk.
        gesture_again: f32 = Game("fTryTalkAnimationTimer", 3.0),
        /// How often they try that in a line, beyond the first time.
        gesture_tries: i32 = Game("iTryTalkAnimationAmount", 5),
        /// Seconds after which somebody can say hello again.
        hello_again: f32 = Game("fAIHelloTimer", 5.0),
        /// How long a speaker waits after the player has persuaded somebody, in seconds.
        success_pause: f32 = Game("fAISpeechChallengeRewardDelay", 1.0),
    }
}

/// The file that moves the lips to a sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lips {
    /// None was asked for.
    #[default]
    None,
    /// It is being loaded.
    Loading,
    /// It is there.
    Ready,
    /// There is no such file, or it cannot be read.
    Failed,
}

/// How far the sound of a voice is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Playing {
    /// Whether the sound is still there. It is not once it was heard to its end, or if there is no such file.
    pub is_there: bool,
    /// Whether it is loaded.
    pub is_ready: bool,
    /// Whether it can be heard now.
    pub is_playing: bool,
    /// Whether it is paused.
    pub is_paused: bool,
    /// How long all of it is, in milliseconds, or 0 if that is not known.
    pub milliseconds: u32,
}

/// What somebody does with their body while they talk.
#[derive(Clone, Debug, PartialEq)]
pub enum Gesture {
    /// What the response asks for.
    Of(Link<Idle>),
    /// The animation that was recorded with the voice. It speaks the line itself, and has to call
    /// [`Speaker::start_voice`] when the voice begins.
    Recorded(VoiceFile),
    /// Anything that fits talking.
    Any,
    /// Anything that one can do in power armor.
    InPowerArmor,
}

/// Something that the rest of the game has to do for a speaker.
#[derive(Clone, Debug, PartialEq)]
pub enum Cue {
    /// The line has this effect.
    Effect(Effect),
    /// The scene that the speaker is in ends, as the line belongs to it or wants that.
    EndScene,
    /// What the speaker says in their scene is over. See
    /// [`Company::finish_speech`](crate::scenes::Company::finish_speech).
    FinishInScene,
    /// What the player says from a holotape is over, if they play one.
    FinishTape,
    /// The player no longer listens or speaks, so that the scene can go on if talking has paused it.
    CalmScene,
    /// The subtitle of the current response is shown.
    ShowSubtitle {
        /// Whether it is so important that it is shown to everybody.
        is_important: bool,
    },
    /// The speaker's subtitle goes away.
    HideSubtitle,
    /// All subtitles go away.
    HideAllSubtitles,
    /// The file for the lips is loaded.
    LoadLips {
        /// The file, whose name ends in `.lip`.
        file: VoiceFile,
        /// Whether the game goes on in the meantime. The player's own is always there at once.
        is_later: bool,
    },
    /// The lips, and the rest of the face, follow the sound.
    MoveLips,
    /// The lips no longer follow any sound.
    ForgetLips,
    /// A voice is heard.
    PlayVoice {
        /// The file.
        file: VoiceFile,
        /// How it sounds, or nothing for what the speaker has, or what is usual.
        output: Option<Link<SoundOutput>>,
        /// Whether it waits for a moment, as no lips have to move to it.
        is_late: bool,
    },
    /// A sound is heard in the place of a voice.
    PlaySound(Link<Sound>),
    /// The sound ends at once.
    StopSound,
    /// The sound becomes more quiet, and ends after so many milliseconds.
    FadeSound(u16),
    /// The speaker is done with the sound, which may go on to its end.
    LeaveSound,
    /// The face is of this kind from now on, or of none.
    ChangeFace(Option<Link<Keyword>>),
    /// The face shows this kind's feeling.
    Express(Link<Keyword>),
    /// The face forgets what it felt, over so many seconds.
    CalmFace(f32),
    /// The eyes stay on the listener for so many seconds.
    HoldEyes(f32),
    /// The speaker ends what they do with their body.
    StopIdle {
        /// Whether that holds for what belongs to the place where they are, too.
        also_of_place: bool,
    },
    /// The speaker can choose something new to do with their body.
    ChooseIdle,
    /// The speaker and the one they talk to no longer look at each other, and both can greet others again.
    LetGo {
        /// Whether the speaker no longer looks at anybody as in a dialogue, too.
        ends_dialogue: bool,
    },
    /// Whoever the player talks to stops, and stays near, as a scene begins with what the player says.
    KeepListener,
    /// The player did all that was left to say, so that a companion can do what they were told.
    PlayerHasSpoken,
    /// The menu for trading opens.
    OpenBarter,
    /// The player has persuaded somebody, gets experience for it, and is told so. See
    /// [`Persuading::take_reward`](crate::scenes::Persuading::take_reward).
    Persuaded,
}

/// Brings a speaker on the stage.
pub trait Performer {
    /// Does something, or notes it for later. Only loading and playing have to show at once in the answers below.
    fn cue(&mut self, cue: Cue);

    /// Chooses the answer for something that has waited until now.
    fn choose(&mut self, waiting: &Waiting) -> Option<Link<Answer>>;

    /// Begins to move, and tells whether that was possible.
    fn gesture(&mut self, gesture: Gesture) -> bool;

    /// How far the file for the lips is.
    fn lips(&self) -> Lips;

    /// How far the last sound is, unless the speaker was done with it.
    fn sound(&self) -> Option<Playing>;

    /// Whether the speaker can choose something new to do with their body, as after [`Cue::ChooseIdle`].
    fn chooses_idle(&self) -> bool;

    /// Whether the player's ears are near enough for a voice that sounds like this.
    fn is_in_earshot(&self, output: Option<Link<SoundOutput>>) -> bool;
}

/// What talking has to know about a speaker in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// Whether it is the player.
    pub is_player: bool,
    /// Whether it is the player, who has persuaded somebody and got nothing for it yet. See
    /// [`Persuading::has_reward`](crate::scenes::Persuading::has_reward).
    pub has_persuaded: bool,
    /// Whether it is the player who gives a command to a companion.
    pub gives_command: bool,
    /// Whether the speaker is among those who are near, and do everything as one sees it. Others say nothing, but what
    /// comes of it happens at once.
    pub is_near: bool,
    /// Whether the model is there.
    pub has_model: bool,
    /// Whether the head is still on.
    pub has_head: bool,
    /// Whether the speaker has a voice, for which there are files.
    pub has_voice: bool,
    /// Whether the speaker has a face without lips that could follow a file.
    pub is_simple: bool,
    /// Whether the speaker is eating.
    pub is_eating: bool,
    /// Whether the speaker wears power armor.
    pub is_in_power_armor: bool,
    /// Whether an animation of their package keeps them from others.
    pub is_busy: bool,
    /// Whether there are animations that were recorded with voices, for somebody like this.
    pub has_recorded_gestures: bool,
    /// Whether the speaker does something that belongs to where they are, and that talking should not end.
    pub is_in_flavor: bool,
    /// The scene that the speaker is in.
    pub scene: Option<InScene>,
}

/// The scene that a speaker is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InScene {
    /// The scene.
    pub scene: Link<Scene>,
    /// Whether it can be interrupted. What is said in others goes on also if nobody can hear it.
    pub is_interruptible: bool,
    /// Whether it is paused.
    pub is_paused: bool,
}

/// What the whole game knows in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Around {
    /// The seconds of this frame.
    pub seconds: f32,
    /// The date.
    pub now: Date,
    /// Whether nothing can be heard at all, as there is no system for sounds. Then the text says how long lines last.
    pub is_silent: bool,
    /// Whether the menu for talking with the player is open.
    pub is_menu_open: bool,
    /// Whether a save is being loaded. What ends then has no effects.
    pub is_loading: bool,
}

/// Where somebody speaks.
#[derive(Debug)]
pub struct Stage<'a, P> {
    /// What the plugins say.
    pub forms: &'a Forms,
    /// What was said so far.
    pub memory: &'a mut Memory,
    /// How long it all takes.
    pub settings: &'a TalkSettings,
    /// What the whole game knows.
    pub around: Around,
    /// What is known of the speaker.
    pub body: Body,
    /// Who does what has to be done.
    pub performer: &'a mut P,
}
