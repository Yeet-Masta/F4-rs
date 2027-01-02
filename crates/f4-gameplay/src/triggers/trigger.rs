//! What an event of an animation can trigger, by the names that the game's files use.

use std::{collections::HashMap, sync::LazyLock};

use f4_core::name::Name;

/// Declares the triggers with the names that files have for them.
macro_rules! triggers {
    ($($(#[$about:meta])* $trigger:ident = $name:literal,)*) => {
        /// Something that happens when an animation says so.
        ///
        /// [`Animated::trigger`](super::Animated::trigger) does it. Some are only for the player, and the files name
        /// them only there, but a mod could give them to anybody.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Trigger {
            $($(#[$about])* $trigger,)*
        }

        impl Trigger {
            /// All of them, in the order of the original.
            pub const ALL: &[Self] = &[$(Self::$trigger,)*];

            /// What files call it.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$trigger => $name,)*
                }
            }
        }
    };
}

triggers! {
    /// A blow with a weapon is on its way.
    WeaponSwing = "WeaponSwingHandler",
    /// From now on, the next blow or arrow can follow.
    NextAttackBegins = "AttackWinStartHandler",
    /// It is too late for another blow or arrow to follow.
    NextAttackEnds = "AttackWinEndHandler",
    /// A blow is over.
    AttackStop = "AttackStopHandler",
    /// They no longer recoil.
    RecoilStop = "RecoilStopHandler",
    /// The spell in the left hand comes out.
    ReleaseLeft = "LeftHandSpellFireHandler",
    /// The spell in the right hand comes out.
    ReleaseRight = "RightHandSpellFireHandler",
    /// The spell of a shout comes out.
    ReleaseVoice = "VoiceSpellFireHandler",
    /// The left hand begins to cast.
    ChargeLeft = "LeftHandSpellCastHandler",
    /// The right hand begins to cast.
    ChargeRight = "RightHandSpellCastHandler",
    /// The voice begins to cast.
    ChargeVoice = "VoiceSpellCastHandler",
    /// They begin to draw their weapons.
    BeginDraw = "WeaponBeginDrawHandler",
    /// They begin to put their weapons away.
    BeginSheathe = "WeaponBeginSheatheHandler",
    /// The weapon is in their hands.
    WeaponDrawn = "WeaponDrawHandler",
    /// The weapon is away.
    WeaponSheathed = "WeaponSheatheHandler",
    /// The animation takes the camera.
    CameraOverrideStart = "CameraOverrideStartHandler",
    /// The animation gives the camera back.
    CameraOverrideStop = "CameraOverrideStopHandler",
    /// A blow hits now.
    HitFrame = "HitFrameHandler",
    /// A blow will hit in a moment.
    AnticipateAttack = "AnticipateAttackHandler",
    /// They no longer stagger.
    StaggerStop = "StaggeredStopHandler",
    /// Somebody has sat down.
    Sit = "ChairEnterHandler",
    /// Somebody has lain down.
    Sleep = "BedEnterHandler",
    /// Somebody has got up from a seat.
    LeaveSeat = "ChairFurnitureExitHandler",
    /// Somebody has got up from a bed.
    LeaveBed = "BedFurnitureExitHandler",
    /// The player has sat down.
    PlayerSits = "PlayerChairEnterHandler",
    /// The player stands before a terminal.
    PlayerUsesTerminal = "PlayerTerminalEnterHandler",
    /// The player has lain down.
    PlayerSleeps = "PlayerBedEnterHandler",
    /// The player has got up from anything.
    PlayerLeavesFurniture = "PlayerFurnitureExitHandler",
    /// They die from an animation that they share with their killer.
    Kill = "KillActorHandler",
    /// They take off.
    TakeOff = "FlightTakeOffHandler",
    /// They fly along.
    Cruise = "FlightCruisingHandler",
    /// They stay in one place in the air.
    Hover = "FlightHoveringHandler",
    /// They land.
    Land = "FlightLandingHandler",
    /// They sit down somewhere high.
    Perch = "FlightPerchingHandler",
    /// They stand on the ground again.
    Landed = "FlightLandHandler",
    /// The animation of landing is over.
    LandingEnds = "FlightLandEndHandler",
    /// They do something else in the air.
    FlightAction = "FlightActionHandler",
    /// What they do in the air begins after its first animation.
    FlightActionBegins = "FlightActionEntryEndHandler",
    /// What they did in the air is over.
    FlightActionEnds = "FlightActionEndHandler",
    /// They grab somebody from the air.
    Grab = "FlightActionGrabHandler",
    /// They let go of whom they grabbed.
    LetGo = "FlightActionReleaseHandler",
    /// They fall out of the sky, and plough the ground.
    CrashLand = "FlightCrashLandStartHandler",
    /// The head follows what they look at.
    HeadTrackingOn = "HeadTrackingOnHandler",
    /// The head no longer does.
    HeadTrackingOff = "HeadTrackingOffHandler",
    /// A bow is drawn.
    BowDrawn = "BowDrawnHandler",
    /// An arrow is let go.
    BowRelease = "BowReleaseHandler",
    /// An arrow is on the string.
    ArrowAttach = "arrowAttachHandler",
    /// The arrow is taken from the string.
    ArrowDetach = "arrowDetachHandler",
    /// The player looks closer along a drawn bow.
    BowZoomStart = "BowZoomStartHandler",
    /// The player no longer does.
    BowZoomStop = "BowZoomStopHandler",
    /// What they cast is broken off.
    InterruptCast = "InterruptCastHandler",
    /// Somebody who was summoned has arrived.
    SummonEnds = "EndSummonAnimationHandler",
    /// It is time for something else to do with the hands and the head.
    PickNewIdle = "PickNewIdleHandler",
    /// The animation of dying is over.
    DeathStop = "DeathStopHandler",
    /// The hand has reached the door that they want to open.
    ActivationDone = "ActionActivateDoneHandler",
    /// They have got off what they rode.
    StopMountCamera = "StopHorseCameraHandler",
    /// A deadly move begins. Nothing follows from it.
    KillMoveStart = "KillMoveStartHandler",
    /// A deadly move is over.
    KillMoveEnd = "KillMoveEndHandler",
    /// An animation that they shared with others is over.
    PairedStop = "PairedStopHandler",
    /// The ground shakes: strength, seconds and frequency, with commas between.
    CameraShake = "CameraShakeHandler",
    /// They cry out as they die.
    DeathEmote = "DeathEmoteHandler",
    /// Their own steps move them from now on.
    MotionDriven = "MotionDrivenHandler",
    /// The animation moves them from now on.
    AnimationDriven = "AnimationDrivenHandler",
    /// The animation moves them, but they can turn.
    AllowRotation = "AllowRotationHandler",
    /// Their bones enter physics, and follow the animation.
    AddRagdoll = "AddRagdollHandler",
    /// Their bones leave physics.
    RemoveRagdoll = "RemoveRagdollHandler",
    /// They turn into a ragdoll that nothing else moves.
    TurnLimp = "RemoveCharacterControllerHandler",
    /// They begin to get up.
    GetUpStart = "GetUpStartHandler",
    /// They stand again.
    GetUpEnd = "GetUpEndHandler",
    /// They stand again after they were a ragdoll for a moment, once that state of the graph ends.
    RagdollAndGetUp = "RagdollAndGetUpHandler",
    /// They sit on what they ride, or stand beside it.
    MountEnd = "MountDismountEndHandler",
    /// Others make way for them.
    EnableBumper = "EnableCharacterBumperHandler",
    /// Others no longer do.
    DisableBumper = "DisableCharacterBumperHandler",
    /// Things are in their way again.
    EnableCollision = "EnableCollisionHandler",
    /// They go through everything.
    DisableCollision = "DisableCollisionHandler",
    /// They no longer fall.
    StartFloating = "StartFloatingHandler",
    /// They fall again.
    StopFloating = "StopFloatingHandler",
    /// Something for the hand is loaded: its name.
    LoadObject = "AnimationObjectLoadHandler",
    /// It is seen: its name.
    DrawObject = "AnimationObjectDrawHandler",
    /// The body leans up and down with the way.
    EnablePitch = "EnableCharacterPitchHandler",
    /// The body stays upright.
    DisablePitch = "DisableCharacterPitchHandler",
    /// They leave the ground.
    Jump = "JumpAnimEventHandler",
    /// They talk in the middle of something else. Nothing follows from it.
    IdleDialogueLock = "IdleDialogueEnterHandler",
    /// They go on with what they did before they talked.
    IdleDialogueUnlock = "IdleDialogueExitHandler",
    /// The camera follows an animation: its name.
    AnimatedCameraStart = "AnimatedCameraStartHandler",
    /// The camera follows an animation from where it is: its name.
    AnimatedCameraDeltaStart = "AnimatedCameraDeltaStartHandler",
    /// The camera no longer follows an animation.
    AnimatedCameraEnd = "AnimatedCameraEndHandler",
    /// They move with a part of their furniture: its name.
    AttachToFurniture = "NPCAttachHandler",
    /// They no longer do.
    DetachFromFurniture = "NPCDetachHandler",
    /// The arms take over how far the player looks up and down.
    PitchOverrideStart = "PitchOverrideStartHandler",
    /// The whole view does again.
    PitchOverrideEnd = "PitchOverrideEndHandler",
    /// The player looks straight ahead.
    ZeroPitch = "ZeroPitchHandler",
    /// A shot is fired.
    WeaponFire = "WeaponFireHandler",
    /// They begin to load a gun, or are done.
    ReloadState = "ReloadStateChangeHandler",
    /// The gun is full.
    ReloadComplete = "ReloadCompleteHandler",
    /// They raise a gun before the eyes, or lower it.
    SightedState = "SightedStateChangeHandler",
    /// The player does.
    PlayerSightedState = "PlayerSightedStateChangeHandler",
    /// They begin to shoot or throw, or are done.
    AttackState = "AttackStateHandler",
    /// The same with what is in the first slot.
    AttackState0 = "AttackStateHandler0",
    /// With what is in the second.
    AttackState1 = "AttackStateHandler1",
    /// With what is in the third.
    AttackState2 = "AttackStateHandler2",
    /// With what is in the fourth.
    AttackState3 = "AttackStateHandler3",
    /// With what is in the fifth.
    AttackState4 = "AttackStateHandler4",
    /// They begin to hold a gun without care, or stop.
    RelaxedState = "RelaxedStateChangeHandler",
    /// They begin to be on guard, or stop.
    AlertState = "AlertStateChangeHandler",
    /// They raise a gun, or stop.
    ReadyState = "ReadyStateChangeHandler",
    /// They point a gun down, or stop.
    GunDownState = "GunDownStateChangeHandler",
    /// They begin to sneak, or stop.
    SneakState = "SneakStateChangeHandler",
    /// The player does.
    PlayerSneakState = "PlayerSneakStateChangeHandler",
    /// The player goes on with what they use.
    LoopingActivate = "LoopingActivateHandler",
    /// The behavior graph begins anew.
    ReevaluateGraph = "ReevaluateGraphStateHandler",
    /// A bone of them is seen again: its name.
    UncullBone = "UncullBoneHandler",
    /// A bone of their furniture is hidden: its name.
    CullFurnitureBone = "CullFurnitureBoneHandler",
    /// It is seen again: its name.
    UncullFurnitureBone = "UncullFurnitureBoneHandler",
    /// Their weapons are hidden.
    CullWeapons = "CullWeaponsHandler",
    /// They are seen again.
    UncullWeapons = "UncullWeaponsHandler",
    /// The body turns with the look.
    TurnToLookOn = "HeadTrackingRotationOnHandler",
    /// It no longer does.
    TurnToLookOff = "HeadTrackingRotationOffHandler",
    /// It is time for a small gesture: which one, as a number.
    IdleFlavor = "IdleFlavorHandler",
    /// The hand has reached what they use.
    PerformActivation = "PerformActivationHandler",
    /// They hold what they fetch.
    AttachReference = "AttachReferenceHandler",
    /// The Pip-Boy starts for the first time.
    PipboyBoot = "PipboyBootSequenceHandler",
    /// The tape is in the Pip-Boy.
    HolotapeLoaded = "HolotapeLoadedHandler",
    /// The face shows what it should.
    FaceEmotion = "FaceEmotionalIdleHandler",
    /// The needle of a stimpak is in.
    UseStimpak = "UseStimpakHandler",
    /// A Stealth Boy is switched on.
    UseStealthBoy = "UseStealthBoyHandler",
    /// The sound that they make as long as they are awake changes: how loud, and within which time.
    FadeAwakeSound = "AwakeSoundFadeHandler",
    /// It ends.
    StopAwakeSound = "AwakeSoundStopHandler",
    /// It waits.
    PauseAwakeSound = "AwakeSoundPauseHandler",
    /// It goes on.
    ResumeAwakeSound = "AwakeSoundResumeHandler",
    /// They say something to whom they fight hand to hand.
    PairedAttackLine = "PairedAttackDialogueHandler",
    /// The thing to throw is in their hand.
    WeaponAttach = "WeaponAttachHandler",
    /// It has left the hand.
    WeaponDetach = "WeaponDetachHandler",
    /// They say the line that was recorded with the animation.
    StartVoice = "StartPCapVoiceHandler",
    /// A shell falls out of the gun.
    EjectShell = "EjectShellCasingHandler",
    /// They kill whom they bent over in the sleep.
    SandmanKill = "SandManKillHandler",
    /// They are knocked over.
    Knockdown = "KnockdownHandler",
    /// They knock over whom they fight.
    KnockdownTarget = "KnockdownTargetHandler",
    /// They cannot die as long as the animation needs them.
    HoldDeath = "SyncDeferDeathHandler",
    /// They may leave an animation that they share before it ends.
    EarlyExit = "SyncEarlyExitHandler",
    /// Nothing interrupts what they do from now on, or something does again.
    DoNotInterrupt = "DoNotInterruptAnimationHandler",
    /// One hears how the player takes another weapon quickly.
    FastEquipSound = "PlayerFastEquipSoundHandler",
    /// They and their furniture no longer share an animation.
    DesyncInteraction = "DesyncInteractionHandler",
    /// Whether they aim has to be as the behavior graph has it.
    UpdateSighted = "UpdateSightedHandler",
}

impl Trigger {
    /// The one that files call `name`, in any case.
    pub fn named(name: Name) -> Option<Self> {
        static NAMED: LazyLock<HashMap<Name, Trigger>> =
            LazyLock::new(|| Trigger::ALL.iter().map(|trigger| (Name::new(trigger.name()), *trigger)).collect());
        NAMED.get(&name).copied()
    }
}
