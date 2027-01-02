//! With whom the player talks, and when they can choose.
//!
//! Scenes say who talks and what can be said. This looks at whom the player aims at: the menu is there for that one, and
//! it goes when the player looks or walks away.

use f4_core::{name::Name, random::Random, settings::settings};
use f4_forms::{Link, scene};
use f4_world::ReferenceKey;

use super::Choice;

/// What is known of somebody who talks. It can be a thing, such as an intercom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Person {
    /// Whether it is an actor.
    pub is_actor: bool,
    /// Whether it is an actor who does anything at all.
    pub has_process: bool,
    /// Whether it is switched off or deleted.
    pub is_gone: bool,
    /// Whether one could see it, as its model is there.
    pub has_model: bool,
    /// Whether it is on the screen, also if the player does not aim at it.
    pub is_on_screen: bool,
    /// The scene that it is in.
    pub scene: Option<Link<scene::Scene>>,
    /// Whether it says something now.
    pub is_talking: bool,
    /// Whether the line that it says has a gesture of its own, and it is not about to choose another one.
    pub has_gesture: bool,
    /// Whether it met the player in a way that wants the camera: a package made it come and greet.
    pub is_greeting: bool,
    /// Whether nothing may interrupt what its body does now.
    pub cannot_be_interrupted: bool,
    /// Whether something else than a menu keeps it from going on with its line.
    pub is_held_back: bool,
}

/// What is known of a scene. If it has a template, what it allows is that of the template.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scene {
    /// Whether the player talks in it.
    pub is_with_player: bool,
    /// Whether it goes on if the player walks away.
    pub holds_player: bool,
    /// Whether the player has walked away from it.
    pub has_lost_player: bool,
    /// Whether it still waits for the player to come back.
    pub waits_for_player: bool,
    /// Whether there is something that the player can choose in it now.
    pub has_choice: bool,
    /// Who spoke last in it.
    pub last_speaker: Option<ReferenceKey>,
}

/// The menus at which the player makes or builds something. Nobody begins a talk there.
pub const WORKBENCHES: [&str; 6] =
    ["WorkshopMenu", "CookingMenu", "CraftingMenu", "ExamineMenu", "PowerArmorModMenu", "Workshop_CaravanMenu"];

/// What else decides in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Surroundings {
    /// What the player aims at, as if to use it.
    pub aim: Option<ReferenceKey>,
    /// Whether the player aims at somebody near enough to talk with.
    pub aims_to_talk: bool,
    /// Whether the camera for talking shows those who talk.
    pub is_in_camera: bool,
    /// Whether one of [`WORKBENCHES`] is open.
    pub is_at_workbench: bool,
    /// Whether the player looks at the Pip-Boy, or raises or lowers it.
    pub is_at_pipboy: bool,
    /// Whether the menu is there. Something else can have closed it.
    pub is_menu_open: bool,
    /// Whether the player has a weapon ready.
    pub has_weapon_ready: bool,
    /// Whether the player is putting their weapon away, or is about to.
    pub puts_weapon_away: bool,
}

/// Something that the conversation wants to happen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cue {
    /// The menu opens. If a settlement is being built, that ends.
    OpenMenu,
    /// The menu closes.
    CloseMenu,
    /// The answers are shown or hidden: [`show_answers`](super::show_answers).
    ShowAnswers(bool),
    /// The menu learns whether the player looks at who talks: [`look_at_speaker`](super::look_at_speaker).
    LookAtSpeaker(bool),
    /// The player is in this scene from now on.
    JoinScene(Option<Link<scene::Scene>>),
    /// The same for a scene that waited for them to come back.
    ComeBack(Link<scene::Scene>),
    /// The player walks away from a scene.
    LeaveScene(Link<scene::Scene>),
    /// A scene goes on to its phases for that.
    BeginWalkAway(Link<scene::Scene>),
    /// The current line of the player's scene can be skipped, or not.
    AllowSkipping(bool),
    /// The player has chosen, or has not chosen yet.
    Choose(Option<Choice>),
    /// Somebody knows that they talk with the player, or do not any more. Then they do not look at the player either.
    Heed(ReferenceKey, bool),
    /// Somebody begins to talk with the player with a gesture, and chooses a new one afterwards. If the flag is not set,
    /// they do not choose one while they are in the middle of one that goes on after their line.
    BeginTalk(ReferenceKey, bool),
    /// Somebody goes on talking with the player, for this frame.
    GoOn(ReferenceKey),
    /// Somebody was talking with the player, and this is over.
    EndTalk(ReferenceKey),
    /// The player does not look at whom they talked with any more.
    LookAway,
    /// An actor is free again: they greet anew, notice the player, and choose a package at once unless they fight.
    Release(ReferenceKey),
    /// An actor whom the player commands does not follow that any more, unless it is this one.
    EndCommand(Option<ReferenceKey>),
    /// An actor is meant to greet the player, or comes by themselves.
    Greet(ReferenceKey, bool),
    /// The player lowers their weapon.
    LowerWeapon,
    /// The player forgets what they still wanted to say in passing.
    ForgetGreetings,
    /// The camera turns to somebody, or to those who talk. The flag says whether that is at the start of a talk.
    TurnTo(Option<ReferenceKey>, bool),
    /// The player cannot do what would end a talk by mistake, or can again.
    HoldControls(bool),
    /// The player says something to interrupt somebody.
    Say(Choice, ReferenceKey),
    /// Somebody stops talking softly. Nobody is the player.
    Fade(Option<ReferenceKey>),
    /// Somebody stops talking at once.
    Silence(ReferenceKey),
    /// Somebody holds on in the middle of their line, or goes on with it.
    Pause(ReferenceKey, bool),
    /// Somebody interrupts what they do with their body, at once or when that is over.
    InterruptGesture(ReferenceKey, bool),
}

settings! {
    /// When the player can interrupt others and look away from them.
    pub struct Patience {
        /// For how many seconds after the answers were shown nobody can be interrupted.
        before_interrupting: f32 = Game("fAICanInterruptGreetingTimer", 2.0),
        /// The chance that the player says something to interrupt somebody, in percent.
        chance_to_speak: f32 = Game("fAIRandomChancePlayerInterrupt", 100.0),
        /// How long the player has to look at somebody until the menu comes, if they have a weapon ready, in seconds.
        before_heeding: f32 = Game("fAIDelayShowDialogueMenuonFocus", 1.0),
        /// Whether somebody whom the player does not aim at is enough at the beginning, if they are on the screen.
        begins_on_screen: bool = Ini("bDialogueUseFrustrumCheckNotPick:Dialogue", true),
        /// Whether the camera turns to who talks whenever the player can skip a line again.
        turns_to_speaker: bool = Ini("bDialogueSwingCameraNewPlayerInput:Dialogue", false),
    }
}

/// What the conversation needs from the rest of the game.
pub trait Talk {
    /// What is known of somebody, or nothing if they are gone.
    fn person(&self, who: ReferenceKey) -> Option<Person>;

    /// What is known of a scene.
    fn scene(&self, scene: Link<scene::Scene>) -> Scene;

    /// The scene that the player is in. It is another one right after [`Cue::JoinScene`] and [`Cue::ComeBack`].
    fn player_scene(&self) -> Option<Link<scene::Scene>>;

    /// Whether the player says something now.
    fn is_player_talking(&self) -> bool;

    /// Whether the player could see an actor if they looked there.
    fn sees(&self, who: ReferenceKey) -> bool;

    /// Whether one sees the player from outside, and the camera for talking did not come from their own eyes.
    fn shows_player(&self) -> bool;

    /// Whether a save is being loaded, while nobody makes plans.
    fn is_loading(&self) -> bool;

    /// The middle between all in a scene, and how many they are.
    fn center(&self, scene: Link<scene::Scene>) -> ([f32; 3], u32);

    /// The settings.
    fn patience(&self) -> Patience;

    /// Lets something happen.
    fn tell(&mut self, cue: Cue);
}

/// What a save keeps of a conversation besides the public fields of [`Conversation`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// See [`Conversation::speaker`].
    pub speaker: Option<ReferenceKey>,
    /// See [`Conversation::is_open`].
    pub is_open: bool,
    /// See [`Conversation::can_skip`].
    pub can_skip: bool,
    /// See [`Conversation::is_closing`].
    pub is_closing: bool,
}

/// See the module. Its public fields are those that scenes and the camera set or ask for.
#[derive(Clone, Debug, PartialEq)]
pub struct Conversation {
    /// Who spoke last.
    pub last_speaker: Option<ReferenceKey>,
    /// With whom the player talks.
    speaker: Option<ReferenceKey>,
    /// Until the camera looks at the speaker again, in seconds.
    pub look_timer: f32,
    /// Until the menu can be shown, in seconds. Scenes let the player wait with it.
    pub until_shown: f32,
    /// The middle between those who talk, in game units.
    pub center: [f32; 3],
    /// How many they are.
    pub people: u32,
    /// Whether the player talks with somebody in the menu, also while something hides it.
    is_open: bool,
    /// Whether the player has walked away.
    pub has_left: bool,
    /// Whether the player can go on before a line is over.
    can_skip: bool,
    /// Whether the menu was told to close.
    is_closing: bool,
    /// Whether the menu slows the game down.
    pub is_slow: bool,
    /// Whether the menu stays open when the scene ends.
    pub stays_open: bool,
    /// Whether the camera behind the player can begin.
    pub is_camera_ready: bool,
    /// Whether the camera turns to who talks when the next talk begins.
    pub turns_at_start: bool,
    /// Whether the answers can be shown as soon as there are some.
    offers_choice: bool,
    /// Whether somebody still has to begin with a gesture.
    has_to_begin: bool,
    can_choose: bool,
    /// Whether the player looks at who talks.
    looks_at_speaker: bool,
    /// How long the player still has to look at somebody until that counts, once it has begun.
    heeding: Option<f32>,
    /// How long ago the answers were shown, or the talk began.
    since_shown: f32,
    /// Whether the scene had nothing to choose when the player turned to somebody.
    waits_for_choice: bool,
}

impl Default for Conversation {
    fn default() -> Self {
        Self {
            last_speaker: None,
            speaker: None,
            look_timer: -1.0,
            until_shown: 0.0,
            center: [0.0; 3],
            people: 0,
            is_open: false,
            has_left: false,
            can_skip: true,
            is_closing: false,
            is_slow: false,
            stays_open: false,
            is_camera_ready: false,
            turns_at_start: false,
            offers_choice: false,
            has_to_begin: false,
            can_choose: false,
            looks_at_speaker: true,
            heeding: None,
            since_shown: 0.0,
            waits_for_choice: false,
        }
    }
}

/// What others can ask.
impl Conversation {
    /// With whom the player talks.
    pub fn speaker(&self) -> Option<ReferenceKey> {
        self.speaker
    }

    /// Whether the player talks with somebody in the menu, also while something hides it.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Whether the player can go on before a line is over.
    pub fn can_skip(&self) -> bool {
        self.can_skip
    }

    /// Whether the player can choose an answer now.
    pub fn can_choose(&self) -> bool {
        self.can_choose
    }

    /// Whether the menu was told to close.
    pub fn is_closing(&self) -> bool {
        self.is_closing
    }

    /// Whether the camera may turn to those who talk now. If it may not, this is the last time.
    pub fn take_look_timer(&mut self) -> bool {
        /// Set by [`Self::look_now`].
        const NOW: f32 = -2.0;
        const NEVER: f32 = -1.0;
        self.look_timer == NOW || {
            self.look_timer = NEVER;
            false
        }
    }

    /// What a save keeps.
    pub fn kept(&self) -> Kept {
        let Self { speaker, is_open, can_skip, is_closing, .. } = *self;
        Kept { speaker, is_open, can_skip, is_closing }
    }

    /// A conversation from a save. [`Self::finish_loading`] has to follow when all people are there.
    pub fn loaded(Kept { speaker, is_open, can_skip, is_closing }: Kept) -> Self {
        Self { speaker, is_open, can_skip, is_closing, ..Self::default() }
    }

    /// Lets the camera turn to those who talk.
    pub fn look_now(&mut self) {
        self.look_timer = -2.0;
    }
}

/// Beginning and ending.
impl Conversation {
    /// Begins to talk with somebody. `is_forced` says whether they came to the player to greet them.
    ///
    /// This does nothing while the player is at a workbench.
    pub fn begin(&mut self, who: Option<ReferenceKey>, is_forced: bool, around: &Surroundings, talk: &mut impl Talk) {
        if around.is_at_workbench {
            return;
        }
        let person = who.and_then(|who| talk.person(who));
        let actor = who.filter(|_| person.is_some_and(|person| person.is_actor));
        talk.tell(Cue::EndCommand(who));
        self.is_camera_ready |= is_forced || actor.is_some() && person.is_some_and(|person| person.is_greeting);
        if let Some(actor) = actor {
            talk.tell(Cue::Greet(actor, is_forced));
            talk.tell(Cue::BeginTalk(actor, true));
        }
        if let Some((old, before)) = self.known_speaker(talk).filter(|(old, _)| Some(*old) != who) {
            self.end(Some(old), before.scene, false, talk);
        }
        self.forget(talk);
        self.speaker = who;
        self.has_to_begin |= actor.is_some();
        if around.has_weapon_ready {
            talk.tell(Cue::LowerWeapon);
        }
        talk.tell(Cue::OpenMenu);
        self.is_open = true;
        talk.tell(Cue::ForgetGreetings);
        talk.tell(Cue::Choose(None));
        self.since_shown = 0.0;
        self.find_center(talk);
        self.allow_skipping(false, talk);
        if std::mem::take(&mut self.turns_at_start) {
            talk.tell(Cue::TurnTo(who, true));
        }
    }

    /// Ends the talk with the one whom the player talks with, as `who` is done or the player goes.
    ///
    /// `scene` is the one that is over. If the player is in another one, nothing happens. `closes` says whether the menu
    /// goes too, and does not only turn to somebody else.
    pub fn end(
        &mut self,
        who: Option<ReferenceKey>,
        scene: Option<Link<scene::Scene>>,
        closes: bool,
        talk: &mut impl Talk,
    ) {
        let own = talk.player_scene();
        if !self.is_open || own.is_some() && scene.is_some() && own != scene {
            return;
        }
        self.is_camera_ready = false;
        let Some((speaker, _)) = self.known_speaker(talk) else { return };
        talk.tell(Cue::EndTalk(speaker));
        talk.tell(Cue::LookAway);
        let is_actor = |who: &ReferenceKey| talk.person(*who).is_some_and(|person| person.is_actor);
        let actor = who.filter(is_actor).or_else(|| Some(speaker).filter(is_actor));
        if let Some(actor) = actor.filter(|actor| {
            !talk.is_loading() && talk.person(*actor).is_some_and(|person| person.has_process && !person.is_gone)
        }) {
            talk.tell(Cue::Release(actor));
        }
        if let Some(own) = own {
            let state = talk.scene(own);
            if state.is_with_player && !state.holds_player {
                if !state.has_lost_player {
                    talk.tell(Cue::LeaveScene(own));
                }
                talk.tell(Cue::BeginWalkAway(own));
            }
        }
        self.forget(talk);
        if closes {
            talk.tell(Cue::CloseMenu);
            self.is_closing = true;
            self.offers_choice = false;
        }
    }

    /// Ends the talk as the player was moved to another place.
    pub fn player_was_moved(&mut self, talk: &mut impl Talk) {
        if !self.has_left {
            self.end(None, talk.player_scene(), true, talk);
        }
    }

    /// Goes on with what a save had.
    pub fn finish_loading(&mut self, talk: &mut impl Talk) {
        if self.is_open {
            talk.tell(Cue::Choose(None));
            match self.known_speaker(talk) {
                Some((_, person)) => talk.tell(Cue::JoinScene(person.scene)),
                None => self.is_open = false,
            }
        }
    }

    /// Lets the one with whom the player talks wait while a menu is open that stops the game.
    pub fn menu_changed(&self, menu: Name, is_open: bool, talk: &mut impl Talk) {
        /// The menu for trade, after which a talk does not go on.
        const TRADE: &str = "BarterMenu";

        let Some((speaker, person)) = self.known_speaker(talk).filter(|(_, person)| person.is_actor) else { return };
        if !matches!(&*menu, TRADE | "PauseMenu" | "PipboyMenu") {
            return;
        }
        if !is_open && *menu == *TRADE {
            talk.tell(Cue::Silence(speaker));
        }
        if is_open {
            talk.tell(Cue::Pause(speaker, true));
        } else if !person.is_held_back {
            talk.tell(Cue::Pause(speaker, false));
        }
    }

    fn forget(&mut self, talk: &mut impl Talk) {
        talk.tell(Cue::HoldControls(false));
        (self.is_open, self.has_left, self.is_slow) = (false, false, false);
        self.look_timer = -1.0;
        self.until_shown = 0.0;
        self.heeding = None;
        self.has_to_begin = false;
        self.looks_at_speaker = true;
    }

    /// Lets the player talk with somebody else without closing the menu, or with nobody.
    ///
    /// This does nothing for an actor whose model is not there.
    pub fn turn_to(&mut self, who: Option<ReferenceKey>, around: &Surroundings, talk: &mut impl Talk) {
        let person = who.and_then(|who| talk.person(who));
        if person.is_some_and(|person| person.is_actor && !person.has_model) {
            return;
        }
        let before = self.known_speaker(talk).filter(|(_, person)| person.is_actor);
        if let Some((old, _)) = before.filter(|(_, person)| person.has_process) {
            talk.tell(Cue::Heed(old, false));
        }
        if who.is_none() {
            if self.until_shown >= 0.0 {
                self.speaker = None;
            }
            return;
        }
        self.until_shown = 0.0;
        self.speaker = who;
        if self.can_offer(before.map(|(old, _)| old), around, talk) && !self.can_choose && Self::has_choice(talk) {
            talk.tell(Cue::ShowAnswers(true));
            self.can_choose = true;
        }
        talk.tell(Cue::HoldControls(true));
        if talk.shows_player() {
            talk.tell(Cue::TurnTo(None, false));
        }
        self.find_center(talk);
    }

    fn known_speaker(&self, talk: &impl Talk) -> Option<(ReferenceKey, Person)> {
        let speaker = self.speaker?;
        Some((speaker, talk.person(speaker)?))
    }

    fn find_center(&mut self, talk: &impl Talk) {
        if let Some(scene) = self.known_speaker(talk).and_then(|(_, person)| person.scene) {
            (self.center, self.people) = talk.center(scene);
        }
    }
}

/// Choosing.
impl Conversation {
    /// Whether the answers can be shown, if there are any. `actor` is the one whom the player has to see.
    fn can_offer(&self, actor: Option<ReferenceKey>, around: &Surroundings, talk: &impl Talk) -> bool {
        !self.has_to_begin
            && talk.player_scene().is_some()
            && self.offers_choice
            && (around.is_in_camera || actor.is_none_or(|actor| talk.sees(actor)))
    }

    /// Whether there is something to choose in the player's scene.
    fn has_choice(talk: &impl Talk) -> bool {
        talk.player_scene().is_some_and(|scene| talk.scene(scene).has_choice)
    }

    fn hide_answers(&mut self, talk: &mut impl Talk) {
        if std::mem::take(&mut self.can_choose) {
            talk.tell(Cue::ShowAnswers(false));
        }
    }

    /// Lets the player go on before a line is over, or not. They cannot choose either if they cannot do that.
    pub fn allow_skipping(&mut self, can_skip: bool, talk: &mut impl Talk) {
        if can_skip && !self.can_skip && self.known_speaker(talk).is_some() && talk.patience().turns_to_speaker {
            talk.tell(Cue::TurnTo(None, false));
        }
        self.can_skip = can_skip;
        self.offers_choice = can_skip;
        talk.tell(Cue::AllowSkipping(can_skip));
        if !can_skip {
            self.hide_answers(talk);
        }
    }

    /// Takes what the player has chosen in the menu. If there is nothing to choose, they interrupt somebody.
    pub fn choose(&mut self, choice: Choice, dice: &mut Random, talk: &mut impl Talk) {
        if self.can_choose {
            talk.tell(Cue::Choose(Some(choice)));
            self.allow_skipping(false, talk);
        } else {
            self.interrupt(choice, dice, talk);
        }
    }

    /// Lets the player interrupt whoever talks in their scene, or stop what they say themselves.
    pub fn interrupt(&self, choice: Choice, dice: &mut Random, talk: &mut impl Talk) {
        let Patience { before_interrupting, chance_to_speak, .. } = talk.patience();
        if self.can_choose || before_interrupting > self.since_shown {
            return;
        }
        let Some((speaker, person)) = self.known_speaker(talk) else { return };
        let Some(scene) = person.scene else { return };
        if talk.is_player_talking() {
            talk.tell(Cue::Fade(None));
            return;
        }
        let last = talk.scene(scene).last_speaker.and_then(|last| Some((last, talk.person(last)?)));
        let (who, person) = last.unwrap_or((speaker, person));
        if person.is_actor && (!person.has_process || person.cannot_be_interrupted) {
            if person.has_process {
                talk.tell(Cue::InterruptGesture(who, true));
            }
            return;
        }
        if dice.between(0.0, 100.0) <= chance_to_speak {
            talk.tell(Cue::Say(choice, who));
        }
        talk.tell(Cue::Fade(Some(who)));
        if person.is_actor {
            talk.tell(Cue::InterruptGesture(who, false));
        }
    }
}

/// What happens in each frame.
impl Conversation {
    /// Looks at whom the player aims at, and lets the menu follow. `seconds` are those since the last frame.
    pub fn update(&mut self, seconds: f32, around: &Surroundings, talk: &mut impl Talk) {
        let Some((speaker, person)) = self.known_speaker(talk) else { return };
        let is_talk = |scene: Link<scene::Scene>, talk: &_| Talk::scene(talk, scene).is_with_player;
        let scene = person.scene.filter(|scene| is_talk(*scene, &*talk));
        let Some(scene) = scene.filter(|_| !person.is_actor || person.has_process) else {
            let is_elsewhere = talk.player_scene().is_some_and(|own| !is_talk(own, &*talk));
            if self.is_open && !around.is_in_camera && is_elsewhere {
                self.end(Some(speaker), person.scene, true, talk);
            }
            return;
        };
        self.since_shown += seconds;
        let now = self.follow_aim(scene, around, talk).unwrap_or(speaker);

        let is_thing = talk.person(now).is_some_and(|person| !person.is_actor);
        if (!self.is_open || around.is_at_pipboy) && !is_thing {
            return;
        }
        // As in the original, this frame still looks at the one from before if the player has just turned away from them.
        let actor = person.is_actor.then_some(speaker);
        let begins_on_screen = self.let_begin(actor, person, talk);
        talk.tell(Cue::GoOn(now));
        let looks = (around.is_in_camera || around.aims_to_talk || begins_on_screen) && !around.is_at_workbench;
        self.reopen(now, around, talk);
        if looks != self.looks_at_speaker {
            self.heed(looks, seconds, around, talk);
        } else if looks && talk.player_scene().is_none() {
            let Scene { holds_player, waits_for_player, .. } = talk.scene(scene);
            if holds_player && waits_for_player {
                talk.tell(Cue::ComeBack(scene));
                (self.offers_choice, self.has_to_begin) = (true, true);
            }
        }
        if looks && self.can_offer(actor, around, talk) {
            if !self.can_choose && Self::has_choice(talk) {
                talk.tell(Cue::ShowAnswers(true));
                self.since_shown = 0.0;
                self.can_choose = true;
            }
        } else {
            self.hide_answers(talk);
        }
    }

    /// Turns to somebody else at whom the player aims, if they talk with the player too, and says to whom.
    fn follow_aim(
        &mut self,
        scene: Link<scene::Scene>,
        around: &Surroundings,
        talk: &mut impl Talk,
    ) -> Option<ReferenceKey> {
        let (aim, other) = around.aim.and_then(|aim| Some((aim, talk.person(aim)?)))?;
        let new = other.scene?;
        let own = talk.player_scene();
        if new == scene || !talk.scene(new).is_with_player {
            if own != Some(new) {
                talk.tell(Cue::JoinScene(Some(new)));
            }
        } else if own.is_none() || self.waits_for_choice || !around.aims_to_talk {
            if other.is_talking {
                self.allow_skipping(true, talk);
                self.waits_for_choice = false;
                return None;
            }
            if other.is_actor && other.has_process {
                talk.tell(Cue::Heed(aim, true));
            }
            self.turn_to(Some(aim), around, talk);
            talk.tell(Cue::Choose(None));
            if own != Some(new) {
                talk.tell(Cue::JoinScene(Some(new)));
            }
            self.waits_for_choice = !Self::has_choice(talk);
            self.offers_choice = !self.waits_for_choice;
            self.can_skip = self.offers_choice;
            return Some(aim);
        }
        None
    }

    /// Lets an actor begin with a gesture if they still have to, and says whether it is enough that one sees them.
    fn let_begin(&mut self, actor: Option<ReferenceKey>, person: Person, talk: &mut impl Talk) -> bool {
        let Some(actor) = actor.filter(|_| self.has_to_begin) else { return false };
        if !person.has_gesture {
            talk.tell(Cue::BeginTalk(actor, false));
        }
        self.has_to_begin = false;
        talk.patience().begins_on_screen && person.is_on_screen
    }

    /// Opens the menu if it should be there and is not.
    fn reopen(&mut self, who: ReferenceKey, around: &Surroundings, talk: &mut impl Talk) {
        let is_wanted = talk.player_scene().is_some_and(|own| !talk.scene(own).has_lost_player);
        if self.until_shown > 0.0 || !is_wanted || around.is_menu_open {
            return;
        }
        if self.is_open {
            talk.tell(Cue::OpenMenu);
        } else {
            self.begin(Some(who), false, around, talk);
            self.has_to_begin = false;
            self.waits_for_choice = true;
        }
    }

    /// Notes that the player looks at who talks, or does not any more. With a weapon ready, the first takes a while.
    fn heed(&mut self, looks: bool, seconds: f32, around: &Surroundings, talk: &mut impl Talk) {
        if looks && (around.has_weapon_ready || around.puts_weapon_away) {
            match &mut self.heeding {
                None => {
                    self.heeding = Some(talk.patience().before_heeding);
                    return;
                }
                Some(rest) if *rest > 0.0 => {
                    *rest -= seconds;
                    return;
                }
                Some(_) => {}
            }
        }
        talk.tell(Cue::LookAtSpeaker(looks));
        self.looks_at_speaker = looks;
        self.heeding = None;
    }
}
