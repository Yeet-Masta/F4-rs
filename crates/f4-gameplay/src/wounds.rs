//! What a hit does to a body, apart from its damage.
//!
//! [`Hurt`] is somebody for a moment: what is kept about their wounds and how they stand, and what one has to know
//! about them. Its methods let them [stagger](Hurt::stagger), [recoil](Hurt::recoil), be [thrown](Hurt::throw) and
//! [get up again](Hurt::stand_up), cry out in [pain](Hurt::feel_pain), make way for who [bumped](Hurt::be_bumped) into
//! them, and turn to [ash, goo or ice](Hurt::apply_change).
//!
//! What others have to do for it goes to [`Others`] as [`Deed`]s, in the order of the original, as some depend on
//! others. Animations are asked for, as what comes next depends on whether they begin.
//!
//! Beside that, this module says to which limb a hit [belongs](limbs), what comes with [lost](limbs::lost) and crippled
//! ones, where [blood](blood) goes, what [things](struck) do that fly against somebody, how hard a [fall](fall) is, how a deadly blow [pushes](push), and what somebody
//! [sees](sight) of their target in V.A.T.S.

pub mod blood;
mod bump;
mod change;
mod deeds;
mod down;
pub mod fall;
pub mod limbs;
mod pain;
pub mod push;
pub mod sight;
mod stagger;
mod state;
pub mod struck;

use f4_ai::life::{LifeState, Posture};

pub use self::{
    bump::{Bump, BumpRules, Evading, Evasion, Meeting, Site, Sphere, Way},
    change::{Change, Remains},
    deeds::{Animation, Deed, Others},
    down::{FallRules, Lying, Scene},
    pain::{Cry, PainRules},
    stagger::{HitPart, Stumble},
    state::{Close, Near, TimerRules, Wounds},
};

/// The settings that these rules need.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    /// How long things last.
    pub timers: TimerRules,
    /// Falling over.
    pub falls: FallRules,
    /// Cries of pain.
    pub pain: PainRules,
    /// Making way for others.
    pub bumps: BumpRules,
}

/// What one has to know about somebody who is hurt.
#[derive(Clone, Copy, Debug, Default)]
pub struct Body {
    /// Whether it is the player.
    pub is_player: bool,
    /// How much they live.
    pub life: LifeState,
    /// Whether they think, which also those far away do.
    pub thinks: bool,
    /// Whether their model is there.
    pub has_model: bool,
    /// Whether physics knows their model.
    pub is_in_physics: bool,
    /// Whether their behavior graph has a ragdoll.
    pub has_ragdoll: bool,
    /// Whether their behavior graph wants them to be a ragdoll.
    pub graph_wants_ragdoll: bool,
    /// Whether they have a capsule that walks.
    pub has_walker: bool,
    /// Whether magic paralyzes them.
    pub is_paralyzed: bool,
    /// Whether an animation moves them, and not their own steps.
    pub is_moved_by_animation: bool,
    /// Whether they float above the ground and do not walk.
    pub floats: bool,
    /// Whether nothing moves their race.
    pub is_immobile: bool,
    /// Whether nothing knocks their race over.
    pub is_never_knocked_down: bool,
    /// Whether they sit, sleep or use something else.
    pub uses_furniture: bool,
    /// How many of their legs are crippled.
    pub crippled_legs: u8,
    /// How far V.A.T.S. is.
    pub vats: Vats,
}

/// How far V.A.T.S. is, as it matters here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Vats {
    /// It does not run.
    #[default]
    Off,
    /// The player chooses what to do.
    Choosing,
    /// It shows what was chosen, or ends.
    Showing,
}

/// Somebody who is hurt, and everybody who has to do something about it.
#[derive(Debug)]
pub struct Hurt<'a, O> {
    /// The settings.
    pub rules: &'a Rules,
    /// What one has to know about them.
    pub body: &'a Body,
    /// What is kept about their wounds.
    pub wounds: &'a mut Wounds,
    /// What they do with their body.
    pub posture: &'a mut Posture,
    /// Those who act on it.
    pub others: &'a mut O,
}
