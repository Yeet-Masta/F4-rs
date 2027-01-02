//! How far somebody is with a package, in saves.

use f4_formats::{Error, Result};
use f4_forms::package::{ProcedureName, Step, StepKind, StepOrder};
use f4_save::{Reader, Writer};

use super::{
    Current, Progress,
    simple::{HoldPosition, Wait},
};
use crate::packages::places::{
    Area, Surroundings,
    saves::{load_count, save_count},
};

macro_rules! remembered {
    ($($name:ident)*) => {
        /// What kind of thing is remembered of a procedure. Some procedures remember the same.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[expect(missing_docs, reason = "the names say what people do")]
        pub enum Remembered {
            $($name,)*
        }

        impl Remembered {
            /// All of them.
            pub const ALL: &[Self] = &[$(Self::$name,)*];

            /// Its name in saves.
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$name => stringify!($name),)*
                }
            }
        }
    };
}

remembered! {
    Acquire Activate Dialogue DialogueActivate Done Eat Escort Find Flee FlightGrab Follow Guard Headtrack HoldPosition
    Hover KeepAnEyeOn LockUnlock Orbit Patrol PlayIdle Range Sandbox Say SitSleep StayAway Travel UseIdleMarker UseMagic
    UseWeapon Wait Wander
}

impl Remembered {
    /// What is remembered of a procedure.
    pub const fn of(name: ProcedureName) -> Self {
        use ProcedureName as Name;
        match name {
            Name::Acquire => Self::Acquire,
            Name::Activate => Self::Activate,
            Name::Dialogue => Self::Dialogue,
            Name::DialogueActivate | Name::ForceGreet => Self::DialogueActivate,
            Name::Done => Self::Done,
            Name::Eat => Self::Eat,
            Name::Escort => Self::Escort,
            Name::Find => Self::Find,
            Name::Flee => Self::Flee,
            Name::FlightGrab => Self::FlightGrab,
            Name::Follow | Name::FollowTo | Name::Pursue => Self::Follow,
            Name::Guard | Name::GuardArea => Self::Guard,
            Name::Headtrack => Self::Headtrack,
            Name::HoldPosition => Self::HoldPosition,
            Name::Hover => Self::Hover,
            Name::KeepAnEyeOn => Self::KeepAnEyeOn,
            Name::LockDoors | Name::UnlockDoors => Self::LockUnlock,
            Name::Orbit => Self::Orbit,
            Name::Patrol => Self::Patrol,
            Name::PlayIdle => Self::PlayIdle,
            Name::Range => Self::Range,
            Name::Sandbox => Self::Sandbox,
            Name::Say => Self::Say,
            Name::Sit | Name::Sleep => Self::SitSleep,
            Name::StayAway => Self::StayAway,
            Name::Travel => Self::Travel,
            Name::UseIdleMarker => Self::UseIdleMarker,
            Name::UseMagic => Self::UseMagic,
            Name::UseWeapon => Self::UseWeapon,
            Name::Wait => Self::Wait,
            Name::Wander => Self::Wander,
        }
    }

    /// Whether the game goes on with a procedure after loading if it finds this in a save.
    ///
    /// For four procedures it never does: to guard an area, to pursue, and to lock or unlock doors. It compares what
    /// they remember with their own name, which is another one, so the whole package begins again. That is a mistake
    /// of the original, and is kept.
    fn goes_on_after_loading(self, name: ProcedureName) -> bool {
        use ProcedureName as Name;
        let is_mistaken = matches!(name, Name::GuardArea | Name::Pursue | Name::LockDoors | Name::UnlockDoors);
        self == Self::of(name) && !is_mistaken
    }
}

/// What saves call the four kinds of groups.
mod names {
    pub(super) const SEQUENCE: &str = "Sequence";
    pub(super) const STACKED: &str = "Stacked";
    pub(super) const RANDOM: &str = "Random";
    pub(super) const SIMULTANEOUS: &str = "Simultaneous";
}

/// Writes and reads what is remembered of procedures.
pub trait Keeper {
    /// What is remembered of a procedure.
    type State;

    /// What kind it is.
    fn kind(&self, state: &Self::State) -> Remembered;

    /// Writes it without its kind.
    fn save(&self, state: &Self::State, writer: &mut Writer<'_>);

    /// Reads one of this kind.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load(&self, kind: Remembered, reader: &mut Reader<'_>) -> Result<Self::State>;
}

impl<S> Progress<S> {
    /// Writes how far somebody is, or that they have not begun.
    pub fn save<K: Keeper<State = S>>(progress: Option<&Self>, keeper: &K, writer: &mut Writer<'_>) {
        let name = match progress {
            None => "",
            Some(Self::Procedure(state)) => keeper.kind(state).name(),
            Some(Self::Sequence(_)) => names::SEQUENCE,
            Some(Self::Stacked(_)) => names::STACKED,
            Some(Self::Random { .. }) => names::RANDOM,
            Some(Self::Simultaneous(_)) => names::SIMULTANEOUS,
        };
        writer.bytes((name.len() as u16).to_le_bytes());
        writer.bytes(name);
        match progress {
            None => {}
            Some(Self::Procedure(state)) => keeper.save(state, writer),
            Some(Self::Sequence(current) | Self::Stacked(current)) => current.save(keeper, writer),
            Some(Self::Random { current, order }) => {
                current.save(keeper, writer);
                save_count(order.len(), writer);
                order.iter().for_each(|place| writer.bytes(place.to_le_bytes()));
            }
            Some(Self::Simultaneous(running)) => {
                save_count(running.len(), writer);
                for (place, progress) in running {
                    writer.bytes(place.to_le_bytes());
                    Self::save(Some(progress), keeper, writer);
                }
            }
        }
    }

    /// Reads how far somebody is. It is nothing if they have not begun, or if the game does not know the name.
    ///
    /// The steps may have changed since, so ask [`fits`](Self::fits) before they go on.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load<K: Keeper<State = S>>(keeper: &K, reader: &mut Reader<'_>) -> Result<Option<Self>> {
        /// No package has so many groups in each other. Broken data could have any number.
        const MOST_LEVELS: u32 = 64;
        Self::load_below(MOST_LEVELS, keeper, reader)
    }

    /// Reads a step that can have so many levels of others below it.
    fn load_below<K: Keeper<State = S>>(levels: u32, keeper: &K, reader: &mut Reader<'_>) -> Result<Option<Self>> {
        let Some(below) = levels.checked_sub(1) else {
            // The reader of saves does not say where it is.
            return Err(Error::Invalid { position: 0, problem: "too many groups of steps in each other".into() });
        };
        let length: u16 = reader.read()?;
        let name = reader.bytes(length.into())?;
        // Names in the game are the same in capitals.
        let is = |other: &str| name.eq_ignore_ascii_case(other.as_bytes());
        Ok(Some(if is(names::SEQUENCE) {
            Self::Sequence(Current::load_below(below, keeper, reader)?)
        } else if is(names::STACKED) {
            Self::Stacked(Current::load_below(below, keeper, reader)?)
        } else if is(names::RANDOM) {
            let current = Current::load_below(below, keeper, reader)?;
            let order = (0..load_count(reader)?).map(|_| reader.read()).collect::<Result<_>>()?;
            Self::Random { current, order }
        } else if is(names::SIMULTANEOUS) {
            let mut running = Vec::new();
            for _ in 0..load_count(reader)? {
                let place = reader.read()?;
                // The original keeps those without a name, and crashes when it goes on with them.
                running.extend(Self::load_below(below, keeper, reader)?.map(|progress| (place, progress)));
            }
            Self::Simultaneous(running)
        } else {
            let Some(&kind) = Remembered::ALL.iter().find(|kind| is(kind.name())) else { return Ok(None) };
            Self::Procedure(keeper.load(kind, reader)?)
        }))
    }

    /// Whether this can belong to a step. If not, the package has changed since, and begins again.
    pub fn fits<K: Keeper<State = S>>(&self, step: &Step, keeper: &K) -> bool {
        let steps = match &step.what {
            StepKind::Procedure(procedure) => {
                let Self::Procedure(state) = self else { return false };
                return procedure.name.is_some_and(|name| keeper.kind(state).goes_on_after_loading(name));
            }
            StepKind::Steps(steps) => steps,
        };
        let count = steps.steps.len();
        let fits_at = |place: u32, progress: &Self| {
            steps.steps.get(place as usize).is_some_and(|step| progress.fits(step, keeper))
        };
        let current_fits = |place: u32, progress: Option<&Self>| match progress {
            Some(progress) => fits_at(place, progress),
            None => count == 0 || (place as usize) < count,
        };
        match (steps.order, self) {
            (StepOrder::Sequence, Self::Sequence(current)) | (StepOrder::Stacked, Self::Stacked(current)) => {
                current_fits(current.place, current.progress.as_deref())
            }
            // Later places that the group does not have are passed over.
            (StepOrder::Random, Self::Random { current, order }) => match order.get(current.place as usize) {
                Some(&place) => current_fits(place, current.progress.as_deref()),
                // All had their turn.
                None => current.progress.is_none(),
            },
            (StepOrder::Simultaneous, Self::Simultaneous(running)) => {
                running.iter().all(|(place, progress)| fits_at(*place, progress))
            }
            _ => false,
        }
    }
}

impl<S> Current<S> {
    fn save<K: Keeper<State = S>>(&self, keeper: &K, writer: &mut Writer<'_>) {
        Progress::save(self.progress.as_deref(), keeper, writer);
        writer.bytes(self.place.to_le_bytes());
    }

    fn load_below<K: Keeper<State = S>>(levels: u32, keeper: &K, reader: &mut Reader<'_>) -> Result<Self> {
        let progress = Progress::load_below(levels, keeper, reader)?.map(Box::new);
        Ok(Self { progress, place: reader.read()? })
    }
}

impl Wait {
    /// Writes how long somebody still waits.
    pub fn save(&self, writer: &mut Writer<'_>) {
        writer.bytes(self.seconds_left.to_le_bytes());
    }

    /// Reads how long somebody still waits.
    ///
    /// # Errors
    ///
    /// If the data ends too early.
    pub fn load(reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { seconds_left: reader.read()? })
    }
}

impl HoldPosition {
    /// Writes the three areas.
    pub fn save(&self, world: &impl Surroundings, writer: &mut Writer<'_>) {
        for area in [&self.hold, &self.preferred, &self.until_engaged] {
            Area::save(area.as_ref(), world, writer);
        }
    }

    /// Reads the three areas.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(world: &impl Surroundings, reader: &mut Reader<'_>) -> Result<Self> {
        let mut area = || Area::load(world, reader);
        Ok(Self { hold: area()?, preferred: area()?, until_engaged: area()? })
    }
}

#[cfg(test)]
mod tests {
    use f4_formats::Result;
    use f4_save::{FormNumbers, Reader, Writer};

    use super::{Keeper, Progress, Remembered};

    /// Remembers nothing but the kind.
    struct Kinds;

    impl Keeper for Kinds {
        type State = Remembered;

        fn kind(&self, state: &Remembered) -> Remembered {
            *state
        }
        fn save(&self, _: &Remembered, _: &mut Writer<'_>) {}
        fn load(&self, kind: Remembered, _: &mut Reader<'_>) -> Result<Remembered> {
            Ok(kind)
        }
    }

    fn load(data: &[u8]) -> Result<Option<Progress<Remembered>>> {
        Progress::load(&Kinds, &mut Reader::new(data, &FormNumbers::default(), 68))
    }

    #[test]
    fn names_are_the_same_in_capitals_and_unknown_ones_are_nothing() {
        assert_eq!(load(b"\x04\0wAiT").unwrap(), Some(Progress::Procedure(Remembered::Wait)));
        assert_eq!(load(b"\x04\0Jump").unwrap(), None);
        assert_eq!(load(b"\0\0").unwrap(), None);
    }

    #[test]
    fn groups_without_an_end_are_an_error() {
        assert!(load(&b"\x08\0Sequence".repeat(100_000)).is_err());
    }
}
