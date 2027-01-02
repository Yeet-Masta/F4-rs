//! What people say about something that the player does.

use f4_formats::plugin::Tag;
use f4_world::ReferenceKey;

use super::{Deed, People, Rest, Stage, Subject, Talks};
use crate::{detection::Priority, packages::rules::flags::Behavior};

/// Something that the player does, and that others notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayerAction {
    /// Strikes with a weapon.
    Strike,
    /// Casts a spell that flies.
    Cast,
    /// Shoots.
    Shoot,
    /// Carries something around.
    Carry,
    /// Jumps.
    Jump,
    /// Knocks something over.
    KnockOver,
    /// Stands on furniture.
    StandOnFurniture,
    /// Aims at somebody.
    Aim,
    /// Destroys something.
    Destroy,
    /// Tries to open something that is locked.
    TryLock,
    /// Picks a pocket.
    PickPocket,
    /// Casts a spell on themselves.
    CastOnSelf,
    /// Shouts.
    Shout,
}

impl PlayerAction {
    /// All of them, in the order of their numbers in the game, which begin with 1.
    pub const ALL: [Self; 13] = [
        Self::Strike,
        Self::Cast,
        Self::Shoot,
        Self::Carry,
        Self::Jump,
        Self::KnockOver,
        Self::StandOnFurniture,
        Self::Aim,
        Self::Destroy,
        Self::TryLock,
        Self::PickPocket,
        Self::CastOnSelf,
        Self::Shout,
    ];

    /// The occasion for what people say about it.
    pub const fn occasion(self) -> Tag {
        Tag(*match self {
            Self::Strike => b"SWMW",
            Self::Cast => b"PCPS",
            Self::Shoot => b"FIWE",
            Self::Carry => b"ZKEY",
            Self::Jump => b"JUMP",
            Self::KnockOver => b"KNOO",
            Self::StandOnFurniture => b"STOF",
            Self::Aim => b"PIRN",
            Self::Destroy => b"DEOB",
            Self::TryLock => b"LOOB",
            Self::PickPocket => b"PICT",
            Self::CastOnSelf => b"PCSS",
            Self::Shout => b"PCSH",
        })
    }

    /// Whether only the owner of the object cares.
    const fn is_about_property(self) -> bool {
        matches!(self, Self::Carry | Self::KnockOver)
    }

    /// Whether people near the player start back.
    const fn startles(self) -> bool {
        matches!(self, Self::Strike | Self::Cast | Self::Shoot)
    }
}

/// What else has to be known for remarks.
pub trait Witnesses {
    /// Whether an object belongs to somebody, also through a faction.
    fn is_owner(&self, object: ReferenceKey, who: ReferenceKey) -> bool;

    /// Lets somebody step out of the way of another one, and gives whether they can.
    fn step_aside(&mut self, who: ReferenceKey, other: ReferenceKey) -> bool;

    /// The player has done something, and nobody need remember it any more.
    fn forget_action(&mut self, action: PlayerAction);
}

/// Seconds until somebody can say something about the player again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pauses {
    /// About anything.
    pub for_all: f32,
    /// About things that the player carries around or knocks over. Nothing ever sets it in the original.
    pub for_property: f32,
}

impl Pauses {
    /// Lets time pass.
    pub fn pass(&mut self, seconds: f32) {
        for left in [&mut self.for_all, &mut self.for_property] {
            if *left >= 0.0 {
                *left -= seconds;
            }
        }
    }
}

/// Something that the player has just done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Incident {
    /// What.
    pub action: PlayerAction,
    /// With which object or person.
    pub object: Option<ReferenceKey>,
    /// At what the player looks.
    pub aimed_at: Option<ReferenceKey>,
}

impl Talks {
    /// How long everybody keeps quiet about what the player does.
    pub fn pauses(&mut self) -> &mut Pauses {
        &mut self.remarks
    }

    /// Lets people react to something that the player has done: one of them says something, and may start back.
    ///
    /// `near` has those around the player with the squares of their distances, the nearest first. See
    /// [`Nearby`](crate::lists::Nearby).
    pub fn react<P: People + Witnesses>(
        &mut self,
        stage: &mut Stage<'_, P>,
        incident: &Incident,
        near: &[(ReferenceKey, f32)],
    ) {
        let Incident { action, object, aimed_at } = *incident;
        let speaker = if action == PlayerAction::Aim {
            aimed_at.filter(|&target| minds_gun(stage, target))
        } else if object.is_none() || aimed_at == object || action == PlayerAction::KnockOver {
            self.find_speaker(stage, action, object, near)
        } else {
            None
        };
        if self.remarks.for_all <= 0.0 && action == PlayerAction::Strike {
            stage.people.forget_action(action);
        }
        let Some(speaker) = speaker else { return };
        let player = stage.player();
        if let Some(answer) = stage.people.answer(Subject::Occasion(action.occasion()), speaker, Some(player), false) {
            self.speak_to_player(stage, speaker, Some(answer), false);
        }
        self.remarks.for_all = stage.settings.between_remarks;
    }

    /// The first one near the player who wants to say something. They may start back, but nobody else does, and nobody at
    /// all while remarks have a pause.
    fn find_speaker<P: People + Witnesses>(
        &self,
        stage: &mut Stage<'_, P>,
        action: PlayerAction,
        object: Option<ReferenceKey>,
        near: &[(ReferenceKey, f32)],
    ) -> Option<ReferenceKey> {
        /// How many people are asked at most.
        const MOST: usize = 10;
        /// How near they are, in game units.
        const DISTANCE: f32 = 350.0;

        let witnesses: Vec<_> = near
            .iter()
            .take(MOST)
            .take_while(|(_, distance_squared)| *distance_squared < DISTANCE * DISTANCE)
            .map(|&(who, _)| who)
            .filter(|&who| can_remark(stage, who))
            .collect();
        if self.remarks.for_all > 0.0 {
            return None;
        }
        for who in witnesses {
            let owns = |object| stage.people.is_owner(object, who) && self.remarks.for_property <= 0.0;
            let speaks = !action.is_about_property() || object.is_some_and(owns);
            if action.startles() {
                flinch(stage, who, action);
            }
            if speaks {
                return Some(who);
            }
        }
        None
    }
}

/// Whether somebody says something if the player aims at them.
fn minds_gun<P: People>(stage: &mut Stage<'_, P>, who: ReferenceKey) -> bool {
    /// How far away they can be, in game units.
    const DISTANCE: f32 = 400.0;

    let player = stage.player();
    let Some(person) = stage.people.person(who) else { return false };
    person.rest != Rest::Sleeps
        && person.can_speak
        && (!person.is_talking || !person.has_line || stage.people.has_noticed(who, player, Priority::High))
        && !person.leaves_out.contains(Behavior::REACTS_TO_PLAYER)
        && stage.is_near(who, player, DISTANCE)
        && !person.life.is_dead()
        && !person.is_in_combat
}

/// Whether somebody near the player can say something about them.
fn can_remark<P: People>(stage: &mut Stage<'_, P>, who: ReferenceKey) -> bool {
    let player = stage.player();
    let Some(person) = stage.people.person(who) else { return false };
    !person.life.is_dead()
        && !person.is_in_combat
        && !person.is_in_command_mode
        && person.rest != Rest::Sleeps
        && stage.people.has_noticed(who, player, Priority::High)
        && !person.is_companion
        && !person.is_talking
        && !person.has_line
        && !person.leaves_out.contains(Behavior::REACTS_TO_PLAYER)
        && person.can_speak
}

/// Lets somebody start back from the player if they are very near.
fn flinch<P: People + Witnesses>(stage: &mut Stage<'_, P>, who: ReferenceKey, action: PlayerAction) {
    let player = stage.player();
    let is_near = stage.people.distance_squared(who, player) < stage.settings.flinch_distance.powi(2);
    if !is_near || !stage.people.sees(who, player, false, Priority::High) {
        return;
    }
    let Some(person) = stage.people.person(who) else { return };
    if person.interruption.is_none() && (!person.is_moving || stage.people.step_aside(who, player)) {
        stage.act(who, Deed::Flinch(action));
    }
}
