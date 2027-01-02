//! How long pictures took.

use std::{
    fmt,
    time::{Duration, Instant},
};

/// How long each picture took, in the order of the pictures.
#[derive(Debug, Default)]
pub struct Costs {
    walking: Vec<Cost>,
    /// Those for which everything had to be read from files, such as behind a door.
    arriving: Vec<Cost>,
}

/// How long a picture took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cost {
    /// Until the processor was done with the whole frame.
    processor: Duration,
    /// Until the graphics card was too, if somebody waited for it.
    whole: Duration,
}

/// A frame that is being measured.
pub struct Measured(Instant);

impl Measured {
    /// Begins now.
    pub fn begin() -> Self {
        Self(Instant::now())
    }

    /// How long it took until now.
    pub fn so_far(&self) -> Duration {
        self.0.elapsed()
    }
}

impl Costs {
    /// Adds a picture with the time of the processor and the whole time. The player can have arrived somewhere with it.
    pub fn add(&mut self, processor: Duration, whole: Duration, has_arrived: bool) {
        let list = if has_arrived { &mut self.arriving } else { &mut self.walking };
        list.push(Cost { processor, whole });
    }
}

impl fmt::Display for Costs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { walking, arriving } = self;
        write!(f, "{} pictures on the way", walking.len())?;
        for (who, of) in [("processor", (|cost| cost.processor) as fn(&Cost) -> Duration), ("whole", |cost| cost.whole)]
        {
            let mut times: Vec<_> = walking.iter().map(of).collect();
            times.sort_unstable();
            let Some(longest) = times.last() else { continue };
            let (middle, most) = (times[times.len() / 2], times[times.len() * 99 / 100]);
            write!(f, "\n  {who}: half below {middle:.1?}, 99 of 100 below {most:.1?}, longest {longest:.1?}")?;
        }
        for Cost { whole, .. } in arriving {
            write!(f, "\n  arrived after {whole:.1?}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn costs_name_the_longest_picture_of_each_kind() {
        let mut costs = Costs::default();
        assert_eq!(costs.to_string(), "0 pictures on the way");
        for number in 1..=200 {
            let time = Duration::from_millis(201 - number);
            costs.add(time, time * 2, false);
        }
        costs.add(Duration::from_secs(3), Duration::from_secs(4), true);
        let expected = "200 pictures on the way\n  \
            processor: half below 101.0ms, 99 of 100 below 199.0ms, longest 200.0ms\n  \
            whole: half below 202.0ms, 99 of 100 below 398.0ms, longest 400.0ms\n  \
            arrived after 4.0s";
        assert_eq!(costs.to_string(), expected);
    }
}
