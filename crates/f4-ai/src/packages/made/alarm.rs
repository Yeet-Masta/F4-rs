//! Somebody raises an alarm.

/// What somebody raises an alarm about.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Alarm {
    /// The crimes. The one that they heard of last comes first.
    pub crimes: Vec<CrimeMark>,
    /// Whether they talk to the criminal first.
    pub talks_first: bool,
}

/// Which crime is meant. What is known of it is where the crimes are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CrimeMark {
    /// The number of its kind in the game.
    pub kind: i8,
    /// Its own number. No other crime of the same game has the same.
    pub number: u32,
}

impl Alarm {
    /// Adds a crime. Whoever does so asks first whether [it is known](Self::is_about), as the game does.
    pub fn add(&mut self, crime: CrimeMark) {
        self.crimes.insert(0, crime);
    }

    /// Whether the alarm is about a crime.
    pub fn is_about(&self, crime: CrimeMark) -> bool {
        self.crimes.contains(&crime)
    }
}
