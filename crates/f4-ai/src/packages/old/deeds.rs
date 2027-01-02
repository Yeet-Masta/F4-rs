//! What people do for a step, besides what they remember.

use f4_navigation::Hazard;
use f4_world::ReferenceKey;
use glam::Vec3;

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
    /// Have this as their target.
    TakeTarget(ReferenceKey),
    /// Look at somebody, and not at anybody else.
    Watch(ReferenceKey),
    /// Look at nobody in particular.
    StopWatching,
    /// Look where they look now, without turning the body.
    HoldLook,
    /// Look wherever they go again.
    ReleaseLook,
    /// Turn to a position.
    TurnTo(Vec3),
    /// Say something to somebody.
    Say(Remark, ReferenceKey),
    /// Play the animation with which somebody warns others.
    Gesture,
    /// Play the animation with which somebody takes something from another one.
    Take(ReferenceKey),
    /// Stop the animation that they play.
    StopIdle,
    /// Run from now on.
    Run,
    /// Get up from furniture.
    GetUp,
    /// Come to a halt.
    Halt,
    /// Go somewhere.
    Walk(Walk),
    /// Keep away from something.
    Retreat(Retreat),
    /// Go to the place of the package.
    Travel {
        /// Whether they run.
        runs: bool,
    },
    /// Follow their target.
    Follow,
    /// Be somewhere else at once.
    Appear(Vec3),
    /// Get out of their power armor.
    LeavePowerArmor,
    /// Put their weapon away at once.
    PutWeaponAway,
    /// Fight somebody.
    Fight(ReferenceKey),
}

/// What somebody says for a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Remark {
    /// They watch a fight.
    ObservesCombat,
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
