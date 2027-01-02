//! How fast an animation walks, so that feet do not slide.
//!
//! Somebody wants to go at a speed in a direction. The behavior graph that moves the legs has a variable for the speed, but
//! what it makes of it depends on its animations: some are only there for certain speeds and directions, some can be
//! played faster, and for some the editor tried out what comes of which number. Files in
//! `AnimTextData\AnimationSpeedInfo` say that for each state machine of a graph with its folders, as a [`Contour`]. Ask it
//! with [`Contour::answer`] what to tell the graph.
//!
//! Directions are in radians, where 0 is forward and a quarter turn to the right is positive. Speeds are in units per second.
//!
//! [`stances`] says where the head and the weapon are, for which the same graphs have files.

pub mod stances;

mod contour;
mod directions;

use std::collections::HashMap;

use f4_core::{name::Name, settings::settings};
use f4_formats::{Result, reader::Reader};

pub use self::contour::{Answer, Change, Contour, Reached};
use crate::library::name;

settings! {
    /// How freely animations are played at another speed than their own.
    pub struct SpeedLimits {
        /// By which part of its own speed an animation can be made faster or slower.
        adjustment: f32 = Ini("fMaxSpeedAdjustmentPercent:Animation", 2.0),
        /// How much nearer a state seems that somebody is in already, so that they do not change it all the time.
        same_state: f32 = Ini("fSameBinAdjustment:Animation", 0.03),
    }
}

/// The speeds of a graph with its folders.
#[derive(Clone, Debug, PartialEq)]
pub struct Speeds {
    contours: HashMap<Name, Contour>,
}

impl Speeds {
    /// Reads a file in `AnimationSpeedInfo`.
    ///
    /// # Errors
    ///
    /// If it is damaged, or has a kind of contour that is not known.
    pub fn read(data: &[u8], limits: &SpeedLimits) -> Result<Self> {
        let mut reader = Reader::new(data);
        let version = reader.read()?;
        let mut contours = HashMap::new();
        for _ in 0..reader.read::<u32>()? {
            let machine = name(&mut reader)?;
            if !machine.is_empty() {
                contours.insert(machine, Contour::read(&mut reader, version, limits, 1)?);
            }
        }
        reader.finish()?;
        Ok(Self { contours })
    }

    /// The speeds of a state machine, by its name after the name of its behavior file, such as `MTBehavior.hkb/Walk_SM`.
    pub fn contour(&self, machine: Name) -> Option<&Contour> {
        self.contours.get(&machine)
    }

    /// The state machines that have speeds, in no order.
    pub fn machines(&self) -> impl Iterator<Item = Name> {
        self.contours.keys().copied()
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::{Answer, Change, Reached, SpeedLimits, Speeds};

    /// A file of version 6.
    #[derive(Default)]
    struct File(Vec<u8>);

    impl File {
        fn whole(mut self, number: u32) -> Self {
            self.0.extend(number.to_le_bytes());
            self
        }

        fn reals(mut self, numbers: &[f32]) -> Self {
            self.0.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
            self
        }

        fn name(mut self, name: &str) -> Self {
            self.0.push(name.len() as u8 + 1);
            self.0.extend(name.bytes());
            self.0.push(0);
            self
        }

        fn flag(mut self, flag: bool) -> Self {
            self.0.push(flag.into());
            self
        }

        /// How the graph gets to what was before this, and how far somebody goes on.
        fn state(self, event: &str, variable: &str, state: u32) -> Self {
            self.name(event).name(variable).whole(state).reals(&[0.0])
        }

        fn clip(self, movement: [f32; 3], playback: &str, speed: f32) -> Self {
            self.name("IndividualClipAnimationSpeedContour").reals(&movement).name(playback).reals(&[speed])
        }

        fn read(&self) -> Speeds {
            Speeds::read(&self.0, &LIMITS).unwrap()
        }
    }

    /// An animation can be played a quarter faster or slower.
    const LIMITS: SpeedLimits = SpeedLimits { adjustment: 0.25, same_state: 0.03 };
    const NORTH: [f32; 3] = [0.0, 1.0, 0.0];

    fn answer(speeds: &Speeds, wanted: f32, direction: f32) -> Answer {
        speeds.contour(Name::new("walk")).unwrap().answer(&LIMITS, wanted, direction, &[])
    }

    fn file() -> File {
        File::default().whole(6).whole(1).name("Walk")
    }

    #[test]
    fn a_clip_plays_faster_up_to_a_limit() {
        let speeds = file().clip(NORTH, "Rate", 100.0).state("", "", 0).read();
        let rate = Name::new("Rate");
        let expected = |speed, factor| Answer { speed: Some(speed), changes: vec![Change::Playback(rate, factor)] };
        assert_eq!(answer(&speeds, 110.0, 0.0), expected(Reached::Exactly(110.0), 1.1));
        assert_eq!(answer(&speeds, 50.0, 0.0), expected(Reached::Nearly(75.0), 0.75));
        assert_eq!(answer(&speeds, 300.0, 0.0), expected(Reached::Nearly(125.0), 1.25));
        // A bug of the original: it takes the rate for slower ones until the speed doubles.
        assert_eq!(answer(&speeds, 150.0, 0.0), expected(Reached::Nearly(125.0), 0.75));
        assert_eq!(answer(&speeds, 100.0, 1.6), Answer::default(), "more than a quarter turn away");
    }

    #[test]
    fn a_choice_by_speed_leads_to_the_state() {
        let file = file().name("CollectionAnimationSpeedContourName").whole(2);
        let file = file.clip(NORTH, "", 100.0).state("", "iState", 0).clip(NORTH, "", 300.0).state("go", "iState", 1);
        let speeds = file.flag(false).state("", "", u32::MAX).read();
        let state = |state| Change::State(Name::new("iState"), state);
        let slow = answer(&speeds, 100.0, 0.0);
        assert_eq!(slow, Answer { speed: Some(Reached::Exactly(100.0)), changes: vec![state(0)] });
        let fast = answer(&speeds, 300.0, 0.0);
        let changes = vec![state(1), Change::Event(Name::new("go"))];
        assert_eq!(fast, Answer { speed: Some(Reached::Exactly(300.0)), changes });
    }

    #[test]
    fn samples_say_what_to_tell_the_graph() {
        let file = file().name("SpeedSampledAnimationSpeedContour").whole(0).reals(&[0.0; 4]).whole(1);
        let file = file.reals(&[0.0]).whole(2).reals(&[1.0, 100.0, 2.0, 200.0]);
        let speeds = file.whole(0).flag(true).state("", "", 0).read();
        let speed = |wanted| answer(&speeds, wanted, 0.0).speed;
        assert_eq!(speed(150.0), Some(Reached::Exactly(1.5)));
        assert_eq!(speed(50.0), Some(Reached::Exactly(0.5)));
        assert_eq!(speed(900.0), Some(Reached::Nearly(2.0)));
    }

    #[test]
    fn damaged_files_are_errors() {
        let read = |file: File| Speeds::read(&file.0, &LIMITS);
        assert!(read(file()).is_err());
        assert!(read(file().name("Unknown")).is_err());
        let deep = (0..10_000).fold(file(), |file, _| file.name("CollectionAnimationSpeedContourName").whole(1));
        assert!(read(deep).is_err());
        assert!(read(File::default().whole(6).whole(0).flag(true)).is_err(), "something is left");
    }
}
