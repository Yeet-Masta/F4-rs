//! What saves keep of the packages that the game made, beyond what every package has.

use std::sync::Arc;

use f4_formats::{Error, Result};
use f4_forms::FormId;
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    Memory,
    alarm::{Alarm, CrimeMark},
    duties::{Duty, EscortDuty, GuardDuty},
    escape::Escape,
    eviction::Eviction,
    spectacle::{Danger, Spectacle, Threat},
};
use crate::packages::{
    choose::MadePackage,
    places::{
        Area, Surroundings,
        saves::{load_count, load_link, save_count, save_link},
    },
    rules::kind::Kind,
    targets::{load_target, save_target},
    tree::guard::watch::Guard,
};

/// What a save has to know to keep these things.
pub trait Archive {
    /// The place of a crime in the list of its kind, as the save has these lists. Nothing if it is not listed.
    fn crime_place(&self, crime: CrimeMark) -> Option<u16>;

    /// The crime at a place in the list of a kind.
    fn crime_at(&self, kind: i8, place: u16) -> Option<CrimeMark>;

    /// The package with this number that a trespasser has, with which others send them away.
    ///
    /// Saves have these with the trespasser, so those have to be read first.
    fn shared_package(&self, id: FormId) -> Option<Arc<MadePackage>>;

    /// The time in milliseconds, by the clock with which people [watch fights](Spectacle::update).
    fn milliseconds(&self) -> u64;
}

/// What stands for no crime.
const NO_CRIME: u32 = u32::MAX;

fn save_numbers(numbers: &[f32], writer: &mut Writer<'_>) {
    for number in numbers {
        writer.bytes(number.to_le_bytes());
    }
}

fn save_flag(flag: bool, writer: &mut Writer<'_>) {
    writer.bytes([u8::from(flag)]);
}

fn load_flag(reader: &mut Reader<'_>) -> Result<bool> {
    Ok(reader.read::<u8>()? != 0)
}

fn save_reference(reference: Option<ReferenceKey>, world: &impl Surroundings, writer: &mut Writer<'_>) {
    writer.form(reference.and_then(|reference| world.id(reference)).unwrap_or_default());
}

fn load_reference(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Option<ReferenceKey>> {
    Ok(world.reference(reader.form()?))
}

fn load_position(reader: &mut Reader<'_>) -> Result<Vec3> {
    Ok(Vec3::from_array(reader.read()?))
}

fn invalid(problem: impl Into<String>) -> Error {
    // The reader of saves does not say where it is.
    Error::Invalid { position: 0, problem: problem.into() }
}

impl Memory {
    /// Writes it.
    pub fn save(&self, archive: &impl Archive, world: &impl Surroundings, writer: &mut Writer<'_>) {
        match self {
            Self::Alarm(alarm) => alarm.save(archive, writer),
            Self::Escape(escape) => escape.save(world, writer),
            Self::Eviction(eviction) => eviction.save(writer),
            Self::Spectacle(spectacle) => spectacle.save(archive.milliseconds(), world, writer),
        }
    }

    /// Reads what packages of a kind have. It is nothing for most kinds.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        kind: Kind,
        archive: &impl Archive,
        world: &impl Surroundings,
        reader: &mut Reader<'_>,
    ) -> Result<Option<Self>> {
        Ok(Some(match kind {
            Kind::Alarm => Self::Alarm(Alarm::load(archive, reader)?),
            Kind::Flee => Self::Escape(Escape::load(world, reader)?),
            Kind::Trespass => Self::Eviction(Eviction::load(reader)?),
            Kind::Spectator => Self::Spectacle(Spectacle::load(archive.milliseconds(), world, reader)?),
            _ => return Ok(None),
        }))
    }
}

impl Alarm {
    /// The original writes a crime that is not listed any more as the first one of the list. Here it is left out.
    fn save(&self, archive: &impl Archive, writer: &mut Writer<'_>) {
        let places = self.crimes.iter().filter_map(|&crime| Some((crime.kind, archive.crime_place(crime)?)));
        let places: Vec<_> = places.collect();
        save_count(places.len(), writer);
        for (kind, place) in places {
            writer.bytes(kind.to_le_bytes());
            writer.bytes(place.to_le_bytes());
        }
        save_flag(self.talks_first, writer);
    }

    /// The crimes are in the opposite order then, as in the original.
    fn load(archive: &impl Archive, reader: &mut Reader<'_>) -> Result<Self> {
        let mut alarm = Self::default();
        for _ in 0..load_count(reader)? {
            let (kind, place) = (reader.read()?, reader.read()?);
            if let Some(crime) = archive.crime_at(kind, place) {
                alarm.add(crime);
            }
        }
        alarm.talks_first = load_flag(reader)?;
        Ok(alarm)
    }
}

impl Escape {
    fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        save_flag(self.finds_own_goal, writer);
        save_flag(self.is_from_fight, writer);
        save_numbers(&self.unused_position.to_array(), writer);
        save_numbers(&[self.safe_seconds], writer);
        for flag in [self.has_escaped, self.knows_danger, self.rides] {
            save_flag(flag, writer);
        }
        save_reference(self.door, world, writer);
        save_reference(self.refuge, world, writer);
        save_count(self.avoided.len(), writer);
        for &danger in &self.avoided {
            save_reference(Some(danger), world, writer);
        }
    }

    fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        let mut escape = Self {
            finds_own_goal: load_flag(reader)?,
            is_from_fight: load_flag(reader)?,
            unused_position: load_position(reader)?,
            safe_seconds: reader.read()?,
            has_escaped: load_flag(reader)?,
            knows_danger: load_flag(reader)?,
            rides: load_flag(reader)?,
            door: load_reference(world, reader)?,
            refuge: load_reference(world, reader)?,
            avoided: Vec::new(),
        };
        for _ in 0..load_count(reader)? {
            // The key that no reference has stands for one that is gone.
            escape.avoided.push(load_reference(world, reader)?.unwrap_or_default());
        }
        Ok(escape)
    }
}

impl Eviction {
    fn save(&self, writer: &mut Writer<'_>) {
        save_numbers(&[self.until_warning], writer);
        writer.bytes(self.warnings.to_le_bytes());
        writer.bytes(self.crime.unwrap_or(NO_CRIME).to_le_bytes());
        writer.bytes(self.patience.to_le_bytes());
        writer.bytes(self.people.to_le_bytes());
        save_link(self.owner, writer);
    }

    fn load(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            until_warning: reader.read()?,
            warnings: reader.read()?,
            crime: Some(reader.read()?).filter(|&crime| crime != NO_CRIME),
            patience: reader.read()?,
            people: reader.read()?,
            owner: load_link(reader)?,
        })
    }
}

impl Spectacle {
    /// Writes it. Times are saved by how long ago they were.
    fn save(&self, now: u64, world: &impl Surroundings, writer: &mut Writer<'_>) {
        writer.bytes(now.wrapping_sub(self.sought_way_at).to_le_bytes());
        save_numbers(&[self.unused_timer, self.silence, self.radius], writer);
        save_flag(self.is_over, writer);
        save_numbers(&self.center.to_array(), writer);
        save_count(self.threats.len(), writer);
        for threat in &self.threats {
            threat.save(now, world, writer);
        }
    }

    fn load(now: u64, world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        let sought_way_at = now.wrapping_sub(reader.read()?);
        let [unused_timer, silence, radius] = reader.read()?;
        let (is_over, center) = (load_flag(reader)?, load_position(reader)?);
        let threats = (0..load_count(reader)?).map(|_| Threat::load(now, world, reader)).collect::<Result<_>>()?;
        Ok(Self { threats, center, radius, is_over, sought_way_at, unused_timer, silence })
    }
}

impl Threat {
    fn save(&self, now: u64, world: &impl Surroundings, writer: &mut Writer<'_>) {
        writer.bytes((self.danger as i32).to_le_bytes());
        writer.bytes(now.wrapping_sub(self.noticed_at).to_le_bytes());
        save_numbers(&[self.radius], writer);
        let positions = [self.attacker_position, self.victim_position];
        for position in positions {
            save_numbers(&position.unwrap_or_default().to_array(), writer);
        }
        for position in positions {
            save_flag(position.is_some(), writer);
        }
        save_reference(self.attacker, world, writer);
        save_reference(self.victim, world, writer);
    }

    fn load(now: u64, world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        let danger = match reader.read::<i32>()? {
            0 => Danger::None,
            1 => Danger::Low,
            2 => Danger::Medium,
            3 => Danger::High,
            other => return Err(invalid(format!("there is no danger {other}"))),
        };
        let noticed_at = now.wrapping_sub(reader.read()?);
        let radius = reader.read()?;
        let (attacker_position, victim_position) = (load_position(reader)?, load_position(reader)?);
        let (had_attacker, had_victim) = (load_flag(reader)?, load_flag(reader)?);
        Ok(Self {
            danger,
            noticed_at,
            radius,
            attacker_position: had_attacker.then_some(attacker_position),
            victim_position: had_victim.then_some(victim_position),
            attacker: load_reference(world, reader)?,
            victim: load_reference(world, reader)?,
        })
    }
}

impl Duty {
    /// Writes it. Which kind it is stands before it.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        match self {
            Self::Guard(duty) => duty.save(world, writer),
            Self::Escort(duty) => writer.form(duty.package.unwrap_or_default()),
            Self::Shoot => {}
        }
    }

    /// Reads what somebody remembers of a package of a kind. It is nothing for kinds of which they remember nothing.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(kind: Kind, world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Option<Self>> {
        Ok(Some(match kind {
            Kind::Guard => Self::Guard(Box::new(GuardDuty::load(world, reader)?)),
            Kind::Escort => {
                let package = Some(reader.form()?).filter(|&package| package != FormId(0));
                Self::Escort(EscortDuty { package, people: Vec::new() })
            }
            Kind::UseWeapon => Self::Shoot,
            _ => return Ok(None),
        }))
    }
}

impl GuardDuty {
    fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        writer.bytes(u32::from(self.is_waiting).to_le_bytes());
        save_numbers(&[self.since_warning], writer);
        writer.bytes(self.warnings.to_le_bytes());
        save_reference(self.warned, world, writer);
        let Guard { warned_area, guarded_area, attacked_area, warning_place } = &self.areas;
        for area in [guarded_area, warned_area, attacked_area, warning_place] {
            Area::save(area.as_ref(), world, writer);
        }
        for flag in [self.interrupts, self.is_gesturing, self.suspects.is_some()] {
            save_flag(flag, writer);
        }
        if let Some(suspects) = &self.suspects {
            save_target(suspects, writer);
        }
    }

    fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        let is_waiting = match reader.read::<u32>()? {
            0 => false,
            1 => true,
            other => return Err(invalid(format!("guards do nothing called {other}"))),
        };
        let (since_warning, warnings) = (reader.read()?, reader.read()?);
        let warned = load_reference(world, reader)?;
        let guarded_area = Area::load(world, reader)?;
        let warned_area = Area::load(world, reader)?;
        let attacked_area = Area::load(world, reader)?;
        let warning_place = Area::load(world, reader)?;
        let (interrupts, is_gesturing) = (load_flag(reader)?, load_flag(reader)?);
        let suspects = if load_flag(reader)? { Some(load_target(reader)?) } else { None };
        Ok(Self {
            is_waiting,
            warned,
            warnings,
            since_warning,
            areas: Guard { warned_area, guarded_area, attacked_area, warning_place },
            suspects,
            interrupts,
            is_gesturing,
        })
    }
}
