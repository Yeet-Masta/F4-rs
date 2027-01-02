//! What the player did, with what it stands for.

use f4_core::name::Name;

/// Declares the actions with the names that they have in the control map.
macro_rules! actions {
    ($($(#[$about:meta])* $action:ident = $name:literal,)*) => {
        /// What a key, button or stick stands for, as far as the controls in the world care.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Action {
            $($(#[$about])* #[doc = concat!("\n\n`", $name, "` in the control map.")] $action,)*
        }

        impl Action {
            /// All of them.
            pub const ALL: &[Self] = &[$(Self::$action,)*];

            /// The name in the control map.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$action => $name,)*
                }
            }
        }
    };
}

actions! {
    /// A key to go forward.
    Forward = "Forward",
    /// A key to go back.
    Back = "Back",
    /// A key to step to the left.
    StrafeLeft = "StrafeLeft",
    /// A key to step to the right.
    StrafeRight = "StrafeRight",
    /// The stick for moving.
    Move = "Move",
    /// The mouse or the stick for looking around.
    Look = "Look",
    /// To sprint.
    Sprint = "Sprint",
    /// To reload, or to draw a weapon and put it away.
    ReadyWeapon = "ReadyWeapon",
    /// To walk on without a key.
    AutoMove = "AutoMove",
    /// To change between walking and running.
    ToggleAlwaysRun = "ToggleAlwaysRun",
    /// To use what one looks at.
    Activate = "Activate",
    /// To take something out of the small list of a container.
    TakeItem = "QCTakeItem",
    /// To jump.
    Jump = "Jump",
    /// To attack.
    PrimaryAttack = "PrimaryAttack",
    /// To aim, or to block.
    SecondaryAttack = "SecondaryAttack",
    /// To walk while it is held.
    Run = "Run",
    /// To sneak.
    Sneak = "Sneak",
    /// To change the view.
    TogglePointOfView = "TogglePOV",
    /// To strike with the weapon, or to throw something.
    Melee = "Melee",
    /// Both keys for attacks at once. No key has this action.
    DualAttack = "DualAttack",
    /// Any key counts as let go, as a menu opened. No key has this action.
    ForceRelease = "ForceRelease",
}

impl Action {
    /// The action with this name, if the controls in the world care for it.
    pub fn named(name: Name) -> Option<Self> {
        Self::ALL.iter().copied().find(|action| name == Name::new(action.name()))
    }
}

/// The state of a key that is down or was just let go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Press {
    /// What it stands for.
    pub action: Action,
    /// How far it is pressed: 1 for keys, up to 1 for triggers, and 0 if it was let go.
    pub value: f32,
    /// For how many seconds it has been down. It is 0 in the frame in which it goes down.
    pub held: f32,
}

impl Press {
    /// What a part sees if its key has to count as let go.
    pub(super) const LET_GO: Self = Self { action: Action::ForceRelease, value: 0.0, held: 0.0 };

    /// Whether the key is down.
    pub fn is_down(&self) -> bool {
        self.value != 0.0
    }

    /// Whether it went down in this frame.
    pub fn is_new(&self) -> bool {
        self.is_down() && self.held == 0.0
    }

    /// Whether it is down, and has been for at least this many seconds.
    pub fn is_held_for(&self, seconds: f32) -> bool {
        self.is_down() && self.held >= seconds
    }

    /// Whether it was let go in this frame.
    pub fn is_released(&self) -> bool {
        self.value == 0.0 && self.held >= 0.0
    }
}

/// Something that the player did with a device.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// A key or button is down, or was just let go.
    Press(Press),
    /// A stick is moved.
    Stick {
        /// What it stands for.
        action: Action,
        /// How far it is to the right and up, between -1 and 1.
        position: [f32; 2],
    },
    /// The mouse was moved by this much to the right and down, which stands for [`Action::Look`].
    Mouse([i32; 2]),
    /// A gamepad came or went.
    Connection,
}
