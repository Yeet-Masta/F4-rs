//! Selectors, and places beside targets, in saves.

use f4_formats::{Error, Result};
use f4_forms::FormId;
use f4_save::{Reader, Writer};
use f4_world::{
    ActorKey,
    time::{Clock, Timer},
};
use glam::Vec3;

use super::{
    Marks, Selector, SelectorKind, Selectors,
    ring::{Angle, Rings, Stand, StandKey},
    search::{Approach, ApproachState, Goal, TriangleId, Waiting},
};
use crate::{
    combat::{
        board::{load_timer, save_timer},
        controller::{Class, Loaded, Saved, SelectorKey, Thing, Things},
    },
    packages::places::saves::{load_count, save_count},
};

/// The names of the classes of selectors in the original.
mod classes {
    pub const BEST: &str = "CombatTargetSelectorStandard";
    pub const PREFERRED: &str = "CombatTargetSelectorPreferred";
    pub const FIXED: &str = "CombatTargetSelectorFixed";
    pub const RANDOM: &str = "CombatTargetSelectorRandom";
}

/// What saves have for the goal that was taken if there is none.
const NO_GOAL: u32 = u32::MAX;

impl Selector {
    /// The class that saves have for it.
    pub fn class(&self) -> Class {
        Class::named(match self.kind {
            SelectorKind::Best { .. } => classes::BEST,
            SelectorKind::Preferred { .. } => classes::PREFERRED,
            SelectorKind::Fixed => classes::FIXED,
            SelectorKind::Random { .. } => classes::RANDOM,
        })
    }

    /// Writes it in the order that the original's files have.
    pub fn save(&self, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        save_actor(self.target, things, writer);
        writer.bytes(self.rank.to_le_bytes());
        writer.bytes(self.marks.bits().to_le_bytes());
        match &self.kind {
            SelectorKind::Best { timer } => save_timer(*timer, clock, writer),
            SelectorKind::Preferred { timer, preferred } => {
                save_timer(*timer, clock, writer);
                save_actor(*preferred, things, writer);
            }
            SelectorKind::Fixed => {}
            SelectorKind::Random { chance, interval, .. } => {
                writer.bytes(chance.to_le_bytes());
                writer.bytes(interval.to_le_bytes());
            }
        }
    }

    /// Reads what [`save`](Self::save) wrote for a selector of the same kind.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(&mut self, things: &dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
        self.target = things.actor(reader.form()?);
        self.rank = reader.read()?;
        self.marks = Marks::from_bits_retain(reader.read()?);
        match &mut self.kind {
            SelectorKind::Best { timer } => *timer = load_timer(clock, reader)?,
            SelectorKind::Preferred { timer, preferred } => {
                *timer = load_timer(clock, reader)?;
                *preferred = things.actor(reader.form()?);
            }
            SelectorKind::Fixed => {}
            SelectorKind::Random { chance, interval, .. } => {
                *chance = reader.read()?;
                *interval = reader.read()?;
            }
        }
        Ok(())
    }
}

impl Selectors {
    /// Makes a selector of a class with nothing in it, if that is a class of selectors.
    pub fn create(&mut self, class: Class) -> Option<SelectorKey> {
        let timer = Timer::STOPPED;
        let kind = [
            (classes::BEST, SelectorKind::Best { timer }),
            (classes::PREFERRED, SelectorKind::Preferred { timer, preferred: None }),
            (classes::FIXED, SelectorKind::Fixed),
            (classes::RANDOM, SelectorKind::Random { timer, chance: 0.0, interval: 0.0 }),
        ]
        .into_iter()
        .find_map(|(name, kind)| (Class::named(name) == class).then_some(kind))?;
        Some(self.all.insert(Selector::new(None, 0, kind)))
    }
}

impl Stand {
    /// The class that saves have for it.
    pub fn class() -> Class {
        Class::named("CombatTargetLocation")
    }

    /// One with nothing in it, to be filled from a save.
    pub fn nowhere() -> Self {
        Self {
            owner: None,
            target: None,
            angle: Angle { middle: 0.0, width: 0.0, start: 0.0, end: 0.0 },
            offset: Vec3::ZERO,
        }
    }

    /// Writes it in the order that the original's files have.
    pub fn save(&self, things: &dyn Things, writer: &mut Writer<'_>) {
        save_actor(self.owner, things, writer);
        save_actor(self.target, things, writer);
        save_angle(&self.angle, writer);
        save_position(self.offset, writer);
    }
}

impl Rings {
    /// Reads what [`Stand::save`] wrote into a place that was made for it with [`restore`](Self::restore), and puts it
    /// into the circle around its target.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load_stand(&mut self, stand: StandKey, things: &dyn Things, reader: &mut Reader<'_>) -> Result<()> {
        let loaded = Stand {
            owner: things.actor(reader.form()?),
            target: things.actor(reader.form()?),
            angle: load_angle(reader)?,
            offset: Vec3::from_array(reader.read()?),
        };
        if let Some(stand) = self.stand_mut(stand) {
            *stand = loaded;
        }
        self.enter(stand);
        Ok(())
    }
}

impl Approach {
    /// The class that saves have for it.
    pub fn class() -> Class {
        Class::named("CombatTargetLocationSearch")
    }

    /// Writes all but the place that was found. That belongs to `result`, the [`Waiting`] that is there as long as
    /// somebody waits for it.
    pub fn save(
        &self,
        result: Option<Thing>,
        things: &dyn Things,
        saved: &mut Saved,
        clock: Clock,
        writer: &mut Writer<'_>,
    ) {
        saved.save(result, things, clock, writer);
        let mut triangles: Vec<_> = self.goals.iter().map(|goal| goal.triangle).collect();
        triangles.sort_unstable();
        triangles.dedup();
        save_count(triangles.len(), writer);
        triangles.iter().for_each(|triangle| writer.bytes(triangle.0.to_le_bytes()));
        save_count(self.goals.len(), writer);
        for Goal { triangle, angle, position } in &self.goals {
            writer.bytes(triangle.0.to_le_bytes());
            save_angle(angle, writer);
            save_position(*position, writer);
        }
        // The target is there twice, as somebody and as a number.
        [self.actor, self.target, self.target].into_iter().for_each(|actor| save_actor(actor, things, writer));
        save_position(self.target_place, writer);
        writer.bytes(self.distance.to_le_bytes());
        writer.bytes(self.size.to_le_bytes());
        writer.bytes(state_number(self.state).to_le_bytes());
        let chosen = self.chosen.and_then(|index| u32::try_from(index).ok());
        writer.bytes(chosen.unwrap_or(NO_GOAL).to_le_bytes());
    }

    /// Reads what [`save`](Self::save) wrote, and who waits for it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        things: &mut dyn Things,
        loaded: &mut Loaded,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<(Self, Option<Thing>)> {
        let result = loaded.load(things, clock, reader)?;
        // The goals have the same triangles.
        for _ in 0..load_count(reader)? {
            reader.read::<u32>()?;
        }
        let goals = (0..load_count(reader)?)
            .map(|_| {
                Ok(Goal {
                    triangle: TriangleId(reader.read()?),
                    angle: load_angle(reader)?,
                    position: Vec3::from_array(reader.read()?),
                })
            })
            .collect::<Result<_>>()?;
        let actor = things.actor(reader.form()?);
        let target = things.actor(reader.form()?);
        reader.form()?;
        let target_place = Vec3::from_array(reader.read()?);
        let [distance, size] = reader.read()?;
        let state = state_from_number(reader.read()?)?;
        let chosen = Some(reader.read::<u32>()?).filter(|&index| index != NO_GOAL).map(|index| index as usize);
        let is_wanted = result.is_some();
        let approach =
            Self { actor, target, distance, size, is_wanted, target_place, goals, state, chosen, stand: None };
        Ok((approach, result))
    }
}

impl Waiting {
    /// The class that saves have for it.
    pub fn class() -> Class {
        Class::named("CombatTargetLocationSearchResult")
    }

    /// Writes the search and the place.
    pub fn save(self, things: &dyn Things, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>) {
        saved.save(self.search, things, clock, writer);
        saved.save(self.stand, things, clock, writer);
    }

    /// Reads what [`save`](Self::save) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(things: &mut dyn Things, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { search: loaded.load(things, clock, reader)?, stand: loaded.load(things, clock, reader)? })
    }
}

fn state_number(state: ApproachState) -> u32 {
    match state {
        ApproachState::Searching => 0,
        ApproachState::Failed => 1,
        ApproachState::Full => 2,
        ApproachState::Found => 3,
    }
}

fn state_from_number(number: u32) -> Result<ApproachState> {
    Ok(match number {
        0 => ApproachState::Searching,
        1 => ApproachState::Failed,
        2 => ApproachState::Full,
        3 => ApproachState::Found,
        number => {
            // The reader of saves does not say where it is.
            let problem = format!("a search for a place beside a target has the state {number}");
            return Err(Error::Invalid { position: 0, problem });
        }
    })
}

fn save_actor(actor: Option<ActorKey>, things: &dyn Things, writer: &mut Writer<'_>) {
    writer.form(actor.map_or(FormId(0), |actor| things.id(actor.into())));
}

fn save_position(position: Vec3, writer: &mut Writer<'_>) {
    position.to_array().iter().for_each(|number| writer.bytes(number.to_le_bytes()));
}

fn save_angle(angle: &Angle, writer: &mut Writer<'_>) {
    let Angle { middle, width, start, end } = *angle;
    [middle, width, start, end].iter().for_each(|number| writer.bytes(number.to_le_bytes()));
}

fn load_angle(reader: &mut Reader<'_>) -> Result<Angle> {
    let [middle, width, start, end] = reader.read()?;
    Ok(Angle { middle, width, start, end })
}
