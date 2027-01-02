//! Functions of `Utility`: waiting, random numbers, the time, and settings.

use std::sync::Arc;

use f4_core::{name::Name, random::Random};
use f4_script::{Call, Natives, Request, Run, Value, Waiting, native::Severity};
use f4_world::calendar::{Calendar, DAY};

use super::{Basics, classes::Utility};

/// What the functions need of the running game.
pub trait Services: Basics {
    /// The time of the game.
    fn calendar(&self) -> &Calendar;

    /// Milliseconds since the program started.
    fn milliseconds(&self) -> u64;

    /// Whether a menu is open that stops the game.
    fn is_in_menu_mode(&self) -> bool;

    /// The dice of the game.
    fn random(&mut self) -> &mut Random;

    /// Lets a script go on after a time. Without a time to wait, it goes on at once.
    fn wait(&mut self, waiting: Waiting<()>, time: Pause);

    /// Runs a function, and then lets a script go on with what it gives.
    fn run_for(&mut self, run: Run, waiting: Waiting<Value>);

    /// The name of a setting from the files of the player, as the program spells it. Case does not matter in the one that
    /// is asked for, which ends in a colon and the section.
    fn setting(&self, name: &str) -> Option<String>;

    /// Changes such a setting for as long as the program runs, and tells whoever needs to know. The value has the type of
    /// the setting. As in the original, nobody is told of texts.
    fn change_setting(&mut self, name: &str, value: Setting);
}

/// How long a script waits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pause {
    /// Seconds, without those in menus.
    Seconds(f32),
    /// Seconds, with those in menus.
    SecondsWithMenus(f32),
    /// Hours of the game.
    Hours(f32),
}

/// The value of a setting.
#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    /// Yes or no.
    Bool(bool),
    /// A whole number.
    Integer(i32),
    /// Any number.
    Number(f32),
    /// Text.
    Text(Arc<str>),
}

impl Setting {
    /// The letters with which the names of such settings begin, and what the log calls them.
    fn kind(&self) -> (&'static [char], &'static str) {
        match self {
            Self::Bool(_) => (&['b'], "a boolean"),
            Self::Integer(_) => (&['i'], "an int"),
            Self::Number(_) => (&['f'], "a float"),
            Self::Text(_) => (&['s', 'S'], "a string"),
        }
    }
}

/// Adds the functions of this class.
pub fn add_to<W: Services>(natives: &mut Natives<W>) {
    natives
        .class::<Utility>()
        .function("CallGlobalFunction", call_global_function)
        .function("CallGlobalFunctionNoWait", call_global_function_no_wait)
        .function("GameTimeToString", time_as_text)
        .function("GetCurrentGameTime", |_: &mut Call<'_>, world: &mut W| world.calendar().days_passed)
        .function("GetCurrentRealTime", seconds)
        .function("GetCurrentStackID", |call: &mut Call<'_>, _: &mut W| call.stack().0)
        .function("IsInMenuMode", |_: &mut Call<'_>, world: &mut W| world.is_in_menu_mode())
        .function("RandomFloat", random_number)
        .function("RandomInt", random_integer)
        .function("SetINIBool", |call: &mut Call<'_>, world: &mut W, name: Arc<str>, value: bool| {
            set(call, world, &name, Setting::Bool(value));
        })
        .function("SetINIFloat", |call: &mut Call<'_>, world: &mut W, name: Arc<str>, value: f32| {
            set(call, world, &name, Setting::Number(value));
        })
        .function("SetINIInt", |call: &mut Call<'_>, world: &mut W, name: Arc<str>, value: i32| {
            set(call, world, &name, Setting::Integer(value));
        })
        .function("SetINIString", |call: &mut Call<'_>, world: &mut W, name: Arc<str>, value: Arc<str>| {
            set(call, world, &name, Setting::Text(value));
        })
        .function("Wait", |call: &mut Call<'_>, world: &mut W, time: f32| wait(call, world, Pause::Seconds(time)))
        .function("WaitGameTime", |call: &mut Call<'_>, world: &mut W, time: f32| wait(call, world, Pause::Hours(time)))
        .function("WaitMenuMode", |call: &mut Call<'_>, world: &mut W, time: f32| {
            wait(call, world, Pause::SecondsWithMenus(time))
        })
        .immediate(&["CallGlobalFunction", "CallGlobalFunctionNoWait"]);
    add_tests_of_the_makers(natives);
}

/// Adds functions with which the makers of the game tested it. In the released game, they only say that they do nothing.
fn add_tests_of_the_makers<W: Services>(natives: &mut Natives<W>) {
    natives
        .class::<Utility>()
        // As in the original, nobody ever lets the script go on.
        .function("CaptureFrameRate", |call: &mut Call<'_>, _: &mut W, _: u32| {
            without_tests::<()>(call, "CaptureFrameRate");
            Some(call.waiting::<Arc<str>>())
        })
        .function("EndFrameRateCapture", |call: &mut Call<'_>, _: &mut W| {
            without_tests::<()>(call, "EndFrameRateCapture");
        })
        .function(
            "EnterTestData",
            |call: &mut Call<'_>, _: &mut W, _: Arc<str>, _: Arc<str>, _: Arc<str>, _: Arc<str>, _: Arc<str>| {
                refuse::<()>(call, "EnterTestData not supported on Win32, non-betaversion, or non-profile builds.");
            },
        )
        .function("GetAverageFrameRate", |call: &mut Call<'_>, _: &mut W| -> f32 {
            without_tests(call, "GetAverageFrameRate")
        })
        .function("GetBudgetCount", |call: &mut Call<'_>, _: &mut W| -> i32 { without_memory(call, "GetBudgetCount") })
        .function("GetBudgetLimit", |call: &mut Call<'_>, _: &mut W, _: u32| -> Arc<str> {
            without_memory(call, "GetBudgetLimit")
        })
        .function("GetBudgetName", |call: &mut Call<'_>, _: &mut W, _: u32| -> Arc<str> {
            without_memory(call, "GetBudgetName")
        })
        .function("GetCurrentBudget", |call: &mut Call<'_>, _: &mut W, _: u32| -> Arc<str> {
            without_memory(call, "GetCurrentBudget")
        })
        .function("GetCurrentMemory", |call: &mut Call<'_>, _: &mut W| -> Arc<str> {
            without_memory(call, "GetCurrentMemory")
        })
        .function("GetMaxFrameRate", |call: &mut Call<'_>, _: &mut W| -> f32 { without_tests(call, "GetMaxFrameRate") })
        .function("GetMinFrameRate", |call: &mut Call<'_>, _: &mut W| -> f32 { without_tests(call, "GetMinFrameRate") })
        .function("OverBudget", |call: &mut Call<'_>, _: &mut W, _: u32| -> bool { without_memory(call, "OverBudget") })
        .function("PostStartUpTimes", |call: &mut Call<'_>, _: &mut W| without_tests::<()>(call, "PostStartUpTimes"))
        .function("StartFrameRateCapture", |call: &mut Call<'_>, _: &mut W| {
            without_tests::<()>(call, "StartFrameRateCapture");
        });
}

/// The answer of a function that is only there in versions of the game for its makers.
fn without_tests<T: Default>(call: &mut Call<'_>, function: &str) -> T {
    refuse(call, &format!("{function} not supported on non-betaversion builds."))
}

/// The answer of a function that is about how much memory the game uses.
fn without_memory<T: Default>(call: &mut Call<'_>, function: &str) -> T {
    refuse(call, &format!("{function} not supported when memory tracking is disabled."))
}

fn refuse<T: Default>(call: &mut Call<'_>, text: &str) -> T {
    call.complain(Severity::Error, text);
    T::default()
}

/// `Function Wait(float afSeconds) global native`, `Function WaitMenuMode(float afSeconds) global native` and `Function
/// WaitGameTime(float afHours) global native`
fn wait<W: Services>(call: &mut Call<'_>, world: &mut W, time: Pause) -> Option<Waiting<()>> {
    let waiting = call.waiting();
    world.wait(waiting, time);
    Some(waiting)
}

/// `int Function RandomInt(int aiMin = 0, int aiMax = 100) global native`. Both limits can come out.
fn random_integer<W: Services>(_: &mut Call<'_>, world: &mut W, a: i32, b: i32) -> i32 {
    world.random().integer_between(a.min(b), a.max(b).wrapping_add(1))
}

/// `float Function RandomFloat(float afMin = 0.0, float afMax = 1.0) global native`
fn random_number<W: Services>(_: &mut Call<'_>, world: &mut W, a: f32, b: f32) -> f32 {
    let (least, most) = if a > b { (b, a) } else { (a, b) };
    world.random().between(least, most)
}

/// `float Function GetCurrentRealTime() global native`: seconds since the program started.
fn seconds<W: Services>(_: &mut Call<'_>, world: &mut W) -> f32 {
    world.milliseconds() as f32 * 0.001
}

/// `string Function GameTimeToString(float afGameTime) global native`: a number of days of the game as a date, such as
/// `10/22/0287 09:30`. As in the original, days count from 0, and months from 1.
fn time_as_text<W: Services>(_: &mut Call<'_>, world: &mut W, days: f32) -> Arc<str> {
    const MINUTES: f32 = 60.0;
    let date = world.calendar().date_after(days);
    let (day, month) = date.day_and_month();
    let hours = days % 1.0 * DAY;
    // The original shows them without a sign, so that -1 becomes a very high number.
    let [hour, minute] = [hours, hours % 1.0 * MINUTES].map(|time| time.floor() as i32 as u32);
    format!("{month:02}/{:02}/{:04} {hour:02}:{minute:02}", day - 1, date.year).into()
}

fn global(script: &str, function: &str, arguments: Vec<Value>) -> Run {
    Run { target: None, class: Name::new(script), function: Name::new(function), arguments, ticket: None }
}

/// `Var Function CallGlobalFunction(string asScriptName, string asFuncName, Var[] aParams) global native`
fn call_global_function<W: Services>(
    call: &mut Call<'_>,
    world: &mut W,
    script: Arc<str>,
    function: Arc<str>,
    arguments: Vec<Value>,
) -> Option<Waiting<Value>> {
    let waiting = call.waiting();
    world.run_for(global(&script, &function, arguments), waiting);
    Some(waiting)
}

/// `Function CallGlobalFunctionNoWait(string asScriptName, string asFuncName, Var[] aParams) global native`
fn call_global_function_no_wait<W: Services>(
    _: &mut Call<'_>,
    world: &mut W,
    script: Arc<str>,
    function: Arc<str>,
    arguments: Vec<Value>,
) {
    world.requests().push(Request::Run(global(&script, &function, arguments)));
}

/// `Function SetINIBool(string ini, bool value) global native`, and the same for other types.
fn set(call: &mut Call<'_>, world: &mut impl Services, name: &str, value: Setting) {
    let Some(known) = world.setting(name) else {
        return refuse(call, &format!("INI setting \"{name}\" does not exist"));
    };
    let (letters, kind) = value.kind();
    if known.starts_with(letters) {
        world.change_setting(&known, value);
    } else {
        refuse::<()>(call, &format!("INI setting \"{name}\" is not {kind}"));
    }
}
