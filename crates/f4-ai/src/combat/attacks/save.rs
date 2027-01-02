//! What attacks remember, in saves.

use f4_core::name::Name;
use f4_formats::{Error, Result};
use f4_save::{Reader, Writer};
use f4_world::time::{Clock, Timer};
use glam::Vec3;

use super::{
    Blow, Burst, ChargedShot, EquipIndex, GunContext, HandContext, HiddenReload, Memory, Rules, Shots, StrikeContext,
    Striking, Task, ThrowContext,
    blocks::{Blocking, BlockingDanger},
    bows::{BowContext, BowShot},
    combatant::Combatant,
};
use crate::combat::{
    board::{load_time, load_timer, load_timers, save_time, save_timer, save_timers},
    controller::{AimKey, KeptKey, PathKey, Thing},
    weapons::Object,
};

/// Writes and reads what an attack only holds on to: [`Saved`](crate::combat::controller::Saved) and
/// [`Loaded`](crate::combat::controller::Loaded) for things of a fight, and
/// [`Holdings`](crate::combat::weapons::Holdings) for what somebody has.
pub trait Archive {
    /// Writes which thing is meant.
    fn save_thing(&mut self, thing: Option<Thing>, writer: &mut Writer<'_>);
    /// Writes which of somebody's objects is meant.
    fn save_object(&mut self, object: Option<Object>, writer: &mut Writer<'_>);
    /// Reads what [`save_thing`](Self::save_thing) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_thing(&mut self, reader: &mut Reader<'_>) -> Result<Option<Thing>>;
    /// Reads what [`save_object`](Self::save_object) wrote.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load_object(&mut self, reader: &mut Reader<'_>) -> Result<Option<Object>>;
}

/// The name that saves have for the timer of special attacks.
const SPECIAL_TIMER: &str = "SpecialAttackRestrictionTimer";
/// What stands for no place. Each part of a place has it.
const NOWHERE: f32 = f32::MAX;

impl Memory {
    /// Finds the strikes that somebody has after this came from a save, where only their timers are.
    pub(in crate::combat) fn find_strikes(&mut self, rests: &[Timer], who: &impl Combatant, rules: &Rules) {
        if let Self::Strikes(context) = self {
            // Somebody can have other attacks by now, if mods have changed.
            context.gather(who, &rules.strikes);
            for (strike, rest_timer) in context.strikes.iter_mut().zip(rests) {
                strike.rest_timer = *rest_timer;
            }
        }
    }

    /// Writes it.
    pub fn save(&self, archive: &mut impl Archive, clock: Clock, writer: &mut Writer<'_>) {
        match self {
            Self::Nothing => {}
            Self::Hand(hand) => {
                save_timers(&[], clock, writer);
                archive.save_thing(hand.item.map(Thing::Kept), writer);
                // There are never so many places.
                writer.bytes(u32::try_from(hand.place).unwrap_or(u32::MAX).to_le_bytes());
                writer.bytes([u8::from(hand.is_taken)]);
            }
            Self::Gun(gun) => {
                save_timers(&[], clock, writer);
                for aim in [gun.aim, gun.covering_aim, gun.current_aim] {
                    archive.save_thing(aim.map(Thing::Aim), writer);
                }
                archive.save_object(gun.gun, writer);
                save_index(gun.index, writer);
                save_timer(gun.other_timer, clock, writer);
                save_timer(gun.hold_timer, clock, writer);
            }
            Self::Bow(bow) => {
                save_timers(&[], clock, writer);
                save_index(bow.index, writer);
                archive.save_thing(bow.aim.map(Thing::Aim), writer);
            }
            Self::Throwing(throwing) => throwing.save(archive, clock, writer),
            Self::Strikes(strikes) => strikes.save(archive, clock, writer),
            Self::Shots(shots) => save_timer(shots.wait_timer, clock, writer),
            Self::Burst(burst) => {
                save_all(&[burst.look_timer, burst.fire_timer, burst.pause_timer], clock, writer);
            }
            Self::ChargedShot(shot) => save_all(&[shot.shots.wait_timer, shot.charge_timer], clock, writer),
            Self::HiddenReload(reload) => {
                archive.save_thing(reload.path.map(Thing::Path), writer);
                let start = reload.start.unwrap_or(Vec3::splat(NOWHERE));
                start.to_array().iter().for_each(|number| writer.bytes(number.to_le_bytes()));
            }
            Self::BowShot(shot) => {
                save_timer(shot.hold_timer, clock, writer);
                save_time(shot.drawn_at, clock, writer);
            }
            Self::Striking(striking) => {
                writer.text(striking.strike.as_ref().map_or(b"", |strike| strike.as_bytes()));
                save_timer(striking.look_timer, clock, writer);
            }
            Self::Blocking(blocking) => {
                save_all(&[blocking.block_timer, blocking.bash_timer], clock, writer);
                if let Some(timer) = blocking.distance_timer {
                    save_timer(timer, clock, writer);
                }
            }
            Self::BlockingDanger(blocking) => save_all(&[blocking.look_timer, blocking.calm_timer], clock, writer),
            Self::Pursuit(path) => archive.save_thing(Some(Thing::Path(*path)), writer),
        }
    }
}

impl Task {
    /// Reads what [`Memory::save`] wrote for this task. `context` is what is around it.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        self,
        context: Option<&Memory>,
        who: &impl Combatant,
        rules: &Rules,
        archive: &mut impl Archive,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<Memory> {
        let (mut memory, rests) = self.load_alone(context, archive, clock, reader)?;
        memory.find_strikes(&rests, who, rules);
        Ok(memory)
    }

    /// Does the same without a look at who it is for. The timers belong to the strikes of whoever it is, who then has to
    /// [find](Memory::find_strikes) them.
    pub(in crate::combat) fn load_alone(
        self,
        context: Option<&Memory>,
        archive: &mut impl Archive,
        clock: Clock,
        reader: &mut Reader<'_>,
    ) -> Result<(Memory, Vec<Timer>)> {
        let mut rests = Vec::new();
        let memory = match self {
            Self::Hand => {
                load_timers(&mut [], clock, reader)?;
                let item = load_item(archive, reader)?;
                let place = reader.read::<u32>()?;
                let place = usize::try_from(place).map_err(|_| invalid("nobody has so many hands"))?;
                Memory::Hand(HandContext { place, item, is_taken: reader.read::<u8>()? != 0 })
            }
            Self::Gun => {
                load_timers(&mut [], clock, reader)?;
                Memory::Gun(GunContext {
                    aim: load_aim(archive, reader)?,
                    covering_aim: load_aim(archive, reader)?,
                    current_aim: load_aim(archive, reader)?,
                    gun: archive.load_object(reader)?,
                    index: load_index(reader)?,
                    other_timer: load_timer(clock, reader)?,
                    hold_timer: load_timer(clock, reader)?,
                })
            }
            Self::Bow => {
                load_timers(&mut [], clock, reader)?;
                let index = load_index(reader)?;
                Memory::Bow(BowContext { index, aim: load_aim(archive, reader)? })
            }
            Self::Throwing(missile) => {
                load_timers(&mut [], clock, reader)?;
                let aim = load_aim(archive, reader)?;
                let weapon = archive.load_object(reader)?;
                let index = load_index(reader)?;
                let radius = if missile == super::Missile::Grenade { reader.read()? } else { 0.0 };
                let thrown_at = load_time(clock, reader)?;
                Memory::Throwing(ThrowContext { missile, aim, weapon, index, radius, thrown_at })
            }
            Self::Strikes(_) => {
                let context;
                (context, rests) = StrikeContext::load(archive, clock, reader)?;
                Memory::Strikes(Box::new(context))
            }
            Self::Shoot { .. } => Memory::Shots(Shots { wait_timer: load_timer(clock, reader)? }),
            Self::ShootBurst { .. } => Memory::Burst(Burst {
                look_timer: load_timer(clock, reader)?,
                fire_timer: load_timer(clock, reader)?,
                pause_timer: load_timer(clock, reader)?,
            }),
            Self::ShootCharged { .. } => Memory::ChargedShot(ChargedShot {
                shots: Shots { wait_timer: load_timer(clock, reader)? },
                charge_timer: load_timer(clock, reader)?,
            }),
            Self::ReloadHidden => {
                let path = load_path(archive, reader)?;
                let start = Vec3::from_array(reader.read()?);
                Memory::HiddenReload(HiddenReload { path, start: Some(start).filter(|it| *it != Vec3::splat(NOWHERE)) })
            }
            Self::ShootBow => {
                Memory::BowShot(BowShot { hold_timer: load_timer(clock, reader)?, drawn_at: load_time(clock, reader)? })
            }
            Self::Strike | Self::StrikeOther => {
                let event = Name::new(&String::from_utf8_lossy(reader.text()?));
                let is_known = match context {
                    Some(Memory::Strikes(strikes)) => strikes.strikes.iter().any(|strike| strike.event == event),
                    _ => false,
                };
                let strike = is_known.then_some(event);
                Memory::Striking(Striking { strike, look_timer: load_timer(clock, reader)? })
            }
            Self::Block | Self::BlockBlow => {
                let [block_timer, bash_timer] = [load_timer(clock, reader)?, load_timer(clock, reader)?];
                let distance_timer = if self == Self::Block { Some(load_timer(clock, reader)?) } else { None };
                Memory::Blocking(Blocking { block_timer, bash_timer, distance_timer })
            }
            Self::BlockDanger => Memory::BlockingDanger(BlockingDanger {
                look_timer: load_timer(clock, reader)?,
                calm_timer: load_timer(clock, reader)?,
            }),
            Self::Pursue => load_path(archive, reader)?.map_or(Memory::Nothing, Memory::Pursuit),
            Self::Take
            | Self::ReadySpell
            | Self::Reload
            | Self::Throw
            | Self::FlushTarget
            | Self::ThrowAtGroup
            | Self::StrikeSpecially
            | Self::Bash
            | Self::Parry
            | Self::AttackFar => Memory::Nothing,
        };
        Ok((memory, rests))
    }
}

impl ThrowContext {
    fn save(&self, archive: &mut impl Archive, clock: Clock, writer: &mut Writer<'_>) {
        save_timers(&[], clock, writer);
        archive.save_thing(self.aim.map(Thing::Aim), writer);
        archive.save_object(self.weapon, writer);
        save_index(self.index, writer);
        if self.missile == super::Missile::Grenade {
            writer.bytes(self.radius.to_le_bytes());
        }
        save_time(self.thrown_at, clock, writer);
    }
}

impl StrikeContext {
    fn save(&self, archive: &mut impl Archive, clock: Clock, writer: &mut Writer<'_>) {
        save_timers(&[(SPECIAL_TIMER, self.special_timer)], clock, writer);
        writer.bytes(self.reach.to_le_bytes());
        writer.bytes(self.slowness.to_le_bytes());
        writer.bytes((self.blow as u32).to_le_bytes());
        archive.save_object(self.object, writer);
        save_index(self.index, writer);
        archive.save_thing(self.aim.map(Thing::Aim), writer);
        // Nobody has that many attacks.
        writer.bytes(u32::try_from(self.strikes.len()).unwrap_or(u32::MAX).to_le_bytes());
        self.strikes.iter().for_each(|strike| save_timer(strike.rest_timer, clock, writer));
    }

    /// Reads what is there without the strikes, and then their timers.
    fn load(archive: &mut impl Archive, clock: Clock, reader: &mut Reader<'_>) -> Result<(Self, Vec<Timer>)> {
        let mut context = Self::empty(Blow::Weapon);
        load_timers(&mut [(SPECIAL_TIMER, &mut context.special_timer)], clock, reader)?;
        context.reach = reader.read()?;
        context.slowness = reader.read()?;
        context.blow = if reader.read::<u32>()? == Blow::Bash as u32 { Blow::Bash } else { Blow::Weapon };
        context.object = archive.load_object(reader)?;
        context.index = load_index(reader)?;
        context.aim = load_aim(archive, reader)?;
        let mut rests = Vec::new();
        for _ in 0..reader.read::<u32>()? {
            rests.push(load_timer(clock, reader)?);
        }
        Ok((context, rests))
    }
}

fn save_all(timers: &[Timer], clock: Clock, writer: &mut Writer<'_>) {
    timers.iter().for_each(|timer| save_timer(*timer, clock, writer));
}

fn save_index(EquipIndex(index): EquipIndex, writer: &mut Writer<'_>) {
    writer.bytes(index.to_le_bytes());
}

fn load_index(reader: &mut Reader<'_>) -> Result<EquipIndex> {
    reader.read().map(EquipIndex)
}

fn load_aim(archive: &mut impl Archive, reader: &mut Reader<'_>) -> Result<Option<AimKey>> {
    match archive.load_thing(reader)? {
        None => Ok(None),
        Some(Thing::Aim(aim)) => Ok(Some(aim)),
        Some(_) => Err(invalid("somebody aims with something that is no aim")),
    }
}

fn load_item(archive: &mut impl Archive, reader: &mut Reader<'_>) -> Result<Option<KeptKey>> {
    match archive.load_thing(reader)? {
        None => Ok(None),
        Some(Thing::Kept(item)) => Ok(Some(item)),
        Some(_) => Err(invalid("somebody takes something into their hands that is no item")),
    }
}

fn load_path(archive: &mut impl Archive, reader: &mut Reader<'_>) -> Result<Option<PathKey>> {
    match archive.load_thing(reader)? {
        None => Ok(None),
        Some(Thing::Path(path)) => Ok(Some(path)),
        Some(_) => Err(invalid("somebody walks on something that is no way")),
    }
}

fn invalid(problem: &str) -> Error {
    // The reader of saves does not say where it is.
    Error::Invalid { position: 0, problem: problem.to_owned() }
}
