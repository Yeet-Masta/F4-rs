//! The state of a fight in saves.

use f4_formats::Result;
use f4_forms::FormId;
use f4_save::{Reader, Writer};
use f4_world::time::{Clock, TimeStamp, Timer};
use glam::Vec3;

use super::{
    Courage, Dangers, Past, Place, Reach, Report, State, TargetSight, ThreatId, UnreachablePlace, UnreachableTarget,
};
use crate::{
    combat::{
        board::{load_time, load_timer, save_time, save_timer},
        controller::Things,
    },
    detection::BodyPart,
    packages::places::{
        Space,
        saves::{load_count, save_count},
    },
};

/// The first version whose saves say where targets were that could not be reached, and since when.
const WITH_PLACES: u8 = 8;
/// The first version whose saves say whether somebody went to look for the target.
const WITH_INVESTIGATED: u8 = 20;

impl State {
    /// Writes it in the order that the original's files have.
    pub fn save(&self, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        let Self { target, courage, reach, past, dangers, is_fleeing, is_initializing } = self;
        let report = &target.report;
        writer.bytes(
            [
                report.is_detected,
                report.is_lost,
                report.is_known,
                report.is_suspected,
                report.is_investigated,
                report.is_confirmed,
                target.is_in_sight,
                target.is_unobstructed,
                target.is_obstructed,
            ]
            .map(u8::from),
        );
        writer.bytes(part_number(target.visible_part).to_le_bytes());
        save_position(target.seen_place, writer);
        save_position(target.visible_place, writer);
        writer.bytes(target.visibility.to_le_bytes());
        writer.bytes(dangers.score.to_le_bytes());
        writer.bytes([courage.first_confidence, courage.confidence]);
        writer.bytes(courage.modifier.to_le_bytes());
        writer.bytes(courage.odds.to_le_bytes());
        writer.bytes([u8::from(*is_fleeing)]);
        writer.bytes(past.damage.to_le_bytes());
        for time in [
            target.seen_at,
            report.detected_at,
            target.obstructed_at,
            past.attacked_at,
            past.was_attacked_at,
            past.was_hurt_at,
            past.was_helpless_at,
            past.path_started_at,
        ] {
            save_time(time, clock, writer);
        }

        save_count(reach.targets.len(), writer);
        for UnreachableTarget { target, place, distance, since } in &reach.targets {
            writer.form(target.map_or(FormId(0), |target| things.id(target.into())));
            save_place(place.unwrap_or(NOWHERE), writer);
            writer.bytes(distance.to_le_bytes());
            save_time(*since, clock, writer);
        }
        save_count(reach.places.len(), writer);
        for UnreachablePlace { place, at } in &reach.places {
            save_place(*place, writer);
            save_time(*at, clock, writer);
        }
        save_count(dangers.near.len(), writer);
        dangers.near.iter().for_each(|danger| writer.form(FormId(danger.0)));
        writer.bytes([u8::from(*is_initializing)]);
        save_timer(courage.timer, clock, writer);
        save_time(dangers.checked_at, clock, writer);
        writer.bytes(dangers.interval.to_le_bytes());
    }

    /// Reads what [`save`](Self::save) wrote. Dangers that there are no longer have to be taken out of it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(things: &dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<Self> {
        let mut flag = || Ok::<_, f4_formats::Error>(reader.read::<u8>()? != 0);
        let [is_detected, is_lost, is_known, is_suspected] = [flag()?, flag()?, flag()?, flag()?];
        let is_investigated = reader.version() >= WITH_INVESTIGATED && reader.read::<u8>()? != 0;
        let [is_confirmed, is_in_sight, is_unobstructed, is_obstructed] =
            reader.read::<[u8; 4]>()?.map(|flag| flag != 0);
        let visible_part = part_from_number(reader.read()?);
        let seen_place = load_position(reader)?;
        let visible_place = load_position(reader)?;
        let [visibility, score]: [f32; 2] = reader.read()?;
        let [first_confidence, confidence]: [u8; 2] = reader.read()?;
        let [modifier, odds]: [f32; 2] = reader.read()?;
        let is_fleeing = reader.read::<u8>()? != 0;
        let damage = reader.read()?;
        let mut time = || load_time(clock, reader);
        let seen_at = time()?;
        let detected_at = time()?;
        let obstructed_at = time()?;
        let past = Past {
            attacked_at: time()?,
            was_attacked_at: time()?,
            was_hurt_at: time()?,
            was_helpless_at: time()?,
            path_started_at: time()?,
            damage,
        };

        let reach = Reach {
            targets: load_list(reader, |reader| {
                let target = things.actor(reader.form()?);
                let has_place = reader.version() >= WITH_PLACES;
                let place = has_place.then(|| load_place(things, reader)).transpose()?;
                let distance = reader.read()?;
                let since = if has_place { load_time(clock, reader)? } else { TimeStamp::now(clock) };
                Ok(UnreachableTarget { target, place, distance, since })
            })?,
            places: load_list(reader, |reader| {
                Ok(UnreachablePlace { place: load_place(things, reader)?, at: load_time(clock, reader)? })
            })?,
        };
        let near = load_list(reader, |reader| Ok(ThreatId(reader.form()?.0)))?;
        let is_initializing = reader.read::<u8>()? != 0;
        let timer: Timer = load_timer(clock, reader)?;
        let checked_at = load_time(clock, reader)?;
        let interval = reader.read()?;

        let report =
            Report { is_detected, is_lost, is_known, is_suspected, is_investigated, is_confirmed, detected_at };
        Ok(Self {
            target: TargetSight {
                report,
                is_in_sight,
                is_unobstructed,
                is_obstructed,
                visible_part,
                seen_place,
                visible_place,
                seen_at,
                obstructed_at,
                visibility,
            },
            courage: Courage { first_confidence, confidence, modifier, odds, timer },
            reach,
            past,
            dangers: Dangers { near, score, checked_at, interval },
            is_fleeing,
            is_initializing,
        })
    }
}

/// What saves get for a place that is not known.
const NOWHERE: Place = Place { position: Vec3::ZERO, space: None };

fn load_list<T>(reader: &mut Reader<'_>, mut load: impl FnMut(&mut Reader<'_>) -> Result<T>) -> Result<Vec<T>> {
    (0..load_count(reader)?).map(|_| load(reader)).collect()
}

fn save_position(position: Vec3, writer: &mut Writer<'_>) {
    position.to_array().iter().for_each(|number| writer.bytes(number.to_le_bytes()));
}

fn load_position(reader: &mut Reader<'_>) -> Result<Vec3> {
    reader.read().map(Vec3::from_array)
}

/// Writes a position and what it is in.
pub(in crate::combat) fn save_place(place: Place, writer: &mut Writer<'_>) {
    save_position(place.position, writer);
    writer.form(match place.space {
        Some(Space::Room(room)) => room.id,
        Some(Space::World(world)) => world.id,
        None => FormId(0),
    });
}

/// Reads what [`save_place`] wrote.
pub(in crate::combat) fn load_place(things: &dyn Things, reader: &mut Reader<'_>) -> Result<Place> {
    Ok(Place { position: load_position(reader)?, space: things.space(reader.form()?) })
}

fn part_number(part: Option<BodyPart>) -> u32 {
    match part {
        None => 0,
        Some(BodyPart::Eyes) => 1,
        Some(BodyPart::Head) => 2,
        Some(BodyPart::Torso) => 3,
        Some(BodyPart::Feet) => 4,
    }
}

fn part_from_number(number: u32) -> Option<BodyPart> {
    match number {
        1 => Some(BodyPart::Eyes),
        2 => Some(BodyPart::Head),
        3 => Some(BodyPart::Torso),
        4 => Some(BodyPart::Feet),
        _ => None,
    }
}
