//! What somebody does: their package, and how far they are with it.

use f4_forms::FormId;

use super::{
    place::{Area, Found, PackagePlace, PackageTarget},
    procedure::Progress,
};
use crate::{
    Reader, Writer,
    fields::{Field, Result, fields, kinds, named, read_part, write_part},
};

/// The package that somebody has, if any.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CurrentPackage(pub Option<Box<Doing>>);

/// A package that somebody has.
#[derive(Clone, Debug, PartialEq)]
pub struct Doing {
    /// The package.
    pub package: FormId,
    /// What it says, if the game itself made it. This is missing if it belongs to somebody else.
    pub made: Option<MadePackage>,
    /// What they keep while they do it.
    pub kept: Option<Kept>,
    /// How they do it.
    pub manner: Manner,
}

fields! {
    /// How somebody does their package.
    pub struct Manner {
        /// The step that they are at, for packages of older kinds.
        pub step: u32,
        /// The hour at which they began.
        pub since: f32,
        /// How they do it. The bits are those of a package.
        pub flags: u32,
        /// What they do beside it. The bits are those of a package.
        pub behavior: u16,
        /// The bits are not known yet. The lowest says while loading that the package is still to be found.
        pub state: u8,
        /// How fast they go, by the numbers of the original.
        pub speed: u8,
        /// Whom or what it is about.
        pub target: FormId,
    }

    /// How a package with steps goes.
    pub struct Steps {
        /// The version of the package. If it has a newer one now, somebody begins with it again.
        pub version: u32,
        /// Inputs that differ from those of the package. If the game made it, these are all.
        pub inputs: Vec<Input>,
        /// How far they are.
        pub progress: Progress,
    }

    /// An input of a package.
    pub struct Input {
        /// Its number.
        pub number: u8,
        /// Its value.
        pub value: InputValue,
    }

    /// Somebody who walks from marker to marker.
    pub struct Patrol {
        /// What they do there: 0 begin, 1 set out, 2 travel, 3 stay.
        pub stage: u32,
        /// How long they have been at the marker, in seconds.
        pub seconds_there: f32,
        /// At which marker they are.
        pub current: u32,
        /// Whether they go forward.
        pub is_forward: bool,
        /// Whether the markers form a ring.
        pub is_ring: bool,
        /// Where the ring begins.
        pub ring_start: u32,
        /// The markers.
        pub points: Vec<FormId>,
    }

    /// Somebody who guards something.
    pub struct Guard {
        /// What they do, by the numbers of the original.
        pub state: u32,
        /// Until they do something else, in seconds.
        pub seconds: f32,
        /// How often they warned somebody.
        pub warnings: u32,
        /// Whom.
        pub warned: FormId,
        /// Where they warn others, and then attack them.
        pub warned_area: Option<Area>,
        /// Where they only warn others.
        pub only_warned_area: Option<Area>,
        /// Where they attack others at once.
        pub attacked_area: Option<Area>,
        /// Where they stand to warn somebody.
        pub warning_place: Option<Area>,
        /// Whether something keeps them from it.
        pub is_interrupted: bool,
        /// Whether they wait for the animation of a warning to end.
        pub waits_for_animation: bool,
        /// Whom they suspect.
        pub suspect: Option<PackageTarget>,
    }

    /// The numbers and flags of a package, as its record has them too.
    pub struct Record {
        /// How somebody does it.
        pub flags: u32,
        /// Its kind once more.
        pub kind: i8,
        /// What can interrupt it.
        pub interrupt: i8,
        /// How fast somebody goes.
        pub speed: u8,
        /// It is never set.
        pub unused: u8,
        /// What somebody does beside it.
        pub behavior: u16,
        /// Bits whose meaning depends on the kind.
        pub kind_flags: u16,
    }

    /// What is special about a talk.
    pub struct Talk {
        /// How far somebody may be turned away, in degrees.
        pub field_of_view: f32,
        /// Whether they do not look at each other.
        pub no_head_tracking: bool,
        /// Whether the other one is left alone.
        pub leaves_target_alone: bool,
        /// Whether who speaks may move.
        pub speaker_moves: bool,
        /// From which distance they begin, in game units.
        pub start_distance: f32,
        /// Whether they only say something, and wait for no answer.
        pub only_says: bool,
        /// What begins it: 0 nothing, 1 the distance, 2 a place.
        pub trigger: u32,
        /// The topic.
        pub topic: FormId,
        /// The place of the other one.
        pub place: Option<PackagePlace>,
    }

    /// What is special about the use of a weapon.
    pub struct Shoot {
        /// Whether every shot hits.
        pub always_hits: bool,
        /// Whether it hurts nobody.
        pub does_no_damage: bool,
        /// Whether somebody crouches.
        pub crouches: bool,
        /// Whether they do not shoot yet.
        pub holds_fire: bool,
        /// Whether they fire volleys.
        pub fires_volleys: bool,
        /// Whether they do it again and again.
        pub repeats: bool,
        /// How many bursts there are.
        pub bursts: u16,
        /// How many shots a volley has at least.
        pub min_shots: u16,
        /// How many it has at most.
        pub max_shots: u16,
        /// How long they wait in between at least, in seconds.
        pub min_wait: f32,
        /// How long they wait at most.
        pub max_wait: f32,
        /// The weapon.
        pub weapon: FormId,
        /// At whom or what.
        pub target: Option<PackageTarget>,
        /// Where.
        pub place: Option<PackagePlace>,
    }

    /// What is special about an escort.
    pub struct Escort {
        /// How far away the others may be, in game units.
        pub follow_radius: u32,
        /// Where somebody looks for them.
        pub place: Option<PackagePlace>,
    }

    /// What is special about following somebody.
    pub struct Follow {
        /// How near somebody has to be to begin, in game units.
        pub start_radius: f32,
        /// Where they begin.
        pub place: Option<PackagePlace>,
    }

    /// What is special about a walk from marker to marker.
    pub struct PatrolManner {
        /// Whether it begins again at its end.
        pub repeats: bool,
        /// Whether it begins at the nearest marker.
        pub starts_at_nearest: bool,
    }

    /// What is special about guarding something.
    pub struct GuardManner {
        /// A distance or a time. The original does not show which.
        pub unknown_number: f32,
        /// A whole number. It is not known what for.
        pub unknown_count: u32,
        /// A switch. It is not known what for.
        pub unknown_switch: bool,
    }

    /// Crimes that somebody raises an alarm for.
    pub struct Alarm {
        /// The crimes, by their kind and their number among those of the kind.
        pub crimes: Vec<CrimePlace>,
        /// Whether they speak to who did it at once.
        pub greets_at_once: bool,
    }

    /// Where a crime stands among those of [`Part::Processes`](crate::Part::Processes).
    pub struct CrimePlace {
        /// Its kind.
        pub kind: u8,
        /// Its place among those of the kind.
        pub place: u16,
    }

    /// Who talks with whom.
    pub struct Partners {
        /// Who begins.
        pub speaker: FormId,
        /// With whom.
        pub target: FormId,
        /// A second place for it.
        pub second_place: FormId,
        /// Whether who begins looks at the other one.
        pub looks_at_target: bool,
        /// Whether the package was made for this talk.
        pub is_made_for_talk: bool,
    }

    /// Where somebody flees to.
    pub struct Flight {
        /// Whether the place has to be chosen.
        pub chooses_place: bool,
        /// Whether they flee from a fight.
        pub is_in_combat: bool,
        /// The place.
        pub place: [f32; 3],
        /// How long they still flee, in seconds.
        pub seconds: f32,
        /// Whether they got away.
        pub has_escaped: bool,
        /// Whether they know from whom they flee.
        pub knows_target: bool,
        /// Whether they ride.
        pub rides: bool,
        /// The door that they flee through.
        pub door: FormId,
        /// Whom or what they flee to.
        pub refuge: FormId,
        /// What they flee from.
        pub avoided: Vec<FormId>,
    }

    /// What somebody watches from a distance.
    pub struct Spectacle {
        /// How long ago they looked for a path, in milliseconds.
        pub since_path: u64,
        /// Until they do something else, in seconds.
        pub seconds: f32,
        /// Until they speak about it, in seconds.
        pub talk_seconds: f32,
        /// How far the danger reaches, in game units.
        pub radius: f32,
        /// Whether it is over.
        pub is_over: bool,
        /// Where it is.
        pub center: [f32; 3],
        /// Who is dangerous there.
        pub threats: Vec<Threat>,
    }

    /// Something dangerous that somebody watches.
    pub struct Threat {
        /// How dangerous it is, by the numbers of the original.
        pub level: u32,
        /// How long ago it was noticed, in milliseconds.
        pub since_noticed: u64,
        /// How far it reaches, in game units.
        pub radius: f32,
        /// Where it comes from.
        pub source_place: [f32; 3],
        /// Where it goes to.
        pub target_place: [f32; 3],
        /// Whether it comes from somebody.
        pub has_source: bool,
        /// Whether it is meant for somebody.
        pub has_target: bool,
        /// From whom it comes.
        pub source: FormId,
        /// For whom it is.
        pub target: FormId,
    }

    /// Somebody who is where they may not be.
    pub struct Trespass {
        /// Until something happens, in seconds.
        pub seconds: f32,
        /// Four whole numbers of which it is not known yet what they are for.
        pub unknown: [u32; 4],
        /// Who it is, or where.
        pub form: FormId,
    }
}

kinds! {
    /// What somebody keeps while they do a package, by the kind of that.
    pub enum Kept: i8 {
        /// Whom they escort.
        Escort(FormId) = 2,
        /// Their markers.
        Patrol(Patrol) = 13,
        /// What they guard.
        Guard(Guard) = 14,
        /// Nothing, for somebody who uses a weapon.
        Shoot = 16,
        /// How far they are with the steps.
        Steps(Steps) = 18,
    }
}

named! {
    /// The value of an input.
    pub enum InputValue {
        /// A switch.
        Bool(bool) = "Bool",
        /// A whole number.
        Int(i32) = "Int",
        /// A number.
        Float(f32) = "Float",
        /// A place.
        Place(PackagePlace) = "Location",
        /// An area.
        Area(Option<Area>) = "LocWrapper",
        /// A reference.
        Reference(PackageTarget) = "SingleRef",
        /// What to look for. Its value is not in saves.
        Target = "TargetSelector",
        /// What is said. Its value is not in saves.
        Topic = "Topic",
        /// What was found.
        Objects(Vec<Found>) = "ObjectList",
    }
}

/// A package that the game itself made.
#[derive(Clone, Debug, PartialEq)]
pub struct MadePackage {
    /// Its numbers and flags.
    pub record: Record,
    /// Where it is done.
    pub place: Option<PackagePlace>,
    /// Whom it is about.
    pub target: Option<PackageTarget>,
    /// What only its kind has.
    pub details: Option<Details>,
    /// What is done for it, by the numbers of the original.
    pub action: i32,
    /// What the running game keeps with it, for some kinds.
    pub purpose: Purpose,
}

kinds! {
    /// What only some kinds of packages have.
    pub enum Details: i8 {
        /// To follow somebody.
        Follow(Follow) = 1,
        /// To escort somebody.
        Escort(Escort) = 2,
        /// To eat something. This is where somebody looks for it.
        Eat(Option<PackagePlace>) = 3,
        /// To use something. This is where somebody looks for it.
        UseItem(Option<PackagePlace>) = 8,
        /// To ambush somebody. This is where somebody waits for them.
        Ambush(Option<PackagePlace>) = 9,
        /// To walk from marker to marker.
        Patrol(PatrolManner) = 13,
        /// To guard something.
        Guard(GuardManner) = 14,
        /// To talk.
        Talk(Talk) = 15,
        /// To use a weapon.
        Shoot(Shoot) = 16,
        /// To go through steps, which the person keeps.
        Steps = 18,
        /// To talk, when the game and not a record wants it.
        GameTalk(Talk) = 28,
    }
}

/// What the running game keeps with a package that it made.
#[derive(Clone, Debug, PartialEq)]
pub enum Purpose {
    /// Nothing.
    None,
    /// Who talks.
    Talk(Partners),
    /// What the alarm is for.
    Alarm(Alarm),
    /// Where somebody flees to.
    Flee(Flight),
    /// What somebody watches.
    Watch(Spectacle),
    /// Who is where they may not be.
    Trespass(Trespass),
}

/// The kinds of packages for which the game keeps more.
mod kind {
    pub(super) const DIALOGUE: i8 = 15;
    pub(super) const ALARM: i8 = 21;
    pub(super) const FLEE: i8 = 22;
    pub(super) const TRESPASS: i8 = 23;
    pub(super) const SPECTATOR: i8 = 24;
    pub(super) const GAME_DIALOGUE: i8 = 28;
}

/// The bits that say what a package has that the game made.
mod parts {
    pub(super) const PLACE: u8 = 1 << 0;
    pub(super) const TARGET: u8 = 1 << 1;
    pub(super) const DETAILS: u8 = 1 << 2;
}

impl MadePackage {
    /// Reads one of a kind, which says what the running game keeps with it.
    fn read(kind: i8, reader: &mut Reader<'_>) -> Result<Self> {
        let record: Record = Field::read(reader)?;
        let has: u8 = reader.read()?;
        let place = read_part(reader, has & parts::PLACE != 0)?;
        let target = read_part(reader, has & parts::TARGET != 0)?;
        let details = if has & parts::DETAILS != 0 { Some(Details::read_contents(record.kind, reader)?) } else { None };
        let action = Field::read(reader)?;
        let purpose = match kind {
            kind::DIALOGUE | kind::GAME_DIALOGUE => Purpose::Talk(Field::read(reader)?),
            kind::ALARM => Purpose::Alarm(Field::read(reader)?),
            kind::FLEE => Purpose::Flee(Field::read(reader)?),
            kind::SPECTATOR => Purpose::Watch(Field::read(reader)?),
            kind::TRESPASS => Purpose::Trespass(Field::read(reader)?),
            _ => Purpose::None,
        };
        Ok(Self { record, place, target, details, action, purpose })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.record.write(writer);
        let bit = |is_there: bool, bit| if is_there { bit } else { 0 };
        (bit(self.place.is_some(), parts::PLACE)
            | bit(self.target.is_some(), parts::TARGET)
            | bit(self.details.is_some(), parts::DETAILS))
        .write(writer);
        write_part(&self.place, writer);
        write_part(&self.target, writer);
        if let Some(details) = &self.details {
            details.write_contents(writer);
        }
        self.action.write(writer);
        match &self.purpose {
            Purpose::None => {}
            Purpose::Talk(partners) => partners.write(writer),
            Purpose::Alarm(alarm) => alarm.write(writer),
            Purpose::Flee(flight) => flight.write(writer),
            Purpose::Watch(spectacle) => spectacle.write(writer),
            Purpose::Trespass(trespass) => trespass.write(writer),
        }
    }
}

impl CurrentPackage {
    /// What stands for no kind of package.
    const NO_KIND: i8 = -1;

    /// The highest byte of forms that the game itself makes.
    const MADE: u32 = 0xff;
}

impl Field for CurrentPackage {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let is_named = reader.names_form()?;
        let package: FormId = Field::read(reader)?;
        if !is_named {
            return Ok(Self(None));
        }
        let made = if package.0 >> 24 == Self::MADE {
            match Field::read(reader)? {
                Self::NO_KIND => None,
                kind => Some(MadePackage::read(kind, reader)?),
            }
        } else {
            None
        };
        let kept = match Field::read(reader)? {
            Self::NO_KIND => None,
            kind => Some(Kept::read_contents(kind, reader)?),
        };
        let manner = Field::read(reader)?;
        // If its plugin is gone, so is what somebody kept for it.
        let is_gone = package == FormId(0);
        Ok(Self((!is_gone).then(|| Box::new(Doing { package, made, kept, manner }))))
    }

    fn write(&self, writer: &mut Writer<'_>) {
        let Some(doing) = self.0.as_deref().filter(|doing| doing.package != FormId(0)) else {
            return writer.form(FormId(0));
        };
        doing.package.write(writer);
        if doing.package.0 >> 24 == Self::MADE {
            match &doing.made {
                Some(made) => {
                    made.record.kind.write(writer);
                    made.write(writer);
                }
                None => Self::NO_KIND.write(writer),
            }
        }
        match &doing.kept {
            Some(kept) => kept.write(writer),
            None => Self::NO_KIND.write(writer),
        }
        doing.manner.write(writer);
    }
}

