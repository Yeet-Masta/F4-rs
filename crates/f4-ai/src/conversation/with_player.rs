//! Somebody who talks with the player, frame by frame.
//!
//! This decides when the player can go on or choose what to say, when somebody becomes impatient, and when a talk is over
//! because the player has walked off. What they say meanwhile goes on by itself.

use f4_forms::{Link, answer::Answer, scene::Scene};
use f4_save::actor::Attention;
use f4_world::ReferenceKey;

use super::{
    Deed, People, Stage, Talks, answer_flags,
    greeting::{Menu, Wanted},
    meeting::Walkers,
    occasions,
};

/// What is known of somebody's voice in a frame, and what a package wants of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Voice {
    /// The answer that they say.
    pub line: Option<Link<Answer>>,
    /// Whether the player can interrupt what they say of it now.
    pub is_interruptible: bool,
    /// Whether the response itself says after how much of it that is.
    pub has_percentage: bool,
    /// Whether it becomes more quiet, as the player has interrupted it.
    pub is_fading: bool,
    /// Whether it is over, and nothing else is said yet.
    pub is_over: bool,
    /// Whether something waits to be said after it.
    pub has_waiting: bool,
    /// Whether their body can make another gesture.
    pub wants_gesture: bool,
    /// What they say if a package has sent them to the player.
    pub wanted: Wanted,
}

/// The part of the menu for talking that those who talk in it change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each is a fact of its own")]
pub struct AtMenu {
    /// Whether it slows the game down.
    pub is_slow: bool,
    /// Whether the answers are shown as soon as there are some.
    pub offers_choice: bool,
    /// Whether the player can choose one.
    pub can_choose: bool,
    /// Seconds until it is shown again, after the player has gone too far away. Above 0, it is hidden.
    pub until_shown: f32,
    /// Seconds for which the player still has to look at somebody until it is shown, if they have begun to.
    pub heeding: Option<f32>,
}

/// What the player does in a talk.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[expect(clippy::struct_excessive_bools, reason = "each is a fact of its own")]
pub struct Listening {
    /// At whom they aim.
    pub aims_at: Option<ReferenceKey>,
    /// Whether they could go on before a line was over, and have not done so yet.
    pub may_go_on: bool,
    /// Whether the menu lets them go on before the line is over.
    pub can_skip: bool,
    /// Whether the menu was told to close.
    pub is_closing: bool,
    /// Whether the menu stays open when a scene ends.
    pub stays_open: bool,
    /// Whether the camera for talking is used.
    pub is_in_camera: bool,
    /// Whether nothing is heard at all, as the sound of the game is off.
    pub hears_nothing: bool,
}

/// What a scene says of those who walk away from it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    /// Whether it goes on if the player walks away. If it has a template, that says it.
    pub holds_player: bool,
    /// Whether the player has walked away.
    pub has_lost_player: bool,
    /// How far the player can go, if it says so itself, in game units. 0 if not.
    pub distance: f32,
    /// How far from their middle those are who take part, in game units.
    pub width: f32,
}

/// The scenes in which the player takes part, and the menu for that.
pub trait Scenes: Menu {
    /// What a scene says of those who walk away from it.
    fn bounds(&self, scene: Link<Scene>) -> Bounds;

    /// What the player does now.
    fn listening(&self) -> Listening;

    /// The square of the distance from the player to the middle of those who talk.
    fn distance_to_middle(&self) -> f32;

    /// The part of the menu that changes here.
    fn at_menu(&mut self) -> &mut AtMenu;

    /// Finds the middle of those who talk, as somebody of them walks.
    fn find_middle(&mut self);

    /// Lets the player choose what they say, if the scene has something for them now. Gives whether it has.
    ///
    /// With `looks_ahead`, this can also be what comes after the line of now. This stays so until there is nothing to
    /// choose.
    fn offer_choice(&mut self, scene: Link<Scene>, looks_ahead: bool) -> bool;

    /// Lets the player go on before the line of now is over.
    fn allow_skipping(&mut self);

    /// The player walks away from a scene, if it lets them.
    fn walk_away(&mut self, scene: Link<Scene>);

    /// Ends the talk of somebody with the player, and closes the menu. If the player is in another scene than `scene`,
    /// nothing happens.
    fn end_talk(&mut self, who: ReferenceKey, scene: Option<Link<Scene>>);

    /// Lets somebody take part in the scene that the player is in.
    fn join(&mut self, who: ReferenceKey, scene: Link<Scene>);
}

impl Talks {
    /// Lets somebody who talks with the player go on with that, in each frame.
    pub fn go_on_with_player<P: People + Walkers + Scenes>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        voice: &Voice,
    ) {
        if stage.people.person(who).is_none() {
            return stage.people.end_talk(who, None);
        }
        if voice.line.is_some() && voice.is_interruptible {
            stage.act(who, Deed::AllowSkipping);
        }
        if stage.people.way(who).is_walking {
            stage.people.find_middle();
        }
        offer_choice(stage, who, voice);
        self.pass_time_with_player(stage, who, voice);

        let player_scene = scene_of(stage, stage.player());
        match scene_of(stage, who) {
            Some(own) if stage.forms.get(own).is_some_and(|scene| stage.is_with_player(scene)) => {
                self.keep_player(stage, who, own);
            }
            Some(_) => {
                if let Some(scene) = player_scene {
                    stage.people.walk_away(scene);
                }
            }
            None => {
                if let Some(scene) = player_scene {
                    stage.people.join(who, scene);
                } else if !stage.people.listening().stays_open {
                    stage.people.end_talk(who, None);
                }
            }
        }

        let is_talking = |stage: &Stage<'_, P>, who| stage.people.person(who).is_some_and(|person| person.is_talking);
        if voice.has_waiting {
            stage.act(who, Deed::SayWaitingLine);
        } else if voice.wants_gesture && !is_talking(stage, who) && is_talking(stage, stage.player()) {
            stage.act(who, Deed::Listen);
        }
        if scene_of(stage, who).is_some_and(|scene| stage.people.bounds(scene).has_lost_player) {
            stage.people.end_talk(who, None);
        }
    }

    /// Lets time pass for how long somebody minds the player, or lets them say what a package has sent them for.
    fn pass_time_with_player<P: People>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey, voice: &Voice) {
        let seconds = stage.around.seconds;
        let is_sent = self.get(who).is_some_and(|talk| talk.is_sent_to_player);
        if is_sent && !stage.around.is_menu_open {
            if stage.people.person(who).is_some_and(|person| person.has_line) {
                return stage.act(who, Deed::GoOnSpeaking);
            }
            let until_greeting = self.near(who).map_or(0.0, |near| near.until_greeting);
            if let Some(near) = self.near_mut(who) {
                near.until_greeting -= seconds;
            }
            if until_greeting <= 0.0 {
                self.speak_as_sent(stage, who, voice.wanted);
            }
        } else if !voice.is_over {
            return;
        }
        if let Some(near) = self.near_mut(who) {
            near.minds_player -= seconds;
        }
    }

    /// Looks whether the player is still with somebody in a scene, or has walked away.
    fn keep_player<P: People + Scenes>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey, scene: Link<Scene>) {
        let bounds = stage.people.bounds(scene);
        let distance = if bounds.distance > 0.0 { bounds.distance } else { stage.settings.leave_distance };
        let reach = distance + bounds.width;
        let is_far = stage.people.distance_to_middle() > reach * reach;
        let Listening { aims_at, may_go_on, is_in_camera, .. } = stage.people.listening();
        let aims_at_them = aims_at == Some(who);

        let slow = stage.settings.slow_distance;
        let is_close = stage.people.distance_to_middle() < slow * slow;
        let is_slow = may_go_on && is_close && aims_at_them && !is_in_camera;
        stage.people.at_menu().is_slow = is_slow;

        if stage.people.at_menu().until_shown > 0.0 {
            self.wait_for_player(stage, who, scene, aims_at_them && !is_far);
        }
        if is_far && !stage.people.bounds(scene).has_lost_player {
            return leave(stage, scene);
        }
        let attention = stage.people.person(who).map(|person| person.attention);
        if attention == Some(Attention::High) && !stage.people.listening().is_closing {
            self.ask_for_answer(stage, who);
        } else {
            let of_player = scene_of(stage, stage.player());
            stage.people.end_talk(who, of_player);
        }
    }

    /// The menu is hidden because the player went away from it. It comes back if they turn to somebody again in time.
    fn wait_for_player<P: People + Scenes>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        scene: Link<Scene>,
        is_heeded: bool,
    ) {
        let (seconds, holds_player) = (stage.around.seconds, stage.people.bounds(scene).holds_player);
        let is_armed = stage.people.person(stage.player()).is_some_and(|player| player.has_weapon_out);
        let before_heeding = stage.settings.before_heeding;
        let menu = stage.people.at_menu();
        if !holds_player {
            menu.until_shown -= seconds;
        }
        if menu.until_shown <= 0.0 {
            stage.act(who, Deed::StopTalking);
            stage.people.walk_away(scene);
        } else if !is_heeded {
            (menu.offers_choice, menu.can_choose, menu.heeding) = (false, false, None);
        } else {
            match menu.heeding {
                // With a weapon in their hands, the player may only aim at somebody by chance.
                None if is_armed => menu.heeding = Some(before_heeding),
                Some(left) if is_armed && left > 0.0 => menu.heeding = Some(left - seconds),
                _ => {
                    self.become_impatient(stage, who);
                    stage.people.open(who, false, None, false);
                    stage.people.at_menu().offers_choice = true;
                }
            }
        }
    }

    /// Lets somebody say something if the player has not answered for a while.
    fn ask_for_answer<P: People>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey) {
        if self.near(stage.player()).is_some_and(|near| near.minds_player < 0.0) {
            self.become_impatient(stage, who);
        }
    }

    fn become_impatient<P: People>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey) {
        let player = stage.player();
        stage.people.say_on(who, occasions::NO_ANSWER, Some(player));
        if let Some(near) = self.near_mut(player) {
            near.minds_player = stage.settings.patience;
        }
    }
}

fn scene_of<P: People>(stage: &Stage<'_, P>, who: ReferenceKey) -> Option<Link<Scene>> {
    stage.people.person(who)?.scene.map(|scene| scene.scene)
}

/// Lets the player choose what they say, as soon as they can interrupt somebody.
fn offer_choice<P: People + Scenes>(stage: &mut Stage<'_, P>, who: ReferenceKey, voice: &Voice) {
    let player = stage.player();
    let is_player_talking = stage.people.person(player).is_some_and(|player| player.is_talking);
    let listening = stage.people.listening();
    if voice.is_fading || is_player_talking || listening.can_skip {
        return;
    }
    if !listening.hears_nothing {
        let can_interrupt = voice
            .line
            .is_none_or(|line| voice.is_interruptible && stage.flags_of(line) & answer_flags::ENDS_SCENE == 0);
        if stage.people.speaker() != Some(who) || !can_interrupt {
            return;
        }
    }
    if voice.line.is_some_and(|line| stage.scene_of(line).is_some()) {
        return;
    }
    if let Some(scene) = scene_of(stage, player)
        && stage.people.offer_choice(scene, voice.has_percentage)
    {
        stage.people.allow_skipping();
        if voice.line.is_some() {
            stage.act(who, Deed::AllowSkipping);
        }
    }
}

/// The player is too far away from a scene. They leave it, or the menu is hidden until they come back.
fn leave<P: People + Scenes>(stage: &mut Stage<'_, P>, scene: Link<Scene>) {
    if !stage.settings.waits_for_player && !stage.people.bounds(scene).holds_player {
        return stage.people.walk_away(scene);
    }
    if stage.people.at_menu().until_shown <= 0.0 {
        stage.people.close();
        let settings = stage.settings;
        let wait =
            if stage.people.listening().is_in_camera { settings.return_time_in_camera } else { settings.return_time };
        stage.people.at_menu().until_shown = wait;
    }
}
