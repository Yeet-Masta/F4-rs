//! Scripts that wait until a number is large enough.

use std::borrow::Cow;

use f4_core::name::Name;
use f4_formats::{Result, reader};
use f4_save::{Reader, Writer};
use f4_script::{Event, Handle, Request, Value};

use super::Statistics;

/// A script that is told. Others on the same thing do not notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Watcher {
    /// What the script is on.
    pub handle: Handle,
    /// The class of the script.
    pub class: Name,
}

impl Watcher {
    /// Tells the script how much a number is, by the event `OnTrackedStatsEvent(string asStat, int aiStatValue)`.
    fn tell(self, stat: &str, value: i32) -> Request {
        Request::Event(Event {
            target: self.handle,
            class: Some(self.class),
            name: Name::new("OnTrackedStatsEvent"),
            arguments: vec![Value::Text(stat.into()), Value::Integer(value)],
            also: Vec::new(),
        })
    }
}

/// Who waits for which numbers.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Watches(Vec<Watched>);

/// A number that somebody waits for. There always is somebody.
#[derive(Clone, Debug, PartialEq)]
struct Watched {
    /// The name of the number. There may be none yet with this name, if a save says so.
    stat: Cow<'static, str>,
    /// Who waits, each once, and for how much.
    watchers: Vec<(Watcher, i32)>,
}

impl Watches {
    fn place(&self, stat: &str) -> Option<usize> {
        self.0.iter().position(|watched| watched.stat.eq_ignore_ascii_case(stat))
    }

    /// Lets a script wait for a number. If it did already, only the new threshold counts.
    fn add(&mut self, stat: Cow<'static, str>, watcher: Watcher, threshold: i32) {
        let Some(place) = self.place(&stat) else {
            self.0.push(Watched { stat, watchers: vec![(watcher, threshold)] });
            return;
        };
        let watchers = &mut self.0[place].watchers;
        match watchers.iter_mut().find(|(other, _)| *other == watcher) {
            Some((_, old)) => *old = threshold,
            None => watchers.push((watcher, threshold)),
        }
    }

    /// Tells all who waited for no more than `value`, and lets them wait no longer.
    ///
    /// The last one takes the place of each who is told. That decides the order of the others, which scripts can notice.
    pub(super) fn tell(&mut self, stat: &str, value: i32, requests: &mut Vec<Request>) {
        let Some(place) = self.place(stat) else { return };
        let watchers = &mut self.0[place].watchers;
        let mut next = 0;
        while let Some(&(watcher, threshold)) = watchers.get(next) {
            if value >= threshold {
                requests.push(watcher.tell(stat, value));
                watchers.swap_remove(next);
            } else {
                next += 1;
            }
        }
        if watchers.is_empty() {
            self.0.remove(place);
        }
    }

    /// Lets a script no longer wait, for one number or for all.
    fn remove(&mut self, watcher: Watcher, stat: Option<&str>) {
        for watched in &mut self.0 {
            if stat.is_none_or(|stat| watched.stat.eq_ignore_ascii_case(stat))
                && let Some(place) = watched.watchers.iter().position(|&(other, _)| other == watcher)
            {
                watched.watchers.swap_remove(place);
            }
        }
        self.0.retain(|watched| !watched.watchers.is_empty());
    }
}

/// The first version of the game's part of saved scripts that has names and thresholds.
const FIRST_WITH_NAMES: u16 = 12;

impl Statistics {
    /// Tells a script once when a number is at least `threshold`, which may be at once. This is
    /// `RegisterForTrackedStatsEvent`.
    ///
    /// Gives whether there is such a number. If not, nobody waits for it, also if it is added later.
    pub fn watch(&mut self, watcher: Watcher, stat: &str, threshold: i32, requests: &mut Vec<Request>) -> bool {
        let Some(place) = self.place(stat) else { return false };
        let number = &self.numbers[place];
        if number.value >= threshold {
            requests.push(watcher.tell(&number.name, number.value));
        } else {
            self.watches.add(number.name.clone(), watcher, threshold);
        }
        true
    }

    /// Lets a script no longer wait for a number. This is `UnregisterForTrackedStatsEvent`.
    pub fn unwatch(&mut self, watcher: Watcher, stat: &str) {
        self.watches.remove(watcher, Some(stat));
    }

    /// Lets a script no longer wait for any number. This is `UnregisterForAllTrackedStatsEvents`.
    pub fn unwatch_all(&mut self, watcher: Watcher) {
        self.watches.remove(watcher, None);
    }

    /// Lets no script wait any longer, as before loading a save.
    pub fn forget_watches(&mut self) {
        self.watches = Watches::default();
    }

    /// Writes who waits for what. It has a place among the scripts of a save, where `number_of` gives the number that
    /// the save has for a script.
    pub fn save_watches(&self, writer: &mut Writer<'_>, number_of: impl Fn(Watcher) -> u64) {
        let Watches(watches) = &self.watches;
        writer.bytes((watches.len() as u32).to_le_bytes());
        for Watched { stat, watchers } in watches {
            writer.bytes((stat.len() as u32).to_le_bytes());
            writer.bytes(stat.as_bytes());
            writer.bytes((watchers.len() as u32).to_le_bytes());
            for &(watcher, threshold) in watchers {
                writer.bytes(number_of(watcher).to_le_bytes());
                writer.bytes(threshold.to_le_bytes());
            }
        }
    }

    /// Reads who waits for what, after [`forget_watches`](Self::forget_watches). `version` is that of the game's part
    /// of the scripts, and `script` gives the script that has a number in the save.
    ///
    /// Gives the numbers of scripts that are gone. As in the original, nobody waits any longer for a number that one of
    /// them waited for, also none of the others.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load_watches(
        &mut self,
        reader: &mut Reader<'_>,
        version: u16,
        script: impl Fn(u64) -> Option<Watcher>,
    ) -> Result<Vec<u64>> {
        let mut gone = Vec::new();
        for _ in 0..reader.read::<u32>()? {
            if version < FIRST_WITH_NAMES {
                // Only the scripts, which then hear of nothing.
                let _script: u64 = reader.read()?;
                continue;
            }
            let length = reader.read::<u32>()?;
            let stat = reader::text(reader.bytes(length as usize)?).into_owned();
            let mut watchers = Vec::new();
            let gone_before = gone.len();
            for _ in 0..reader.read::<u32>()? {
                let number = reader.read()?;
                let threshold = reader.read()?;
                match script(number) {
                    Some(watcher) => watchers.push((watcher, threshold)),
                    None => gone.push(number),
                }
            }
            if gone.len() == gone_before && !watchers.is_empty() {
                let watched = Watched { stat: Cow::Owned(stat), watchers };
                match self.watches.place(&watched.stat) {
                    Some(place) => self.watches.0[place] = watched,
                    None => self.watches.0.push(watched),
                }
            }
        }
        Ok(gone)
    }
}
