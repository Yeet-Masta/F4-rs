//! Kinds of packages, and what people do for those of older kinds.
//!
//! All packages of the game's files are of one kind, [`Kind::Custom`], with steps of their own. The game itself still
//! makes others, for example if somebody flees or is in the way.

use f4_formats::plugin::Tag;
use f4_forms::package::{PackageTarget, TargetChoice};

use super::objects::ObjectKind;

macro_rules! numbered {
    ($(#[$doc:meta])* $name:ident: $type:ty { $($(#[$variant_doc:meta])* $variant:ident)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[expect(missing_docs, reason = "the names say what people do")]
        pub enum $name {
            $($(#[$variant_doc])* $variant,)*
        }

        impl $name {
            /// All of them, in the order of their numbers in the game, which begin with 0.
            pub const ALL: &[Self] = &[$(Self::$variant,)*];

            /// The one with this number, if the game knows it.
            pub fn from_number(number: $type) -> Option<Self> {
                Self::ALL.get(usize::try_from(number).ok()?).copied()
            }

            /// Its number in the game.
            pub const fn number(self) -> $type {
                self as $type
            }
        }
    };
}

numbered! {
    /// What kind a package is of, for [`Package::kind`](f4_forms::package::Package::kind).
    Kind: i8 {
        Explore Follow Escort Eat Sleep Wander Travel Accompany UseItemAt Ambush FleeWithoutCombat CastMagic Sandbox
        Patrol Guard Dialogue UseWeapon Find
        /// One with steps.
        Custom
        /// One that others are based on.
        Template
        Activate Alarm Flee Trespass Spectator Greet GetUp DoNothing InGameDialogue Surface SearchForAttacker
        AvoidReference BumpReaction GrenadeReaction StealWarning PickpocketWarning MovementBlocked VampireFeed
        Cannibal Land
        /// The game does not use it.
        Unused
        Mount Dismount ClearMountPosition ClearPowerArmorExit
    }
}

numbered! {
    /// What people do for a package.
    Action: i32 {
        Travel Wander
        /// Uses something that was looked for.
        FindAndActivate
        /// Gets a certain thing.
        Acquire
        Sleep Eat FollowWithEscort
        /// Follows somebody to ambush them.
        AmbushFollow
        EscortPerson EscortObject Dialogue Alarm Activate Greet ObserveCombat ObserveDialogue TalkToDead Flee
        Trespass GetUp
        /// Goes to somebody.
        FindPerson
        Mount Dismount DoNothing
        /// Gets any thing of a kind.
        AcquireAny
        Accompany UseItemAt VampireFeed Ambush Surface FleeWithoutCombat Search ClearMountPosition WaitForDialogue
        AvoidReference Sandbox Patrol BumpReaction GrenadeReaction Guard StealWarning PickpocketWarning UseWeapon
        Follow MovementBlocked Cannibal
        /// The steps of the package.
        Custom
        Land KeepAnEyeOn WarnToLeave CustomFlee ClearPowerArmorExit
    }
}

/// What a package of an older kind is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    /// A reference, by the type of its base. Nothing if it is gone.
    Reference(Option<Tag>),
    /// Any reference to an object, by the type of that.
    Object(Tag),
    /// Anything of a kind.
    Kind(ObjectKind),
    /// What the person is linked to, by the type of its base. Nothing if there is no link.
    Linked(Option<Tag>),
    /// Something else, or a target without a reference, object or kind.
    Unclear,
}

/// What a package of an older kind has.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Parts {
    /// What it is about.
    pub aim: Option<Aim>,
    /// Whether it has a place with a radius that is not 0.
    pub has_radius: bool,
    /// Whether it has a second place, which has a reference, an object or a kind of objects, or is a link.
    pub has_second_place: bool,
}

impl Kind {
    /// The flag in [`Package::kind_flags`](f4_forms::package::Package::kind_flags) of a package to sandbox around what
    /// the person is linked to.
    const SANDBOXES_AT_LINK: u16 = 1 << 6;

    /// Whether only somebody can do such a package who is linked to something, as that is its place.
    pub const fn needs_link(self, is_place_linked: bool, kind_flags: u16) -> bool {
        match self {
            Self::Travel | Self::Patrol => is_place_linked,
            Self::Sandbox => is_place_linked || kind_flags & Self::SANDBOXES_AT_LINK != 0,
            _ => false,
        }
    }

    /// Whether the game makes such a package to interrupt what somebody does.
    ///
    /// [`GetUp`](Self::GetUp) and [`SearchForAttacker`](Self::SearchForAttacker) do not count, nor do the last ones.
    pub const fn is_interruption(self) -> bool {
        match self {
            Self::Activate
            | Self::Alarm
            | Self::Flee
            | Self::Trespass
            | Self::Spectator
            | Self::Greet
            | Self::DoNothing
            | Self::InGameDialogue
            | Self::Surface
            | Self::AvoidReference
            | Self::BumpReaction
            | Self::GrenadeReaction
            | Self::StealWarning
            | Self::PickpocketWarning
            | Self::MovementBlocked
            | Self::VampireFeed
            | Self::Cannibal => true,
            Self::Explore
            | Self::Follow
            | Self::Escort
            | Self::Eat
            | Self::Sleep
            | Self::Wander
            | Self::Travel
            | Self::Accompany
            | Self::UseItemAt
            | Self::Ambush
            | Self::FleeWithoutCombat
            | Self::CastMagic
            | Self::Sandbox
            | Self::Patrol
            | Self::Guard
            | Self::Dialogue
            | Self::UseWeapon
            | Self::Find
            | Self::Custom
            | Self::Template
            | Self::GetUp
            | Self::SearchForAttacker
            | Self::Land
            | Self::Unused
            | Self::Mount
            | Self::Dismount
            | Self::ClearMountPosition
            | Self::ClearPowerArmorExit => false,
        }
    }

    /// What people do for a package of this kind.
    ///
    /// Nothing if it lacks what it needs, or if people cannot do such packages. The game then makes it one to travel,
    /// without anything to travel to.
    pub fn action(self, parts: &Parts) -> Option<Action> {
        Some(match self {
            Self::Explore => return parts.explore(),
            Self::Follow => {
                parts.aim?;
                if parts.has_second_place { Action::AmbushFollow } else { Action::Follow }
            }
            Self::Escort if parts.aim?.is_person() => Action::EscortPerson,
            Self::Escort => Action::EscortObject,
            Self::Eat => Action::Eat,
            Self::Sleep => Action::Sleep,
            Self::Wander => Action::Wander,
            Self::Travel => Action::Travel,
            Self::Accompany => Action::Accompany,
            Self::UseItemAt => Action::UseItemAt,
            Self::Ambush => Action::Ambush,
            Self::FleeWithoutCombat => Action::FleeWithoutCombat,
            Self::Sandbox => Action::Sandbox,
            Self::Patrol => Action::Patrol,
            Self::Guard => Action::Guard,
            Self::Dialogue | Self::InGameDialogue => Action::Dialogue,
            Self::UseWeapon => Action::UseWeapon,
            Self::Custom | Self::Template => Action::Custom,
            Self::Activate => Action::Activate,
            Self::Alarm => Action::Alarm,
            Self::Flee => Action::Flee,
            Self::Trespass => Action::Trespass,
            Self::Spectator => Action::ObserveCombat,
            Self::GetUp => Action::GetUp,
            Self::DoNothing => Action::DoNothing,
            Self::Surface => Action::Surface,
            Self::SearchForAttacker => Action::Search,
            Self::AvoidReference => Action::AvoidReference,
            Self::BumpReaction => Action::BumpReaction,
            Self::GrenadeReaction => Action::GrenadeReaction,
            Self::StealWarning => Action::StealWarning,
            Self::PickpocketWarning => Action::PickpocketWarning,
            Self::MovementBlocked => Action::MovementBlocked,
            Self::Land => Action::Land,
            Self::Mount => Action::Mount,
            Self::Dismount => Action::Dismount,
            Self::ClearMountPosition => Action::ClearMountPosition,
            Self::ClearPowerArmorExit => Action::ClearPowerArmorExit,
            Self::CastMagic | Self::Find | Self::Greet | Self::VampireFeed | Self::Cannibal | Self::Unused => {
                return None;
            }
        })
    }
}

impl Parts {
    /// What somebody does who explores.
    fn explore(&self) -> Option<Action> {
        let Some(aim) = self.aim else {
            return Some(if self.has_radius { Action::Wander } else { Action::Travel });
        };
        Some(match aim {
            Aim::Reference(None) => Action::Acquire,
            _ if aim.is_person() => Action::FindPerson,
            Aim::Reference(Some(base)) if is_used_in_place(base) || base.0 == *b"CONT" => Action::FindAndActivate,
            Aim::Reference(Some(_)) => Action::Acquire,
            Aim::Object(object) if is_used_in_place(object) => Action::FindAndActivate,
            Aim::Kind(
                ObjectKind::Activator
                | ObjectKind::Door
                | ObjectKind::Flora
                | ObjectKind::Furniture
                | ObjectKind::Bed
                | ObjectKind::Chair,
            ) => Action::FindAndActivate,
            Aim::Object(_) | Aim::Kind(_) => Action::AcquireAny,
            // As in the original, a link counts only for an escort.
            Aim::Linked(_) | Aim::Unclear => return None,
        })
    }
}

impl Aim {
    fn is_person(self) -> bool {
        match self {
            Self::Reference(base) | Self::Linked(base) => base.is_some_and(|base| base.0 == *b"NPC_"),
            Self::Object(object) => object.0 == *b"NPC_",
            Self::Kind(kind) => kind == ObjectKind::Person,
            Self::Unclear => false,
        }
    }
}

/// Whether people use objects of this type where they are, and do not take them.
fn is_used_in_place(object: Tag) -> bool {
    matches!(&object.0, b"ACTI" | b"DOOR" | b"STAT" | b"SCOL" | b"TREE" | b"FLOR" | b"FURN" | b"TERM")
}

impl Action {
    /// Whether nobody else may take the target in the meantime.
    pub const fn reserves_target(self) -> bool {
        matches!(
            self,
            Self::FindAndActivate
                | Self::Acquire
                | Self::Sleep
                | Self::Eat
                | Self::AcquireAny
                | Self::Custom
                | Self::KeepAnEyeOn
                | Self::WarnToLeave
        )
    }

    /// How many targets somebody looks for who does this. [`i32::MAX`] stands for as many as there are.
    pub const fn targets(self, target: Option<&PackageTarget>) -> i32 {
        let Some(target) = target else { return 0 };
        match (target.who, self) {
            (TargetChoice::Reference(_) | TargetChoice::Linked(_) | TargetChoice::Myself, _) => 1,
            _ if target.value > 0 => target.value,
            (_, Self::UseItemAt) => 1,
            (_, Self::FindAndActivate | Self::Acquire | Self::AcquireAny) => i32::MAX,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_formats::plugin::Tag;

    use super::{Action, Aim, Kind, Parts};

    #[test]
    fn numbers_are_those_of_the_game() {
        assert_eq!((Kind::ALL.len(), Kind::Custom.number()), (45, 18));
        assert_eq!((Action::ALL.len(), Action::Custom.number()), (52, 46));
        assert_eq!([-1, 45].map(Kind::from_number), [None; 2]);
    }

    #[test]
    fn exploring_depends_on_what_there_is() {
        let explore = |aim| Kind::Explore.action(&Parts { aim, ..Parts::default() });
        assert_eq!(explore(None), Some(Action::Travel));
        assert_eq!(explore(Some(Aim::Object(Tag(*b"NPC_")))), Some(Action::FindPerson));
        // Only a certain container is opened.
        assert_eq!(explore(Some(Aim::Object(Tag(*b"CONT")))), Some(Action::AcquireAny));
        assert_eq!(explore(Some(Aim::Reference(Some(Tag(*b"CONT"))))), Some(Action::FindAndActivate));
    }
}
