//! What the controls see of the player, and what they ask for.

use f4_ai::life::{Gun, Weapon};
use f4_world::ActorKey;

use super::{Axis, Hindrances};

/// The game around the controls.
pub trait Surroundings {
    /// How things are at this moment. Every deed can change it.
    fn now(&self) -> Now;

    /// Does what the player asks for, and says whether it was possible. The answer only counts for the deeds that say
    /// so.
    fn act(&mut self, deed: Deed) -> bool;
}

/// How things are for the player at a moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    /// What keeps them from doing anything.
    pub hindrances: Hindrances,
    /// Whether they look through a scope, which is a menu.
    pub is_scope_open: bool,
    /// Whether they may fight, as input layers say.
    pub may_fight: bool,
    /// Whether they may use things, as input layers say.
    pub may_use_things: bool,
    /// Whether they may carry things, as input layers say.
    pub may_carry: bool,
    /// Whether they may open the Pip-Boy, as input layers say.
    pub may_open_pip_boy: bool,
    /// Whether they may move, as input layers say.
    pub may_move: bool,
    /// Whether their hands are bound, as at the start of a game in which one cannot use anything.
    pub has_bound_hands: bool,
    /// Whether they use a gamepad.
    pub has_gamepad: bool,

    /// Whether nothing keeps them from running.
    pub can_run: bool,
    /// Whether they want to sprint.
    pub wants_to_sprint: bool,
    /// Whether their animation sprints.
    pub is_sprinting: bool,
    /// Whether they move at all.
    pub is_moving: bool,
    /// Whether their legs are broken.
    pub is_crippled: bool,
    /// Whether they sneak.
    pub is_sneaking: bool,
    /// Whether they swim.
    pub is_swimming: bool,
    /// Whether they are in the air, by jumping or falling.
    pub is_in_air: bool,
    /// Whether the ground lets them jump.
    pub can_jump: bool,
    /// Whether they ride.
    pub is_riding: bool,
    /// Whether they sit or lie, or are about to.
    pub is_seated: bool,

    /// Whether they wear power armor.
    pub has_power_armor: bool,
    /// Whether there is room to get out of it.
    pub has_room_to_leave: bool,
    /// Whether they could fire a fusion core out of power armor: with the perk, and with power left in it.
    pub can_launch_core: bool,

    /// Where their weapon is.
    pub weapon: Weapon,
    /// What they do with a gun.
    pub gun: Gun,
    /// The weapon in their hands.
    pub held: Option<HeldWeapon>,
    /// The kind of what is in the main hand and in the other one. `None` is for what is no weapon.
    pub kinds: [Option<u8>; 2],
    /// Whether they have ammunition for it.
    pub has_ammunition: bool,
    /// How many rounds are in it.
    pub rounds: u32,
    /// The action that the key for attacks begins with this weapon.
    pub attack: Play,
    /// Whether they block, or want to.
    pub blocks: bool,
    /// Whether they can aim.
    pub can_aim: bool,
    /// Whether they shoot at the moment.
    pub is_shooting: bool,
    /// Whether they strike at the moment.
    pub is_striking: bool,
    /// Whether their attack can be broken off, as with a bow that is drawn.
    pub holds_attack: bool,
    /// Whether nobody is there who would mind a shot: they do not fight, no enemy is near, and the last time that
    /// somebody was told of a shot is long ago.
    pub is_peaceful: bool,
    /// Whether they throw something at the moment.
    pub is_throwing: bool,
    /// What they have ready to throw.
    pub thrown: Option<Thrown>,
    /// Whether they can throw it now.
    pub can_throw: bool,

    /// The spells of their left and right hand.
    pub hands: [MagicHand; 2],
    /// Whether they cast with both hands.
    pub casts_with_both: bool,
    /// Whether they could.
    pub can_cast_with_both: bool,

    /// What they look at and can use.
    pub picked: Option<Picked>,
    /// Whom a gamepad helps them to aim at.
    pub aimed_at: Option<ActorKey>,
    /// Whether a companion waits for a command.
    pub commands: bool,
    /// How they carry something.
    pub hold: Option<Hold>,

    /// Whether the menu of a dialogue is open.
    pub is_talking: bool,
    /// Whether the dialogue turns them to somebody.
    pub is_turned_by_dialogue: bool,
    /// Whether V.A.T.S. is on.
    pub is_in_vats: bool,
    /// Whether the camera of a shot in V.A.T.S. or of a dialogue is on, during which nobody sneaks.
    pub is_in_shot: bool,
    /// Whether the menu for building is open.
    pub is_building: bool,
    /// Whether a workshop is near that they can open.
    pub has_workshop: bool,
}

impl Now {
    /// Whether the weapon is out.
    pub(super) fn is_drawn(&self) -> bool {
        matches!(self.weapon, Weapon::Out | Weapon::WantsToPutAway | Weapon::PuttingAway)
    }

    /// Whether they aim over the sights.
    pub(super) fn is_aiming(&self) -> bool {
        matches!(self.gun, Gun::Aiming | Gun::FiringAimed)
    }
}

/// What matters of a weapon that is in the player's hands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeldWeapon {
    /// Whether it is a gun.
    pub is_gun: bool,
    /// Whether it goes on shooting.
    pub is_automatic: bool,
    /// Whether it shoots again and again while the key is held, but each time anew.
    pub repeats: bool,
    /// Whether the player chooses what goes into it.
    pub takes_any_thing: bool,
    /// Seconds after a shot until the next one. `None` leaves it as it is.
    pub pause: Option<f32>,
}

/// What the player has ready to throw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Thrown {
    /// Whether it is a grenade for which a perk shows the way that it will take.
    pub shows_way: bool,
}

/// How the player carries something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Before them, by holding the key for using things.
    Carried,
    /// From afar.
    Telekinesis,
}

/// What the player looks at and can use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Picked {
    /// Who it is, if it is somebody.
    pub person: Option<Person>,
    /// What it holds, if it is a holotape.
    pub tape: Option<Tape>,
    /// Whether one uses it for as long as the key is held.
    pub is_held_for_use: bool,
}

/// Somebody whom the player looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Person {
    /// Who it is.
    pub key: ActorKey,
    /// Whether they can be given commands.
    pub takes_commands: bool,
    /// Whether the player could heal them instead.
    pub needs_healing: bool,
    /// Whether they are down and cannot be killed.
    pub is_down: bool,
}

/// What is on a holotape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tape {
    /// Something to listen to.
    Sound,
    /// A game or a terminal, for which one has to see the Pip-Boy.
    Screen,
}

/// The magic of one hand.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MagicHand {
    /// Whether there is a spell that they can cast.
    pub can_cast: bool,
    /// The spell that they chose.
    pub spell: Option<Spell>,
    /// Who casts it. Without this, nothing happens.
    pub caster: Option<Caster>,
}

/// What matters of a spell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spell {
    /// Whether it takes both hands.
    pub takes_both_hands: bool,
    /// Whether it is only for who casts it.
    pub is_for_oneself: bool,
    /// Whether it goes on for as long as one casts it.
    pub goes_on: bool,
    /// Seconds until it is ready.
    pub charge: f32,
}

/// What casts a spell for a hand.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Caster {
    /// What it casts now.
    pub spell: Option<Spell>,
    /// How far it is.
    pub state: Casting,
}

/// How far somebody is in casting a spell, as far as the keys care.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Casting {
    /// None of the others.
    #[default]
    Other,
    /// It begins or charges, and nothing comes of it if the key is let go.
    Charging,
    /// It goes off when the key is let go.
    Ready,
    /// It went off. Pressing the key again breaks it off.
    Released,
    /// It is cast.
    Casting,
    /// It goes on.
    GoingOn,
}

/// A hand, as spells have it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// The left one, which the key for the other attack uses.
    Left = 0,
    /// The right one.
    Right = 1,
}

/// Declares the actions with their names in the original.
macro_rules! plays {
    ($($(#[$about:meta])* $play:ident = $code:literal,)*) => {
        /// An action that starts an animation, out of those that the game knows by four letters. The `DOBJ` record says
        /// which `AACT` record each is.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        pub enum Play {
            $($(#[$about])* $play,)*
        }

        impl Play {
            /// All of them.
            pub const ALL: &[Self] = &[$(Self::$play,)*];

            /// The four letters of the default object.
            pub fn code(self) -> [u8; 4] {
                match self {
                    $(Self::$play => *$code,)*
                }
            }
        }
    };
}

plays! {
    /// An attack with the left hand.
    LeftAttack = b"AALA",
    /// The key for that is let go.
    LeftRelease = b"AALR",
    /// An attack with the right hand.
    #[default]
    RightAttack = b"AARA",
    /// The key for that is let go.
    RightRelease = b"AARR",
    /// The attack is broken off.
    RightInterrupt = b"AARI",
    /// An attack with both hands.
    DualAttack = b"AADA",
    /// The keys for that are let go.
    DualRelease = b"AADL",
    /// To use something.
    Activate = b"AAAC",
    /// To sneak or to stop it.
    Sneak = b"AASN",
    /// To begin to sprint.
    SprintStart = b"AAST",
    /// To stop it.
    SprintStop = b"AASP",
    /// A power attack with the left hand.
    LeftPowerAttack = b"ALPA",
    /// A power attack with the right hand.
    RightPowerAttack = b"AAPA",
    /// A power attack with both hands.
    DualPowerAttack = b"ADPA",
    /// An attack that somebody else plays along with.
    RightSyncAttack = b"AARS",
    /// To reload.
    Reload = b"AREL",
    /// A blow with the gun.
    Melee = b"AMEL",
    /// To fire once.
    FireSingle = b"AFIS",
    /// To fire something that was charged.
    FireCharge = b"AFCH",
    /// To charge it.
    FireChargeHold = b"AFCO",
    /// To fire again and again.
    FireAutomatic = b"AFIA",
    /// To fire without ammunition.
    FireEmpty = b"AFEM",
    /// To throw something.
    Throw = b"ATHR",
    /// To leave furniture in the other way.
    LeaveOtherWay = b"AIXA",
    /// To begin to use something for as long as the key is held.
    BeginLongUse = b"ABLA",
    /// To stop that.
    EndLongUse = b"AELA",
}

/// What teaches the player something, if they do it for the first time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lesson {
    /// They aim: `IronSightsEntered`.
    Aims,
    /// They stop it: `IronSightsExited`.
    StopsAiming,
    /// They sneak: `SneakModeEntered`.
    Sneaks,
    /// They stop it: `SneakModeExited`.
    StopsSneaking,
}

/// Who keeps the Pip-Boy closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// The key for using things: `Activation Handler Disable`.
    Using,
    /// The key for the view: `Toggle POV Input Layer`.
    Viewing,
}

/// What the player's keys ask for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    /// Carry out an action, as [`acting::act`](super::acting::act) does. It can fail.
    Play(Play),
    /// Draw the weapon (`true`), or put it away.
    Draw(bool),
    /// Aim over the sights (`true`), or only hold the gun. It can fail.
    Aim(bool),
    /// Let the animation of somebody who plays along know whether the player aims.
    AimTogether(bool),
    /// Tell the lessons for new players.
    Teach(Lesson),
    /// Tell others that somebody shoots without a reason, and then not again for this many seconds.
    TellOfShot {
        /// How long nobody is told of the next one.
        silence: f32,
    },
    /// Tell who listens that the key for blows was let go.
    TellOfBlow,
    /// Tell who listens that this hand casts its spell, or that which is cast already.
    TellOfSpell {
        /// Which hand.
        hand: Hand,
        /// Whether it is the one that is being cast. Otherwise it is the one that was chosen.
        is_cast_already: bool,
    },
    /// Cast the chosen spell of a hand.
    Cast(Hand),
    /// Cast the chosen spells of both hands.
    CastBoth,
    /// Let go of the spell that is ready in a hand, and let V.A.T.S. know.
    ReleaseSpell(Hand),
    /// Break off the spell of a hand.
    BreakOffSpell {
        /// Which hand.
        hand: Hand,
        /// Whether what it has cost comes back.
        gives_back: bool,
    },
    /// Remember for remarks of others that the player cast a spell.
    NoteSpell {
        /// Whether it was for themselves.
        is_for_oneself: bool,
    },
    /// Show the way that the grenade in the hand will take.
    ShowWay,
    /// Show it no more.
    HideWay,
    /// Play the sound of something that is ready to be thrown.
    SoundArmed,
    /// Fire a fusion core out of the power armor.
    LaunchCore,
    /// Jump. This is for who swims, rides, or stands on the ground.
    Jump,
    /// Begin or stop to sprint, as soon as that is possible.
    ToggleSprint,
    /// Stand up if they sneak.
    StopSneaking,
    /// Use what they look at. It can fail.
    UsePicked,
    /// Remember what they look at as the thing that is used while the key is held, or nothing.
    RememberUsed(bool),
    /// Say that their hands are bound.
    SayBound,
    /// Pick up what they look at.
    PickUp,
    /// Let go of what they carry.
    PutDown,
    /// Throw what they carry, after the key was held for this many seconds.
    ThrowCarried(f32),
    /// Turn what they carry.
    TurnCarried {
        /// Around which axis.
        axis: Axis,
        /// By how much, in radians.
        angle: f32,
    },
    /// Get out of the power armor.
    LeavePowerArmor,
    /// Say that there is no room for it.
    SayNoRoom,
    /// Let somebody wait for a command.
    BeginCommand(ActorKey),
    /// Stop the holotape that plays.
    StopTape,
    /// Play the holotape that they look at: at once (`true`), or after putting it into the Pip-Boy.
    PlayTape(bool),
    /// Tell who listens that what they look at has changed.
    TellPickedChanged,
    /// Keep the Pip-Boy closed.
    ForbidPipBoy(Layer),
    /// Let it open again.
    AllowPipBoy(Layer),
    /// Ask the dialogue whether they may look away. It can fail.
    AskToLookAway,
    /// Turn them to nobody.
    StopTurning,
    /// Close the menu of the dialogue, and end its camera.
    LeaveDialogue,
    /// Open the workshop that is near. It can fail.
    OpenWorkshop,
}
