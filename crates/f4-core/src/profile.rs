//! How long things take: one way to measure it that costs nothing while nobody does.

use std::{
    fmt,
    ops::AddAssign,
    time::{Duration, Instant},
};

/// Measures pieces of work, each of which can have others in it.
///
/// Work is given to it as a closure. While the meter is off, it just runs that, and does not even look at the clock:
///
/// ```
/// use f4_core::profile::{Entry, Meter};
///
/// let mut meter = Meter::on();
/// let sum = meter.measure("Add", |meter| {
///     meter.count("Numbers", 2);
///     1 + 2
/// });
/// assert_eq!(sum, 3);
/// let [Entry::Begin("Add"), Entry::Count("Numbers", 2), Entry::End(time)] = meter.take()[..] else { panic!() };
/// assert_eq!(time.calls, 1);
/// ```
#[derive(Clone, Debug, Default)]
pub struct Meter {
    /// What was measured, if somebody wants to know.
    entries: Option<Vec<Entry>>,
}

/// What a [`Meter`] writes down, in the order in which it happens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    /// A piece of work begins. What follows until its end belongs to it.
    Begin(&'static str),
    /// There were this many of something.
    Count(&'static str, u32),
    /// The piece of work ends that began last.
    End(Time),
}

/// How long a kind of work took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Time {
    /// All of it together.
    pub spent: Duration,
    /// How often it was done.
    pub calls: u32,
}

/// How long something takes that is done once in each frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameTime {
    began: Duration,
    /// What it took in this frame, or nothing before it ends.
    pub spent: Duration,
    /// What it took in the frame before.
    pub before: Duration,
}

impl Meter {
    /// A meter that measures. [`Meter::default`] is one that does not.
    pub fn on() -> Self {
        Self { entries: Some(Vec::new()) }
    }

    /// Whether it measures. Ask this before working something out that only goes into [`count`](Self::count).
    pub fn is_on(&self) -> bool {
        self.entries.is_some()
    }

    /// Does some work and writes down how long it takes.
    pub fn measure<T>(&mut self, name: &'static str, work: impl FnOnce(&mut Self) -> T) -> T {
        if !self.is_on() {
            return work(self);
        }
        self.write(Entry::Begin(name));
        let start = Instant::now();
        let result = work(self);
        self.write(Entry::End(Time { spent: start.elapsed(), calls: 1 }));
        result
    }

    /// Writes down that there were this many of something, unless there were none.
    pub fn count(&mut self, name: &'static str, count: u32) {
        if count != 0 {
            self.write(Entry::Count(name, count));
        }
    }

    /// Writes down work that was measured before, as a [`Time`] that adds up many pieces. `inner` adds what belongs to it.
    pub fn add(&mut self, name: &'static str, time: Time, inner: impl FnOnce(&mut Self)) {
        if self.is_on() {
            self.write(Entry::Begin(name));
            inner(self);
            self.write(Entry::End(time));
        }
    }

    /// What was measured since this was called last.
    pub fn take(&mut self) -> Vec<Entry> {
        self.entries.as_mut().map(std::mem::take).unwrap_or_default()
    }

    fn write(&mut self, entry: Entry) {
        if let Some(entries) = &mut self.entries {
            entries.push(entry);
        }
    }
}

impl Time {
    /// Does some work and adds how long it takes, if `is_measured`.
    pub fn measure<T>(&mut self, is_measured: bool, work: impl FnOnce() -> T) -> T {
        if !is_measured {
            return work();
        }
        let start = Instant::now();
        let result = work();
        *self += Self { spent: start.elapsed(), calls: 1 };
        result
    }
}

impl AddAssign for Time {
    fn add_assign(&mut self, other: Self) {
        self.spent += other.spent;
        self.calls = self.calls.saturating_add(other.calls);
    }
}

impl FrameTime {
    /// Begins the work of a frame, at a time on any clock.
    pub fn begin_frame(&mut self, now: Duration) {
        *self = Self { began: now, spent: Duration::ZERO, before: self.spent };
    }

    /// Ends the work and returns what it took.
    pub fn end(&mut self, now: Duration) -> Duration {
        self.spent = now.saturating_sub(self.began);
        self.spent
    }
}

/// Entries as text, with a line for each piece of work and what is in it further to the right.
#[derive(Clone, Copy, Debug)]
pub struct Table<'a>(pub &'a [Entry]);

impl fmt::Display for Table<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut depth = 0_usize;
        for (place, entry) in self.0.iter().enumerate() {
            match *entry {
                Entry::Begin(name) => {
                    let indent = depth * 2;
                    depth += 1;
                    write!(f, "{:indent$}{name}", "")?;
                    match self.end_of(place) {
                        Some(Time { spent, calls: 0 | 1 }) => writeln!(f, ": {:.3} ms", spent.as_secs_f64() * 1e3)?,
                        Some(Time { spent, calls }) => {
                            writeln!(f, ": {:.3} ms in {calls} calls", spent.as_secs_f64() * 1e3)?;
                        }
                        None => writeln!(f, ": not over yet")?,
                    }
                }
                Entry::Count(name, count) => writeln!(f, "{:indent$}{name}: {count}", "", indent = depth * 2)?,
                Entry::End(_) => depth = depth.saturating_sub(1),
            }
        }
        Ok(())
    }
}

impl Table<'_> {
    /// How long the work took that begins at a place.
    fn end_of(&self, begin: usize) -> Option<Time> {
        let mut depth = 0_usize;
        self.0[begin + 1..].iter().find_map(|entry| match entry {
            Entry::Begin(_) => {
                depth += 1;
                None
            }
            Entry::Count(..) => None,
            Entry::End(time) if depth == 0 => Some(*time),
            Entry::End(_) => {
                depth -= 1;
                None
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_written_while_it_is_off() {
        let mut meter = Meter::default();
        let result = meter.measure("Outer", |meter| {
            meter.count("Things", 3);
            meter.add("Inner", Time::default(), |_| panic!("nobody wants to know"));
            5
        });
        assert_eq!((result, meter.take()), (5, vec![]));
        let mut time = Time::default();
        assert_eq!((time.measure(false, || 7), time), (7, Time::default()));
    }

    #[test]
    fn entries_become_a_table() {
        let mut meter = Meter::on();
        let time = |milliseconds, calls| Time { spent: Duration::from_millis(milliseconds), calls };
        meter.add("Step", time(12, 1), |meter| {
            meter.add("Find", time(5, 20), |meter| meter.count("Pairs", 8));
            meter.count("Nothing", 0);
            meter.add("Solve", time(6, 1), |_| {});
        });
        let entries = meter.take();
        assert_eq!(
            Table(&entries).to_string(),
            "Step: 12.000 ms\n  Find: 5.000 ms in 20 calls\n    Pairs: 8\n  Solve: 6.000 ms\n"
        );
        assert_eq!(Table(&entries[..1]).to_string(), "Step: not over yet\n");
        assert!(meter.is_on() && meter.take().is_empty());
    }

    #[test]
    fn a_frame_knows_the_one_before() {
        let at = Duration::from_millis;
        let mut time = FrameTime::default();
        time.begin_frame(at(10));
        assert_eq!((time.end(at(13)), time.end(at(14))), (at(3), at(4)));
        time.begin_frame(at(20));
        assert_eq!((time.spent, time.before), (at(0), at(4)));
    }
}
