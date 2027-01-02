//! How people in the world talk with each other and with the player.
//!
//! [`Talks`] keeps what is remembered of everybody who can talk. What it does for them, in the order of a frame:
//!
//! - [`chatter`]: who greets the player in passing, and who says something to nobody in particular.
//! - [`partners`]: who chats with whom, and when they look for somebody again.
//! - [`remarks`]: what people say about something that the player does.
//! - [`greeting`]: how somebody speaks to the player, or is spoken to, and what ends that.
//! - [`with_player`]: somebody who talks with the player, until one of them has enough.
//! - [`parts`]: what follows from it that somebody joins a scene or leaves it.
//! - [`meeting`]: two people who go to each other to talk.
//! - [`steps`]: the steps of packages in which people talk.
//!
//! Which line somebody says is up to whoever has the dialogue of the game, and so are voices, faces, ways and the menu
//! in which the player answers. All of that is asked of [`People`], or given to them as a [`Deed`].

pub mod chatter;
pub mod greeting;
pub mod meeting;
pub mod partners;
pub mod parts;
pub mod remarks;
pub mod steps;
#[cfg(test)]
mod tests;
pub mod with_player;

use std::collections::VecDeque;

use f4_core::{random::Random, settings::settings};
use f4_formats::plugin::Tag;
use f4_forms::{Form, Forms, Link, answer::Answer, dialogue::Topic, package::TopicChoice, quest::Quest, scene::Scene};
use f4_save::actor::Attention;
use f4_world::ReferenceKey;
use glam::Vec3;
use slotmap::SecondaryMap;

use crate::{
    detection::Priority,
    life::{KnockedDown, LifeState},
    packages::rules::{flags::Behavior, kind::Kind},
};

settings! {
    /// How near people have to be to talk, and how long they wait between talks.
    pub struct TalkSettings {
        /// How near the player has to be for a greeting whose line does not say it, in game units.
        greeting_distance: f32 = Game("fAIMinGreetingDistance", 150.0),
        /// How near the player has to be for people to say something to nobody in particular, in game units.
        chatter_distance: f32 = Game("fAIIdleChatterDistance", 1000.0),
        /// Seconds from one such line to the next, whoever says it.
        between_chatter: f32 = Game("fTimeBetweenIdleChatter", 4.0),
        /// Seconds until somebody greets the player again.
        between_greetings: f32 = Game("fAIGreetingTimer", 20.0),
        /// Seconds until somebody who was sent to speak to the player tries it again.
        between_forced_greetings: f32 = Game("fAIForceGreetingTimer", 3.0),
        /// How near the player has to be for two others to chat, in game units.
        chat_distance: f32 = Game("fDistancetoPlayerforConversations", 3000.0),
        /// How near two people have to be to begin a chat, in game units.
        partner_distance: f32 = Game("fAISocialRadiusToTriggerConversation", 900.0),
        /// The same indoors.
        partner_distance_indoors: f32 = Game("fAISocialRadiusToTriggerConversationInterior", 500.0),
        /// The least number of seconds until somebody looks for a partner again.
        least_search_time: f32 = Game("fAISocialTimerForConversationsMin", 5.0),
        /// The greatest number of seconds until then.
        most_search_time: f32 = Game("fAISocialTimerForConversationsMax", 30.0),
        /// Seconds until somebody chats again with whom they have chatted.
        same_partner_time: f32 = Game("fAItalktosameNPCtimer", 120.0),
        /// Seconds from one remark about the player to the next.
        between_remarks: f32 = Game("fCommentOnPlayerActionsTimer", 10.0),
        /// How near the player has to be for people to start back, in game units.
        flinch_distance: f32 = Game("fTriggerAvoidPlayerDistance", 400.0),
        /// Seconds for which somebody who talks with the player minds them.
        minds_player: f32 = Game("fAIInDialogueModewithPlayerTimer", 30.0),
        /// Seconds until somebody becomes impatient because the player does not answer.
        patience: f32 = Game("fAICommentWaitingForPlayerInput", 10.0),
        /// How near people go to each other to talk, in game units, if their package does not say it.
        talk_distance: f32 = Game("fAIDialogueDistance", 170.0),
        /// Seconds for which two people wait for a scene between them to begin.
        scene_wait: f32 = Game("fAISocialTimerToWaitForEvent", 20.0),
        /// How much farther than their place people go for a talk, in game units.
        extra_distance: f32 = Game("fSandBoxExtraDialogueRange", 384.0),
        /// How near people who meet have to come, in game units.
        meeting_distance: i32 = Game("iAISocialDistanceToTriggerEvent", 90),
        /// The same if they see each other already.
        meeting_distance_in_sight: i32 = Game("iAIMaxSocialDistanceToTriggerEvent", 500),
        /// How far the player can go away from those who talk with them, if the scene does not say it, in game units.
        leave_distance: f32 = Game("fAIInDialogueModeWithPlayerDistance", 250.0),
        /// How near the player has to be to them for the game to slow down, in game units.
        slow_distance: f32 = Game("fAIInDialogueModeSlowDownPlayerDistance", 190.0),
        /// Whether the menu is only hidden if the player goes too far away, and they can come back for a while.
        waits_for_player: bool = Ini("bDialogueDelayMenuExit:Dialogue", true),
        /// For how many seconds the player can come back.
        return_time: f32 = Game("fGameOutofDialogueMenuTimer", 25.0),
        /// The same if the camera for talking is used.
        return_time_in_camera: f32 = Game("fGameOutofDialogueCameraMenuTimer", 0.1),
        /// For how many seconds the player has to look at somebody until the menu comes back, with a weapon in their
        /// hands.
        before_heeding: f32 = Game("fAIDelayShowDialogueMenuonFocus", 1.0),
        /// How near somebody has to be to a dead body to say something about it, in game units.
        corpse_distance: f32 = Game("fDeadReactionDistance", 400.0),
    }
}

/// What people talk about if it is no topic of their own. See [`Topic::occasion`].
pub mod occasions {
    use f4_formats::plugin::Tag;

    /// Somebody meets someone.
    pub const HELLO: Tag = Tag(*b"HELO");
    /// Somebody begins a conversation.
    pub const GREETING: Tag = Tag(*b"GREE");
    /// Somebody has nothing to do.
    pub const IDLE: Tag = Tag(*b"IDLE");
    /// Somebody sees a dead body.
    pub const CORPSE: Tag = Tag(*b"NOTI");
    /// Somebody dies.
    pub const DEATH: Tag = Tag(*b"DETH");
    /// Somebody waits for the player to answer.
    pub const NO_ANSWER: Tag = Tag(*b"WFPI");
    /// Somebody was sent to the player to tell them something.
    pub const SENT_TO_PLAYER: Tag = Tag(*b"PFGT");

    /// The letters of all occasions, in the order of their numbers in the game.
    const LETTERS: &str = "\
        CUST PFGT RUMO FVDL INTI FLAT BRIB ASKG GIFF ASKF STAY RELE
        SHRE FRJT HEAL ASSI ENTE SCEN SHOW AGRE REFU FEXT MREF TRAD
        PRJT ATCK POAT BASH HIT_ FLEE BLED AVTH DETH BLOC TAUT THGR
        ALKL ORFB ORAV ORFL ORTC FLBK RQST BGST CRIL PATT STEA YIEL
        ACYI PICC ASSA MURD ASNC MUNC PICN STFN TRAN TRES WTCR VPSS
        VPSL VPES VPEL ALIL LOIL NOTA NOTC NOTL ALTN ALTC COTN COLO
        LOTN LOTC DFDA SERU REPA TRAV TRAI BAEX REEX RECH RCEX TREX
        OBCO NOTI TITG GBYE HELO SWMW FIWE ZKEY JUMP KNOO DEOB STOF
        LOOB PICT PURS IDAT SCCH PCPS PCSS PCSH IDLE BREA ENBZ EXBZ
        ACAC PIRN OUTB GRNT LWBS IMPT IMNG IMNU IMQU WFPI GREE PADR
        PATR PAFU PAAC PACO PAFI";

    /// The occasion with a number, which saves have for it.
    pub fn by_number(number: u32) -> Option<Tag> {
        let letters = LETTERS.split_whitespace().nth(usize::try_from(number).ok()?)?;
        Some(Tag(letters.as_bytes().try_into().ok()?))
    }

    /// The number of an occasion, if the game knows it.
    pub fn number(occasion: Tag) -> Option<u32> {
        let place = LETTERS.split_whitespace().position(|letters| *letters.as_bytes() == occasion.0)?;
        u32::try_from(place).ok()
    }
}

/// The flags of an answer that matter for greetings.
mod answer_flags {
    /// The player hears it also if the speaker is in a scene.
    pub const INTERRUPTS: u16 = 0x80;
    /// The scene ends in which the speaker is.
    pub const ENDS_SCENE: u16 = 0x40;
    /// The speaker can go on walking meanwhile.
    pub const MAY_WALK: u16 = 0x400;
}

/// The flag of a scene in which the player takes part.
const WITH_PLAYER: u32 = 0x20;

/// Somebody, as far as talking has to know them.
#[derive(Clone, Copy, Debug, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each is a fact of its own")]
pub struct Person {
    /// Where they are.
    pub position: Vec3,
    /// Whether their cell is a room. Nothing if they are in no cell.
    pub is_indoors: Option<bool>,
    /// Whether their model is there.
    pub has_model: bool,
    /// Whether one sees all of them, and they do not fade.
    pub is_visible: bool,
    /// How closely the game looks at what they do.
    pub attention: Attention,
    /// Whether nobody can kill them for good.
    pub is_essential: bool,
    /// Whether they are a ghost, whom nothing hurts.
    pub is_ghost: bool,
    /// Whether they still have their head.
    pub has_head: bool,
    /// Whether they are disabled or deleted.
    pub is_gone: bool,
    /// How much they live.
    pub life: LifeState,
    /// Whether something has knocked them out.
    pub is_knocked_out: bool,
    /// Whether they are able to speak. See [`can_speak`].
    pub can_speak: bool,
    /// Whether nobody hears a greeting or the like from them, as their record says.
    pub is_taciturn: bool,
    /// Whether nobody sees them because of magic.
    pub is_invisible: bool,
    /// Whether they sit or sleep.
    pub rest: Rest,
    /// The furniture that they use.
    pub seat: Option<Seat>,
    /// Whether they ride, or sit in something that moves.
    pub is_mounted: bool,
    /// Whether they swim.
    pub swims: bool,
    /// Whether they walk.
    pub is_moving: bool,
    /// Whether nothing keeps them from walking.
    pub can_move: bool,
    /// Whether nothing keeps them from turning.
    pub can_turn: bool,
    /// Whether they turn their body to whom they look at.
    pub turns_to_target: bool,
    /// Whether they have a weapon in their hands, or are about to.
    pub has_weapon_out: bool,
    /// Whether they are in a fight, also if they only search for somebody.
    pub is_in_combat: bool,
    /// Whether they are in the middle of a fight.
    pub is_fighting: bool,
    /// Whether they run away from somebody.
    pub is_fleeing: bool,
    /// Whether they are where they are not allowed to be.
    pub is_trespassing: bool,
    /// Whether they are a guard.
    pub is_guard: bool,
    /// Whether they are a companion of the player.
    pub is_companion: bool,
    /// Whether they do what the player commands at the moment.
    pub is_in_command_mode: bool,
    /// Whether they belong to somebody who commands them, such as who has summoned them.
    pub has_commander: bool,
    /// Whether one hears them, or sees what they say.
    pub is_talking: bool,
    /// Whether their line is not over.
    pub has_line: bool,
    /// Whether they are not done yet with something that a package or a script has told them to say.
    pub has_order_to_speak: bool,
    /// Whether their voice makes a sound.
    pub has_sound: bool,
    /// Whether the subtitle of their line is shown.
    pub has_subtitle: bool,
    /// The scene that they are in.
    pub scene: Option<InScene>,
    /// The kind of their package for every day.
    pub package: Option<Kind>,
    /// The kind of the one that interrupts it.
    pub interruption: Option<Kind>,
    /// Whether the package that they do now keeps them waiting for a talk.
    pub waits_to_talk: bool,
    /// Whom they look at because of a talk.
    pub faces: Option<ReferenceKey>,
    /// Whether they look at somebody for something that counts more than a greeting.
    pub is_attentive: bool,
    /// Whether their package is about the player.
    pub is_after_player: bool,
    /// What they do not do at the moment, as a package or a command says so.
    pub leaves_out: Behavior,
    /// Whether their race talks with the player. See [`can_be_spoken_to`].
    pub race_speaks: bool,
    /// Whether their race talks in the middle of a fight.
    pub speaks_in_combat: bool,
    /// How long their race waits between lines to nobody in particular, at least and at most.
    pub race_chatter: [f32; 2],
    /// How long they wait themselves, by two actor values.
    pub own_chatter: [f32; 2],
    /// What these two values are for everybody else.
    pub usual_chatter: [f32; 2],
    /// The topic with which they have to begin, if something says so.
    pub opening: Option<Link<Topic>>,
}

impl Person {
    /// The kind of package that they do now.
    pub fn running(&self) -> Option<Kind> {
        self.interruption.or(self.package)
    }

    /// Whether they are alarmed, which guards are who want to arrest somebody.
    fn is_alarmed(&self) -> bool {
        self.package == Some(Kind::Alarm)
    }

    /// Whether their package for every day is of a kind that interrupts others.
    fn has_interrupting_package(&self) -> bool {
        self.package.is_some_and(Kind::is_interruption)
    }
}

/// Whether somebody sits or sleeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rest {
    /// They stand.
    #[default]
    Stands,
    /// They sit.
    Sits,
    /// They sleep.
    Sleeps,
    /// They are about to sit, sleep or stand up.
    Changes,
}

/// Furniture that somebody uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    /// Whether nobody can talk in it.
    pub must_be_left: bool,
    /// Whether they are on their way into it or out of it.
    pub is_changing: bool,
    /// Whether it is a workbench.
    pub is_workbench: bool,
}

/// A scene that somebody is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InScene {
    /// Which one.
    pub scene: Link<Scene>,
    /// Whether it waits for something.
    pub is_paused: bool,
    /// Whether it is a chat between two people, which quests begin if somebody [asks](partners::Chats::request) for it.
    pub is_chat: bool,
}

/// Whether somebody is able to speak, by what they do with their body.
///
/// Those who lie on the ground can.
pub fn can_speak(is_paralyzed: bool, knocked: KnockedDown, life: LifeState) -> bool {
    let is_up = matches!(knocked, KnockedDown::No | KnockedDown::Down);
    !is_paralyzed && !life.is_dead() && is_up && life != LifeState::Unconscious
}

/// Whether the player can speak to somebody, by what their race does. A script can have said otherwise about themselves,
/// which [`Extra::CanTalkToPlayer`](f4_save::extra::Extra::CanTalkToPlayer) keeps.
pub fn can_be_spoken_to(own: Option<bool>, race_speaks: bool) -> bool {
    own.unwrap_or(race_speaks)
}

/// Something that somebody does because of a talk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// They look at somebody because of a talk.
    Face(ReferenceKey),
    /// They no longer do. If it is slow, they keep to them for a moment.
    LookAway {
        /// Whether they do so slowly.
        slowly: bool,
    },
    /// They end what they say, as if they had never begun.
    StopTalking,
    /// They say something on an occasion to somebody, at once or when their line of now is over.
    SaySoon {
        /// The occasion.
        occasion: Tag,
        /// To whom.
        listener: ReferenceKey,
    },
    /// They get up from their furniture.
    GetUp,
    /// They stop walking.
    StandStill,
    /// They turn to somebody and go after them, without leading them anywhere.
    TurnAfterPlayer,
    /// It is remembered that the player has heard from them.
    HaveSpoken,
    /// Something outside of their scene happens to them, so that it may wait or end: they greet the player, or the
    /// player speaks to them.
    DisturbScene {
        /// Whether that is over.
        is_over: bool,
    },
    /// They start back from something that the player does.
    Flinch(remarks::PlayerAction),
    /// They look for another package.
    LookForPackage,
    /// They look for another package as soon as it is their turn.
    LookForPackageSoon,
    /// Their package is looked at anew, as if the time for that was over.
    RecheckPackage,
    /// No scene holds them to their package any more, unless a save is being loaded.
    StopKeepingPackage,
    /// Their package for every day counts as their own again, and not as one from a scene.
    ReleasePackage,
    /// They no longer look at whom they look if there is nothing better.
    ForgetUsualTarget,
    /// The scene that the player can come back to is forgotten.
    ForgetKeptScene,
    /// Scripts are told that the player talks with them.
    TellTalkWithPlayer,
    /// Something that they do disturbs the scene that they have just joined.
    DisturbNewScene {
        /// Which scene.
        scene: Link<Scene>,
        /// What they do.
        by: parts::Outside,
    },
    /// Their face goes back to how it was before the scene.
    RestFace,
    /// They leave their fight.
    LeaveCombat,
    /// Their line that waits for the one of now to end is forgotten.
    ForgetWaitingLines,
    /// Magic that changes them ends, such as being invisible.
    EndAlteredStates,
    /// Who they ride stops.
    HaltMount,
    /// They no longer sprint.
    StopSprinting,
    /// What they cast is interrupted.
    InterruptCasting,
    /// They give themselves up to the guard who speaks to them.
    Yield,
    /// They are done with a package that interrupted them, and go on with what they did before.
    EndInterruption,
    /// They drop a package that interrupted them, whatever comes next.
    DropInterruption,
    /// They go on with the package from before a meeting.
    ResumePackage,
    /// They say an answer, as a package has told them.
    SayByOrder {
        /// Which one.
        answer: Link<Answer>,
        /// Whether its subtitle is shown in any case.
        shows_subtitle: bool,
    },
    /// Nobody hears them, but what an answer brings about happens as if they had said it.
    SaySilently(Link<Answer>),
    /// They go on with the line that they have, if they wait for something before its next response.
    GoOnSpeaking,
    /// They say what has waited the longest for the line of now to end.
    SayWaitingLine,
    /// The player can go on before their line is over.
    AllowSkipping,
    /// They make a gesture as somebody who listens, if their package has none of its own.
    Listen,
    /// The line that they have is forgotten.
    ForgetLine,
    /// They look at somebody because of something that they do. See
    /// [`Reason::Action`](crate::looking::attention::Reason::Action).
    LookAt(ReferenceKey),
    /// They no longer look at whom a script or a scene has told them to.
    ForgetScriptedTarget,
    /// Their lips no longer move.
    RestLips,
    /// They end the gesture or animation that they make.
    EndGesture,
    /// If they have nothing better to look at, they look at somebody, or at nobody in particular.
    Glance(Option<ReferenceKey>),
    /// They look for somebody else to look at in a second.
    LookAroundSoon,
    /// If their package has a target, it is free for others again.
    ReleaseMarker,
    /// They forget where they were going.
    ForgetWay,
    /// Their scene waits for them, or goes on.
    HoldScene {
        /// Whether it waits.
        waits: bool,
    },
    /// Their scene ends.
    EndScene,
    /// They wait for the one who wants to talk with them.
    WaitToTalk,
    /// They turn their body to somebody.
    TurnTo(ReferenceKey),
}

/// What the rest of the game knows, and does for those who talk.
pub trait People {
    /// What is known of somebody now. Nothing if they are not there any more.
    fn person(&self, who: ReferenceKey) -> Option<Person>;

    /// The square of the distance between two, without what they are wide. Those who are in different worlds are
    /// infinitely far away.
    fn distance_squared(&self, who: ReferenceKey, other: ReferenceKey) -> f32;

    /// Whether somebody has noticed another one. See [`Detection::request`](crate::detection::knowledge::Detection).
    fn has_noticed(&mut self, who: ReferenceKey, other: ReferenceKey, priority: Priority) -> bool;

    /// Whether nothing is between somebody and another one. With `looks_around` it does not matter where they look.
    fn sees(&mut self, who: ReferenceKey, other: ReferenceKey, looks_around: bool, priority: Priority) -> bool;

    /// What somebody would say about something. `is_activated` is whether the player has just spoken to them, or they to
    /// the player because of it, which some answers need.
    fn answer(
        &mut self,
        subject: Subject,
        speaker: ReferenceKey,
        listener: Option<ReferenceKey>,
        is_activated: bool,
    ) -> Option<Link<Answer>>;

    /// Lets somebody say an answer. What they said before ends.
    fn say(&mut self, who: ReferenceKey, answer: Link<Answer>);

    /// Lets somebody find something to say on an occasion, and say it, to somebody or to nobody. Gives whether they do.
    fn say_on(&mut self, who: ReferenceKey, occasion: Tag, listener: Option<ReferenceKey>) -> bool;

    /// Chooses how long people wait. Lines are chosen with the same random numbers.
    fn random(&mut self) -> &mut Random;

    /// Lets somebody do something.
    fn act(&mut self, who: ReferenceKey, deed: Deed);
}

/// What an answer is wanted for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Subject {
    /// A topic.
    Topic(Link<Topic>),
    /// An occasion for which quests have topics.
    Occasion(Tag),
}

/// What is the same for everybody in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each is a fact of its own")]
pub struct Around {
    /// The player.
    pub player: ReferenceKey,
    /// How many seconds the frame takes.
    pub seconds: f32,
    /// Whether V.A.T.S. is open.
    pub is_targeting: bool,
    /// Whether the player builds something in a settlement.
    pub is_building: bool,
    /// Whether the menu for talking is open.
    pub is_menu_open: bool,
    /// Whether the player has spoken to somebody, who has not answered yet.
    pub has_player_begun: bool,
    /// Whether the player is at a workbench, or uses a menu like that of one.
    pub is_crafting: bool,
    /// Whether the player sleeps or waits.
    pub is_resting: bool,
    /// Whether the player eats from a dead body.
    pub is_feeding: bool,
    /// Whether so much happens that the game leaves out what is not needed.
    pub is_crowded: bool,
    /// Whether nobody has to be noticed, as detection is turned off.
    pub ignores_detection: bool,
}

/// Everything that is needed to let people talk for a frame.
#[derive(Debug)]
pub struct Stage<'a, P> {
    /// What the plugins say.
    pub forms: &'a Forms,
    /// How near and how long.
    pub settings: &'a TalkSettings,
    /// What is the same for everybody.
    pub around: Around,
    /// The rest of the game.
    pub people: &'a mut P,
}

impl Subject {
    /// What a package wants somebody to talk about, if it is anything.
    pub fn new(choice: TopicChoice) -> Option<Self> {
        match choice {
            TopicChoice::Topic(topic) => topic.map(Self::Topic),
            TopicChoice::Occasion(letters) => Some(Self::Occasion(Tag(letters))),
        }
    }
}

impl<P: People> Stage<'_, P> {
    fn player(&self) -> ReferenceKey {
        self.around.player
    }

    fn act(&mut self, who: ReferenceKey, deed: Deed) {
        self.people.act(who, deed);
    }

    fn is_near(&self, who: ReferenceKey, other: ReferenceKey, distance: f32) -> bool {
        self.people.distance_squared(who, other) <= distance * distance
    }

    fn flags_of(&self, answer: Link<Answer>) -> u16 {
        self.forms.get(answer).map_or(0, |answer| answer.data.flags)
    }

    /// The scene that an answer leads to, if it does.
    fn scene_of(&self, answer: Link<Answer>) -> Option<&Form<Scene>> {
        self.forms.get(answer)?.data.scene.and_then(|scene| self.forms.get(scene))
    }

    /// How much the quest counts that an answer belongs to.
    fn priority_of(&self, answer: Link<Answer>) -> u8 {
        let quest = || -> Option<&Form<Quest>> {
            let topic = self.forms.get(self.forms.get(answer)?.data.topic?)?;
            self.forms.get(topic.data.quest?)
        };
        quest().map_or(0, |quest| quest.data.priority)
    }

    /// Whether the player takes part in a scene. If it has a template, that says it.
    fn is_with_player<'a>(&'a self, mut scene: &'a Form<Scene>) -> bool {
        /// The original has no limit, and never ends if scenes are templates of each other.
        const MOST_TEMPLATES: usize = 64;

        for _ in 0..MOST_TEMPLATES {
            let Some(template) = scene.data.template.and_then(|template| self.forms.get(template)) else { break };
            scene = template;
        }
        scene.data.flags & WITH_PLAYER != 0
    }
}

/// What is remembered of somebody who talks.
#[derive(Clone, Debug, PartialEq)]
pub struct Talk {
    /// With whom they talk, or talked last.
    pub with: Option<ReferenceKey>,
    /// Whether they chat with somebody who is not the player, or are about to.
    pub chats: bool,
    /// Whether they speak to the player.
    pub greets_player: bool,
    /// Whether a package has sent them to speak to the player.
    pub is_sent_to_player: bool,
    /// What holds for them because of their scene.
    pub ties: parts::Ties,
    /// What only those have who are near the player.
    pub near: Option<Near>,
}

impl Talk {
    fn new() -> Self {
        Self {
            with: None,
            chats: false,
            greets_player: false,
            is_sent_to_player: false,
            ties: parts::Ties::default(),
            near: None,
        }
    }
}

/// What is remembered of somebody near the player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Near {
    /// Seconds until they say something to nobody in particular, which become less without an end. Nothing if it has to
    /// be chosen, or while they wait for their turn.
    pub until_chatter: Option<f32>,
    /// Seconds until they look for somebody to chat with.
    pub until_search: f32,
    /// Seconds until they forget [`spoken_to`](Self::spoken_to).
    pub until_forgotten: f32,
    /// Those with whom they have chatted.
    pub spoken_to: Vec<ReferenceKey>,
    /// The chat that they have asked for, or that somebody has asked them for.
    pub chat: Option<Chat>,
    /// With whom that is.
    pub partner: Option<ReferenceKey>,
    /// Whether it was them who began it.
    pub has_begun: bool,
    /// To whom a scene sends them for a chat.
    pub sent_to: Option<ReferenceKey>,
    /// Seconds until they can greet the player.
    pub until_greeting: f32,
    /// What they said to the player last.
    pub last_greeting: Option<Link<Answer>>,
    /// What they want to say to the player next, which says how near the player has to be.
    pub next_greeting: Option<Link<Answer>>,
    /// Whether they could not look for a greeting yet, as it was not their turn.
    pub has_ticket: bool,
    /// Whether they talk with the player.
    pub is_with_player: bool,
    /// For how many seconds they mind the player.
    pub minds_player: f32,
    /// That they will speak to the player as soon as they can.
    pub intent: Option<Intent>,
    /// Whether they have cried out as they died.
    pub has_cried_out: bool,
}

/// The number of a chat that was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chat(pub u32);

/// That somebody will speak to the player, or the player to them, as soon as they can.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Intent {
    /// Whether it is them who want it, and not the player.
    pub is_forced: bool,
    /// What they will say, if that is known.
    pub greeting: Option<Link<Answer>>,
}

/// What is remembered of everybody who talks.
#[derive(Clone, Debug, Default)]
pub struct Talks {
    talks: SecondaryMap<ReferenceKey, Talk>,
    /// Who waits to say something to nobody in particular. The first one is next.
    chatterers: VecDeque<ReferenceKey>,
    /// Who looks for somebody to chat with. The last one is next.
    seekers: Vec<ReferenceKey>,
    /// Seconds since somebody said something to nobody in particular, while nobody else does.
    chatter: Option<f32>,
    /// Whether somebody speaks to the player, and for how many seconds.
    greeting: Option<f32>,
    /// Whether a talk goes on that nobody may disturb.
    has_important_talk: bool,
    tickets: chatter::Tickets,
    remarks: remarks::Pauses,
}

impl Talks {
    /// What is remembered of somebody.
    pub fn get(&self, who: ReferenceKey) -> Option<&Talk> {
        self.talks.get(who)
    }

    /// The same, to change it.
    pub fn get_mut(&mut self, who: ReferenceKey) -> Option<&mut Talk> {
        self.talks.get_mut(who)
    }

    /// Somebody can talk from now on.
    pub fn begin(&mut self, who: ReferenceKey) {
        self.talks.insert(who, Talk::new());
    }

    /// Somebody is near the player from now on. They wait a while before they look for somebody to chat with.
    pub fn come_near(&mut self, who: ReferenceKey, dice: &mut Random, settings: &TalkSettings) {
        if let Some(talk) = self.talks.get_mut(who) {
            talk.near = Some(Near {
                until_search: partners::search_time(dice, settings),
                until_forgotten: settings.same_partner_time,
                ..Near::default()
            });
        }
    }

    /// Somebody is no longer near. They do not wait for their turn any more, and forget all but whom they talked with.
    pub fn move_away(&mut self, who: ReferenceKey) {
        self.chatterers.retain(|other| *other != who);
        self.seekers.retain(|other| *other != who);
        if let Some(talk) = self.talks.get_mut(who) {
            talk.near = None;
        }
    }

    /// Somebody is gone for good. Nobody remembers them.
    pub fn end(&mut self, who: ReferenceKey) {
        self.move_away(who);
        self.talks.remove(who);
        for (_, talk) in &mut self.talks {
            if let Some(near) = &mut talk.near
                && let Some(place) = near.spoken_to.iter().position(|other| *other == who)
            {
                near.spoken_to.remove(place);
            }
        }
    }

    /// Whether a talk goes on that nobody may disturb.
    pub fn has_important_talk(&self) -> bool {
        self.has_important_talk
    }

    /// Notes whether such a talk goes on. Only the console begins one, and saves have it.
    pub fn set_important_talk(&mut self, goes_on: bool) {
        self.has_important_talk = goes_on;
    }

    fn near(&self, who: ReferenceKey) -> Option<&Near> {
        self.talks.get(who)?.near.as_ref()
    }

    fn near_mut(&mut self, who: ReferenceKey) -> Option<&mut Near> {
        self.talks.get_mut(who)?.near.as_mut()
    }
}
