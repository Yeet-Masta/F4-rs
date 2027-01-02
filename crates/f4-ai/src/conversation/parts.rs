//! Somebody becomes a part of a scene, or is none any more.
//!
//! Whoever has the scenes calls this, and then notes in which scene somebody is.

use f4_forms::{Link, scene::Scene};
use f4_save::actor::Attention;
use f4_world::ReferenceKey;

use super::{Deed, People, Stage, Talks, meeting::Meetings};
use crate::packages::rules::kind::Kind;

/// The flag of a scene that other talks can interrupt.
const IS_INTERRUPTIBLE: u32 = 0x10;

/// What a scene says of somebody who takes part in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each is a fact of its own")]
pub struct Part {
    /// Whether it goes on without them, so that nothing that they do disturbs it.
    pub is_optional: bool,
    /// Whether they only do what the scene wants.
    pub follows_only_scene: bool,
    /// Whether the player cannot command them.
    pub cannot_be_commanded: bool,
    /// Whether the scene goes on. It can still wait for them.
    pub is_running: bool,
}

/// What holds for somebody because of their scene. More than one can have added to it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ties {
    /// Whether the player talks with them there.
    pub is_with_player: bool,
    /// See [`Part::follows_only_scene`].
    pub follows_only_scene: bool,
    /// See [`Part::cannot_be_commanded`].
    pub cannot_be_commanded: bool,
}

/// What is known of the package of somebody who leaves a scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Leaving {
    /// Whether their package is from the scene, and was told to stay.
    pub keeps_package: bool,
    /// Whether they may choose another one: nothing forbids it, no command of the player holds them, and if it is the
    /// player, the game moves them and they use no furniture.
    pub may_choose_package: bool,
}

/// What somebody does that can disturb the scene that they join.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outside {
    /// They fight.
    Combat,
    /// They talk with the player in another scene.
    Talk,
    /// They watch others fight.
    WatchedCombat,
}

impl Talks {
    /// Somebody becomes a part of a scene. Gives whether they are. They are not yet if it does not run.
    ///
    /// `ignores_combat` is whether they do not care about a fight that they are in.
    pub fn join_scene<P: People>(
        &mut self,
        stage: &mut Stage<'_, P>,
        who: ReferenceKey,
        scene: Link<Scene>,
        part: &Part,
        ignores_combat: bool,
    ) -> bool {
        let record = stage.forms.get(scene);
        let is_with_player = record.is_some_and(|record| stage.is_with_player(record));
        let is_interruptible = record.is_some_and(|record| record.data.flags & IS_INTERRUPTIBLE != 0);
        let Some(talk) = self.get_mut(who) else { return false };
        stage.act(who, Deed::StopKeepingPackage);
        talk.ties.follows_only_scene |= part.follows_only_scene;
        talk.ties.cannot_be_commanded |= part.cannot_be_commanded;
        if is_with_player {
            talk.ties.is_with_player = true;
            stage.act(who, Deed::TellTalkWithPlayer);
        }

        let person = stage.people.person(who);
        let outside = person.filter(|_| !part.is_optional).and_then(|person| {
            if person.is_in_combat && !ignores_combat && person.attention == Attention::High {
                Some(Outside::Combat)
            } else if talk.ties.is_with_player && !is_with_player {
                Some(Outside::Talk)
            } else {
                (person.running() == Some(Kind::Spectator)).then_some(Outside::WatchedCombat)
            }
        });
        if let Some(outside) = outside {
            stage.act(who, Deed::DisturbNewScene { scene, by: outside });
        }
        if part.is_running && !is_interruptible {
            talk.chats = false;
        }
        part.is_running
    }

    /// Somebody is no longer a part of the scene that they were in. They look away, and look for something else to do.
    pub fn leave_scene<P: People + Meetings>(&mut self, stage: &mut Stage<'_, P>, who: ReferenceKey, leaving: Leaving) {
        let Some(person) = stage.people.person(who) else { return };
        stage.act(who, Deed::StopKeepingPackage);
        stage.act(who, Deed::RestFace);
        if who == stage.player() {
            stage.act(who, Deed::LookAway { slowly: false });
            if person.scene.is_some() {
                stage.act(who, Deed::ForgetKeptScene);
            }
        }
        if !leaving.keeps_package {
            stage.act(who, Deed::ForgetScriptedTarget);
            stage.act(who, Deed::ForgetUsualTarget);
            if !person.life.is_dead_for_good() && leaving.may_choose_package {
                stage.act(who, Deed::LookForPackageSoon);
            }
            stage.act(who, Deed::RecheckPackage);
        } else if person.package.is_some() {
            stage.act(who, Deed::ReleasePackage);
        }

        if person.scene.is_some_and(|scene| scene.is_chat) {
            self.end_meeting(stage, who);
        } else if let Some(scene) = person.scene
            && stage.forms.get(scene.scene).is_some_and(|scene| stage.is_with_player(scene))
        {
            if let Some(near) = self.near_mut(who) {
                near.is_with_player = false;
            }
            stage.act(who, Deed::HaveSpoken);
        }
        if let Some(talk) = self.get_mut(who) {
            talk.ties = Ties::default();
        }
    }
}
