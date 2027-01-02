//! Aims and views in saves, in the order that the original's files have.

use f4_core::name::Name;
use f4_formats::Result;
use f4_forms::{FormId, Link};
use f4_save::{Reader, Writer};
use f4_world::{
    ReferenceKey,
    time::{Clock, Timer},
};
use glam::{Vec2, Vec3};

use super::{Aim, AimFlags, Following, Gaze, Manner, Purpose, Rank, Shooting, Stand, View, ViewRank, view::ViewFlags};
use crate::combat::{
    board::{load_time, load_timer, save_time, save_timer},
    controller::{Class, Things},
    formulas::Range,
};

impl Rank {
    const ALL: [Self; 7] =
        [Self::None, Self::VeryLow, Self::Low, Self::Medium, Self::High, Self::VeryHigh, Self::Critical];

    /// Numbers that the game never writes count as the highest rank.
    fn from_number(number: u32) -> Self {
        Self::ALL.get(number as usize).copied().unwrap_or(Self::Critical)
    }
}

impl ViewRank {
    const ALL: [Self; 6] = [Self::None, Self::Low, Self::Medium, Self::High, Self::VeryHigh, Self::Critical];

    /// As [`Rank::from_number`].
    fn from_number(number: u32) -> Self {
        Self::ALL.get(number as usize).copied().unwrap_or(Self::Critical)
    }
}

impl Aim {
    /// What saves have for the class of such an aim.
    pub fn class(&self) -> Class {
        Class::named(match self.manner {
            Manner::Fixed => "CombatAimController",
            Manner::Follow(_) => "CombatTrackTargetAimController",
            Manner::Strike(..) => "CombatMeleeAimController",
            Manner::Shoot(_) => "CombatProjectileAimController",
            Manner::Disable => "CombatDisableAimController",
            Manner::Copy => "CombatMatchTargetAimController",
        })
    }

    /// An aim of a class with nothing in it, if it is the class of one.
    pub fn of_class(class: Class) -> Option<Self> {
        let manners = [
            Manner::Fixed,
            Manner::Follow(Following::default()),
            Manner::Strike(Following::default(), 0.0),
            Manner::Shoot(Box::new(Shooting::empty())),
            Manner::Disable,
            Manner::Copy,
        ];
        manners.into_iter().map(|manner| Self::new(manner, Rank::None)).find(|aim| aim.class() == class)
    }

    /// Writes it.
    pub fn save(&self, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        save_numbers(self.place.to_array(), writer);
        save_reference(self.target, things, writer);
        writer.bytes((self.rank as u32).to_le_bytes());
        writer.bytes((self.current_rank as u32).to_le_bytes());
        writer.bytes(self.purpose.0.to_le_bytes());
        writer.bytes(self.flags.bits().to_le_bytes());
        save_timer(self.timer, clock, writer);
        match &self.manner {
            Manner::Fixed | Manner::Disable | Manner::Copy => {}
            Manner::Follow(following) => following.save(writer),
            Manner::Strike(following, near) => {
                following.save(writer);
                writer.bytes(near.to_le_bytes());
            }
            Manner::Shoot(shooting) => shooting.save(clock, writer),
        }
    }

    /// Reads what [`save`](Self::save) wrote for an aim of the same class.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(&mut self, things: &dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
        self.place = Vec3::from_array(reader.read()?);
        self.target = things.reference(reader.form()?);
        self.rank = Rank::from_number(reader.read()?);
        self.current_rank = Rank::from_number(reader.read()?);
        self.purpose = Purpose(reader.read()?);
        self.flags = AimFlags::from_bits_retain(reader.read()?);
        self.timer = load_timer(clock, reader)?;
        match &mut self.manner {
            Manner::Fixed | Manner::Disable | Manner::Copy => {}
            Manner::Follow(following) => *following = Following::load(reader)?,
            Manner::Strike(following, near) => {
                *following = Following::load(reader)?;
                *near = reader.read()?;
            }
            Manner::Shoot(shooting) => **shooting = Shooting::load(clock, reader)?,
        }
        Ok(())
    }
}

impl Following {
    fn save(self, writer: &mut Writer<'_>) {
        writer.bytes(self.max_distance.to_le_bytes());
        writer.bytes([u8::from(self.remembers)]);
    }

    fn load(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { max_distance: reader.read()?, remembers: reader.read::<u8>()? != 0 })
    }
}

impl Shooting {
    fn save(&self, clock: Clock, writer: &mut Writer<'_>) {
        let Self { stand, range, .. } = self;
        writer.form(self.projectile.map_or(FormId(0), |projectile| projectile.id));
        save_numbers([self.speed, self.blast_radius, self.delay], writer);
        save_numbers(stand.place.to_array(), writer);
        save_numbers(stand.rotation.to_array(), writer);
        save_numbers(stand.aim.to_array(), writer);
        for place in [self.muzzle, self.target_place, self.target_offset, self.miss] {
            save_numbers(place.to_array(), writer);
        }
        save_numbers([self.inaccuracy, self.flight_time, self.fire_time, range.min, range.max], writer);
        save_time(self.blocked_at, clock, writer);
        writer.text(self.node.as_ref().map_or(&[], |node| node.as_bytes()));
    }

    fn load(clock: Clock, reader: &mut Reader<'_>) -> Result<Self> {
        let projectile = Some(reader.form()?).filter(|&id| id != FormId(0)).map(Link::new);
        let [speed, blast_radius, delay] = reader.read()?;
        let stand = Stand {
            place: Vec3::from_array(reader.read()?),
            rotation: Vec3::from_array(reader.read()?),
            aim: Vec2::from_array(reader.read()?),
        };
        let [muzzle, target_place, target_offset, miss] = {
            let mut place = || reader.read().map(Vec3::from_array);
            [place()?, place()?, place()?, place()?]
        };
        let [inaccuracy, flight_time, fire_time, min, max] = reader.read()?;
        let blocked_at = load_time(clock, reader)?;
        let node = reader.text()?;
        Ok(Self {
            projectile,
            speed,
            blast_radius,
            delay,
            stand,
            muzzle,
            target_place,
            target_offset,
            miss,
            flight_time,
            fire_time,
            range: Range { min, max },
            inaccuracy,
            blocked_at,
            node: (!node.is_empty()).then(|| Name::new(&String::from_utf8_lossy(node))),
        })
    }
}

impl View {
    /// What saves have for the class of such a view.
    pub fn class(&self) -> Class {
        Class::named(match self.gaze {
            Gaze::Target => "CombatViewControllerStandard",
            Gaze::Glance { .. } => "CombatViewControllerGlance",
            Gaze::Way { .. } => "CombatViewControllerPath",
        })
    }

    /// A view of a class with nothing in it, if it is the class of one.
    pub fn of_class(class: Class) -> Option<Self> {
        let timer = Timer::STOPPED;
        let gazes = [Gaze::Target, Gaze::Glance { at: None, timer }, Gaze::Way { timer }];
        let views = gazes.map(|gaze| Self { gaze, ..Self::of_target(ViewRank::None) });
        views.into_iter().find(|view| view.class() == class)
    }

    /// Writes it.
    pub fn save(&self, things: &dyn Things, clock: Clock, writer: &mut Writer<'_>) {
        save_numbers(self.place.to_array(), writer);
        writer.bytes((self.rank as u32).to_le_bytes());
        writer.bytes(self.flags.bits().to_le_bytes());
        match self.gaze {
            Gaze::Target => {}
            Gaze::Glance { at, timer } => {
                save_reference(at, things, writer);
                save_timer(timer, clock, writer);
            }
            Gaze::Way { timer } => save_timer(timer, clock, writer),
        }
    }

    /// Reads what [`save`](Self::save) wrote for a view of the same class.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(&mut self, things: &dyn Things, clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
        self.place = Vec3::from_array(reader.read()?);
        self.rank = ViewRank::from_number(reader.read()?);
        self.flags = ViewFlags::from_bits_retain(reader.read()?);
        match &mut self.gaze {
            Gaze::Target => {}
            Gaze::Glance { at, timer } => {
                *at = things.reference(reader.form()?);
                *timer = load_timer(clock, reader)?;
            }
            Gaze::Way { timer } => *timer = load_timer(clock, reader)?,
        }
        Ok(())
    }
}

fn save_numbers<const N: usize>(numbers: [f32; N], writer: &mut Writer<'_>) {
    numbers.iter().for_each(|number| writer.bytes(number.to_le_bytes()));
}

fn save_reference(reference: Option<ReferenceKey>, things: &dyn Things, writer: &mut Writer<'_>) {
    writer.form(reference.map_or(FormId(0), |reference| things.id(reference)));
}
