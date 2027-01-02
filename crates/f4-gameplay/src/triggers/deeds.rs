//! What others have to know and do for somebody whose animation triggers something.

use f4_ai::{
    combat::attacks::{AttackState, EquipIndex},
    life::Flight,
    packages::tree::use_object::activation::Rest,
};
use f4_core::name::Name;
use f4_forms::{Link, furnishing::AnimationObject, sound::Sound};
use f4_world::{ActorKey, ReferenceKey};
use glam::Vec3;

/// What [`Animated`](super::Animated) needs from the rest of the game.
///
/// Questions come in the middle of the deeds, as some answers depend on what was done before.
pub trait Others {
    /// Does one thing.
    fn act(&mut self, deed: Deed);

    /// Lets them begin an animation. Returns whether it begins.
    fn animate(&mut self, animation: Animation) -> bool;

    /// The weapon in this slot.
    fn weapon(&self, slot: EquipIndex) -> Option<Weapon>;

    /// All weapons that they have in their hands, in the order in which they took them.
    fn weapons(&self) -> Vec<Weapon>;

    /// How far an attack with what is in this slot has come, or a blow if nothing is there.
    fn attack_state(&self, slot: EquipIndex) -> AttackState;

    /// How much closer they look along a bow in this slot: what perks make of 0.
    fn bow_zoom(&mut self, slot: EquipIndex) -> f32;

    /// What they cast by one way, if they can cast by it at all.
    fn casting(&self, channel: Channel) -> Option<Casting>;

    /// Lets go of what they cast. Returns whether it comes out.
    fn release(&mut self, channel: Channel) -> bool;

    /// The furniture that they want to use, or use.
    fn reserved(&self) -> Option<Furniture>;

    /// The furniture that they use, from when they get on it until they have left it.
    fn occupied(&self) -> Option<Furniture>;

    /// With what they share an animation, such as their furniture.
    fn interacts_with(&self) -> Option<ReferenceKey>;

    /// Hides a bone with all that hangs on it, or shows it again. Returns whether there is such a bone.
    fn hide_bone(&mut self, of: ReferenceKey, bone: Name, hides: bool) -> bool;

    /// Whether the model of something has a node of this name.
    fn has_node(&self, of: ReferenceKey, node: Name) -> bool;

    /// Hides their weapons for the sake of the animation, or shows them again. Returns whether there were any.
    fn hide_weapons(&mut self, hides: bool) -> bool;

    /// Whom or what they would grab from the air with this bone. It needs a body on both sides.
    fn prey(&self, bone: Name) -> Option<Prey>;

    /// The thing for a hand with this editor name.
    fn object(&self, name: Name) -> Option<Link<AnimationObject>>;

    /// The player heals whom they told a companion to heal. Returns whether that worked.
    fn heal_target(&mut self) -> bool;
}

/// An animation that somebody else begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Animation {
    /// The one with which a behavior graph begins: `ActionInitializeGraphToBaseState`.
    Base,
    /// A small gesture: `ActionIdleFlavor`. The graph's variable for which one it is goes back to -1 afterwards.
    Flavor(Option<i32>),
}

/// A weapon that somebody has in their hands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weapon {
    /// How far an attack with it has come.
    pub attack: AttackState,
    /// Whether it goes on firing.
    pub is_automatic: bool,
    /// Attacking with it.
    pub attack_sound: Option<Link<Sound>>,
    /// Drawing it.
    pub equip_sound: Option<Link<Sound>>,
    /// Putting it away.
    pub unequip_sound: Option<Link<Sound>>,
    /// Changing to it quickly.
    pub fast_equip_sound: Option<Link<Sound>>,
}

/// One of the ways by which actors cast.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    /// The left hand.
    Left,
    /// The right hand.
    Right,
    /// The voice, for shouts.
    Voice,
}

/// What somebody casts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Casting {
    /// Whether something was chosen that is cast.
    pub has_spell: bool,
    /// Whether it waits for its animation, which is `Progress::Requested` of [`cast`](crate::magic::cast).
    pub is_requested: bool,
}

/// A piece of furniture, as far as sitting down and getting up need it.
#[derive(Clone, Debug, PartialEq)]
pub struct Furniture {
    /// Which one it is.
    pub key: ReferenceKey,
    /// Whether it is a power armor that one gets into.
    pub is_power_armor: bool,
    /// Whether it is a terminal.
    pub is_terminal: bool,
    /// From where the player sees who sits there.
    pub view: View,
    /// Whether it lets the player change the view all the same, once they sit.
    pub allows_other_view: bool,
    /// Whether it took controls from the player who got on it.
    pub limits_controls: bool,
    /// Whether one can fight while using it.
    pub allows_combat: bool,
    /// Whether an animation only plays once all places are taken.
    pub waits_until_full: bool,
    /// Whether it has a place left.
    pub has_free_place: bool,
    /// Who uses which place.
    pub users: Vec<Option<ActorKey>>,
}

/// From where the player sees somebody who sits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// As they like.
    #[default]
    Any,
    /// Only through their eyes.
    FirstPerson,
    /// Only from outside.
    ThirdPerson,
}

/// Whom or what somebody grabs from the air.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prey {
    /// Who, if it is somebody.
    pub actor: Option<ActorKey>,
    /// Whether their death has to wait for something.
    pub is_death_held: bool,
}

/// One thing that somebody else has to do. It is about the one who is animated unless it says something else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    // Attacks.
    /// An attack with what is in this slot has come so far.
    SetAttack(EquipIndex, AttackState),
    /// Forget which attack they make.
    ForgetAttack,
    /// Everything that follows from a blow that misses too: noise, and what it costs.
    Swing(EquipIndex),
    /// Hit what the weapon reaches now.
    Strike(EquipIndex),
    /// Let others see the blow coming.
    AnnounceStrike(EquipIndex),
    /// Shoot or throw.
    Fire(EquipIndex),
    /// Let bits fly out of a creature that shoots, if the graphics card can draw them.
    ShowDebris(EquipIndex),
    /// Load the gun.
    Reload(EquipIndex),
    /// Show that the player begins to load a gun, or is done. It means nothing for others.
    ShowReloading(bool),
    /// Let an empty shell fall out of the gun.
    EjectShell(EquipIndex),
    /// Put the model of what is thrown into the hand.
    AttachWeapon(EquipIndex),
    /// Take it out of the hand.
    DetachWeapon(EquipIndex),
    /// Put an arrow on the string.
    AttachArrow(EquipIndex),
    /// Take it away.
    DetachArrow(EquipIndex),
    /// The [gun](f4_ai::life::Posture::gun) is held in another way now.
    NoteGun,
    /// Hold the gun before the eyes, or no longer.
    SetSighted(bool),
    /// Begin to raise the gun before the eyes, or to lower it.
    Aim(bool),
    /// Be ready with the weapon in hand, or with it away, as the animation is over.
    FinishWeapon {
        /// Whether it is out.
        is_out: bool,
    },
    /// Sneak, or stop.
    Sneak(bool),

    // Magic.
    /// Begin to charge what they cast.
    Charge(Channel),
    /// A shout has come so far.
    SetVoice(VoiceStep),
    /// Nobody shouts again before this many seconds are over.
    RestVoice(f32),
    /// Break off the shout.
    EndShout,
    /// Let the controller shake for this variation of a shout.
    RumbleShout(u32),
    /// Break off everything that they cast.
    InterruptCast {
        /// Whether magic is given back that was paid. It is not if they stagger.
        refunds: bool,
    },
    /// Obey who summoned them.
    ObeySummoner,

    // Furniture.
    /// They sit, sleep or stand.
    Rest {
        /// What they do.
        rest: Rest,
        /// Whether all that belongs to it follows, as for those near the player. Otherwise only their posture changes.
        is_near: bool,
    },
    /// Share the animation of their furniture from now on, in their final place.
    FinishEntering,
    /// Leave that animation, in their final place.
    FinishLeaving,
    /// Turn to somebody in this power armor.
    EnterPowerArmor(ReferenceKey),
    /// Turn to somebody without one.
    LeavePowerArmor,
    /// The player has control of themselves again, as no package leads them any more.
    FreePlayer,
    /// Offer to wait or to sleep.
    OfferWait(ReferenceKey),
    /// Give back some controls that this furniture took from the player as they got on it: to walk, to use things, to
    /// fight, to open menus, and V.A.T.S.
    EaseControls {
        /// The furniture.
        furniture: ReferenceKey,
        /// Whether the player can change between the two views again.
        allows_other_view: bool,
    },
    /// Forbid the player to fight.
    ForbidFighting(ReferenceKey),
    /// Give back all controls that this furniture took.
    RestoreControls(ReferenceKey),
    /// Show what is on this terminal.
    ShowTerminal(ReferenceKey),
    /// Close the menu of a workbench.
    CloseWorkbench,
    /// Move with a node of this furniture.
    AttachTo(ReferenceKey, Name),
    /// No longer do.
    Detach,
    /// Get out of what they use at once, as soon as nothing runs that minds.
    LeaveFurniture,
    /// They and who they ride are no longer getting on or off.
    EndMounting(ActorKey),

    // The camera.
    /// Let animations alone move the camera in the first person, or no longer.
    OverrideCamera(bool),
    /// Look at the drawn weapon as the camera does then.
    ShowWeaponDrawn,
    /// The camera for furniture ends.
    EndFurnitureCamera {
        /// Whether they have just sat down, and have not got up.
        has_entered: bool,
    },
    /// Go back to the camera from before they sat down.
    ReturnCamera,
    /// Look at the Pip-Boy with the camera, which has to wait until its first start is over.
    HoldPipboyCamera,
    /// Let the camera follow the animation with this name.
    AnimateCamera {
        /// Its name.
        name: Name,
        /// Whether it begins where the camera is.
        from_here: bool,
    },
    /// No longer let it follow an animation.
    EndCameraAnimation,
    /// Let the arms take over how far the player looks up and down in the first person, or no longer.
    OverridePitch(bool),
    /// Look straight ahead.
    LevelCamera,
    /// Shake all cameras nearby.
    ShakeCamera {
        /// How strongly.
        strength: f32,
        /// For how many seconds.
        seconds: f32,
        /// How often.
        frequency: f32,
    },
    /// Look closer along a bow, or no longer.
    ZoomBow(bool),
    /// Let the time of the world go this much faster.
    SetTimeFactor(f32),
    /// The player aims, or stops. Scripts and tutorials ask for it.
    NoteSights(bool),
    /// One hears how they hold their breath to aim, or breathe out.
    Breathe {
        /// Whether they hold it.
        holds: bool,
    },
    /// Tell quests that the player aims at somebody.
    TellAimedAt(ActorKey),

    // The body.
    /// Fly in another way from the next step on.
    Fly(Flight),
    /// Let bodies touch them as for grabbing somebody in the air, or as usual.
    TouchAsGrabber(bool),
    /// Begin what they do in the air.
    BeginFlightAction,
    /// Tie whom they grabbed to a bone, or untie them. The graph's variable `ConstraintOffset` says where at the bone.
    Tie {
        /// The bone.
        bone: Name,
        /// Whether they are tied.
        holds: bool,
        /// The factor for the mass of who was grabbed, as long as this lasts.
        mass_factor: f32,
    },
    /// Be at this place, and look there.
    Land {
        /// The place.
        place: Vec3,
        /// Where they look, in radians from north.
        heading: f32,
    },
    /// Note on this marker that somebody has fallen there. The meaning of the flag for it is not known.
    UseCrashMarker(ReferenceKey),
    /// Plough the ground where they slide along.
    PloughGround,
    /// The head no longer follows what they look at.
    ForgetLookTarget,
    /// Be moved in this way.
    MoveBy(Mover),
    /// Tell the AI for fights that something else is going to [move](Self::MoveBy) them.
    AnnounceMover {
        /// What has moved them until now.
        before: Mover,
        /// What will.
        after: Mover,
    },
    /// Let blows that kill push the body, or not.
    AllowDeathPush(bool),
    /// Put the ragdoll back to where the animation has it.
    ResetRagdoll,
    /// Let the ragdoll enter the physics of the place.
    AddRagdoll,
    /// Let all other bodies of the model enter it.
    AddBodies,
    /// Take all bodies of the model out of it.
    RemoveBodies,
    /// Count as something that moves by itself, also what hangs on them.
    FreeAttachments,
    /// Give the physics of the place to the behavior graph.
    EnterPhysics,
    /// Let the joints of the ragdoll become firm within this many seconds.
    EaseJoints(f32),
    /// Turn into a ragdoll that the graph does not lead any more.
    BeginRagdoll,
    /// The behavior graph no longer has to go on also if nobody sees it.
    EndForcedGraph,
    /// The behavior graph stops.
    StopGraph,
    /// Let all bodies of the model fall and roll freely.
    FallApart,
    /// Put the capsule that walks where they stand and look, upright, and let it no longer spin.
    PlaceWalker,
    /// Only put it to where they are.
    MoveWalker,
    /// Find out at once how the ground tilts the body.
    UpdateTilt,
    /// Let the capsule stand, swim or fly.
    SetWalker(Walker),
    /// Put the capsule into physics, or take it out.
    AddWalker(bool),
    /// Tell the behavior graph that they stand on something: `bSyncJumpState` becomes false.
    EndJump,
    /// Tell scripts that the player swims.
    TellSwims,
    /// Magic has made them stand up.
    FinishReanimating,
    /// Move the bones by animations again, and touch others with them as a living body does.
    FollowAnimations,
    /// Count as standing soon.
    ClearKnocked,
    /// Others make way for the capsule, or not.
    SetBumper(bool),
    /// Let things be in their way, or not.
    SetCollision(bool),
    /// Let nothing pull them down, or let it.
    Float(bool),
    /// Let the body lean with the way.
    AllowPitch(bool),
    /// Jump.
    Jump {
        /// How high, in game units.
        height: f32,
    },

    // Life and death.
    /// Die now, and turn limp at once if there is a killer.
    Die {
        /// Who killed them.
        killer: Option<ActorKey>,
    },
    /// Somebody who was grabbed dies, and turns limp at once.
    KillPrey(ActorKey),
    /// The death of somebody who was grabbed no longer waits.
    ReleasePrey(ActorKey),
    /// Be dead, as the animation of dying is over.
    FinishDying,
    /// Cry out while dying.
    CryDying,
    /// Death has to wait, or no longer.
    HoldDeath(bool),
    /// Forget that it had to.
    ForgetHeldDeath,
    /// The deadly move is over. Who should die of it does.
    EndKillMove,
    /// Kill whom they bent over.
    KillSleeper,
    /// Throw somebody over, away from where the animated one stands.
    Throw {
        /// Whom. Nobody else means the animated one.
        whom: Option<ActorKey>,
        /// How strongly.
        force: f32,
    },

    // Animations with others.
    /// Take no part any more in any animation that they share.
    LeaveScenes,
    /// They, or somebody else, no longer keep in step with others in an animation that goes on.
    Desynchronize(Option<ActorKey>),
    /// Be allowed to leave a shared animation before its end.
    AllowEarlyExit,
    /// They and their furniture no longer share an animation.
    LeaveInteraction,

    // Talking.
    /// Stop talking.
    StopTalking,
    /// Say something to this person about fighting hand to hand.
    SayPairedAttack(Option<ActorKey>),
    /// Say the line that was recorded with the animation.
    StartVoice,
    /// Change whether they can be interrupted.
    SwitchInterruptible,
    /// Break off the line that the player waits for.
    InterruptLine,
    /// Show the feeling that the line has.
    ShowFeeling,

    // Sounds.
    /// Play a sound where they are.
    PlaySound(Link<Sound>),
    /// The sound that they make while they are awake.
    AwakeSound(AwakeSound),

    // Things.
    /// Load something for their hand.
    LoadObject(Link<AnimationObject>),
    /// Show it.
    DrawObject(Link<AnimationObject>),
    /// Do what one does to use this door.
    Activate(ReferenceKey),
    /// They have used the door that they remembered.
    ForgetDoor,
    /// The hand is where it has to be to use something.
    AllowActivation,
    /// The player goes on with what they use.
    GoOnActivating,
    /// Take this and hold it in the mouth, if it has a model. All of a stack is taken.
    Fetch(ReferenceKey),
    /// Nothing has to be fetched any more.
    ForgetFetched,
    /// Tell whoever waits that they hold something now.
    TellHolds,
    /// Use a stimpak.
    UseStimpak,
    /// Use a Stealth Boy.
    UseStealthBoy {
        /// Who uses it, if the player told somebody else to.
        by: Option<ActorKey>,
    },
    /// Nobody does anything more for the player's last order.
    ForgetHelper,
    /// The animation that belongs to what the player used in the Pip-Boy is done.
    ForgetPipboyItem,
    /// Show how the Pip-Boy starts.
    ShowPipboyBoot,
    /// Play the tape that is in the Pip-Boy.
    PlayHolotape,

    // What to do next.
    /// Choose something else to do with the hands and the head.
    PickNewIdle,
    /// Tell scripts that it is time for that.
    TellPicksIdle,
    /// Begin once more what they did before.
    RepeatIdle,
}

/// Where somebody lies who gets up, as the behavior graph has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Rising {
    /// They were dead, and magic lets them stand up.
    #[default]
    FromDeath,
    /// On the ground.
    FromGround,
    /// In water.
    FromWater,
    /// Nobody knows.
    Unknown,
}

impl Rising {
    /// What the graph's variable `GetUpType` says.
    pub fn from_number(number: i32) -> Self {
        match number {
            0 => Self::FromDeath,
            1 => Self::FromGround,
            2 => Self::FromWater,
            _ => Self::Unknown,
        }
    }
}

/// How far a shout has come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum VoiceStep {
    /// Nobody shouts.
    #[default]
    None = 0,
    /// The spell charges.
    Charging = 2,
    /// It is ready to come out.
    Ready = 4,
    /// It comes out.
    Releasing = 5,
}

/// What moves somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mover {
    /// Their own steps.
    Steps,
    /// The animation.
    Animation,
    /// The animation, but they can turn.
    AnimationWithTurning,
}

/// What a capsule that walks does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Walker {
    /// It is in the air until it finds the ground.
    InAir = 2,
    /// It swims.
    Swims = 5,
    /// It is that of a creature that only swims.
    OnlySwims = 6,
}

/// What happens to the sound that somebody makes while they are awake.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AwakeSound {
    /// It changes.
    Fade {
        /// How loud it becomes.
        volume: f32,
        /// Within how many milliseconds.
        milliseconds: u16,
    },
    /// It ends.
    Stop,
    /// It waits.
    Pause,
    /// It goes on.
    Resume,
}
