//! What somebody keeps in mind while they fight.

use f4_forms::FormId;

use super::{held::Held, search::CoverLocation};
use crate::{
    Reader, Writer,
    actor::mind::Timer,
    fields::{Field, Result, Text, class, fields, kinds},
};

fields! {
    /// What somebody keeps in mind while they fight.
    pub struct Board {
        /// Values by their names.
        pub values: Vec<Entry>,
        /// What is simply so or not. The bits are those of the original.
        pub flags: u32,
    }

    /// The last door through which somebody fled.
    pub struct FleeDoor {
        /// The door.
        pub door: FormId,
        /// The moment when.
        pub used_at: f32,
    }

    /// Covering fire.
    pub struct CoveringFire {
        /// Where it goes to.
        pub place: [f32; 3],
        /// Who shoots.
        pub shooter: FormId,
        /// Who asked for it.
        pub requester: FormId,
        /// What it is for, by the numbers of the original.
        pub kind: u32,
        /// How far it is. The bits are those of the original.
        pub flags: u32,
        /// Until it ends.
        pub timer: Timer,
    }
}

kinds! {
    /// Covering fire, which several fighters can have.
    pub enum Suppression: u32 {
        /// The only kind.
        Fire(CoveringFire) = class("CombatSuppressiveFireBehavior"),
    }
}

/// Something that somebody keeps in mind.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The name that the original has for it.
    pub name: Text,
    /// What it is.
    pub value: Value,
}

/// What somebody can keep in mind.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// A time that runs out.
    Timer(Timer),
    /// A moment.
    Moment(f32),
    /// People and things.
    References(Vec<FormId>),
    /// A door.
    FleeDoor(FleeDoor),
    /// Where they have cover.
    Cover(Held<CoverLocation>),
    /// Covering fire.
    Suppression(Held<Suppression>),
    /// Something with a name that is not known. The bytes name forms by the list of their save.
    Unknown(Box<[u8]>),
}

/// The names of moments.
const MOMENTS: [&str; 5] = [
    "CombatDisarmedTimeStamp",
    "LastGrenadeThrowTimeStamp",
    "LastAnimationDrivenAttackTimeStamp",
    "FindAttackLocationFailedTimeStamp",
    "CombatOffNavmeshTimeStamp",
];
/// The names of lists of people and things.
const REFERENCES: [&str; 2] = ["CombatAreaInvalidatedAreaSet", "CombatGroupMemberKilledSet"];
const FLEE_DOOR: &str = "LastFleeDoor";
const COVER: &str = "CombatCurrentCoverLocation";
const SUPPRESSION: &str = "SuppressiveFireBehavior";
/// The names of timers.
const TIMERS: [&str; 25] = [
    "AcquireObjectTimer",
    "CoverSearchFailedTimer",
    "CoverFlankRestrictionTimer",
    "CombatTunnelPathRestrictTimer",
    "MagicDisarmRestrictionTimer",
    "MagicParalyzeRestrictionTimer",
    "MagicReanimateRestrictionTimer",
    "MagicRestoreRestrictionTimer",
    "MagicScriptRestrictionTimer",
    "MagicStaggerRestrictionTimer",
    "MagicSummonRestrictionTimer",
    "DialogueAttackTimer",
    "DialogueFleeTimer",
    "DialogueBleedoutTimer",
    "DialogueAvoidThreatTimer",
    "DialogueTauntTimer",
    "DialogueAllyKilledTimer",
    "DialogueOrderTimer",
    "DialogueRequestSupportTimer",
    "DialogueProvideSupportTimer",
    "DialogueDetectionIdleTimer",
    "DialogueDetectionStartTimer",
    "DialogueDetectionTransitionTimer",
    "DetectionDialogueEndTimer",
    "SpecialAttackRestrictionTimer",
];

impl Value {
    fn read(name: &[u8], reader: &mut Reader<'_>) -> Result<Self> {
        let is = |known: &str| name.eq_ignore_ascii_case(known.as_bytes());
        Ok(if TIMERS.into_iter().any(is) {
            Self::Timer(Field::read(reader)?)
        } else if MOMENTS.into_iter().any(is) {
            Self::Moment(Field::read(reader)?)
        } else if REFERENCES.into_iter().any(is) {
            Self::References(Field::read(reader)?)
        } else if is(FLEE_DOOR) {
            Self::FleeDoor(Field::read(reader)?)
        } else if is(COVER) {
            Self::Cover(Field::read(reader)?)
        } else if is(SUPPRESSION) {
            Self::Suppression(Field::read(reader)?)
        } else {
            Self::Unknown(reader.rest().into())
        })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        match self {
            Self::Timer(timer) => timer.write(writer),
            Self::Moment(moment) => moment.write(writer),
            Self::References(references) => references.write(writer),
            Self::FleeDoor(door) => door.write(writer),
            Self::Cover(cover) => cover.write(writer),
            Self::Suppression(suppression) => suppression.write(writer),
            Self::Unknown(bytes) => writer.bytes(bytes),
        }
    }
}

impl Field for Entry {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let name = Text::read(reader)?;
        let length = reader.count()?;
        let value = reader.part(length as usize, |part| Value::read(&name.0, part))?;
        Ok(Self { name, value })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.name.write(writer);
        writer.sized(|writer| self.value.write(writer));
    }
}
