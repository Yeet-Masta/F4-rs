//! What somebody did today, and what they would have done while nobody looked.

use f4_forms::{
    Form, FormId, Forms, Link,
    package::{Package, Schedule},
};

use super::{Candidates, chosen::Chosen};
use crate::packages::rules::{
    self,
    flags::Flags,
    schedule::{self, Weekday},
};

/// The packages that somebody did today and that they do only [once a day](Flags::ONCE_PER_DAY).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DoneToday(Vec<(FormId, u8)>);

impl DoneToday {
    /// Notes that they did a package on a day of the month.
    pub fn add(&mut self, package: FormId, day: u8) {
        match self.0.iter_mut().find(|(other, _)| *other == package) {
            Some((_, done)) => *done = day,
            None => self.0.push((package, day)),
        }
    }

    /// Whether they did a package. This is [`was_done_today`](rules::Circumstances::was_done_today).
    pub fn contains(&self, package: FormId) -> bool {
        self.0.iter().any(|&(other, _)| other == package)
    }

    /// Each package with the day of the month on which they did it, in no certain order.
    pub fn iter(&self) -> impl Iterator<Item = (FormId, u8)> {
        self.0.iter().copied()
    }

    /// Forgets what they did on other days. The game does this in each frame.
    ///
    /// What ends late is forgotten at once. The original takes the minutes of a package for hours there, so that it
    /// forgets nearly everything that has a length, and people can do it again on the same day.
    pub fn forget_old(&mut self, today: u8, forms: &Forms) {
        let ends_late =
            |package: FormId| forms.packages.get(package).is_some_and(|package| ends_late(&package.data.schedule));
        self.0.retain(|&(package, day)| day == today && !ends_late(package));
    }
}

/// Whether a package would end late, if its minutes were hours.
fn ends_late(schedule: &Schedule) -> bool {
    const LATE: f32 = 21.0;
    schedule::start_hour(schedule) + schedule.minutes as f32 >= LATE
}

/// A day, and an hour of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    /// The year, of which only the order counts.
    pub year: i32,
    /// The month, from 1.
    pub month: u8,
    /// The day of the month, from 1.
    pub day: u8,
    /// The whole hour.
    pub hour: u8,
}

/// The packages that somebody would have begun between two dates, for those whom nobody looked at in the meantime.
///
/// Only those count that people have to complete. They come in the order of the days on which they would have begun,
/// but for the month, the day and the day of the week it is enough that theirs is not later. As in the original, the
/// day of the week is that of the last day on all days. The next day after the end of a month is its day 0.
pub fn missed<'a>(packages: &[&'a Form<Package>], from: Date, until: Date, weekday: Weekday) -> Vec<&'a Form<Package>> {
    const DAY: f32 = 24.0;
    const MONTHS: u8 = 12;

    let wanted = packages.iter().filter(|package| flags(package).contains(Flags::MUST_COMPLETE));
    let wanted: Vec<_> = wanted.copied().collect();
    let mut missed: Vec<&Form<Package>> = Vec::new();
    let Date { mut year, mut month, mut day, .. } = from;
    loop {
        let is_last = (year, month, day) == (until.year, until.month, until.day);
        let hour = if is_last { f32::from(until.hour) } else { DAY };
        for &package in &wanted {
            let schedule = &package.data.schedule;
            let begins = (schedule.month == 0 || i32::from(schedule.month) <= i32::from(month))
                && (schedule.date == 0 || i32::from(schedule.date) <= i32::from(day))
                && (schedule.day_of_week == -1 || i32::from(schedule.day_of_week) <= weekday as i32)
                && (schedule.hour == -1 || schedule::start_hour(schedule) <= hour);
            if begins && !missed.iter().any(|other| other.id == package.id) {
                missed.push(package);
            }
        }
        day += 1;
        if day > schedule::days_in(month) {
            (day, month) = (0, month + 1);
            if month > MONTHS {
                (month, year) = (1, year + 1);
            }
        }
        let is_before = day < until.day || month < until.month || year < until.year;
        let is_same = day <= until.day && month <= until.month && year <= until.year;
        if missed.len() == wanted.len() || !(is_before || is_same && until.hour != 0) {
            return missed;
        }
    }
}

impl<'a> Candidates<'a> {
    /// The packages among which somebody can have missed some: those of the alias that gave them their package, or else
    /// those of their own list.
    ///
    /// `package` is the one that they have, or had before the game made one for them.
    pub fn missable(&self, package: Option<&Chosen>) -> Vec<&'a Form<Package>> {
        let of_alias = package.and_then(|package| {
            let gives_it = |link: &Option<Link<Package>>| link.is_some_and(|link| link.id == package.id());
            self.aliases.iter().find(|gifts| gifts.packages.iter().any(gives_it))
        });
        let mut packages: Vec<&Form<Package>> = Vec::new();
        let mut add = |package: &'a Form<Package>| {
            if !packages.iter().any(|other| other.id == package.id) {
                packages.push(package);
            }
        };
        match of_alias {
            Some(gifts) => gifts.packages.iter().flatten().filter_map(|&link| self.forms.get(link)).for_each(&mut add),
            None => rules::everyday(self.forms, &self.person.packages).for_each(&mut add),
        }
        packages
    }
}

fn flags(package: &Form<Package>) -> Flags {
    Flags::from_bits_retain(package.data.flags)
}

#[cfg(test)]
mod tests {
    use f4_forms::{
        FormId,
        package::{Package, Schedule},
    };

    use super::{DoneToday, ends_late};

    #[test]
    fn minutes_count_as_hours() {
        let schedule = |hour, minute, minutes| Schedule { hour, minute, minutes, ..Package::default().schedule };
        assert!(ends_late(&schedule(21, 0, 0)));
        assert!(!ends_late(&schedule(20, 30, 0)));
        // From eight, for thirteen minutes, or for twelve.
        assert!(ends_late(&schedule(8, 0, 13)));
        assert!(!ends_late(&schedule(8, 0, 12)));
    }

    #[test]
    fn a_package_is_noted_once() {
        let mut done = DoneToday::default();
        for (package, day) in [(1, 3), (2, 3), (1, 4)] {
            done.add(FormId(package), day);
        }
        assert_eq!(done.iter().collect::<Vec<_>>(), [(FormId(1), 4), (FormId(2), 3)]);
        assert!(done.contains(FormId(2)) && !done.contains(FormId(3)));
    }
}
