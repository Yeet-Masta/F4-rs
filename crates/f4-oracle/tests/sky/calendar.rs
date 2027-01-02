//! Hours, days and months, and how they are written.

use std::{ffi::c_char, ptr};

use f4_core::name::Name;
use f4_forms::form::FormId;
use f4_oracle::{
    game::{self, Game, game},
    shading::Memory,
};
use f4_world::calendar::{Calendar, Part, Span, Spans, Words};
use proptest::prelude::*;

/// The game's calendar with its six variables.
struct Original {
    calendar: Box<Memory>,
    variables: [Box<Memory>; 6],
}

/// Where the calendar has the addresses of its variables, and the midnights.
const VARIABLES: usize = 0x8;
const MIDNIGHTS: usize = 0x38;
/// Where a variable has its value.
const VALUE: usize = 0x30;
/// The numbers of the variables, in the order of the game's calendar.
const IDS: [u32; 6] = [0x35, 0x36, 0x37, 0x38, 0x39, 0x3a];

/// Where the game has the address of its calendar.
const CALENDAR: usize = 0x1458d0ac0;

impl Original {
    /// The same time as ours, after a save was loaded.
    fn new(game: &Game, ours: &mut Calendar) -> Self {
        let mut original = Self { calendar: Memory::new(), variables: [(); 6].map(|()| Memory::new()) };
        for (place, (variable, id)) in original.variables.iter_mut().zip(IDS).enumerate() {
            variable.set(VALUE, *ours.global_mut(FormId(id)).unwrap());
            original.calendar.set(VARIABLES + place * 8, variable.address());
        }
        // SAFETY: a place for the address of the calendar, and the signature of `SetRawDaysPassed`.
        unsafe {
            game.global::<usize>(CALENDAR).write(original.calendar.address());
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x140d1e520)(&raw mut *original.calendar);
        }
        ours.continue_from_save();
        original
    }

    fn numbers(&self) -> [f32; 6] {
        self.variables.each_ref().map(|variable| variable.get(VALUE))
    }
}

fn numbers(calendar: &Calendar) -> [f32; 6] {
    let Calendar { year, month, day, hour, days_passed, time_scale, .. } = *calendar;
    [year, month, day, hour, days_passed, time_scale]
}

prop_compose! {
    /// Any time. Scripts can also set one that there is not.
    fn time()(
        year in 1_u16..400,
        month in prop_oneof![9 => 1_u8..=12, 1 => 0_u8..=14],
        day in prop_oneof![9 => 1_u8..=31, 1 => 0_u8..=40],
        hour in prop_oneof![0.0_f32..24.0, (0_u8..24).prop_map(f32::from)],
        days in 0_u16..2000,
        // With the last one, a second is an hour, so that some days end at midnight itself.
        time_scale in prop_oneof![Just(20.0), 0.0_f32..200.0, Just(3600.0)],
    ) -> Calendar {
        let mut calendar = Calendar::default();
        calendar.year = year.into();
        calendar.month = month.into();
        calendar.day = day.into();
        calendar.hour = hour;
        calendar.days_passed = f32::from(days) + hour / 24.0;
        calendar.time_scale = time_scale;
        calendar
    }
}

/// The words that the game has without any plugin.
fn words(game: &Game) -> Words {
    /// Addresses of settings: 12 months and then 7 days, and the 7 parts of a day, each with two numbers behind it.
    const MONTHS: usize = 0x1436da7d8;
    const SPANS: usize = 0x1436da910;
    /// Settings themselves.
    const OTHERS: [usize; 4] = [0x1436da9b8, 0x1436da9d0, 0x1436daa48, 0x1436daa60];
    /// Where a setting has its value and its name.
    const TEXT: usize = 0x8;
    const NAME: usize = 0x10;
    // SAFETY: these are addresses of settings with texts, which end with a 0.
    let settings: Vec<(String, String)> = unsafe {
        let listed = (0..19).map(|place| MONTHS + place * 8).chain((0..7).map(|place| SPANS + place * 24));
        let listed = listed.map(|place| *game.global::<usize>(place)).chain(OTHERS);
        listed.map(|setting| [NAME, TEXT].map(|field| game::text(*game.global(setting + field))).into()).collect()
    };
    Words::new(|name| settings.iter().find(|(known, _)| known == name).expect("a known word").1.clone())
}

/// How the game writes a part of a time.
fn original_text(game: &Game, tag: usize, days: f32) -> String {
    /// A text of the game: its address, its size, and how much room it has.
    #[repr(C)]
    struct Text(*const u8, [u16; 2]);
    let mut text = Text(ptr::null(), [0; 2]);
    // SAFETY: the signature of `GetTimeDateStringForValue`. The text begins empty and is not freed.
    unsafe {
        let write: unsafe extern "win64" fn(*const usize, f32, *mut Text) = game.function(0x140d1dff0);
        write(game.global::<usize>(tag), days, &raw mut text);
        if text.0.is_null() { String::new() } else { game::text(text.0) }
    }
}

const SPANS: [Span; 7] =
    [Span::Sunrise, Span::Morning, Span::Afternoon, Span::Evening, Span::Sunset, Span::Night, Span::Midnight];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn time_goes_by_as_in_the_game(
        calendar in time(),
        steps in prop::collection::vec(prop_oneof![9 => 0.0_f32..600.0, 1 => 0.0_f32..40_000.0, 5 => (0_u8..30).prop_map(f32::from)], 1..20),
    ) {
        let game = game();
        let mut calendar = calendar;
        let mut original = Original::new(&game, &mut calendar);
        for seconds in steps {
            let was = original.calendar.get::<u32>(MIDNIGHTS);
            let is_new_day = calendar.go_on(seconds);
            // SAFETY: the signature of `Calendar::Update`.
            unsafe {
                let update: unsafe extern "win64" fn(*mut Memory, f32) = game.function(0x140d1d850);
                update(&raw mut *original.calendar, seconds);
            }
            prop_assert_eq!(numbers(&calendar).map(f32::to_bits), original.numbers().map(f32::to_bits));
            prop_assert_eq!(calendar.midnights, original.calendar.get::<u32>(MIDNIGHTS));
            prop_assert_eq!(is_new_day, calendar.midnights != was);
        }
        // SAFETY: the signatures of `GetHoursPassed` and `GetDayOfTheWeek`.
        let wholes = [0x140d1db40, 0x140d1dbe0].map(|address| unsafe {
            game.function::<unsafe extern "win64" fn(*const Memory) -> u32>(address)(&raw const *original.calendar)
        });
        prop_assert_eq!([calendar.whole_hours_passed(), calendar.weekday()], wholes);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn times_are_written_as_in_the_game(calendar in time(), days in prop_oneof![0.0_f32..3000.0, -2.0_f32..2.0], seed: u32) {
        /// Where the game has the names of the parts.
        const TAGS: [(&str, usize); 11] = [
            ("Day", 0x145a73be8),
            ("Month", 0x145a73bf0),
            ("MonthWord", 0x145a73bf8),
            ("Year", 0x145a73c00),
            ("Weekday", 0x145a73be0),
            ("Hour", 0x145a73c08),
            ("Hour12", 0x145a73c10),
            ("Minutes", 0x145a73c20),
            ("Meridiem", 0x145a73c18),
            ("TimeSpan", 0x145a73c28),
            ("Timer", 0x145a73c30),
        ];
        let game = game();
        let mut calendar = calendar;
        let original = Original::new(&game, &mut calendar);
        let (words, spans): (_, Spans) = (words(&game), game.settings(seed % 4));
        for (name, tag) in TAGS {
            let part = Part::named(Name::new(name)).unwrap();
            prop_assert_eq!(calendar.text(part, days, &words, &spans), original_text(&game, tag, days), "{}", name);
        }
        let mut now = [0_u8; 64];
        // SAFETY: the signature of `GetTimeDateString`, with a buffer of this size.
        let now = unsafe {
            let write: unsafe extern "win64" fn(*const Memory, *mut c_char, u32, bool) = game.function(0x140d1dca0);
            write(&raw const *original.calendar, now.as_mut_ptr().cast(), now.len() as u32, false);
            game::text(now.as_ptr())
        };
        prop_assert_eq!(calendar.now_as_text(&words), now);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn days_have_the_same_parts(hour in (0_u8..=96).prop_map(|part| f32::from(part) / 4.0), seed: u32) {
        /// The numbers of the two that have no name.
        const OTHERS: [(Span, i32); 2] = [(Span::AnyDay, 8), (Span::AnyNight, 9)];
        let game = game();
        let spans: Spans = game.settings(seed % 16);
        for (span, number) in SPANS.into_iter().zip(0..).chain(OTHERS) {
            // SAFETY: the signature of `CheckTimeSpan`.
            let theirs = unsafe { game.function::<unsafe extern "win64" fn(i32, f32) -> bool>(0x140d1de20)(number, hour) };
            prop_assert_eq!(spans.contains(span, hour), theirs, "{:?}", span);
        }
        // SAFETY: the signature of `FindTimeSpanForHour`, whose other arguments nobody gives.
        let first = unsafe { game.function::<unsafe extern "win64" fn(f32, u64, i32) -> i32>(0x140d1e7c0)(hour, 0, -1) };
        prop_assert_eq!(spans.at(hour), usize::try_from(first).ok().map(|first| SPANS[first]));
    }
}
