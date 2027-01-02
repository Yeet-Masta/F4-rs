//! Threats in saves.

use f4_formats::{Error, Result};
use f4_forms::FormId;
use f4_save::{Reader, Writer};
use f4_world::{
    ReferenceKey,
    time::{Clock, Timer},
};
use glam::Vec3;

use super::{Kind, Threat, ThreatFlags, Threats};
use crate::{
    combat::{
        board::{load_time, save_time},
        controller::{Class, Things},
        state::ThreatId,
    },
    packages::places::saves::{load_count, save_count},
};

/// The number of the first threat among the things of a fight in a save. Those that others hold on to have
/// [numbers of their own](crate::combat::controller::Saved), which start at 2 and never come near this.
const FIRST_NUMBER: u64 = 1 << 62;
/// Stands beside the number, as all of the threat follows.
const IS_WHOLE: u64 = 1;

impl Threats {
    /// Writes all of them in the way of the original.
    pub fn save(&self, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        save_count(self.all.len(), writer);
        for (number, threat) in (FIRST_NUMBER..).step_by(2).zip(&self.all) {
            writer.form(FormId(threat.id.0));
            writer.bytes((number | IS_WHOLE).to_le_bytes());
            writer.bytes(threat.kind.class().0.to_le_bytes());
            threat.save(things, clock, writer);
        }
        save_time(self.added_at, clock, writer);
    }

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken, or has a kind of threat that there is not.
    pub fn load(things: &dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<Self> {
        let mut threats = Self::default();
        for _ in 0..load_count(reader)? {
            let id = ThreatId(reader.form()?.0);
            let _number: u64 = reader.read()?;
            let class = Class(reader.read()?);
            let kind = Kind::ALL.into_iter().find(|kind| kind.class() == class).ok_or_else(|| Error::Invalid {
                // The reader of saves does not say where it is.
                position: 0,
                problem: format!("there is no threat of the class {:#x}", class.0),
            })?;
            let threat = Threat { id, ..Threat::load(kind, things, clock, reader)? };
            threats.insert(threat, clock);
        }
        threats.added_at = load_time(clock, reader)?;
        Ok(threats)
    }
}

impl Threat {
    fn save(&self, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        let Self { id, kind: _, source, owner, target, place, rotation, velocity, .. } = self;
        let reference = |reference: &Option<ReferenceKey>| reference.map_or(FormId(0), |key| things.id(key));
        writer.form(FormId(id.0));
        writer.form(reference(source));
        writer.bytes(self.radius.to_le_bytes());
        save_time(self.begins_at, clock, writer);
        save_time(self.ends_at, clock, writer);
        writer.bytes(self.damage.to_le_bytes());
        save_vector(*place, writer);
        save_vector(*rotation, writer);
        for number in [self.length, self.height, self.spread, self.gravity] {
            writer.bytes(number.to_le_bytes());
        }
        save_vector(*velocity, writer);
        writer.form(reference(owner));
        writer.form(reference(target));
        writer.bytes(self.flags.bits().to_le_bytes());
    }

    fn load(kind: Kind, things: &dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<Self> {
        let id = ThreatId(reader.form()?.0);
        let source = things.reference(reader.form()?);
        let radius = reader.read()?;
        let begins_at = load_time(clock, reader)?;
        let ends_at = load_time(clock, reader)?;
        let damage = reader.read()?;
        let place = Vec3::from_array(reader.read()?);
        let rotation = Vec3::from_array(reader.read()?);
        let [length, height, spread, gravity] = reader.read()?;
        let velocity = Vec3::from_array(reader.read()?);
        let owner = things.reference(reader.form()?);
        let target = things.reference(reader.form()?);
        let flags = ThreatFlags::from_bits_retain(reader.read()?);
        Ok(Self {
            id,
            kind,
            source,
            owner,
            target,
            place,
            rotation,
            velocity,
            radius,
            length,
            height,
            spread,
            gravity,
            damage,
            begins_at,
            ends_at,
            flags,
            // Saves do not say when the speed was looked at.
            velocity_timer: Timer::STOPPED,
        })
    }
}

fn save_vector(vector: Vec3, writer: &mut Writer<'_>) {
    vector.to_array().iter().for_each(|number| writer.bytes(number.to_le_bytes()));
}
