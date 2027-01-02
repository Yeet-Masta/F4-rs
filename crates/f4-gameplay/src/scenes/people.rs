//! What scenes have to know of people, and what people have to do in them.

use f4_forms::{
    Link, answer::Answer, dialogue::Topic, package::Package, quest::Quest, scene::Scene, sound::SoundOutput,
};
use f4_world::ReferenceKey;

use super::{Choice, OnAir};
use crate::{dialogue::Circumstances, radio::Progress};

/// What is known of somebody, or something, in a scene.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Person {
    /// Whether it is an actor, and not something like an intercom.
    pub is_actor: bool,
    /// The scene that they are in.
    pub scene: Option<Link<Scene>>,
    /// Whether they are dead or dying.
    pub is_dead: bool,
    /// Whether they are not there for now.
    pub is_disabled: bool,
    /// Whether they are about to be disabled.
    pub is_being_disabled: bool,
    /// Whether they are gone.
    pub is_deleted: bool,
    /// Whether they are being brought back to life.
    pub is_reanimated: bool,
    /// Whether they are paralyzed.
    pub is_paralyzed: bool,
    /// Whether they do anything at all.
    pub has_process: bool,
    /// Whether they are near the player, and do everything as one sees it.
    pub is_near: bool,
    /// Whether they fight.
    pub is_in_combat: bool,
    /// Whether they fight, but act as if they did not.
    pub ignores_combat: bool,
    /// Whether they watch others fight.
    pub watches_combat: bool,
    /// Whether they follow somebody's commands.
    pub is_commanded: bool,
    /// Whether their model is there.
    pub has_model: bool,
    /// Whether what belongs to their model is loaded.
    pub is_loaded: bool,
    /// Whether their model is being loaded.
    pub is_loading: bool,
    /// Whether they are on their way to somewhere.
    pub is_walking: bool,
    /// Whether the camera sees all of them.
    pub is_seen: bool,
    /// The furniture that they use, if any.
    pub seat: Option<Seat>,
    /// Whether they talk with the player in a scene. See [`Direction::BeWithPlayer`]. It ends with the scene for them.
    pub is_with_player: bool,
    /// Whether their package belongs to a scene. See [`Direction::KeepPackage`].
    pub keeps_package: bool,
    /// Whether they are in a talk with somebody.
    pub is_in_talk: bool,
    /// Whether it was them who began a small talk.
    pub began_talk: bool,
    /// Whether they are talking.
    pub is_talking: bool,
    /// Whether their voice has a response that is not over. See [`Speaker::is_given`](crate::talking::Speaker::is_given).
    pub is_given: bool,
    /// Whether so much of their response is said that it counts as said. See
    /// [`Speaker::counts_as_said`](crate::talking::Speaker::counts_as_said).
    pub counts_as_said: bool,
    /// Whether the rest of their line is left out.
    pub is_cut_short: bool,
    /// What they are talking about, or talked about last in this scene.
    pub topic: Option<Link<Topic>>,
    /// The answer that they are saying.
    pub answer: Option<Link<Answer>>,
    /// Whether the last response of it is said.
    pub is_last_response: bool,
    /// Whether the response has to end when the scene does.
    pub stops_with_scene: bool,
    /// Whom they look at because a scene wants it.
    pub looks_at: Option<ReferenceKey>,
    /// Whom they look at because of a talk.
    pub faces: Option<ReferenceKey>,
    /// For whom it is meant what they say in a scene.
    pub talks_to: Option<ReferenceKey>,
}

/// How somebody uses furniture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    /// Whether one has to leave it to talk.
    pub must_be_left: bool,
    /// Whether they are in it, or about to be.
    pub is_taken: bool,
    /// Whether they are still on their way into it.
    pub is_being_entered: bool,
}

/// Something that somebody has to do, or that is done with them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Direction {
    /// They look at somebody because the scene wants it.
    LookAt(ReferenceKey),
    /// They no longer do.
    LookAway,
    /// What they say in the scene is meant for somebody, or for nobody.
    TalkTo(Option<ReferenceKey>),
    /// They talk with somebody now.
    TalkWith(ReferenceKey),
    /// They look at somebody because of a talk, or at nobody.
    Face(Option<ReferenceKey>),
    /// They go to somebody for a small talk.
    GoTalkTo(ReferenceKey),
    /// They are not in a small talk any more, or need not wait for one.
    EndSmallTalk,
    /// For so many seconds they go on facing whom they faced.
    KeepFacing(f32),
    /// They turn their body to whom they look at, or not.
    TurnBody(bool),
    /// They do so if they have to, as their head does not turn so far.
    TurnAsNeeded,
    /// They sound like this from now on, or as they always do.
    SoundLike(Option<Link<SoundOutput>>),
    /// A line that only an animation said counts as over. See [`Speaker::settle`](crate::talking::Speaker::settle).
    Settle,
    /// What they talked about in the scene is over. See [`Speaker::forget_topic`](crate::talking::Speaker::forget_topic).
    ForgetTopic,
    /// They leave their furniture.
    StandUp,
    /// They stop walking.
    StopWalking,
    /// They greet the player.
    GreetPlayer,
    /// A talk with the player begins: the camera can turn to them, and the menu opens.
    MeetPlayer,
    /// They know that they are the one with whom the player talks.
    HeedPlayer,
    /// They take part in a scene with the player from now on, which scripts are told.
    JoinPlayer,
    /// They talk with the player now, as their scene is one with the player, or do not while it is paused.
    BeWithPlayer(bool),
    /// A talk with the player ends, and so does what their package did for it.
    EndTalk,
    /// They show with their body that they listen to what the player has chosen.
    Listen(Choice),
    /// They end what they did for the scene with their body, and can choose something new.
    Relax,
    /// Others who are linked to them say the same, such as loudspeakers.
    Broadcast,
    /// They end what they do in a fight.
    StopFighting,
    /// They cannot fight until the action is over, or can again. This counts for each action on its own: they can once
    /// none of them forbids it any more.
    ForbidFighting(bool),
    /// They take part in an action of a scene, which only the player has to know, or do not any more.
    TakePart(bool),
    /// They end another package that came between, such as talking with the player.
    EndInterruption,
    /// They look for another package at once.
    ChoosePackage,
    /// Their packages belong to the scene, or do not any more.
    KeepPackage(bool),
    /// They are free to turn to other things.
    CanBeInterrupted(bool),
}

/// Something that the menu for talking does, or the camera for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuCue {
    /// It opens for something that is no actor. Actors [do this themselves](Direction::MeetPlayer).
    Open(ReferenceKey),
    /// It is shown again, as it was only hidden.
    Show,
    /// The player talks with somebody else from now on, without closing it.
    TalkWith(ReferenceKey),
    /// It closes, as the scene that it belongs to is over.
    Close,
    /// It stays open when the scene ends, as the player goes on talking in another one, or does not.
    StayOpen(bool),
    /// What one can choose is hidden, and the player cannot choose any more.
    HideChoices,
    /// The player can go on with a button before a line is over, or cannot.
    AllowSkipping(bool),
    /// It shows how one goes on.
    ShowHelp,
    /// It shows how hard it is to persuade somebody with each choice.
    ShowChallenges,
    /// Scripts are told that the player can try to persuade somebody.
    TellChallenge,
    /// It is told that the player did not persuade somebody.
    ShowFailure,
    /// The player turns to somebody.
    TurnTo(ReferenceKey),
    /// The player goes on turning.
    KeepTurning,
    /// The camera for talking begins anew.
    StartCamera,
    /// The camera for talking ends.
    StopCamera,
    /// The player gets some time to answer before somebody becomes impatient.
    WaitForPlayer,
    /// So many seconds of that time are over.
    LosePatience(f32),
    /// The player has walked away from the one they talk with.
    WalkAway,
}

/// What scenes have to know of the menu for talking.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Menu {
    /// Whether the player talks with somebody in it.
    pub is_open: bool,
    /// Whether one sees it.
    pub is_shown: bool,
    /// Whether it stays open when the scene ends. See [`MenuCue::StayOpen`].
    pub stays_open: bool,
    /// Whether the player can go on with a button before a line is over.
    pub can_skip: bool,
    /// Whether the player can choose now.
    pub can_choose: bool,
    /// Seconds until it can be shown again.
    pub until_shown: f32,
    /// With whom the player talks.
    pub speaker: Option<ReferenceKey>,
    /// Whether the camera looks at those who talk.
    pub has_camera: bool,
    /// Whether one sees the player from outside.
    pub shows_player: bool,
}

/// People as scenes see them. Whoever connects the parts of the game does this.
pub trait People: Circumstances {
    /// Who has a number in a quest.
    fn member(&self, quest: Link<Quest>, number: u32) -> Option<ReferenceKey>;

    /// Whether a quest can go on without somebody.
    fn is_optional(&self, quest: Link<Quest>, number: u32) -> bool;

    /// Gives somebody a number in a quest, in the place of whoever had it.
    fn set_member(&mut self, quest: Link<Quest>, number: u32, who: ReferenceKey);

    /// Whether two people have time for a small talk, and the player is near enough for it.
    fn can_chat(&self, who: ReferenceKey, with: ReferenceKey) -> bool;

    /// Whether the cell of somebody is not loaded, so that nothing happens there.
    fn is_out_of_reach(&self, who: ReferenceKey) -> bool;

    /// How far the player is from the middle between some people.
    fn distance_to_middle(&self, people: &[ReferenceKey]) -> f32;

    /// What is known of somebody.
    fn person(&self, who: ReferenceKey) -> Person;

    /// Notes which scene somebody is in. If that is none, their packages and their talk with the player no longer belong
    /// to one, they look at nobody, and can choose what they do next.
    fn set_scene(&mut self, who: ReferenceKey, scene: Option<Link<Scene>>);

    /// Lets somebody do something.
    fn direct(&mut self, who: ReferenceKey, direction: Direction);

    /// Lets somebody begin to say an answer, and tells whether that was possible. See
    /// [`Speaker::say`](crate::talking::Speaker::say).
    fn say(&mut self, who: ReferenceKey, answer: Link<Answer>) -> bool;

    /// Ends what somebody says. See [`Speaker::stop`](crate::talking::Speaker::stop).
    fn stop(&mut self, who: ReferenceKey, is_forced: bool);

    /// Lets the line of somebody go on behind the response that is said now, if that is the last one.
    fn skip_response(&mut self, who: ReferenceKey);

    /// Lets something that is no actor go on with what it says. `is_over` is whether its voice has to end.
    fn let_thing_speak(&mut self, who: ReferenceKey, is_over: bool);

    /// Whether somebody can turn their head to another one.
    fn can_look_at(&self, who: ReferenceKey, other: ReferenceKey) -> bool;

    /// Whether the body of somebody faces another one.
    fn is_facing(&self, who: ReferenceKey, other: ReferenceKey) -> bool;

    /// How much of their response somebody has said, in percent.
    fn percent_said(&self, who: ReferenceKey) -> f32;

    /// Lets something that is no actor say an answer to a topic that it chooses itself, instead of what it says now.
    fn speak(&mut self, who: ReferenceKey, topic: Option<Link<Topic>>, output: Option<Link<SoundOutput>>);

    /// What is known of the menu for talking.
    fn menu(&self) -> Menu;

    /// Lets the menu do something.
    fn tell_menu(&mut self, cue: MenuCue);

    /// Turns the camera to whom the player talks with, and tells whether it is there.
    fn turn_camera(&mut self) -> bool;

    /// Whether the player aims at somebody near, as they have to for talking with them.
    fn is_aimed_at(&self, who: ReferenceKey) -> bool;

    /// The chance that the player persuades somebody with an answer, in percent, with all perks. See
    /// [`Persuasion::chance`](f4_core::formulas::persuasion::Persuasion::chance).
    fn persuasion(&self, who: ReferenceKey, answer: Link<Answer>) -> f32;

    /// Lets an action on the radio have its turn, with [`OnAir::play`].
    fn send(&mut self, on_air: OnAir<'_>) -> Progress;

    /// Whether somebody can begin with a package now.
    fn can_follow(&mut self, who: ReferenceKey, package: Link<Package>) -> bool;

    /// Lets somebody follow a package in the place of what they did before.
    fn follow(&mut self, who: ReferenceKey, package: Link<Package>);

    /// What somebody does of a package.
    fn progress(&self, who: ReferenceKey, package: Link<Package>) -> Following;
}

/// How far somebody is with a package of a scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Following {
    /// They do something else, and have forgotten it.
    Lost,
    /// They do something else meanwhile, and come back to it.
    Interrupted,
    /// They follow it.
    Follows,
    /// They have done all that it says.
    IsDone,
}
