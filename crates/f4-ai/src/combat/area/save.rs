//! Areas and places in saves.

use f4_formats::{Error, Result};
use f4_forms::{FormId, Link};
use f4_save::{Reader, Writer};
use f4_world::{
    ActorKey, ReferenceKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;

use super::{
    Area, Areas, Bounds, Follow, HeldArea, Hold, Kind, PlaceKeeper, Places, Standard,
    hold::Patience,
    places::{Purpose, TakenPlace},
};
use crate::{
    combat::{
        board::{load_timer, save_timer},
        controller::{AreaKey, Class, Things},
        events::HoldArea,
        shapes::{self, Shape},
    },
    packages::places::{
        Space,
        saves::{load_count, save_count},
    },
};

/// The names of the classes of areas in the original.
mod classes {
    pub const FIXED: &str = "CombatAreaShape";
    pub const AROUND: &str = "CombatAreaReference";
    pub const STANDARD: &str = "CombatAreaStandard";
    pub const HOLD: &str = "CombatAreaHoldPosition";
}

/// What saves have where there is no shape: the number that stands for none, and nothing after it.
const NO_SHAPE: u32 = u32::MAX;
/// What saves have for the position that counts, if there never was one.
const NOTHING: i32 = -1;

impl Area {
    /// The class that saves have for it.
    pub fn class(&self) -> Class {
        Class::named(match self.kind {
            Kind::Fixed => classes::FIXED,
            Kind::Around(_) => classes::AROUND,
            Kind::Standard(_) => classes::STANDARD,
            Kind::Hold(_) => classes::HOLD,
        })
    }

    /// Writes it in the order that the original's files have.
    pub fn save(&self, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        let Self { package, rank, is_enabled, is_active, timer, bounds, kind } = self;
        writer.form(package.map_or(FormId(0), |package| package.id));
        writer.bytes(rank.to_le_bytes());
        writer.bytes([u8::from(*is_enabled), u8::from(*is_active)]);
        save_timer(*timer, clock, writer);
        save_bounds(bounds, writer);
        match kind {
            Kind::Fixed => {}
            Kind::Around(follow) => save_follow(follow, things, clock, writer),
            Kind::Standard(Standard { base_radius }) => writer.bytes(base_radius.to_le_bytes()),
            Kind::Hold(hold) => {
                save_follow(&hold.follow, things, clock, writer);
                save_count(hold.areas.len(), writer);
                for HeldArea { purpose, bounds, reference } in &hold.areas {
                    writer.bytes((*purpose as u32).to_le_bytes());
                    save_bounds(bounds, writer);
                    save_reference(*reference, things, writer);
                }
                let Patience { since, seconds } = hold.patience;
                writer.bytes(since.saved(clock).to_le_bytes());
                writer.bytes(seconds.to_le_bytes());
                let active = hold.active.and_then(|index| i32::try_from(index).ok());
                writer.bytes(active.unwrap_or(NOTHING).to_le_bytes());
            }
        }
    }

    /// Reads what [`save`](Self::save) wrote for an area of the same kind.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(&mut self, things: &dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
        self.package = Some(reader.form()?).filter(|&id| id != FormId(0)).map(Link::new);
        self.rank = reader.read()?;
        [self.is_enabled, self.is_active] = reader.read::<[u8; 2]>()?.map(|it| it != 0);
        self.timer = load_timer(clock, reader)?;
        self.bounds = load_bounds(things, reader)?;
        match &mut self.kind {
            Kind::Fixed => {}
            Kind::Around(follow) => *follow = load_follow(things, clock, reader)?,
            Kind::Standard(standard) => standard.base_radius = reader.read()?,
            Kind::Hold(hold) => {
                hold.follow = load_follow(things, clock, reader)?;
                hold.areas = (0..load_count(reader)?)
                    .map(|_| {
                        let purpose = purpose(reader.read()?)?;
                        let bounds = load_bounds(things, reader)?;
                        Ok(HeldArea { purpose, bounds, reference: things.reference(reader.form()?) })
                    })
                    .collect::<Result<_>>()?;
                let since = TimeStamp::from_saved(reader.read()?, clock);
                hold.patience = Patience { since, seconds: reader.read()? };
                hold.active = usize::try_from(reader.read::<i32>()?).ok();
            }
        }
        Ok(())
    }
}

impl Areas {
    /// Makes an area of a class with nothing in it, if that is a class of areas.
    pub fn create(&mut self, class: Class) -> Option<AreaKey> {
        let kind = [
            (classes::FIXED, Kind::Fixed),
            (classes::AROUND, Kind::Around(Follow::new(None))),
            (classes::STANDARD, Kind::Standard(Standard::default())),
            (classes::HOLD, Kind::Hold(Hold::nothing())),
        ]
        .into_iter()
        .find_map(|(name, kind)| (Class::named(name) == class).then_some(kind))?;
        Some(self.insert(Area::new(Bounds { shape: None, space: None }, kind)))
    }
}

impl PlaceKeeper {
    /// The class that saves have for it.
    pub fn class() -> Class {
        Class::named("CombatPositionTracker")
    }

    /// Writes whose it is.
    pub fn save(self, things: &dyn Things, writer: &mut Writer<'_>) {
        writer.form(self.actor.map_or(FormId(0), |actor| things.id(actor.into())));
    }

    /// Reads what [`save`](Self::save) wrote. The caller lets it [listen](Self::listen) again.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(things: &dyn Things, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { actor: things.actor(reader.form()?) })
    }
}

impl Places {
    /// Writes all places.
    pub fn save(&self, things: &dyn Things, writer: &mut Writer<'_>) {
        save_count(self.taken.len(), writer);
        for (&(actor, purpose), &TakenPlace { center, radius }) in &self.taken {
            writer.form(things.id(actor.into()));
            writer.bytes((purpose as u32).to_le_bytes());
            center.to_array().iter().for_each(|number| writer.bytes(number.to_le_bytes()));
            writer.bytes(radius.to_le_bytes());
        }
    }

    /// Reads what [`save`](Self::save) wrote. Who is gone has no place any more.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(things: &dyn Things, reader: &mut Reader<'_>) -> Result<Self> {
        let mut places = Self::default();
        for _ in 0..load_count(reader)? {
            let actor: Option<ActorKey> = things.actor(reader.form()?);
            let purpose = match reader.read::<u32>()? {
                0 => Purpose::Main,
                1 => Purpose::PartOfWay,
                number => return Err(unknown("purpose of a place", number)),
            };
            let center = Vec3::from_array(reader.read()?);
            let radius = reader.read()?;
            if let Some(actor) = actor {
                places.taken.insert((actor, purpose), TakenPlace { center, radius });
            }
        }
        Ok(places)
    }
}

fn save_follow(follow: &Follow, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
    save_reference(follow.reference, things, writer);
    save_timer(follow.timer, clock, writer);
}

fn load_follow(things: &dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<Follow> {
    let reference = things.reference(reader.form()?);
    Ok(Follow { reference, timer: load_timer(clock, reader)? })
}

fn save_reference(reference: Option<ReferenceKey>, things: &dyn Things, writer: &mut Writer<'_>) {
    writer.form(reference.map_or(FormId(0), |reference| things.id(reference)));
}

fn save_bounds(bounds: &Bounds, writer: &mut Writer<'_>) {
    match bounds.shape {
        Some(shape) => shapes::Member { id: 0, shape, is_forbidden: false }.save(writer),
        None => writer.bytes(NO_SHAPE.to_le_bytes()),
    }
    writer.form(match bounds.space {
        Some(Space::Room(room)) => room.id,
        Some(Space::World(world)) => world.id,
        None => FormId(0),
    });
}

fn load_bounds(things: &dyn Things, reader: &mut Reader<'_>) -> Result<Bounds> {
    let shape: Option<Shape> = shapes::Member::load(reader)?.map(|member| member.shape);
    Ok(Bounds { shape, space: things.space(reader.form()?) })
}

fn purpose(number: u32) -> Result<HoldArea> {
    match number {
        0 => Ok(HoldArea::Hold),
        1 => Ok(HoldArea::Preferred),
        2 => Ok(HoldArea::UntilEngaged),
        number => Err(unknown("purpose of an area", number)),
    }
}

fn unknown(what: &str, number: u32) -> Error {
    // The reader of saves does not say where it is.
    Error::Invalid { position: 0, problem: format!("there is no {what} with the number {number}") }
}
