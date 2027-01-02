//! The radio of the Pip-Boy: which stations the player has found, and the dial that goes from one to the next.

use f4_core::{name::Name, settings};

use super::{
    arm::Gesture,
    data::{Entry, Group, New, Source, Tree, Value},
    menu::{Event, Host, Part},
    rows,
};
use crate::{
    menu::Reach,
    movie::{self, Movie, Object},
};

settings! {
    /// How the dial moves.
    pub struct Settings {
        /// The lowest frequency that it can be set to.
        lowest: f32 = Game("fPipboyRadioMinFrequency", 80.0),
        /// The highest one.
        highest: f32 = Game("fPipboyRadioMaxFrequency", 110.0),
        /// How far it goes in a frame on its way to another station.
        speed: f32 = Ini("fRadioStationChaseSpeed:Pipboy", 1.0),
        /// On its way, static is heard each time that it has gone so far, as a part of the whole scale. 0 is never.
        static_distance: f32 = Ini("fRadioStaticBurstFreq:Pipboy", 0.05),
    }
}

/// The frequency of a radio that was never set to any.
const NOT_SET: f32 = 0.0;

/// What the radio can receive.
pub trait Stations {
    /// The frequencies of all stations that the player has found, in the order in which that happened.
    fn found_stations(&self) -> Vec<f32>;

    /// The name of a station, if there is one with this frequency now.
    fn station_name(&self, frequency: f32) -> Option<&str>;

    /// Whether the player is where a station can be heard.
    fn is_in_range(&self, frequency: f32) -> bool;

    /// Whether the radio of the Pip-Boy is on.
    fn is_radio_on(&self) -> bool;

    /// The frequency that it is set to, whether it is on or not.
    fn radio_frequency(&self) -> f32;

    /// What happened since the last frame, in its order.
    fn radio_news(&self) -> &[News];
}

/// Something that happened to the radio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// The player came to where a station can be heard, or left.
    Station {
        /// Its frequency.
        frequency: f32,
        /// Whether it can be heard now.
        is_in_range: bool,
    },
    /// The radio was switched, or set to another frequency.
    Tuned {
        /// The new frequency.
        frequency: f32,
        /// Whether the dial only passes it on its way to a station.
        is_passing: bool,
    },
}

/// The radio, as far as the Pip-Boy changes it.
pub trait Dial: Stations {
    /// Sets the radio to a frequency. `is_passing` is for those on the way to a station.
    fn tune_radio(&mut self, frequency: f32, is_passing: bool);

    /// Switches the radio on or off, with a click.
    fn switch_radio(&mut self, is_on: bool);

    /// Lets the animation of the arm show where the needle is, from 0 to 1: its variable `fRadioTune`.
    ///
    /// The player's own model has it, and the one that is seen through their eyes.
    fn show_needle(&mut self, place: f32);

    /// Lets the player take their hand from the dial, by `ActionPipboyRadioOff`.
    fn let_go_of_dial(&mut self);

    /// Plays static, which is `UIPipBoyRadioStaticBurst`.
    fn play_static(&mut self);

    /// Ends the holotape that plays.
    fn stop_holotape(&mut self);
}

/// The dial, which goes to a station step by step, also when the Pip-Boy is closed meanwhile.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tuner {
    /// How it moves.
    pub settings: Settings,
    /// The frequency that it is on its way to.
    wanted: Option<f32>,
}

impl Tuner {
    /// Lets the dial go to a frequency.
    pub fn seek(&mut self, frequency: f32) {
        self.wanted = Some(frequency);
    }

    /// Goes on for a frame.
    pub fn update(&mut self, dial: &mut impl Dial) {
        let Some(wanted) = self.wanted else { return };
        let now = dial.radio_frequency();
        if (now - wanted).abs() <= self.settings.speed {
            self.wanted = None;
            self.settings.set(wanted, false, dial);
        } else {
            let step = if wanted > now { self.settings.speed } else { -self.settings.speed };
            self.settings.set(now + step, true, dial);
        }
    }
}

impl Settings {
    /// Sets the radio to a frequency, or the closest one that there is, and lets that be seen and heard.
    fn set(&self, frequency: f32, is_passing: bool, dial: &mut impl Dial) {
        let old = dial.radio_frequency();
        let new = if frequency > self.highest {
            self.highest
        } else if frequency < self.lowest {
            self.lowest
        } else {
            frequency
        };
        if new == old {
            return;
        }
        let [old, place] = [old, new].map(|frequency| self.place(frequency));
        dial.tune_radio(new, is_passing);
        dial.show_needle(place);
        if self.static_distance != 0.0 {
            let per_scale = 1.0 / self.static_distance;
            let [old, place] = [old, place].map(|place| movie::Value::from(per_scale * place).integer());
            if old != place {
                dial.play_static();
            }
        }
    }

    /// Where a frequency is on the scale, from 0 to 1.
    fn place(&self, frequency: f32) -> f32 {
        1.0 - (self.highest - frequency) / (self.highest - self.lowest)
    }

    fn middle(&self) -> f32 {
        self.lowest + (self.highest - self.lowest) * 0.5
    }
}

/// Names of values in the tree.
mod names {
    pub const TEXT: &str = "text";
    pub const FREQUENCY: &str = "frequency";
    /// Whether the radio is on and set to it.
    pub const IS_ACTIVE: &str = "active";
    pub const IS_IN_RANGE: &str = "inRange";
}

/// Fills [`Group::Radio`].
#[derive(Clone, Copy, Debug, Default)]
pub struct Radio;

/// Adds a station, if there is one with this frequency.
fn add(frequency: f32, tree: &mut Tree, stations: &impl Stations) {
    let Some(name) = stations.station_name(frequency) else { return };
    let object = tree.push(tree.group(Group::Radio), New::Object);
    tree.insert(object, Name::new(names::TEXT), name);
    tree.insert(object, Name::new(names::FREQUENCY), frequency);
    let is_active = stations.is_radio_on() && stations.radio_frequency() == frequency;
    tree.insert(object, Name::new(names::IS_ACTIVE), is_active);
    tree.insert(object, Name::new(names::IS_IN_RANGE), stations.is_in_range(frequency));
}

fn is_at(tree: &Tree, station: Entry, frequency: f32) -> bool {
    rows::value(tree, station, names::FREQUENCY) == Some(&Value::Number(frequency))
}

impl<E: Stations> Source<E> for Radio {
    fn group(&self) -> Group {
        Group::Radio
    }

    fn fill(&mut self, tree: &mut Tree, stations: &E, _: bool) {
        for frequency in stations.found_stations() {
            add(frequency, tree, stations);
        }
    }

    fn update(&mut self, tree: &mut Tree, stations: &E) {
        for news in stations.radio_news() {
            let listed = tree.items(tree.group(Group::Radio));
            match *news {
                News::Station { frequency, is_in_range } => {
                    let Some(&station) = listed.iter().find(|station| is_at(tree, **station, frequency)) else {
                        add(frequency, tree, stations);
                        continue;
                    };
                    // Whoever sends may be gone by now, and its name with it.
                    rows::set(tree, station, names::TEXT, stations.station_name(frequency).unwrap_or_default());
                    rows::set(tree, station, names::IS_IN_RANGE, is_in_range);
                }
                News::Tuned { frequency, is_passing } => {
                    let can_be_active = !is_passing && stations.is_radio_on();
                    let is_active = |station: &Entry| (*station, can_be_active && is_at(tree, *station, frequency));
                    for (station, is_active) in listed.iter().map(is_active).collect::<Vec<_>>() {
                        rows::set(tree, station, names::IS_ACTIVE, is_active);
                    }
                }
            }
        }
    }
}

/// Shows [`Group::Radio`], and switches the radio.
#[derive(Clone, Copy, Debug, Default)]
pub struct RadioPage {
    /// Whether the player has a hand at the dial.
    is_at_dial: bool,
}

impl RadioPage {
    /// Fills the list `RadioList` of `info`.
    pub fn write(tree: &Tree, info: &Object, movie: &mut dyn Movie) {
        /// What the movie calls the values of the tree.
        const MEMBERS: [(&str, &str); 4] = [
            ("text", names::TEXT),
            ("frequency", names::FREQUENCY),
            ("active", names::IS_ACTIVE),
            ("enabled", names::IS_IN_RANGE),
        ];
        let movie::Value::Object(list) = movie.member(info, "RadioList") else { return };
        let mut stations = Vec::new();
        for &station in tree.items(tree.group(Group::Radio)) {
            let has_name =
                matches!(rows::value(tree, station, names::TEXT), Some(Value::Text(name)) if !name.is_empty());
            if has_name {
                let members = MEMBERS.map(|(member, name)| (member, rows::shown(tree, station, name)));
                stations.push(rows::create(movie, members));
            }
        }
        rows::replace(movie, &list, stations);
    }

    /// Puts the hand to the dial, or takes it away.
    fn reach_for_dial<E: Host + Dial>(&mut self, engine: &mut E) {
        self.is_at_dial = !self.is_at_dial;
        if !self.is_at_dial {
            engine.let_go_of_dial();
            return;
        }
        engine.play(Gesture::Radio);
        if engine.radio_frequency() == NOT_SET {
            let settings = engine.pipboy().tuner.settings;
            settings.set(settings.middle(), false, engine);
        }
        engine.stop_holotape();
    }

    /// Switches the radio off if it plays this station, and otherwise on and to it.
    fn choose<E: Host + Dial>(&mut self, frequency: f32, engine: &mut E) {
        if engine.is_radio_on() && engine.radio_frequency() == frequency {
            self.reach_for_dial(engine);
            engine.switch_radio(false);
        } else {
            engine.switch_radio(true);
            engine.pipboy().tuner.seek(frequency);
        }
    }
}

impl<E: Host + Dial> Part<E> for RadioPage {
    fn group(&self) -> Group {
        Group::Radio
    }

    fn show(&mut self, info: &Object, reach: &mut Reach<'_, E>) {
        Self::write(&reach.engine.pipboy().tree, info, reach.movie);
    }

    fn call(&mut self, function: &str, arguments: &[movie::Value], reach: &mut Reach<'_, E>) -> movie::Value {
        if let ("ToggleRadioStationActiveStatus", [frequency]) = (function, arguments) {
            self.choose(frequency.number(), reach.engine);
        }
        movie::Value::Undefined
    }

    fn hear(&mut self, event: Event, reach: &mut Reach<'_, E>) {
        match event {
            Event::Entered if !self.is_at_dial => self.reach_for_dial(reach.engine),
            Event::Left if self.is_at_dial => self.reach_for_dial(reach.engine),
            Event::Opened
            | Event::Entered
            | Event::Left
            | Event::Tab(_)
            | Event::ItemsChanged
            | Event::Stick(..)
            | Event::Closed => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Dial, News, Stations, Tuner};

    /// A radio that writes down what is done to it.
    struct Set {
        frequency: f32,
        tuned: Vec<(f32, bool)>,
        statics: usize,
    }

    impl Stations for Set {
        fn found_stations(&self) -> Vec<f32> {
            Vec::new()
        }
        fn station_name(&self, _: f32) -> Option<&str> {
            None
        }
        fn is_in_range(&self, _: f32) -> bool {
            false
        }
        fn is_radio_on(&self) -> bool {
            true
        }
        fn radio_frequency(&self) -> f32 {
            self.frequency
        }
        fn radio_news(&self) -> &[News] {
            &[]
        }
    }

    impl Dial for Set {
        fn tune_radio(&mut self, frequency: f32, is_passing: bool) {
            self.frequency = frequency;
            self.tuned.push((frequency, is_passing));
        }
        fn switch_radio(&mut self, _: bool) {}
        fn show_needle(&mut self, place: f32) {
            // The scale goes from 80 to 110.
            assert!((place - (self.frequency - 80.0) / 30.0).abs() < 1e-5, "{place} for {}", self.frequency);
        }
        fn let_go_of_dial(&mut self) {}
        fn play_static(&mut self) {
            self.statics += 1;
        }
        fn stop_holotape(&mut self) {}
    }

    #[test]
    fn the_dial_goes_to_a_station_step_by_step() {
        let mut set = Set { frequency: 90.75, tuned: Vec::new(), statics: 0 };
        let mut tuner = Tuner::default();
        tuner.seek(92.25);
        for _ in 0..5 {
            tuner.update(&mut set);
        }
        // Static is heard each 1.5 on the scale: here between 91.75 and 92.25, at 92.
        assert_eq!((set.tuned, set.statics), (vec![(91.75, true), (92.25, false)], 1));
    }

    #[test]
    fn the_dial_stops_at_the_end_of_the_scale() {
        let mut set = Set { frequency: 109.5, tuned: Vec::new(), statics: 0 };
        let mut tuner = Tuner::default();
        tuner.seek(111.0);
        for _ in 0..3 {
            tuner.update(&mut set);
        }
        assert_eq!(set.tuned, [(110.0, true)]);
    }
}
