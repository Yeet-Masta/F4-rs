//! People who sit, sleep, eat, or spend their time in some other way, in saves.

use f4_core::formulas::activities::{Pastime, Routine};
use f4_formats::{Error, Result};
use f4_forms::FormId;
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;

use super::{
    Resident, Target,
    idle_marker::AtMarker,
    meal::Meal,
    rest::Rest,
    sandbox::{
        Allowed, Chance, Doing, NO_PLACE, Options, PASTIMES, Sandbox, Stage, WaysIn, appointment::Appointments,
        needs_furniture,
    },
};
use crate::packages::{
    places::{
        Area, Surroundings,
        saves::{load_count, load_link, save_count, save_link},
    },
    range::Moment,
    tree::saves::Remembered,
};

/// Writes and reads what these procedures keep of others: ways, the use of an object, and strolls.
pub trait Keepsakes: Surroundings {
    /// A way that was asked for.
    type Path;
    /// What is remembered while somebody uses an object.
    type Use;
    /// What is remembered while somebody strolls around.
    type Stroll;

    /// The time on the clock of the AI.
    fn now(&self) -> f32;
    /// Whether the package has an input with this number.
    fn has_input(&self, number: u8) -> bool;

    /// Writes a way, or that there is none.
    fn save_path(&self, path: Option<&Self::Path>, writer: &mut Writer<'_>);
    /// Reads a way, or that there is none.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_path(&self, reader: &mut Reader<'_>) -> Result<Option<Self::Path>>;
    /// Writes how somebody uses an object.
    fn save_use(&self, usage: &Self::Use, writer: &mut Writer<'_>);
    /// Reads how somebody uses an object. What it is comes [later](Resident::aim_use).
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_use(&self, reader: &mut Reader<'_>) -> Result<Self::Use>;
    /// Writes a stroll.
    fn save_stroll(&self, stroll: &Self::Stroll, writer: &mut Writer<'_>);
    /// Reads a stroll.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_stroll(&self, reader: &mut Reader<'_>) -> Result<Self::Stroll>;
}

fn save_reference(reference: Option<ReferenceKey>, world: &impl Surroundings, writer: &mut Writer<'_>) {
    writer.form(reference.and_then(|reference| world.id(reference)).unwrap_or_default());
}

fn load_reference(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Option<ReferenceKey>> {
    Ok(world.reference(reader.form()?))
}

fn save_switch(switch: bool, writer: &mut Writer<'_>) {
    writer.bytes([u8::from(switch)]);
}

fn load_switch(reader: &mut Reader<'_>) -> Result<bool> {
    Ok(reader.read::<u8>()? != 0)
}

fn save_moment(moment: Moment, now: f32, writer: &mut Writer<'_>) {
    writer.bytes(moment.saved(now).to_le_bytes());
}

fn load_moment(now: f32, reader: &mut Reader<'_>) -> Result<Moment> {
    Ok(Moment::from_saved(reader.read()?, now))
}

/// The number for something that there is not.
const NOTHING: u32 = u32::MAX;
/// The number of the input for a target that is none.
const NO_INPUT: u8 = u8::MAX;

impl<P: Clone + PartialEq, U> Rest<P, U> {
    /// Writes it. Their way is not in saves.
    pub fn save<K: Keepsakes<Path = P, Use = U>>(&self, keepsakes: &K, writer: &mut Writer<'_>) {
        let input = match self.target {
            Target::Input(number) => number,
            Target::Chosen(_) => NO_INPUT,
        };
        writer.bytes([input]);
        save_switch(self.sleeps, writer);
        save_switch(self.ignores_reservations, writer);
        save_switch(self.usage.is_some(), writer);
        if let Some(usage) = &self.usage {
            keepsakes.save_use(usage, writer);
        }
    }

    /// Reads it. Then it has to be [finished](Self::finish_loading), or the sandbox around it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load<K: Keepsakes<Path = P, Use = U>>(keepsakes: &K, reader: &mut Reader<'_>) -> Result<Self> {
        /// Since this version, saves say whether people take reserved places.
        const SAYS_IGNORES_RESERVATIONS: u8 = 0x29;

        let input: u8 = reader.read()?;
        let target =
            if input != NO_INPUT && keepsakes.has_input(input) { Target::Input(input) } else { Target::Chosen(None) };
        Ok(Self {
            target,
            sleeps: load_switch(reader)?,
            ignores_reservations: reader.version() >= SAYS_IGNORES_RESERVATIONS && load_switch(reader)?,
            usage: if load_switch(reader)? { Some(keepsakes.load_use(reader)?) } else { None },
            path: None,
        })
    }

    /// Lets somebody go on after loading, as a procedure of its own and with this first input.
    ///
    /// If the package does not have the input any more that they used, they begin again with this one.
    pub fn finish_loading<R: Resident<Path = P, Use = U>>(&mut self, first: u8, person: &mut R) {
        match (self.target, &mut self.usage) {
            (Target::Chosen(_), usage) => {
                *usage = None;
                self.target = Target::Input(first);
            }
            (target, Some(usage)) => person.aim_use(usage, target),
            (_, None) => {}
        }
    }
}

impl Meal {
    /// Writes it.
    pub fn save(&self, writer: &mut Writer<'_>) {
        save_link(self.food, writer);
        writer.bytes(self.kind.to_le_bytes());
        save_switch(self.has_eaten, writer);
        save_switch(self.pretends, writer);
    }

    /// Reads it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            food: load_link(reader)?,
            kind: reader.read()?,
            has_eaten: load_switch(reader)?,
            pretends: load_switch(reader)?,
        })
    }
}

impl<P: Clone + PartialEq> AtMarker<P> {
    /// Writes it.
    pub fn save<K: Keepsakes<Path = P>>(&self, keepsakes: &K, writer: &mut Writer<'_>) {
        save_switch(self.is_new, writer);
        save_reference(self.marker, keepsakes, writer);
        writer.form(self.idle.map_or(FormId(0), |idle| idle.id));
        writer.bytes(self.number.to_le_bytes());
        save_moment(self.next_at, keepsakes.now(), writer);
        keepsakes.save_path(self.path.as_ref(), writer);
        save_switch(self.is_there, writer);
    }

    /// Reads it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load<K: Keepsakes<Path = P>>(keepsakes: &K, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            is_new: load_switch(reader)?,
            marker: load_reference(keepsakes, reader)?,
            idle: reader.form()?.link(),
            number: reader.read()?,
            next_at: load_moment(keepsakes.now(), reader)?,
            path: keepsakes.load_path(reader)?,
            failures: 0,
            is_there: load_switch(reader)?,
        })
    }
}

/// The bits of what people can do in a sandbox.
mod allowed {
    pub(super) const EATING: u32 = 1 << 0;
    pub(super) const SLEEPING: u32 = 1 << 1;
    pub(super) const IDLE_MARKERS: u32 = 1 << 3;
    pub(super) const SITTING: u32 = 1 << 4;
    pub(super) const STROLLING: u32 = 1 << 5;
    pub(super) const SPECIAL_FURNITURE: u32 = 1 << 6;
}

impl Allowed {
    fn bits(self) -> u32 {
        [
            (self.eating, allowed::EATING),
            (self.sleeping, allowed::SLEEPING),
            (self.idle_markers, allowed::IDLE_MARKERS),
            (self.sitting, allowed::SITTING),
            (self.strolling, allowed::STROLLING),
            (self.special_furniture, allowed::SPECIAL_FURNITURE),
        ]
        .into_iter()
        .fold(0, |bits, (is_on, bit)| if is_on { bits | bit } else { bits })
    }

    fn from_bits(bits: u32) -> Self {
        let has = |bit| bits & bit != 0;
        Self {
            eating: has(allowed::EATING),
            sleeping: has(allowed::SLEEPING),
            idle_markers: has(allowed::IDLE_MARKERS),
            sitting: has(allowed::SITTING),
            strolling: has(allowed::STROLLING),
            special_furniture: has(allowed::SPECIAL_FURNITURE),
        }
    }
}

fn save_pastime(pastime: Option<Pastime>, writer: &mut Writer<'_>) {
    let number = PASTIMES.iter().position(|&other| Some(other) == pastime);
    writer.bytes(number.map_or(NOTHING, |number| number as u32).to_le_bytes());
}

fn load_pastime(reader: &mut Reader<'_>) -> Result<Option<Pastime>> {
    Ok(PASTIMES.get(reader.read::<u32>()? as usize).copied())
}

impl Chance {
    fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        save_pastime(self.pastime, writer);
        writer.bytes(self.weight.to_le_bytes());
        writer.bytes(self.score.to_le_bytes());
        writer.bytes(self.furniture.unwrap_or(NOTHING).to_le_bytes());
        save_reference(self.object, world, writer);
    }

    fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            pastime: load_pastime(reader)?,
            weight: reader.read()?,
            score: reader.read()?,
            furniture: Some(reader.read()?).filter(|&place| place != NOTHING),
            object: load_reference(world, reader)?,
        })
    }
}

impl<P> WaysIn<P> {
    /// Reads how many ways in somebody has tried. They look for the ways themselves again.
    fn load(reader: &mut Reader<'_>) -> Result<Self> {
        let tried = Some(reader.read()?).filter(|&tried| tried != NOTHING);
        Ok(Self { tried, path: None, entry: None, chance: 0, has_walking_entry: false })
    }
}

impl<P: Clone + PartialEq, U, S> Doing<P, U, S> {
    /// Writes what somebody does, or that they do nothing, with its kind.
    fn save<K: Keepsakes<Path = P, Use = U, Stroll = S>>(doing: Option<&Self>, keepsakes: &K, writer: &mut Writer<'_>) {
        let kind = doing.map(|doing| match doing {
            Self::Rest(_) => Remembered::SitSleep,
            Self::Meal(_) => Remembered::Eat,
            Self::Stroll(_) => Remembered::Wander,
            Self::Marker(_) => Remembered::UseIdleMarker,
        });
        let name = kind.map_or("", Remembered::name);
        writer.bytes((name.len() as u16).to_le_bytes());
        writer.bytes(name);
        match doing {
            Some(Self::Rest(rest)) => rest.save(keepsakes, writer),
            Some(Self::Meal(meal)) => meal.save(writer),
            Some(Self::Stroll(stroll)) => keepsakes.save_stroll(stroll, writer),
            Some(Self::Marker(marker)) => marker.save(keepsakes, writer),
            None => {}
        }
    }

    fn load<K: Keepsakes<Path = P, Use = U, Stroll = S>>(
        keepsakes: &K,
        reader: &mut Reader<'_>,
    ) -> Result<Option<Self>> {
        let length: u16 = reader.read()?;
        let name = reader.bytes(length.into())?;
        // Names in the game are the same in capitals.
        let kind = Remembered::ALL.iter().find(|kind| name.eq_ignore_ascii_case(kind.name().as_bytes()));
        Ok(Some(match kind {
            None => return Ok(None),
            Some(Remembered::SitSleep) => Self::Rest(Rest::load(keepsakes, reader)?),
            Some(Remembered::Eat) => Self::Meal(Meal::load(reader)?),
            Some(Remembered::Wander) => Self::Stroll(keepsakes.load_stroll(reader)?),
            Some(Remembered::UseIdleMarker) => Self::Marker(AtMarker::load(keepsakes, reader)?),
            Some(other) => {
                // The reader of saves does not say where it is.
                let problem = format!("nobody in a sandbox does {}", other.name()).into();
                return Err(Error::Invalid { position: 0, problem });
            }
        }))
    }
}

/// The appointments by their numbers.
const ROUTINES: [Routine; 4] = [Routine::Sleep, Routine::Breakfast, Routine::Lunch, Routine::Dinner];

impl<P: Clone + PartialEq, U, S> Sandbox<P, U, S> {
    /// Writes it.
    pub fn save<K: Keepsakes<Path = P, Use = U, Stroll = S>>(&self, keepsakes: &K, writer: &mut Writer<'_>) {
        let now = keepsakes.now();
        writer.bytes((self.stage as u32).to_le_bytes());
        save_pastime(self.pastime, writer);
        writer.bytes(self.duration.to_le_bytes());
        writer.bytes(self.since.to_le_bytes());
        save_switch(self.has_begun, writer);
        for moment in [self.next_area_at, self.look_at, self.arrives_at] {
            save_moment(moment, now, writer);
        }
        for switch in [self.chooses_again, self.knows_seat, self.knows_bed, self.options.only_preferred] {
            save_switch(switch, writer);
        }
        // A number of idle markers that the original never counts.
        writer.bytes(0_u32.to_le_bytes());
        writer.bytes([self.place]);
        let Appointments { routine, day, start, duration } = self.appointments;
        writer.bytes(day.to_le_bytes());
        for number in [start, duration, self.options.energy] {
            writer.bytes(number.to_le_bytes());
        }
        let routine = ROUTINES.iter().position(|&other| Some(other) == routine);
        writer.bytes(routine.map_or(NOTHING, |routine| routine as u32).to_le_bytes());
        writer.bytes(self.weights);
        save_reference(self.object, keepsakes, writer);
        save_reference(self.previous, keepsakes, writer);
        save_count(self.chances.len(), writer);
        self.chances.iter().for_each(|chance| chance.save(keepsakes, writer));
        Area::save(self.area.as_ref(), keepsakes, writer);
        Doing::save(self.doing.as_ref(), keepsakes, writer);
        writer.bytes(self.options.pastimes.bits().to_le_bytes());
        keepsakes.save_path(self.path.as_ref(), writer);
        writer.bytes(self.options.stroll.to_le_bytes());
        for switch in [self.was_taken, self.options.fills_scene, self.options.only_owned] {
            save_switch(switch, writer);
        }
        writer.bytes(self.options.above.to_le_bytes());
        writer.bytes(self.options.below.to_le_bytes());
        save_count(self.furniture.len(), writer);
        for furniture in &self.furniture {
            writer.bytes(furniture.tried.unwrap_or(NOTHING).to_le_bytes());
        }
    }

    /// Reads it. Then it has to be [finished](Self::finish_loading).
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load<K: Keepsakes<Path = P, Use = U, Stroll = S>>(keepsakes: &K, reader: &mut Reader<'_>) -> Result<Self> {
        let now = keepsakes.now();
        let stage = match reader.read::<u32>()? {
            0 => Stage::Arriving,
            1 => Stage::Ending,
            2 => Stage::Approaching,
            3 => Stage::Busy,
            4 => Stage::SeekingWays,
            other => {
                let problem = format!("nobody in a sandbox can be at stage {other}").into();
                return Err(Error::Invalid { position: 0, problem });
            }
        };
        let pastime = load_pastime(reader)?;
        let [duration, since] = reader.read()?;
        let has_begun = load_switch(reader)?;
        let next_area_at = load_moment(now, reader)?;
        let look_at = load_moment(now, reader)?;
        let arrives_at = load_moment(now, reader)?;
        let [chooses_again, knows_seat, knows_bed, only_preferred] =
            reader.read::<[u8; 4]>()?.map(|switch| switch != 0);
        // The number of idle markers.
        let _: u32 = reader.read()?;
        let place = reader.read()?;
        let day = reader.read()?;
        let [start, appointment_duration, energy] = reader.read()?;
        let routine = ROUTINES.get(reader.read::<u32>()? as usize).copied();
        let weights = reader.read()?;
        let object = load_reference(keepsakes, reader)?;
        let previous = load_reference(keepsakes, reader)?;
        let chances = (0..load_count(reader)?).map(|_| Chance::load(keepsakes, reader)).collect::<Result<Vec<_>>>()?;
        let area = Area::load(keepsakes, reader)?;
        let doing = Doing::load(keepsakes, reader)?;
        let pastimes = Allowed::from_bits(reader.read()?);
        let path = keepsakes.load_path(reader)?;
        let stroll = reader.read()?;
        let [was_taken, fills_scene, only_owned] = reader.read::<[u8; 3]>()?.map(|switch| switch != 0);
        let [above, below] = reader.read()?;
        let furniture = (0..load_count(reader)?).map(|_| WaysIn::load(reader)).collect::<Result<Vec<_>>>()?;
        Ok(Self {
            area,
            options: Options {
                pastimes,
                only_preferred,
                energy,
                stroll,
                fills_scene,
                only_owned,
                usable: None,
                above,
                below,
            },
            stage,
            chances,
            furniture,
            searches: 0,
            path,
            pastime,
            doing,
            duration,
            since,
            object,
            place,
            previous,
            next_area_at,
            look_at,
            arrives_at,
            weights,
            appointments: Appointments { routine, day, start, duration: appointment_duration },
            has_begun,
            chooses_again,
            knows_seat,
            knows_bed,
            goes_on: true,
            was_taken,
        })
    }

    /// Lets somebody go on after loading, once all references are there.
    ///
    /// They take the place again that they had. If somebody else has it, they take another one. Who finds none, or whose
    /// object is gone, chooses again. Nobody takes a place if the person `is_restored`, which the original asks the
    /// saved change for.
    pub fn finish_loading<R: Resident<Path = P, Use = U, Stroll = S>>(&mut self, is_restored: bool, person: &mut R) {
        let mut has_lost = false;
        let mut place = 0;
        while let Some(chance) = self.chances.get(place) {
            let needs_nothing = matches!(chance.pastime, Some(Pastime::EatStanding | Pastime::Wandering));
            if chance.object.is_none() && !needs_nothing {
                self.chances.swap_remove(place);
                has_lost = true;
            } else {
                place += 1;
            }
        }

        let object = self.object.filter(|&object| person.presence(object).is_some());
        if let Some(object) = object.filter(|_| !is_restored) {
            match person.user(object, self.place.into(), true) {
                Some(user) if user == person.me() => {}
                Some(_) => match person.reserve_free(object) {
                    Some(place) => self.place = place as u8,
                    None => has_lost = true,
                },
                None => {
                    person.reserve(object, self.place.into(), true);
                }
            }
        }
        if object.is_none() || has_lost {
            (self.pastime, self.duration) = (None, 0.0);
            (self.object, self.place) = (None, NO_PLACE);
            self.chooses_again = true;
            if has_lost {
                self.look_at = Moment::LONG_AGO;
            }
        } else if self.pastime.is_some_and(needs_furniture)
            && let Some(Doing::Rest(rest)) = &mut self.doing
        {
            rest.target = Target::Chosen(object);
            if let Some(usage) = &mut rest.usage {
                person.aim_use(usage, rest.target);
            }
        }
        self.area = self.area.filter(|area| area.cell(person).is_some() || area.world(person).is_some());
    }
}
