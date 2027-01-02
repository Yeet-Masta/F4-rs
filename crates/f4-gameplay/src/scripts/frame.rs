//! When in a frame scripts run, and for how long.
//!
//! [`Scripts`] has the machine, the functions that it can call, and the clocks of scripts. The frame calls these, each in
//! its stage and in this order:
//!
//! | Stage of `f4_game` | While time goes on | While a menu stops it |
//! |---|---|---|
//! | `Begin` | [`Scripts::tick`] | the same |
//! | `Minds` | [`Scripts::update`] | the same |
//! | `Scripts` | [`Scripts::take_turns`] | [`Scripts::run`] |
//! | `Streaming` | [`Scripts::do_deeds`] | [`Scripts::do_few_deeds`], after the picture |
//! | `Surroundings` | [`Scripts::take_turns`] again | nothing |
//!
//! So each script gets two turns of 100 steps in an ordinary frame, however long they take. Only in a menu scripts go on
//! until `fExtraTaskletBudgetMS` is over. After the player has travelled, [`Scripts::catch_up`] does all of it many
//! times behind the loading screen.
//!
//! What scripts work on is the [`Host`], which is lent to all of these. Each `now` is a clock that never goes back. Its
//! start does not matter.

use std::{
    mem,
    time::{Duration, Instant},
};

use f4_core::{name::Name, settings::settings};
use f4_script::{Finished, Limits, Machine, Natives, Request, StackId, Surroundings, Time, profile::Profiler};

use super::{
    debug::Logs,
    later::{Done, Later, Line, PutOff},
};

settings! {
    /// How long scripts may run while nobody sees it.
    pub struct Loading {
        /// Milliseconds behind a loading screen, after the player has travelled.
        budget: f32 = Ini("fPostLoadUpdateTimeMS:Papyrus", 500.0),
    }
}

settings! {
    /// Whether scripts can be [measured](f4_script::profile).
    pub struct Profiling {
        /// Lets scripts and the console ask for it. Until they do, nothing is written.
        is_on: bool = Ini("bEnableProfiling:Papyrus", false),
    }
}

/// What scripts need of the game in a frame.
pub trait Host: Surroundings {
    /// What can be [put off](Later).
    type Deed;

    /// What the game asks of scripts.
    fn requests(&mut self) -> &mut Vec<Request>;

    /// What scripts asked for and the game has not done yet.
    fn later(&mut self) -> &mut Later<Self::Deed>;

    /// Where the log of scripts is written.
    fn logs(&mut self) -> &mut Logs;

    /// Adds to the [requests](Self::requests) what is due now: first timers and waits that are over, then who sees whom,
    /// and then distances between two things.
    fn add_what_is_due(&mut self, clocks: &Clocks);

    /// Does what was put off. `deed` can remember how far it is, if it takes more than one frame.
    fn carry_out(&mut self, stack: StackId, deed: &mut Self::Deed) -> Done;

    /// A function has ended that the game wanted to run.
    fn finished(&mut self, finished: Finished);
}

/// The clocks by which scripts wait, in thousandths of their unit. They begin at 0 when the program starts, and are not
/// saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clocks {
    /// Milliseconds that were played, without the time in menus.
    pub played: u32,
    /// Milliseconds that were played, with the time in menus.
    pub with_menus: u32,
    /// Thousandths of a day that have passed in the world.
    pub calendar: u32,
}

impl Clocks {
    /// Thousandths, as the original makes them: a number that does not fit loses its highest bits.
    fn thousandths(number: f32) -> u32 {
        /// Of numbers that are too high for 64 bits, the processor makes one whose lower half is 0.
        const TOO_HIGH: f32 = 9_223_372_036_854_775_808.0;

        let number = number * 1000.0;
        if number.abs() < TOO_HIGH { number as i64 as u32 } else { 0 }
    }
}

/// The scripts of the running game.
#[derive(Debug)]
pub struct Scripts<E> {
    /// What runs them.
    pub machine: Machine,
    /// The functions of the game that they can call.
    pub natives: Natives<E>,
    /// What time it is for them.
    clocks: Clocks,
    limits: Limits,
    loading: Duration,
    /// Whether nothing may change, as a game is being saved or loaded.
    is_frozen: bool,
}

impl<E: Host> Scripts<E> {
    /// The machine without any script. Times that make no sense are brought into their limits.
    pub fn new(limits: Limits, loading: &Loading, natives: Natives<E>) -> Self {
        let limits = Limits {
            update_budget: within(limits.update_budget, 10.0),
            script_budget: within(limits.script_budget, 10.0),
            ..limits
        };
        Self {
            machine: Machine::new(&limits),
            natives,
            clocks: Clocks::default(),
            loading: milliseconds(within(loading.budget, 10_000.0)),
            limits,
            is_frozen: false,
        }
    }

    /// Writes the first lines of the log, with the settings. This is for when the program starts.
    pub fn introduce(&self, engine: &mut E) {
        let Limits { update_budget, script_budget, smallest_page, largest_page, memory, depth } = self.limits;
        let loading = self.loading.as_secs_f32() * 1000.0;
        let [smallest_page, largest_page, memory, depth] =
            [smallest_page, largest_page, memory, depth].map(i32::cast_unsigned);
        let lines = [
            format!(
                "Update budget: {update_budget:.6}ms (Extra tasklet budget: {script_budget:.6}ms, \
                 Load screen budget: {loading:.6}ms)"
            ),
            format!("Memory page: {smallest_page} (min) {largest_page} (max) {memory} (max total)"),
            format!("Maximum stack depth: {depth}"),
            "This is a script log only and does not contain information on any other part of the game, \
             including crashes."
                .into(),
        ];
        for line in lines {
            engine.logs().write(&line);
        }
    }

    /// Lets scripts be [measured](f4_script::profile) from now on, if `bEnableProfiling` is on. This is for when the program starts.
    pub fn allow_profiling(&mut self, profiling: &Profiling) {
        let start = Instant::now();
        self.machine.set_profiler(profiling.is_on.then(|| Profiler::new(move || start.elapsed())));
    }

    /// What time it is for scripts.
    pub fn clocks(&self) -> &Clocks {
        &self.clocks
    }

    /// Lets the clocks go on by the `seconds` of a frame, which are fewer in slow motion. `days` is how many days have
    /// passed in the world.
    pub fn tick(&mut self, seconds: f32, is_in_menu: bool, days: f32) {
        if !self.is_frozen {
            let passed = Clocks::thousandths(if seconds > 0.0 { seconds } else { 0.0 });
            self.clocks.with_menus = self.clocks.with_menus.wrapping_add(passed);
            if !is_in_menu {
                self.clocks.played = self.clocks.played.wrapping_add(passed);
            }
        }
        self.clocks.calendar = Clocks::thousandths(days);
    }

    /// Tells scripts what has happened and what they have waited for. Then it calls the functions of the game that they
    /// wanted, and ends their own.
    pub fn update(&mut self, engine: &mut E, now: &mut dyn FnMut() -> Duration) {
        self.update_within(engine, self.limits.update_budget, now);
    }

    /// As [`update`](Self::update), of which the original uses 90 % of this many milliseconds.
    fn update_within(&mut self, engine: &mut E, budget: f32, now: &mut dyn FnMut() -> Duration) {
        if self.is_frozen {
            return;
        }
        let start = now();
        engine.add_what_is_due(&self.clocks);
        self.take_requests(engine);
        let limits = Limits { update_budget: budget, ..self.limits };
        let left = limits.for_update(now().saturating_sub(start));
        self.machine.update(&self.natives, engine, Time::new(left, now));
        self.machine.watch_crowd(engine, Duration::from_millis(self.clocks.with_menus.into()));
        self.settle(engine);
    }

    /// Lets each script that can go on do 100 steps.
    pub fn take_turns(&mut self, engine: &mut E) {
        // No time is left as soon as somebody looks at this clock a second time, which is after all had their turn.
        let mut looks = 0;
        let mut clock = || {
            looks += 1;
            Duration::from_nanos(looks)
        };
        self.run_for(engine, Duration::ZERO, &mut clock);
    }

    /// Lets scripts run until all of them wait, or until `fExtraTaskletBudgetMS` is over.
    pub fn run(&mut self, engine: &mut E, now: &mut dyn FnMut() -> Duration) {
        self.run_for(engine, self.limits.for_scripts(), now);
    }

    fn run_for(&mut self, engine: &mut E, budget: Duration, now: &mut dyn FnMut() -> Duration) {
        if self.is_frozen {
            return;
        }
        self.machine.run_scripts(&self.natives, engine, Time::new(budget, now));
        self.settle(engine);
    }

    /// Does what scripts have asked for in the last frame.
    pub fn do_deeds(&mut self, engine: &mut E, now: &mut dyn FnMut() -> Duration) {
        /// In milliseconds. No setting changes this.
        const CHANGES: f32 = 0.5;

        self.take_requests(engine);
        self.do_line(engine, Line::Casts, self.few(), now);
        self.do_line(engine, Line::Changes, milliseconds(CHANGES), now);
    }

    /// As [`do_deeds`](Self::do_deeds), while a menu stops the game. It has less time, and nobody casts a spell.
    pub fn do_few_deeds(&mut self, engine: &mut E, now: &mut dyn FnMut() -> Duration) {
        self.take_requests(engine);
        self.do_line(engine, Line::Changes, self.few(), now);
    }

    /// How long deeds may take if nothing else says it.
    fn few(&self) -> Duration {
        milliseconds(self.limits.update_budget * DEEDS_SHARE)
    }

    /// Does deeds until the time is over. One is always done.
    fn do_line(&mut self, engine: &mut E, line: Line, budget: Duration, now: &mut dyn FnMut() -> Duration) {
        // This happens also if everything stands still, as in the original. It decides what comes first afterwards.
        engine.later().begin(line);
        if self.is_frozen {
            return;
        }
        let start = now();
        while let Some(PutOff { stack, mut deed }) = engine.later().pop(line) {
            match engine.carry_out(stack, &mut deed) {
                Done::NotYet => engine.later().put_back(line, PutOff { stack, deed }),
                Done::Answer(value) => self.machine.resume(&self.natives, engine, stack, value),
                Done::Unnoticed => {}
            }
            if now().saturating_sub(start) > budget {
                break;
            }
        }
        self.settle(engine);
    }

    /// Lets scripts do for half a second what they could not do while the player travelled. This is for when they have
    /// arrived, behind a loading screen. Without one, nothing of it happens.
    ///
    /// `days` is how many days have passed in the world.
    pub fn catch_up(&mut self, engine: &mut E, days: f32, now: &mut dyn FnMut() -> Duration) {
        self.clocks.calendar = Clocks::thousandths(days);
        let start = now();
        while now().saturating_sub(start) <= self.loading {
            let left = self.loading.saturating_sub(now().saturating_sub(start));
            let for_deeds = if left.is_zero() { self.few() } else { left.mul_f32(DEEDS_SHARE) };
            let for_update = if left.is_zero() { self.limits.update_budget } else { left.as_secs_f32() * 1000.0 };
            self.update_within(engine, for_update, now);
            self.do_line(engine, Line::Casts, for_deeds, now);
            self.do_line(engine, Line::Changes, for_deeds, now);
            self.run_for(engine, Duration::ZERO, now);
        }
    }

    /// Lets everything stand still while a game is saved or loaded. Scripts do nothing, and their time does not go on.
    pub fn freeze(&mut self) {
        self.is_frozen = true;
    }

    /// Lets everything go on after [`freeze`](Self::freeze).
    pub fn thaw(&mut self) {
        self.is_frozen = false;
    }

    /// Whether everything stands still.
    pub fn is_frozen(&self) -> bool {
        self.is_frozen
    }

    /// Forgets everything that runs or waits, before another game begins or is loaded: all objects, stacks, deeds and
    /// requests, and the logs of users. The clocks go on.
    ///
    /// Whoever has timers and registrations of scripts has to forget them too.
    pub fn begin_anew(&mut self, engine: &mut E) {
        self.write_log(engine);
        engine.logs().write("Reverting game...");
        let profiler = self.machine.end_profiling();
        self.machine = Machine::new(&self.limits);
        self.machine.set_profiler(profiler);
        self.write_log(engine);
        engine.requests().clear();
        engine.later().clear();
        engine.logs().close_users();
    }

    /// Hands over what the game asks of scripts, also what it asks for meanwhile.
    fn take_requests(&mut self, engine: &mut E) {
        if self.is_frozen {
            return;
        }
        loop {
            let requests = mem::take(engine.requests());
            if requests.is_empty() {
                break;
            }
            for request in requests {
                self.machine.take(&self.natives, engine, request);
            }
        }
    }

    /// Hands over what ended, and writes the log. Functions of the game may have asked scripts for something meanwhile, or
    /// ended a wait at once. The machine gets that now, so that those who waited still have their next turn in this frame.
    fn settle(&mut self, engine: &mut E) {
        self.take_requests(engine);
        for finished in self.machine.take_finished() {
            engine.finished(finished);
        }
        self.write_log(engine);
    }

    /// Writes into the log what the machine had to say since the last time.
    fn write_log(&mut self, engine: &mut E) {
        for report in self.machine.take_log() {
            let text = report.text(|handle| engine.describe(handle));
            engine.logs().write(&text);
        }
        if let Some(profiler) = self.machine.profiler() {
            for entry in profiler.take_entries(|handle| engine.describe(handle)) {
                engine.logs().write_profile(entry);
            }
        }
    }
}

/// Where the compiled script of a class is among the game's files. [`Surroundings::script`] needs that. Classes of mods are
/// often in folders, as `MyMod:Quests:Start`.
pub fn file_of(class: Name) -> String {
    format!("Scripts\\{}.pex", class.replace(':', "\\"))
}

/// The part of the time of an update that deeds get.
const DEEDS_SHARE: f32 = 0.05;

/// Brings a number of milliseconds from a file into its limits. What is no number becomes the lowest one.
fn within(number: f32, most: f32) -> f32 {
    const LEAST: f32 = 0.1;
    number.max(LEAST).min(most)
}

fn milliseconds(number: f32) -> Duration {
    Duration::try_from_secs_f32(number / 1000.0).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use f4_core::name::Name;
    use f4_formats::script::Script;
    use f4_script::{Finished, Handle, Limits, Natives, NoScript, Request, StackId, Surroundings, Value};

    use super::{Clocks, Host, Loading, Scripts};
    use crate::scripts::{
        debug::Logs,
        later::{Done, Later, Line},
    };

    /// A game without scripts. Its deeds are the milliseconds that they take.
    #[derive(Default)]
    struct Game {
        requests: Vec<Request>,
        later: Later<u64>,
        logs: Logs,
        now: u64,
        done: Vec<u64>,
    }

    impl Surroundings for Game {
        fn script(&mut self, _: Name) -> Result<Script, NoScript> {
            Err(NoScript::Missing)
        }

        fn describe(&self, _: Option<Handle>) -> String {
            String::new()
        }

        fn is_kind(&self, _: Handle, _: Name) -> Option<bool> {
            None
        }
    }

    impl Host for Game {
        type Deed = u64;

        fn requests(&mut self) -> &mut Vec<Request> {
            &mut self.requests
        }

        fn later(&mut self) -> &mut Later<u64> {
            &mut self.later
        }

        fn logs(&mut self) -> &mut Logs {
            &mut self.logs
        }

        fn add_what_is_due(&mut self, clocks: &Clocks) {
            self.now += u64::from(clocks.played);
        }

        fn carry_out(&mut self, _: StackId, deed: &mut u64) -> Done {
            self.done.push(*deed);
            Done::Unnoticed
        }

        fn finished(&mut self, _: Finished) {}
    }

    fn scripts(update_budget: f32) -> Scripts<Game> {
        let limits = Limits { update_budget, script_budget: f32::NAN, ..Limits::default() };
        Scripts::new(limits, &Loading { budget: 1e9 }, Natives::default())
    }

    #[test]
    fn times_are_kept_within_limits() {
        let budgets = [0.0, 1.2, 99.0].map(|budget| scripts(budget).limits.update_budget.to_bits());
        assert_eq!(budgets, [0.1_f32, 1.2, 10.0].map(f32::to_bits));
        let scripts = scripts(1.2);
        assert_eq!(scripts.limits.script_budget.to_bits(), 0.1_f32.to_bits());
        assert_eq!(scripts.loading, Duration::from_secs(10));
    }

    #[test]
    fn a_menu_stops_only_one_clock() {
        let mut scripts = scripts(1.2);
        for (seconds, is_in_menu) in [(0.25, false), (0.5, true), (-3.0, false)] {
            scripts.tick(seconds, is_in_menu, 1.5);
        }
        assert_eq!(*scripts.clocks(), Clocks { played: 250, with_menus: 750, calendar: 1500 });
        scripts.freeze();
        scripts.tick(1.0, false, 2.0);
        assert_eq!(*scripts.clocks(), Clocks { played: 250, with_menus: 750, calendar: 2000 });
    }

    #[test]
    fn deeds_wait_for_the_next_frame_and_casts_for_the_end_of_menus() {
        let (mut scripts, mut game) = (scripts(1.2), Game::default());
        let mut now = || Duration::ZERO;
        for (line, deed) in [(Line::Changes, 1), (Line::Casts, 2)] {
            game.later.put_off(line, StackId(0), deed).unwrap();
        }
        scripts.freeze();
        scripts.do_few_deeds(&mut game, &mut now);
        assert!(game.done.is_empty());
        scripts.thaw();
        game.later.put_off(Line::Changes, StackId(0), 3).unwrap();
        // What was there when everything stood still had its turn, and waits for the next one.
        scripts.do_few_deeds(&mut game, &mut now);
        assert_eq!(game.done, [3]);
        scripts.do_deeds(&mut game, &mut now);
        assert_eq!(game.done, [3, 2, 1]);
    }

    #[test]
    fn one_deed_is_done_however_long_it_takes() {
        let (mut scripts, mut game) = (scripts(1.2), Game::default());
        (0..5).for_each(|deed| game.later.put_off(Line::Changes, StackId(0), deed).unwrap());
        // A quarter of a millisecond passes each time that somebody looks at this clock. Changes get half of one, and the
        // time is only over when more than that is gone.
        let mut looks = 0;
        let mut now = || {
            looks += 1;
            Duration::from_micros(250 * looks)
        };
        scripts.do_deeds(&mut game, &mut now);
        assert_eq!(game.done, [0, 1, 2]);
        scripts.do_few_deeds(&mut game, &mut now);
        assert_eq!(game.done, [0, 1, 2], "what is left over waits until the other queue had its turn");
        scripts.do_few_deeds(&mut game, &mut now);
        assert_eq!(game.done, [0, 1, 2, 3]);
    }

    #[test]
    fn nothing_is_left_of_the_last_game() {
        let (mut scripts, mut game) = (scripts(1.2), Game::default());
        scripts.tick(1.0, false, 0.0);
        game.later.put_off(Line::Casts, StackId(0), 1).unwrap();
        game.requests.push(Request::Return { stack: StackId(3), value: Value::None });
        assert!(game.logs.open_user(Name::new("Mine")));
        scripts.begin_anew(&mut game);
        assert_eq!((game.later, game.requests), (Later::default(), vec![]));
        assert_eq!(game.logs.users().count(), 0);
        assert_eq!(scripts.clocks().played, 1000);
    }
}
