//! What somebody does, in saves.

use std::sync::Arc;

use f4_formats::{Error, Result};
use f4_forms::{
    FormId, Forms, Link,
    package::{PackagePlace, StepKind, StepOrder, Steps},
};
use f4_save::{Reader, Writer};

use super::{
    chosen::{Chosen, Content, MadePackage},
    errand::{Doing, Errand, last_step_of},
};
use crate::packages::{
    inputs::{
        Inputs, Value, is_current,
        made::{Made, keep_an_eye_on, wait_for_dialogue, warn_to_leave},
        older::Older,
    },
    made::{Archive, Duty, Memory},
    places::{
        Surroundings,
        saves::{load_place, save_place},
    },
    rules::{
        flags::{Behavior, Flags, Manner, Speed},
        kind::{Action, Kind},
    },
    targets::{load_target, save_target},
    tree::{self, Progress, saves::Keeper},
};

/// What stands for nothing where a kind is expected.
const NONE: i8 = -1;

/// Numbers from here on are those of forms that the game made.
const FIRST_MADE: u32 = 0xff00_0000;

/// The bits that say what a package that the game made has in a save.
mod parts {
    pub(super) const PLACE: u8 = 1 << 0;
    pub(super) const TARGET: u8 = 1 << 1;
    pub(super) const CONTENT: u8 = 1 << 2;
}

impl<S> Errand<S> {
    /// Writes a package that somebody has, or that they have none.
    ///
    /// The game keeps more for [some](Kind::keeps_more) packages that it makes, which is not here yet. So the save says
    /// that they have none, and they look for another one after loading.
    pub fn save<K: Keeper<State = S> + Archive>(
        errand: Option<&Self>,
        forms: &Forms,
        keeper: &K,
        world: &impl Surroundings,
        writer: &mut Writer<'_>,
    ) {
        let keeps_more = |errand: &&Self| made_kind(errand).is_some_and(Kind::keeps_more);
        let Some(errand) = errand.filter(|errand| !keeps_more(errand)) else { return writer.form(FormId(0)) };
        writer.form(errand.package.id());
        if let Chosen::Made(made) = &errand.package {
            if made.is_shared() {
                writer.bytes(NONE.to_le_bytes());
            } else {
                writer.bytes(made.package.kind.to_le_bytes());
                made.save(keeper, world, writer);
            }
        }
        // What was kept of another package does not belong there. The original would crash.
        let has_steps = !matches!(&errand.package, Chosen::Made(made) if matches!(made.content, Content::Older(_)));
        let doing = errand.doing.as_ref().filter(|_| has_steps);
        let duty = errand.duty.as_ref().filter(|_| doing.is_none());
        let kind = if doing.is_some() { Some(Kind::Custom) } else { duty.map(Duty::kind) };
        writer.bytes(kind.map_or(NONE, Kind::number).to_le_bytes());
        if let Some(duty) = duty {
            duty.save(world, writer);
        }
        if let Some(doing) = doing {
            let record = errand.package.package(forms);
            writer.bytes(record.map_or(0, |package| u32::from(package.version)).to_le_bytes());
            // Packages that the game made have none in their record, so that all are written.
            let original = record.map(Inputs::from);
            doing.inputs.save(original.as_ref(), world, writer);
            Progress::save(doing.progress.as_ref(), keeper, writer);
        }
        writer.bytes(errand.step.to_le_bytes());
        writer.bytes(errand.since.to_le_bytes());
        writer.bytes(errand.manner.flags.bits().to_le_bytes());
        writer.bytes(errand.manner.behavior.bits().to_le_bytes());
        // Only says while loading that the package is still to be found.
        writer.bytes([0]);
        // No package has a speed that the game does not know.
        writer.bytes([errand.manner.speed.map_or(0, |speed| speed as u8)]);
        writer.form(errand.target.and_then(|target| world.id(target)).unwrap_or_default());
    }

    /// Reads a package that somebody has. It is nothing if they have none, or if no plugin has it any more.
    ///
    /// If the package has another version now, or other steps, they begin with it again.
    ///
    /// # Errors
    ///
    /// If the data is broken, or has a package of a kind that [keeps more](Kind::keeps_more).
    pub fn load<K: Keeper<State = S> + Archive>(
        forms: &Forms,
        keeper: &K,
        world: &impl Surroundings,
        reader: &mut Reader<'_>,
    ) -> Result<Option<Self>> {
        let id = reader.form()?;
        if id == FormId(0) {
            return Ok(None);
        }
        let mut package = if id.0 < FIRST_MADE {
            Some(Chosen::Record(Link::new(id)))
        } else {
            match reader.read()? {
                NONE => keeper.shared_package(id),
                kind => Some(Arc::new(MadePackage::load(id, kind, keeper, world, reader)?)),
            }
            .map(Chosen::Made)
        };
        let kind: i8 = reader.read()?;
        let (mut doing, mut duty) = (None, None);
        match Kind::from_number(kind) {
            Some(Kind::Custom) => {
                let Some(package) = &mut package else { return Err(invalid("steps of a package that is gone")) };
                doing = Some(load_doing(package, forms, keeper, world, reader)?);
            }
            Some(kind) => {
                duty = Duty::load(kind, world, reader)?;
                if duty.is_none() {
                    return Err(invalid(format!("what is kept for a package of the kind {kind:?}")));
                }
            }
            None if kind == NONE => {}
            None => return Err(invalid(format!("there is no kind {kind} of packages"))),
        }
        let step: u32 = reader.read()?;
        let since = reader.read()?;
        let (flags, behavior) = (reader.read()?, reader.read()?);
        let _is_to_be_found: u8 = reader.read()?;
        let speed = Speed::from_number(reader.read()?);
        let target = world.reference(reader.form()?);
        let manner =
            Manner { flags: Flags::from_bits_retain(flags), behavior: Behavior::from_bits_retain(behavior), speed };
        let package = package.filter(|package| package.package(forms).is_some());
        Ok(package.map(|package| {
            let step = step.min(last_step_of(&package));
            Self { package, manner, doing, duty, step, since, target }
        }))
    }
}

/// The kind of a package that the game made.
fn made_kind<S>(errand: &Errand<S>) -> Option<Kind> {
    if let Chosen::Made(made) = &errand.package { Kind::from_number(made.package.kind) } else { None }
}

impl Kind {
    /// Whether the game keeps more in saves for somebody who does a package of this kind that it made, and nothing here
    /// has that: what was said already, and the way of a patrol.
    pub const fn keeps_more(self) -> bool {
        matches!(self, Self::Dialogue | Self::InGameDialogue | Self::Patrol)
    }
}

/// Reads what is kept of the steps of a package, and looks whether it still fits.
fn load_doing<K: Keeper>(
    package: &mut Chosen,
    forms: &Forms,
    keeper: &K,
    world: &impl Surroundings,
    reader: &mut Reader<'_>,
) -> Result<Doing<K::State>> {
    let version = reader.read()?;
    let original = match package {
        Chosen::Record(link) => forms.get(*link).map(|form| Inputs::from(&form.data)).unwrap_or_default(),
        Chosen::Made(_) => Inputs::default(),
    };
    let mut inputs = original.clone();
    inputs.load(world, reader)?;
    let progress = Progress::load(keeper, reader)?;
    match package {
        Chosen::Record(link) => {
            let Some(form) = forms.get(*link) else { return Ok(Doing { inputs, progress }) };
            let find = |link| forms.get(link).map(|form| &form.data);
            if !is_current(&form.data, version, find) {
                return Ok(Doing::new(original));
            }
            let fits = match (&progress, tree::steps(&form.data, find)) {
                (Some(progress), Some(steps)) => progress.fits(steps, keeper),
                _ => true,
            };
            Ok(if fits { Doing { inputs, progress } } else { Doing::new(original) })
        }
        Chosen::Made(made) => {
            if let Content::Steps(made) = &mut Arc::make_mut(made).content {
                made.inputs = inputs.clone();
            }
            Ok(Doing { inputs, progress })
        }
    }
}

impl MadePackage {
    /// Whether it is for several people, and so saved with somebody else: the trespasser whom they send away.
    fn is_shared(&self) -> bool {
        self.package.kind == Kind::Trespass.number()
    }

    /// Writes what it says, what it has if it is of an older kind, and what it remembers. Steps and their inputs are
    /// with the person.
    pub fn save(&self, archive: &impl Archive, world: &impl Surroundings, writer: &mut Writer<'_>) {
        let package = &self.package;
        writer.bytes(package.flags.to_le_bytes());
        writer.bytes(package.kind.to_le_bytes());
        writer.bytes(package.interrupt.to_le_bytes());
        // Nothing is in the last one.
        writer.bytes([package.speed, 0]);
        writer.bytes(package.behavior.to_le_bytes());
        writer.bytes(package.kind_flags.to_le_bytes());

        let (place, target, details) = match &self.content {
            Content::Steps(_) => (None, None, None),
            Content::Older(older) => (older.place.as_ref(), older.target.as_ref(), older.details()),
        };
        let has_content = details.is_some() || matches!(self.content, Content::Steps(_));
        let has = [(place.is_some(), parts::PLACE), (target.is_some(), parts::TARGET), (has_content, parts::CONTENT)];
        writer.bytes([has.into_iter().filter(|(is_there, _)| *is_there).fold(0, |bits, (_, bit)| bits | bit)]);
        if let Some(place) = place {
            save_place(place, writer);
        }
        if let Some(target) = target {
            save_target(target, writer);
        }
        if let Some(details) = details {
            details.save(writer);
        }
        writer.bytes(self.action.number().to_le_bytes());
        if let Some(memory) = &self.memory {
            memory.save(archive, world, writer);
        }
    }

    /// Reads one of this kind, with the number that it has from now on.
    ///
    /// # Errors
    ///
    /// If the data ends too early, or names a kind or an action that there is not.
    pub fn load(
        id: FormId,
        kind: i8,
        archive: &impl Archive,
        world: &impl Surroundings,
        reader: &mut Reader<'_>,
    ) -> Result<Self> {
        let flags: u32 = reader.read()?;
        // The same as `kind`.
        let _kind: i8 = reader.read()?;
        let (interrupt, speed): (i8, u8) = (reader.read()?, reader.read()?);
        let _unused: u8 = reader.read()?;
        let (behavior, kind_flags): (u16, u16) = (reader.read()?, reader.read()?);

        let has: u8 = reader.read()?;
        let kind = Kind::from_number(kind).ok_or_else(|| invalid(format!("there is no kind {kind} of packages")))?;
        if kind.keeps_more() {
            return Err(invalid(format!("what the game keeps for a package of the kind {kind:?}")));
        }
        // One with steps has nothing but these.
        let mut older = if kind == Kind::Custom { None } else { Older::new(kind) };
        let mut place = None;
        if has & parts::PLACE != 0 {
            place = Some(load_place(&PackagePlace::default(), reader)?);
        }
        let mut target = None;
        if has & parts::TARGET != 0 {
            target = Some(load_target(reader)?);
        }
        if let Some(older) = &mut older {
            older.flags = Flags::from_bits_retain(flags);
            older.kind_flags = kind_flags;
            older.place = place.or(older.place);
            older.target = target.or(older.target);
            if has & parts::CONTENT != 0
                && let Some(details) = older.details_mut()
            {
                details.load(reader)?;
            }
        }
        let action: i32 = reader.read()?;
        let action =
            Action::from_number(action).ok_or_else(|| invalid(format!("there is no action {action} of packages")))?;
        let mut made = match older {
            Some(older) => Self::older(id, older, action),
            None => Self::with_steps(id, action, steps_again(action)),
        };
        (made.package.flags, made.package.kind_flags) = (flags, kind_flags);
        (made.package.interrupt, made.package.speed, made.package.behavior) = (interrupt, speed, behavior);
        made.memory = Memory::load(kind, archive, world, reader)?;
        Ok(made)
    }
}

/// The steps of a package that the game made, without their inputs, as a save does not have them.
///
/// The game only makes them again for three of its packages. Who flees or follows an escort stands still after loading,
/// until they look for another package.
fn steps_again(action: Action) -> Made {
    let (nobody, nowhere) = (FormId(0), || Value::Bool(false));
    let step = match action {
        Action::KeepAnEyeOn => keep_an_eye_on(nobody, nowhere(), nowhere()).step,
        Action::WarnToLeave => warn_to_leave(nobody, nowhere()).step,
        Action::WaitForDialogue => wait_for_dialogue().step,
        _ => {
            let mut step = wait_for_dialogue().step;
            step.what =
                StepKind::Steps(Steps { order: StepOrder::Sequence, flags: 0, steps: Vec::new(), changes: None });
            step
        }
    };
    Made { step, inputs: Inputs::default() }
}

fn invalid(problem: impl Into<String>) -> Error {
    // The reader of saves does not say where it is.
    Error::Invalid { position: 0, problem: problem.into() }
}
