//! Rules of packages: when one runs, what may interrupt it, and how somebody behaves while it does.

pub mod attacks;
pub mod causes;
pub mod extra;
pub mod flags;
pub mod kind;
pub mod objects;
pub mod schedule;

use f4_forms::{Form, Forms, Link, condition::Conditions, package::Package};

use self::{
    flags::{Flags, Interruption},
    kind::Kind,
    schedule::Moment,
};

/// What decides whether somebody can run a package, apart from its record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circumstances {
    /// The time.
    pub now: Moment,
    /// Whether they did it today. Only counts for packages that run [once a day](Flags::ONCE_PER_DAY).
    pub was_done_today: bool,
    /// Whether the package [needs a link](Kind::needs_link), and they have none. Only older kinds can.
    pub lacks_link: bool,
}

/// Whether somebody can run a package now. `template` is the one that it is based on.
///
/// `hold` tells whether conditions are true for them. It is only asked if everything else fits.
pub fn can_run(
    package: &Package,
    template: Option<&Package>,
    circumstances: &Circumstances,
    mut hold: impl FnMut(&Conditions) -> bool,
) -> bool {
    let flags = Flags::from_bits_retain(package.flags);
    let is_allowed = if flags.contains(Flags::ONCE_PER_DAY) {
        // The original does not look at the others then.
        !circumstances.was_done_today
    } else {
        !flags.contains(Flags::NEVER) && !circumstances.lacks_link
    };
    is_allowed
        && schedule::is_on(&package.schedule, &circumstances.now)
        && hold(&package.conditions)
        && template.is_none_or(|template| hold(&template.conditions))
}

/// Why a package cannot be one of those that somebody has for every day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unusable {
    /// It is a template. Only packages that are based on it can run.
    Template,
    /// It is only for fights.
    ForCombat,
    /// It belongs to a quest, which gives it to people itself.
    OfQuest,
}

/// Checks whether a package can be one of those that somebody has for every day.
///
/// # Errors
///
/// If it cannot.
pub fn check_everyday(package: &Package) -> Result<(), Unusable> {
    if package.kind == Kind::Template.number() {
        Err(Unusable::Template)
    } else if Interruption::from_number(package.interrupt) == Some(Interruption::Combat) {
        Err(Unusable::ForCombat)
    } else if package.quest.is_some() {
        Err(Unusable::OfQuest)
    } else {
        Ok(())
    }
}

/// Those packages of somebody's list that exist and [are for every day](check_everyday), in its order.
pub fn everyday<'a>(forms: &'a Forms, list: &'a [Link<Package>]) -> impl Iterator<Item = &'a Form<Package>> {
    list.iter().filter_map(|&link| forms.get(link)).filter(|package| check_everyday(&package.data).is_ok())
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link, package::Package};

    use super::{
        Circumstances, Unusable, can_run, check_everyday,
        flags::Flags,
        schedule::{Moment, Weekday},
    };

    const NOON: Circumstances = Circumstances {
        now: Moment { month: 10, day: 23, weekday: Weekday::Friday, hour: 12.0 },
        was_done_today: false,
        lacks_link: false,
    };

    #[test]
    fn a_daily_package_ignores_that_it_never_runs() {
        let mut package = Package::default();
        package.flags = Flags::NEVER.bits();
        assert!(!can_run(&package, None, &NOON, |_| true));
        package.flags |= Flags::ONCE_PER_DAY.bits();
        assert!(can_run(&package, None, &NOON, |_| true));
        assert!(!can_run(&package, None, &Circumstances { was_done_today: true, ..NOON }, |_| true));
    }

    #[test]
    fn conditions_of_the_template_count_too() {
        let (package, template) = (Package::default(), Package::default());
        let mut answers = [true, false].into_iter();
        assert!(!can_run(&package, Some(&template), &NOON, |_| answers.next().unwrap()));
    }

    #[test]
    fn packages_of_quests_are_not_for_every_day() {
        let mut package = Package::default();
        assert_eq!(check_everyday(&package), Ok(()));
        package.quest = Some(Link::new(FormId(0x800)));
        assert_eq!(check_everyday(&package), Err(Unusable::OfQuest));
        package.interrupt = 4;
        assert_eq!(check_everyday(&package), Err(Unusable::ForCombat));
        package.kind = 19;
        assert_eq!(check_everyday(&package), Err(Unusable::Template));
    }
}
