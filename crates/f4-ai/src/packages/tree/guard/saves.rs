//! What saves keep of these procedures.

use f4_formats::Result;
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    Avoided, WayKey,
    flee::Flee,
    flight::{Hover, Orbit, Trip},
    grab::Grab,
    stay_away::StayAway,
    watch::{Guard, KeepAnEyeOn},
};
use crate::packages::places::{
    Area, Surroundings,
    saves::{load_count, save_count},
};

/// Writes and reads ways, whose form in a save belongs to whoever finds them.
pub trait WayArchive {
    /// Writes a way, or that there is none.
    fn save_way(&self, way: Option<WayKey>, writer: &mut Writer<'_>);

    /// Reads what [`save_way`](Self::save_way) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_way(&self, reader: &mut Reader<'_>) -> Result<Option<WayKey>>;
}

/// Writes and reads what is remembered of travelling.
pub trait TravelArchive: WayArchive {
    /// What is remembered of travelling.
    type Travel;

    /// Writes it.
    fn save_travel(&self, travel: &Self::Travel, writer: &mut Writer<'_>);

    /// Reads it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_travel(&self, reader: &mut Reader<'_>) -> Result<Self::Travel>;
}

fn save_numbers(numbers: &[f32], writer: &mut Writer<'_>) {
    for number in numbers {
        writer.bytes(number.to_le_bytes());
    }
}

fn save_flags<const COUNT: usize>(flags: [bool; COUNT], writer: &mut Writer<'_>) {
    writer.bytes(flags.map(u8::from));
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

impl Avoided {
    fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        save_count(self.references().len(), writer);
        self.references().iter().for_each(|&reference| save_reference(Some(reference), world, writer));
    }

    fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        let count = load_count(reader)?;
        // The key that no reference has stands for one that is gone.
        let references = (0..count).map(|_| Ok(load_reference(world, reader)?.unwrap_or_default()));
        references.collect::<Result<_>>().map(Self::from_saved)
    }
}

impl<T> Flee<T> {
    /// Writes it. What the package says anyway in each frame is not all there.
    pub fn save(&self, world: &impl Surroundings, archive: &impl TravelArchive<Travel = T>, writer: &mut Writer<'_>) {
        Area::save(self.goal.as_ref(), world, writer);
        save_flags([self.travel.is_some()], writer);
        if let Some(travel) = &self.travel {
            archive.save_travel(travel, writer);
        }
        save_numbers(&self.unused_position.to_array(), writer);
        let Self { distance, goal_radius, avoided_radius, silence, longest_distance, .. } = *self;
        save_numbers(&[distance, goal_radius, avoided_radius, silence, longest_distance], writer);
        self.avoided.save(world, writer);
        save_reference(self.door, world, writer);
        save_reference(self.refuge, world, writer);
        save_flags([self.has_escaped, self.finds_own_goal], writer);
        archive.save_way(self.way, writer);
    }

    /// Reads it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        world: &impl Surroundings,
        archive: &impl TravelArchive<Travel = T>,
        reader: &mut Reader<'_>,
    ) -> Result<Self> {
        let goal = Area::load(world, reader)?;
        let travel = if load_flag(reader)? { Some(archive.load_travel(reader)?) } else { None };
        let unused_position = Vec3::from_array(reader.read()?);
        let [distance, goal_radius, avoided_radius, silence, longest_distance] = reader.read()?;
        let avoided = Avoided::load(world, reader)?;
        Ok(Self {
            goal,
            travel,
            unused_position,
            distance,
            goal_radius,
            avoided_radius,
            silence,
            longest_distance,
            avoided,
            door: load_reference(world, reader)?,
            refuge: load_reference(world, reader)?,
            has_escaped: load_flag(reader)?,
            finds_own_goal: load_flag(reader)?,
            way: archive.load_way(reader)?,
        })
    }
}

impl StayAway {
    /// Writes it. The original has room for a way here, but never any way.
    pub fn save(&self, world: &impl Surroundings, archive: &impl WayArchive, writer: &mut Writer<'_>) {
        save_numbers(&[self.distance, self.goal_radius, self.avoided_radius], writer);
        self.avoided.save(world, writer);
        save_flags([self.is_quiet, self.faces_danger], writer);
        archive.save_way(None, writer);
    }

    /// Reads it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, archive: &impl WayArchive, reader: &mut Reader<'_>) -> Result<Self> {
        let [distance, goal_radius, avoided_radius] = reader.read()?;
        let avoided = Avoided::load(world, reader)?;
        let (is_quiet, faces_danger) = (load_flag(reader)?, load_flag(reader)?);
        archive.load_way(reader)?;
        Ok(Self { avoided, distance, goal_radius, avoided_radius, is_quiet, faces_danger })
    }
}

impl Trip {
    /// Saves only have whether there is one, as the way is saved with the person.
    fn save(self, writer: &mut Writer<'_>) {
        save_flags([self != Self::None], writer);
    }

    fn load(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(if load_flag(reader)? { Self::FromSave } else { Self::None })
    }
}

impl Hover {
    /// Writes it.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        Area::save(self.area.as_ref(), world, writer);
        self.trip.save(writer);
    }

    /// Reads it. The way is known after [`Trip::resume`].
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { area: Area::load(world, reader)?, trip: Trip::load(reader)? })
    }
}

impl Orbit {
    /// Writes it.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        save_flags([self.begins_in_air], writer);
        Area::save(self.area.as_ref(), world, writer);
        self.trip.save(writer);
    }

    /// Reads it. The way is known after [`Trip::resume`].
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        let begins_in_air = load_flag(reader)?;
        Ok(Self { begins_in_air, area: Area::load(world, reader)?, trip: Trip::load(reader)? })
    }
}

impl Grab {
    /// Writes it.
    pub fn save(&self, world: &impl Surroundings, archive: &impl WayArchive, writer: &mut Writer<'_>) {
        save_reference(self.target, world, writer);
        archive.save_way(self.way, writer);
        save_flags([self.begins_in_air, self.is_grabbing], writer);
    }

    /// Reads it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, archive: &impl WayArchive, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            target: load_reference(world, reader)?,
            way: archive.load_way(reader)?,
            begins_in_air: load_flag(reader)?,
            is_grabbing: load_flag(reader)?,
        })
    }
}

impl Guard {
    /// Writes the areas. Whom they suspect is not there, as the package says it in each frame.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        let known = [&self.guarded_area, &self.warning_place];
        save_flags(known.map(Option::is_some), writer);
        known.into_iter().flatten().for_each(|area| area.save_known(world, writer));
        Area::save(self.warned_area.as_ref(), world, writer);
        Area::save(self.attacked_area.as_ref(), world, writer);
    }

    /// Reads the areas.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        let known = [load_flag(reader)?, load_flag(reader)?];
        let mut load_if = |is_there: bool| is_there.then(|| Area::load_known(world, reader)).transpose();
        let (guarded_area, warning_place) = (load_if(known[0])?, load_if(known[1])?);
        Ok(Self {
            guarded_area,
            warning_place,
            warned_area: Area::load(world, reader)?,
            attacked_area: Area::load(world, reader)?,
        })
    }
}

impl KeepAnEyeOn {
    /// Writes both areas.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        Area::save(self.observed_area.as_ref(), world, writer);
        Area::save(self.final_area.as_ref(), world, writer);
    }

    /// Reads both areas.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { observed_area: Area::load(world, reader)?, final_area: Area::load(world, reader)? })
    }
}
