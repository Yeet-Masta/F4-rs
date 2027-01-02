//! Questions about the time of the day, and about time that passes.

use super::{Function, Player};

/// What these questions have to know.
pub trait Clock: Player {
    /// The hour of the day, such as 13.5 for half past one.
    fn hour(&self) -> f32;

    /// The day of the week, where 0 is Sunday.
    fn day_of_week(&self) -> u32;

    /// Whether an hour is in a part of the day, whose limits are settings.
    fn is_within(&self, hour: f32, span: TimeSpan) -> bool;

    /// Whether the player sleeps or waits, so that hours pass at once.
    fn is_time_passing(&self) -> bool;

    /// How long this game has been played, in milliseconds.
    fn milliseconds_played(&self) -> u64;

    /// How long this frame takes, in seconds.
    fn frame_seconds(&self) -> f32;
}

/// A part of the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum TimeSpan {
    Sunrise,
    Morning,
    Afternoon,
    Evening,
    Sunset,
    Night,
    Midnight,
    /// From the beginning of the morning until the end of the afternoon.
    AnyDay,
    /// The rest.
    AnyNight,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Clock>(id: u16) -> Option<Function<W>> {
    Some(match id {
        12 => Function::<W>::asked("GetSecondsPassed", |world, _| world.frame_seconds()).without_subject(),
        18 => Function::<W>::asked("GetCurrentTime", |world, _| world.hour()).without_subject(),
        170 => Function::<W>::asked("GetDayOfWeek", |world, _| world.day_of_week() as f32).without_subject(),
        265 => Function::<W>::whether_asked("IsTimePassing", |world, _| world.is_time_passing()).without_subject(),
        716 => Function::<W>::asked("GetRealHoursPassed", |world, _| {
            const SECONDS: f32 = 0.001;
            const SIXTIETH: f32 = 1.0 / 60.0;

            world.milliseconds_played() as f32 * SECONDS * SIXTIETH * SIXTIETH
        })
        .without_subject(),
        757 => span("IsTimeSpanSunrise", |world, _| is_now(world, TimeSpan::Sunrise)),
        758 => span("IsTimeSpanMorning", |world, _| is_now(world, TimeSpan::Morning)),
        759 => span("IsTimeSpanAfternoon", |world, _| is_now(world, TimeSpan::Afternoon)),
        760 => span("IsTimeSpanEvening", |world, _| is_now(world, TimeSpan::Evening)),
        761 => span("IsTimeSpanSunset", |world, _| is_now(world, TimeSpan::Sunset)),
        762 => span("IsTimeSpanNight", |world, _| is_now(world, TimeSpan::Night)),
        763 => span("IsTimeSpanMidnight", |world, _| is_now(world, TimeSpan::Midnight)),
        764 => span("IsTimeSpanAnyDay", |world, _| is_now(world, TimeSpan::AnyDay)),
        765 => span("IsTimeSpanAnyNight", |world, _| is_now(world, TimeSpan::AnyNight)),
        _ => return None,
    })
}

/// A function that says whether it is a part of the day.
const fn span<W: Clock>(name: &'static str, is_now: fn(&W, &super::Question<'_>) -> bool) -> Function<W> {
    Function::whether_asked(name, is_now).without_subject()
}

fn is_now(world: &impl Clock, span: TimeSpan) -> bool {
    world.is_within(world.hour(), span)
}
