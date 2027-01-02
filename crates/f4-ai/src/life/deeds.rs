//! What others have to do when somebody dies, falls down or comes back to life.

use f4_world::ActorKey;

use super::LifeState;

/// What [`ActorLife`](super::ActorLife) needs from the rest of the game.
///
/// It calls [`act`](Self::act) in the order of the original. Whoever implements this can do each thing at once, or
/// keep them in a list. Only [`animate`](Self::animate) has an answer that matters for what comes next.
pub trait Others {
    /// Does one thing. Much of it does not apply to everybody, such as to silence a radio: then nothing happens.
    fn act(&mut self, deed: Deed);

    /// Lets the actor begin an animation. Returns how many seconds it takes, or nothing if it does not begin.
    fn animate(&mut self, animation: Animation) -> Option<f32>;

    /// How somebody is doing who has to do with the actor's death.
    fn person(&self, key: ActorKey) -> Person;

    /// A random number below `count`.
    fn random_below(&mut self, count: u32) -> u32;
}

/// Somebody who has to do with an actor's death.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Person {
    /// Whether they follow the player.
    pub is_companion: bool,
    /// Whether they stand in for the player in V.A.T.S.
    pub stands_for_player: bool,
    /// Who commands them.
    pub commander: Option<ActorKey>,
    /// Whether they sneak.
    pub is_sneaking: bool,
    /// Whether the actor could defend themselves: they do not fight, or they fight this person.
    pub is_known_enemy: bool,
    /// Whether the actor would attack this person even if that is no crime to answer.
    pub is_attacked_on_sight: bool,
}

/// An animation, by what it is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Animation {
    /// Goes down on their knees.
    FallDown,
    /// Gets up from there.
    GetUp,
    /// Dies, for somebody with this partner or killer.
    Die(Option<ActorKey>),
    /// Dies in the way of those who have no better one.
    DieSimply(Option<ActorKey>),
    /// Is hit deadly for the first time while death is [held back](super::Deferral::hold).
    AlmostDie,
    /// Passes out.
    PassOut,
    /// Comes to.
    ComeTo,
    /// Is as at the start, without a transition.
    BeginAnew,
}

/// What others hear of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// Scripts: somebody went down on their knees.
    FellDown,
    /// Listeners in the game: an actor who cannot be killed went down.
    Bleedout,
    /// Scripts: somebody begins to die.
    Dying {
        /// Who did it.
        killer: Option<ActorKey>,
    },
    /// Scripts: somebody is dead.
    Dead {
        /// Who did it.
        killer: Option<ActorKey>,
    },
    /// Scripts: somebody would have died, but death is held back.
    DeathDeferred {
        /// Who did it.
        killer: Option<ActorKey>,
    },
    /// Listeners in the game: somebody was killed.
    Killed {
        /// Who did it.
        killer: Option<ActorKey>,
    },
    /// Quests that wait for a death.
    Story {
        /// Who did it.
        killer: Option<ActorKey>,
    },
    /// Scripts: somebody passed out, or came to.
    Consciousness {
        /// Whether they passed out.
        is_lost: bool,
    },
    /// Listeners in the game: the player's state changed.
    PlayerState(LifeState),
    /// Listeners in the game: the player dies.
    PlayerKilled {
        /// Who did it.
        killer: Option<ActorKey>,
        /// How much the last blow took.
        damage: f32,
    },
}

/// A part of an actor that saves only have if it changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Saved {
    /// How much they live.
    Life,
    /// The place of their body, as physics moved it.
    Body,
    /// Limbs that are off.
    Limbs,
}

/// How a dead body gets its first push.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Push {
    /// Only if it hardly moves: just enough so that it does not stay in the air.
    AtLeast,
    /// From the blow.
    Blow {
        /// Who dealt it.
        attacker: Option<ActorKey>,
        /// How strong it was.
        force: f32,
        /// What it is multiplied with if it was magic.
        magic_factor: f32,
    },
    /// On in the direction in which they moved, or forward if they stood.
    Onward {
        /// How fast.
        speed: f32,
    },
    /// Forward.
    Forward {
        /// How fast.
        speed: f32,
    },
}

/// One thing that somebody else has to do. It is about the actor themselves unless it says something else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Tell others.
    Tell(News),
    /// Saves have to have this from now on.
    Save(Saved),
    /// Saves do not need this any more.
    SaveNoMore(Saved),

    // What they think and do.
    /// Forget where to go.
    StopWalking,
    /// Stop fighting.
    StopFighting,
    /// Stop talking at once.
    StopTalking,
    /// Finish what they say and do in a scene, so that it goes on without them.
    FinishSceneActions,
    /// Let their scene decide what becomes of it now that they die.
    LeaveScene,
    /// Close the menu with what the player can say, if it is about them.
    CloseDialogueMenu,
    /// End a package that interrupted another one.
    EndInterruption,
    /// Choose a package anew.
    ChoosePackage,
    /// Give up the package that runs once, then the current one.
    DropPackages,
    /// Forget the greetings that wait.
    ForgetGreetings,
    /// Say no greeting that was about to come.
    SkipGreeting,
    /// Forget the crime that they react to.
    ForgetCrime,
    /// Forget whom they see and hear.
    ForgetDetected,
    /// Forget the crimes of which they were the victim, all over the world.
    ForgetCrimesAgainst,
    /// Forget which crimes of the player they know.
    ForgetPlayerCrimes,
    /// Look at nothing any more.
    ForgetLookTargets,
    /// End what the player told them to do.
    EndCommand,
    /// Stop following the player.
    LeavePlayer,
    /// Forget that they trespassed.
    ForgetTrespassing,
    /// Note the time at which they did something last.
    NoteTime,

    // What they look and sound like.
    /// Close the eyes, over some frames.
    CloseEyes,
    /// Close them at once.
    CloseEyesAtOnce,
    /// Open them.
    OpenEyes,
    /// Let the eyes follow what there is to see, or not.
    MoveEyes(bool),
    /// End the sound of a creature that is awake.
    EndAwakeSound,
    /// Begin or end it, as their state wants it.
    UpdateAwakeSound,
    /// End all other sounds that only the living make.
    EndLivingSounds,
    /// End the sounds of what they hold.
    EndWeaponSounds,
    /// Turn off the radio that they carry.
    StopRadio,
    /// Take away the subtitle of what they say.
    HideSubtitle,
    /// Say something while dying.
    SayLastWords,
    /// Forget what they were about to say while dying.
    ForgetLastWords,
    /// Become visible again. At once means that they come from nowhere, as after a door.
    Appear {
        /// Whether it is at once.
        at_once: bool,
    },
    /// Take away the flashes of their gun.
    EndMuzzleFlashes,
    /// Take away what sticks out of crippled limbs.
    RemoveCrippleEffects,

    // What they have.
    /// Forget what they were about to put on and take off.
    ForgetQueuedItems,
    /// End what they cast.
    StopCasting,
    /// Choose no spell and no power any more.
    ForgetChosenMagic,
    /// Put away the spells of both hands.
    UnequipSpells,
    /// Get what others find on a dead body.
    AddDeathItems,
    /// Let go of their weapons, if they can.
    DropWeapons,
    /// End the magic on them.
    DispelAll,
    /// Get everything new that their record gives them.
    ResetInventory,
    /// Remove what they dropped, unless a quest needs it.
    HideDroppedItems,
    /// Let their power armor go on without them.
    LeavePowerArmor,
    /// Forget which frame of power armor is theirs.
    UnlinkPowerArmor,
    /// Give up how well their armor protects them, which is worked out again when asked for, and no longer count as
    /// trespassing or as a guard.
    ForgetArmorRating,

    // Furniture.
    /// Everybody who uses them, such as the rider of a mount, gets up, and is killed.
    KillUsers,
    /// Get away from what they use, if it is not something to stay in after death. They are knocked out of it if the
    /// place is loaded, and otherwise are just out of it.
    LeaveFurniture,
    /// Get up quickly, so that they can fall down.
    GetUpFromFurniture,
    /// Free their place in furniture for others.
    FreeFurniture,
    /// Free places that they only reserved.
    ForgetReservation,
    /// Count as standing from now on, unless they stay in their furniture.
    CountAsStanding,
    /// End animations that they share with others.
    LeaveSharedAnimations,

    // Their body.
    /// Not stagger any more, and stand in no special way.
    StandNormally,
    /// Not be moved by somebody else's deadly move.
    EndKillMove,
    /// Go nowhere, and neither sneak nor run.
    ForgetMovement,
    /// Stop where they are.
    Halt,
    /// Be in no special way at all: not flying, sitting, sneaking, staggering, knocked down, aiming or drawing a
    /// weapon.
    ForgetPosture,
    /// Not count as knocked down.
    ForgetKnock,
    /// Let what paralyzed them go: the ragdoll moves again.
    EndParalysis,
    /// Get ready to keep the ragdoll out of walls.
    PrepareRagdoll,
    /// Take away the body that others bump into.
    RemoveBumper,
    /// Put it back.
    RestoreBumper,
    /// Say to physics whether they are down.
    MarkDown(bool),
    /// Say to physics that the player is dead.
    MarkPlayerDead,
    /// Give the physics of the place to the behavior graph of somebody in furniture.
    EnterPhysics,
    /// Let other things touch them as they touch dead bodies.
    TouchAsDead,
    /// Turn into a ragdoll, which still follows an animation.
    BeginRagdoll,
    /// Turn into a limp ragdoll at once, away from this person.
    FallLimp(Option<ActorKey>),
    /// Count as something that moves by itself, as there is no ragdoll that does.
    NoteMotion,
    /// Be moved by physics, as a thing is.
    MoveByPhysics,
    /// Push the body.
    Push(Push),
    /// Give up the capsule that walks.
    RemoveWalker,
    /// Put that capsule where the body is, and take the graph out of physics, as an animation will wake them.
    KeepWalker,
    /// Take the whole body out of physics.
    RemoveFromPhysics,
    /// Keep the place of the body's parts for saves, and mark it as a dead one.
    KeepRagdoll,
    /// The body keeps its place from now on.
    MarkBodyPlaced,
    /// Fly down and crash.
    CrashLand,
    /// Be no more one of those who fly in the sky.
    LeaveSky,
    /// Be a living body again: take the ragdoll away, open the eyes, give back the walking capsule and the body that
    /// others bump into, and forget weapons that were dropped.
    RestoreBody,
    /// Make the behavior graph anew.
    ResetGraph,
    /// Get back the limbs that came off.
    RestoreLimbs,
    /// Look whole again after having turned to ash or goo.
    RestoreLook,
    /// Load their model.
    LoadModel,
    /// Put the walking capsule where they are, upright and not falling.
    PlaceWalker,
    /// Move only as animations say, and not as physics does.
    FollowAnimations,

    // Their values.
    /// Change health by this, as damage does, or as healing if it is positive.
    ChangeHealth {
        /// How much.
        by: f32,
        /// Who did it.
        cause: Option<ActorKey>,
    },
    /// Get all health and limbs back. See [`full_recovery`](super::full_recovery).
    Recover,
    /// Get the damage to health back, whatever it is.
    RestoreHealth,
    /// Forget values that were worked out and remembered, bases too.
    ForgetValues,

    // What others know and do.
    /// Everybody in a fight who is not the player remembers this body.
    NoteBody,
    /// Their group in the fight reacts to the death.
    TellGroup {
        /// Who did it.
        killer: Option<ActorKey>,
    },
    /// What they fight with hears of damage.
    TellFighter {
        /// Who did it.
        attacker: Option<ActorKey>,
        /// How much.
        damage: f32,
    },
    /// Make a noise that others can hear.
    MakeNoise {
        /// Whether it is as quiet as a kill while sneaking.
        is_quiet: bool,
        /// For how many seconds others can hear it.
        seconds: f32,
    },
    /// Those who saw it call murder.
    CallMurder {
        /// Who did it.
        murderer: ActorKey,
    },
    /// Be no more on the [list of the living](super::Living).
    LeaveLiving,
    /// Count one more dead of their kind.
    CountDead,
    /// Count none of their kind as dead.
    ForgetDeadCount,
    /// Note in their location whether this important person is dead.
    MarkInLocation {
        /// Whether they are.
        is_dead: bool,
    },
    /// Look again whether their location is cleared, as they are its boss.
    CheckLocationCleared,
    /// Be no friend of the player any more.
    BecomeEnemy,
    /// Note in the factions of their record that the player is an enemy.
    MarkFactions,

    // The player.
    /// The perks of the player get to know of a kill.
    TellPerksOfKill,
    /// The player has murdered somebody.
    MarkMurderer,
    /// The player gets experience for the kill.
    GiveExperience {
        /// Whether perks can change how much, as the player did it in person.
        asks_perks: bool,
    },
    /// Others think anew of the player.
    ForgetReactions,
    /// Close all menus.
    CloseMenus,
    /// Show the player's death as V.A.T.S. does.
    ShowDeath,
    /// Let physics forget how the player's body moved, as one could not see it so far.
    ForgetBodyMotion,
    /// Let all parts of the player's body rest.
    RestBody,
    /// Look from outside at how the player is down, or end that.
    WatchDown(bool),
    /// Say that the player bleeds out, and take the controls away, or give them back.
    BlockControls(bool),
    /// End what V.A.T.S. shows.
    EndVats,
    /// Close the workshop.
    CloseWorkshop,

    // The rest.
    /// Kill them soon, outside of what runs now: [`kill`](super::ActorLife::kill).
    QueueKill {
        /// How much the last blow took.
        damage: f32,
        /// Whether quests hear of it.
        is_told: bool,
        /// Whether they go limp at once.
        is_limp: bool,
    },
    /// Run the script command that tells of damage.
    TellScriptsOfDamage(f32),
    /// Be there again after having been removed as a body.
    Undelete,
    /// Be removed. Whoever was made while playing is gone for good.
    Delete {
        /// Whether they are gone for good.
        is_final: bool,
    },
    /// The heap of ash that they became is removed, and for good if they are too.
    DeleteAshes {
        /// Whether it is gone for good.
        is_final: bool,
    },
    /// Forget what a save has about the place of their body.
    ForgetSavedBody,
    /// Forget what a save has about their animations, and all that is left of it in memory.
    ForgetSavedState,
    /// Be enabled again, if only fading out disabled them.
    EnableAfterFading,
    /// Be another one of those whom the leveled list allows.
    ChooseLeveled,
    /// Begin to think, as they did not so far.
    BeginThinking,
    /// Forget all that they think and begin anew, with the game looking most closely.
    ThinkAnew,
    /// Be in the physics of the place.
    EnterWorld,
    /// Be in furniture at once the next time, without walking there, also if the player sees it.
    UseFurnitureAtOnce,
    /// Go back to where the plugin has them.
    Return {
        /// Whether they also turn as the plugin has it, and not as their package wants.
        as_placed: bool,
    },
}
