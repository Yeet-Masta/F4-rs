//! What others have to do for somebody who is hurt.

use f4_world::ActorKey;
use glam::Vec3;

use super::{Lying, Remains, Stumble, limbs::Arm};

/// What [`Hurt`](super::Hurt) needs from the rest of the game.
pub trait Others {
    /// Does one thing. Much of it does not apply to everybody, such as to silence a gun: then nothing happens.
    fn act(&mut self, deed: Deed);

    /// Lets them begin an animation. Returns whether it begins.
    fn animate(&mut self, animation: Animation) -> bool;

    /// How strongly a push of this force lets them stagger who cannot be knocked over, from 0 to 4. Levels and perks
    /// count.
    fn stagger_strength(&mut self, force: i32) -> u8;
}

/// An animation, by what it is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Animation {
    /// Staggers from a blow, or stumbles over something.
    Stagger(Stumble),
    /// Recoils from a blow that somebody held off.
    Recoil {
        /// Whether it is the long animation.
        is_large: bool,
    },
    /// Holds off a blow.
    Block,
    /// Is knocked over.
    KnockOver,
    /// Turns limp, away from this person.
    FallLimp(Option<ActorKey>),
    /// Both legs give way.
    LegsGiveWay,
}

/// One thing that somebody else has to do. It is about the one who is hurt unless it says something else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    // For the behavior graph.
    /// Tell the graph how strongly they stagger: `staggerMagnitude`.
    SetStaggerStrength(f32),
    /// Keep in the graph in which direction they walk as they begin to stumble: `Direction` goes to
    /// `InitialStumbleDirection`.
    KeepStumbleDirection,
    /// Tell the graph which [kind](f4_forms::body::BodyPartNumbers::kind) of part was hit: `HitReactionBodyPart`.
    SetHitPart(u8),
    /// Tell the graph that they get up from the ground: `GetUpType` becomes 1.
    SetGetUpType,
    /// Let the graph go on for this many seconds at once.
    UpdateGraph(f32),

    // Their body.
    /// Count as something that moves by itself, also what hangs on them.
    FreeAttachments,
    /// Let bones move that an animation held.
    UnlockBones,
    /// Give the physics of the place to the behavior graph.
    EnterPhysics,
    /// Let other things touch them as they touch dead bodies.
    TouchAsDead,
    /// Turn into a ragdoll, which still follows an animation.
    BeginRagdoll,
    /// Be no ragdoll any more.
    EndRagdoll,
    /// Be moved by animations again, and be touched as a living body.
    FollowAnimations,
    /// Let the joints of the ragdoll follow how it is now.
    UpdateJoints,
    /// Take what hangs on them out of physics.
    RemoveAttachments,
    /// Let each part of the ragdoll weigh as much as at the start.
    RestoreMass,
    /// Join the parts of the body to one.
    JoinParts,
    /// Let those parts go again.
    SeparateParts,
    /// Get ready to keep the ragdoll out of walls.
    PrepareRagdoll,
    /// Move the parts of the model to where the bones are.
    UpdateModel,
    /// Push the whole body away from a place.
    PushAway {
        /// That place.
        from: Vec3,
        /// How strongly.
        force: f32,
    },
    /// Push the capsule that walks, for those without a ragdoll.
    PushWalker {
        /// In game units per second.
        velocity: Vec3,
        /// For how long.
        seconds: f32,
    },
    /// Let the capsule stay low where they lie.
    LowerWalker,
    /// Take the capsule out of physics.
    RemoveWalker,
    /// Let the capsule stand still at once. If it `holds`, nothing else moves it either until this comes again.
    StopWalker {
        /// Whether it does.
        holds: bool,
    },
    /// Turn to this heading at once.
    SetHeading(f32),
    /// Saves have to have the place of their body from now on.
    SaveBody,
    /// Saves do not need it any more.
    SaveBodyNoMore,
    /// Forget where the parts of the ragdoll lay when it was saved.
    ForgetRagdoll,

    // What they do.
    /// Throw them over soon, outside of what runs now: [`throw`](super::Hurt::throw).
    QueueThrow {
        /// From where.
        from: Vec3,
        /// How strongly.
        force: f32,
    },
    /// Let them get up soon, outside of what runs now: [`stand_up`](super::Hurt::stand_up).
    QueueStandUp,
    /// Paralyze them soon, outside of what runs now: [`paralyze`](super::Hurt::paralyze).
    QueueParalyze,
    /// Look soon what becomes of the body, outside of what runs now: [`apply_change`](super::Hurt::apply_change).
    QueueChange,
    /// Cry out soon, outside of what runs now: [`feel_pain`](super::Hurt::feel_pain).
    QueuePain(super::Cry),
    /// Get out of what they use, at once.
    LeaveFurniture {
        /// Whether also of something from which they cannot get up, such as a mount that flies.
        always: bool,
    },
    /// End what they cast.
    StopCasting,
    /// Take away the flashes of their gun.
    EndMuzzleFlashes,
    /// Stop talking at once.
    StopTalking,
    /// Stop in the middle of what they say.
    HoldVoice,
    /// Go on with it.
    ResumeVoice,
    /// Let the eyes follow what there is to see, or not.
    MoveEyes(bool),
    /// Close the eyes and let the face be still, as a dead one.
    StillFace,
    /// Let the face move again.
    WakeFace,
    /// Remember when somebody looked at them last.
    NoteTime,
    /// Hold on to no weapon any more that they dropped as they fell.
    ForgetDroppedWeapons,
    /// Draw the weapon, or put it away, as the posture says.
    UpdateWeapon,
    /// Look at nothing in particular.
    ForgetLookTarget,
    /// Be dying from now on.
    BeginDying,
    /// Be dead after this many seconds.
    WaitForDeath(f32),

    // The player.
    /// Look from outside at how the player is down, or end that.
    WatchDown(bool),
    /// Make the picture blur, this much.
    BlurPicture(f32),
    /// Let the controller shake.
    Shake {
        /// From 0 to 1.
        strength: f32,
        /// For how long.
        seconds: f32,
    },

    // Talking and walking.
    /// Cry out.
    CryOut,
    /// Stop where they are.
    Halt,
    /// Begin a package that makes way for this person.
    MakeWay {
        /// Who bumped into them.
        bumper: ActorKey,
        /// Whether it interrupts what they do, and not only waits for its turn.
        interrupts: bool,
    },
    /// Choose something else to do with the hands and the head.
    ChooseIdle,
    /// Show that somebody ran into them.
    PlayBumped,
    /// Say something to who bumped into them.
    Complain(ActorKey),
    /// Forget what the player did just now.
    IgnorePlayerDeed,
    /// Follow this way.
    Follow(super::Way),
    /// Look where they look now, while they walk elsewhere.
    KeepLooking,
    /// End an animation that stands in the way of walking.
    StopIdle,
    /// Go on to the next step of the package.
    NextStep,
    /// Turn to this place, if it is not within this angle already.
    TurnTo {
        /// The place.
        place: Vec3,
        /// The angle in radians.
        within: f32,
    },

    // Turning to something else.
    /// Hide the body or a part of it.
    Hide(Remains),
    /// Forget the parts of the model, and that they had a face.
    ForgetModel,
    /// Take the whole body out of physics.
    LeavePhysics,
    /// Be dead now, with all that follows.
    FinishDeath,
    /// Let both legs count as crippled: their conditions become 0.
    CrippleLegs,
    /// Let go of what they hold or wear beside weapons, such as a torch.
    DropExtras,
    /// Put away what needs the arm with this condition.
    FreeArm(Arm),
    /// Change how much they are paralyzed by this.
    ChangeParalysis(f32),
}

impl Lying {
    /// Where the feet point, if they get up now: nobody gets up with the head first.
    pub(super) fn heading(&self) -> Option<f32> {
        let way = if self.is_on_back { -self.to_head } else { self.to_head };
        f4_core::maths::heading(way)
    }
}
