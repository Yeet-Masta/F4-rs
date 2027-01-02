//! What people do for a step, besides what they remember.

use f4_navigation::Hazard;
use f4_world::ReferenceKey;
use glam::Vec3;

use crate::packages::made::Flight;

/// Something that somebody does for a step, in the order in which to do it.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// Go on with the step so many places further, or back if it is negative. Behind the last one, the package is done.
    GoOn(i32),
    /// End what interrupts their package, and go on with that.
    EndInterruption,
    /// End only what they do first, and go on with their package.
    EndShortInterruption,
    /// Have the package end with the next interruption.
    MarkPackage,
    /// Look for the target of the package anew.
    FindTarget,
    /// Look for the place of the package anew.
    FindPlace,
    /// Have this as their target.
    TakeTarget(ReferenceKey),
    /// Look at somebody, and not at anybody else.
    Watch(ReferenceKey),
    /// Look at nobody in particular.
    StopWatching,
    /// Look at somebody, if nothing matters more.
    LookAt(ReferenceKey),
    /// Do not [look](Self::LookAt) at them any more.
    StopLooking,
    /// Look where they look now, without turning the body.
    HoldLook,
    /// Look wherever they go again.
    ReleaseLook,
    /// Turn to a position.
    TurnTo(Vec3),
    /// Say something to somebody.
    Say(Remark, ReferenceKey),
    /// Say what is left of what they say, or something else that fits, to somebody or to nobody in particular.
    KeepTalking(Option<ReferenceKey>),
    /// Play the animation with which somebody warns others.
    Gesture,
    /// Play the animation with which somebody takes something from another one.
    Take(ReferenceKey),
    /// Play the animation with which somebody cowers.
    Cower,
    /// Stop the animation that they play.
    StopIdle,
    /// Run from now on.
    Run,
    /// Walk from now on.
    WalkOn,
    /// Walk or run, by how far it still is. Who walks begins to run `far` away. Who runs goes on until they are `near`.
    Hurry {
        /// In game units.
        near: f32,
        /// In game units.
        far: f32,
    },
    /// Get up from furniture.
    GetUp,
    /// Come to a halt.
    Halt,
    /// Go somewhere.
    Walk(Walk),
    /// Keep away from something.
    Retreat(Retreat),
    /// Go to somebody, until they are so near, in game units.
    Approach(ReferenceKey, f32),
    /// Go to where they guard something.
    TakePost(Post),
    /// Go to the place of the package.
    Travel {
        /// Whether they run.
        runs: bool,
    },
    /// Set out to the place of the package, at the usual pace.
    SetOut,
    /// Follow their target.
    Follow,
    /// Be somewhere else at once.
    Appear(Vec3),
    /// Get out of their power armor.
    LeavePowerArmor,
    /// Draw their weapon.
    DrawWeapon,
    /// Put their weapon away.
    LowerWeapon,
    /// Hold their weapon ready from now on, or not any more.
    StayAlert(bool),
    /// Aim at somebody.
    AimAt(ReferenceKey),
    /// Notice somebody, whether they can or not.
    Notice(ReferenceKey),
    /// Count as one who guards a thing.
    GuardThing(ReferenceKey),
    /// Put their weapon away at once.
    PutWeaponAway,
    /// [Begin to flee](Flight::begin).
    Flee(Flight),
    /// Look for a [door](crate::packages::made::Escape::find_door) through which to flee.
    FindDoor,
    /// Run away from everybody [whom they avoid](crate::packages::made::Escape::hazards), wherever that leads.
    RunAway {
        /// How far, in game units.
        distance: f32,
        /// How near to the end of the way is enough.
        radius: f32,
    },
    /// Load what their next spell needs.
    PrepareSpell,
    /// Cast it on themselves, and have no next one any more.
    CastSpell,
    /// Flee from somebody else too.
    Avoid(ReferenceKey),
    /// Be done with what they do for the package, and look for another one.
    Finish,
    /// Give up the package, as nobody has it again, and look for another one.
    Drop,
    /// Do not wait any more, whatever the package says.
    StopWaiting,
    /// Run after whom they pursue.
    Pursue,
    /// Let an alarm be.
    StopAlarm,
    /// Somebody does not flee from them any more.
    Reassure(ReferenceKey),
    /// Tell everybody that somebody is where they may not be, which is a crime from then on.
    ReportTrespass(ReferenceKey),
    /// Quests learn that they arrest somebody, for a crime of a kind by its number.
    ReportArrest(ReferenceKey, i8),
    /// Their faction has the player as an enemy from now on, or not any more.
    MakeEnemy(bool),
    /// The player wakes up.
    WakePlayer,
    /// The player's conversation with somebody else ends.
    EndConversation(ReferenceKey),
    /// Stop to talk themselves.
    StopTalking,
    /// Alarms are over for somebody, and nobody fights them any more.
    SettleAlarm(ReferenceKey),
    /// Be as fast at the end of their way as they are now.
    PassGoal,
    /// Remember that they did the package today.
    RememberDay,
    /// Play an animation that fits, if they are free to.
    PlayIdle,
    /// Fight somebody.
    Fight(ReferenceKey),
}

/// What somebody says for a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Remark {
    /// They watch a fight.
    ObservesCombat,
    /// They flee.
    Flees,
    /// Somebody should leave.
    Trespass,
    /// Somebody took something.
    Theft,
    /// Somebody has a hand in their pocket.
    Pickpocket,
}

/// Where somebody goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk {
    /// Where to, in the room or world in which they are.
    pub position: Vec3,
    /// How near is near enough, in game units. Nothing if what is usual for ways counts.
    pub radius: Option<f32>,
    /// Whether they walk, whatever is usual for the package.
    pub walks: bool,
}

/// Where somebody stands who guards something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Post {
    /// What it is near to.
    pub goal: PostGoal,
    /// How near is near enough, in game units.
    pub radius: f32,
}

/// What a [`Post`] is near to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PostGoal {
    /// The place from where they warn others.
    WarningPlace,
    /// Where they were put in the editor.
    Start,
    /// Somebody or something.
    Reference(ReferenceKey),
}

/// How somebody keeps away from something, wherever that leads.
#[derive(Clone, Debug, PartialEq)]
pub struct Retreat {
    /// How far away is far enough, in game units.
    pub distance: f32,
    /// How near to the end of the way is enough.
    pub radius: f32,
    /// What to keep away from. Without anything, it is the target.
    pub hazards: Vec<Hazard>,
    /// What they look at once they are there.
    pub faces: Option<Vec3>,
    /// Whether they run, whatever is usual for the package.
    pub runs: bool,
}
