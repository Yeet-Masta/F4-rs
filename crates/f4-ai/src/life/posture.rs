//! What somebody does with their body: how they stand and move, and what is with their weapon.

use bitflags::bitflags;
use f4_save::actor::ActorState;

use super::LifeState;
use crate::packages::rules::flags::Speed;

bitflags! {
    /// How somebody moves. Only the bits whose use was seen in the code have names.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Movement: u16 {
        /// Walks.
        const WALKS = 1 << 6;
        /// Runs.
        const RUNS = 1 << 7;
        /// Sprints.
        const SPRINTS = 1 << 8;
        /// Swims.
        const SWIMS = 1 << 10;
        /// Jogs.
        const JOGS = 1 << 12;
        /// Walks fast.
        const WALKS_FAST = 1 << 13;

        const _ = Self::ALL_BITS;
    }
}

impl Movement {
    /// The bits that there are, also those without a name.
    const ALL_BITS: u16 = (1 << 14) - 1;

    /// The bits for the speeds, of which one is set.
    const SPEEDS: Self = Self::WALKS.union(Self::RUNS).union(Self::JOGS).union(Self::WALKS_FAST);

    /// The same movement with this as its greatest speed.
    #[must_use]
    pub fn with_speed(self, speed: Speed) -> Self {
        self.difference(Self::SPEEDS)
            | match speed {
                Speed::Walk => Self::WALKS,
                Speed::Jog => Self::JOGS,
                Speed::Run => Self::RUNS,
                Speed::FastWalk => Self::WALKS_FAST,
            }
    }
}

/// Declares enums with the numbers that they have in saves.
macro_rules! numbered {
    ($($(#[$about:meta])* $name:ident { $($(#[$doc:meta])* $variant:ident = $number:literal,)* })*) => {$(
        $(#[$about])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum $name {
            $($(#[$doc])* $variant = $number,)*
        }

        impl $name {
            /// What a save means by this number. Those that are not used count as 0.
            pub fn from_number(number: u8) -> Self {
                match number {
                    $($number => Self::$variant,)*
                    _ => Self::default(),
                }
            }
        }
    )*};
}

numbered! {
    /// Whether and how somebody flies.
    Flight {
        /// They do not.
        #[default]
        None = 0,
        /// They take off.
        TakingOff = 1,
        /// They fly along.
        Cruising = 2,
        /// They stay in one place in the air.
        Hovering = 3,
        /// They land.
        Landing = 4,
        /// They sit somewhere high.
        Perching = 5,
        /// They do something else in the air.
        Acting = 6,
    }

    /// How far somebody is in falling over and getting up.
    KnockedDown {
        /// They stand.
        #[default]
        No = 0,
        /// Something throws them.
        Thrown = 1,
        /// Something will throw them in a moment.
        AboutToBeThrown = 2,
        /// They are out cold.
        Out = 3,
        /// They will be out cold in a moment.
        AboutToBeOut = 4,
        /// They wait for their turn to fall.
        Waiting = 5,
        /// They get up.
        GettingUp = 6,
        /// They lie.
        Down = 7,
        /// They wait until the game has time for them.
        WaitingForGame = 8,
    }

    /// Where somebody has their weapon.
    Weapon {
        /// Put away.
        #[default]
        Away = 0,
        /// They want to draw it.
        WantsToDraw = 1,
        /// They draw it.
        Drawing = 2,
        /// It is out.
        Out = 3,
        /// They want to put it away.
        WantsToPutAway = 4,
        /// They put it away.
        PuttingAway = 5,
    }

    /// What somebody does with a gun that is out.
    Gun {
        /// There is none.
        #[default]
        None = 0,
        /// They hold it without care.
        Relaxed = 1,
        /// It points down.
        Down = 2,
        /// They are on guard.
        Alert = 3,
        /// They reload.
        Reloading = 4,
        /// It is ready.
        Ready = 5,
        /// They aim.
        Aiming = 6,
        /// They fire.
        Firing = 7,
        /// They aim and fire.
        FiringAimed = 8,
    }

    /// How low somebody stands.
    Stance {
        /// Upright.
        #[default]
        Normal = 0,
        /// They sneak.
        Sneaking = 1,
        /// Behind cover that is very low.
        VeryLowCover = 2,
        /// Behind low cover.
        LowCover = 3,
        /// Behind cover of middle height.
        MiddleCover = 4,
        /// Behind high cover.
        HighCover = 5,
    }

    /// Whether somebody uses furniture or the like.
    Interacting {
        /// No.
        #[default]
        No = 0,
        /// They are about to.
        Beginning = 1,
        /// Yes.
        Yes = 2,
        /// They are about to stop.
        Ending = 3,
    }

    /// How hard a hit makes somebody recoil.
    Recoil {
        /// Not at all.
        #[default]
        None = 0,
        /// A little.
        Small = 1,
        /// A lot.
        Large = 2,
    }
}

impl Weapon {
    /// The weapon is out now, or away. Nothing changes if they want the opposite already.
    pub fn finish(&mut self, is_out: bool) {
        let (opposite, new) = if is_out { (Self::WantsToPutAway, Self::Out) } else { (Self::WantsToDraw, Self::Away) };
        if *self != opposite {
            *self = new;
        }
    }
}

impl Gun {
    /// They begin something with the gun. Aiming and firing go together, and everything else ends what was before.
    pub fn begin(&mut self, what: Self) {
        *self = match (what, *self) {
            (Self::Firing, Self::Aiming | Self::FiringAimed) | (Self::Aiming, Self::Firing | Self::FiringAimed) => {
                Self::FiringAimed
            }
            _ => what,
        };
    }

    /// They end something with it. Who ends one of aiming and firing goes on with the other. Nothing changes if they
    /// did something else.
    pub fn end(&mut self, what: Self) {
        *self = match (what, *self) {
            (Self::Firing, Self::FiringAimed) => Self::Aiming,
            (Self::Aiming, Self::FiringAimed) => Self::Firing,
            (what, now) if what == now => Self::None,
            (_, now) => now,
        };
    }
}

/// What somebody does with their body, but for how much they [live](LifeState).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Posture {
    /// How they move.
    pub movement: Movement,
    /// Whether they fly.
    pub flight: Flight,
    /// Whether something knocked them down.
    pub knocked: KnockedDown,
    /// How far they are in a blow. The numbers are not known, except that 0 is none.
    pub melee_attack: u8,
    /// Whether they talk to the player.
    pub is_talking_to_player: bool,
    /// Whether they always run.
    pub is_forced_to_run: bool,
    /// Whether they always sneak.
    pub is_forced_to_sneak: bool,
    /// Whether their head follows what they look at.
    pub tracks_with_head: bool,
    /// Whether magic is making their dead body walk.
    pub is_reanimating: bool,
    /// Where their weapon is.
    pub weapon: Weapon,
    /// What they do with their gun.
    pub gun: Gun,
    /// Whether they want to block.
    pub wants_to_block: bool,
    /// How they recoil.
    pub recoil: Recoil,
    /// Whether they may fly.
    pub may_fly: bool,
    /// Whether something is in the way of their flight.
    pub is_flight_blocked: bool,
    /// Whether they stagger.
    pub is_staggered: bool,
    /// How low they stand.
    pub stance: Stance,
    /// Whether they use furniture or the like.
    pub interacting: Interacting,
    /// Whether their body turns with their look.
    pub turns_to_look: bool,
    /// Whether they share an animation with somebody.
    pub is_paired: bool,
}

impl Default for Posture {
    /// Somebody new, or who has just come [back to life](super::ActorLife::resurrect): they stand, and look around.
    fn default() -> Self {
        Self {
            movement: Movement::empty(),
            flight: Flight::None,
            knocked: KnockedDown::No,
            melee_attack: 0,
            is_talking_to_player: false,
            is_forced_to_run: false,
            is_forced_to_sneak: false,
            tracks_with_head: true,
            is_reanimating: false,
            weapon: Weapon::Away,
            gun: Gun::None,
            wants_to_block: false,
            recoil: Recoil::None,
            may_fly: true,
            is_flight_blocked: false,
            is_staggered: false,
            stance: Stance::Normal,
            interacting: Interacting::No,
            turns_to_look: true,
            is_paired: false,
        }
    }
}

impl Posture {
    /// What saves have for it, together with how much they live.
    pub fn saved(&self, life: LifeState) -> ActorState {
        ActorState {
            movement: self.movement.bits(),
            flying: self.flight as u8,
            life: life.number(),
            knocked: self.knocked as u8,
            melee_attack: self.melee_attack,
            is_talking_to_player: self.is_talking_to_player,
            is_forced_to_run: self.is_forced_to_run,
            is_forced_to_sneak: self.is_forced_to_sneak,
            is_tracking: self.tracks_with_head,
            is_reanimating: self.is_reanimating,
            weapon: self.weapon as u8,
            wants_to_block: self.wants_to_block,
            recoil: self.recoil as u8,
            may_fly: self.may_fly,
            is_staggered: self.is_staggered,
            is_flight_blocked: self.is_flight_blocked,
            stance: self.stance as u8,
            gun: self.gun as u8,
            interacting: self.interacting as u8,
            is_turning_to_look: self.turns_to_look,
            is_paired: self.is_paired,
        }
    }

    /// The posture and the state of life that [`saved`](Self::saved) gave. Numbers that the game does not use count
    /// as 0, and a state of life that it does not know as [`Alive`](LifeState::Alive).
    pub fn from_saved(saved: &ActorState) -> (Self, LifeState) {
        let posture = Self {
            movement: Movement::from_bits_truncate(saved.movement),
            flight: Flight::from_number(saved.flying),
            knocked: KnockedDown::from_number(saved.knocked),
            melee_attack: saved.melee_attack,
            is_talking_to_player: saved.is_talking_to_player,
            is_forced_to_run: saved.is_forced_to_run,
            is_forced_to_sneak: saved.is_forced_to_sneak,
            tracks_with_head: saved.is_tracking,
            is_reanimating: saved.is_reanimating,
            weapon: Weapon::from_number(saved.weapon),
            gun: Gun::from_number(saved.gun),
            wants_to_block: saved.wants_to_block,
            recoil: Recoil::from_number(saved.recoil),
            may_fly: saved.may_fly,
            is_flight_blocked: saved.is_flight_blocked,
            is_staggered: saved.is_staggered,
            stance: Stance::from_number(saved.stance),
            interacting: Interacting::from_number(saved.interacting),
            turns_to_look: saved.is_turning_to_look,
            is_paired: saved.is_paired,
        };
        (posture, LifeState::from_number(saved.life).unwrap_or_default())
    }
}
