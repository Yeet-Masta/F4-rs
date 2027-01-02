//! The made-up game that the port works on.

use std::{env, fs, path::PathBuf, process, time::Duration};

use f4_core::name::Name;
use f4_formats::script::Script;
use f4_forms::FormId;
use f4_gameplay::scripts::{
    debug::{DebugHost, Filled, Goal, Logging, Logs, Travel},
    frame::{Clocks, Host},
    later::{Done, Later, Line},
};
use f4_script::{Finished, Handle, NoScript, Request, Scripted, StackId, Surroundings, Value};

use super::{
    deeds::{Diary, OURS, Pawn},
    original::Files,
};

/// Something that a made-up function puts off.
#[derive(Clone, Debug, PartialEq)]
pub struct Chore {
    pub number: u32,
    /// How many milliseconds it takes each time.
    pub cost: i32,
    /// How often it has to be tried again.
    pub rounds: u32,
    /// Whether a script waits for it.
    pub has_waiter: bool,
    /// Where it puts another one off when it is done.
    pub adds: Option<Line>,
}

impl Chore {
    /// Does it once. Returns whether it is over.
    pub fn attempt(&mut self, diary: &mut Diary, stack: u32) -> bool {
        diary.act("Spend", stack, &format!("chore {}", self.number), self.cost);
        let is_over = self.rounds == 0;
        self.rounds = self.rounds.saturating_sub(1);
        is_over
    }

    /// The one that it puts off.
    pub fn child(&self) -> Self {
        Self { number: self.number + 10_000, rounds: 0, has_waiter: false, adds: None, ..*self }
    }

    /// What the script that waits for it gets.
    pub fn answer(&self) -> i32 {
        self.number as i32 * 3
    }
}

/// Which of the stacks that wait are due at a time. Nothing of the original is like this: its timers are replaced, too.
pub fn due(waiting: &[u32], clocks: &Clocks) -> Vec<u32> {
    let time = clocks.with_menus / 16 + clocks.played / 50 + clocks.calendar / 100;
    waiting.iter().copied().filter(|stack| (stack * 7 + time).is_multiple_of(9)).collect()
}

/// The game.
pub struct Kitchen {
    files: Files,
    requests: Vec<Request>,
    pub later: Later<Chore>,
    logs: Logs,
    folder: PathBuf,
    travel: Travel,
    pub finished: Vec<(u32, Value)>,
    /// What fills the aliases of the only quest.
    pub aliases: Vec<Filled>,
    pub switches: Switches,
}

/// What is not seen in a call of a function.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    pub has_menus: bool,
    pub has_detection: bool,
    pub is_over: bool,
}

/// The number of the only quest. Its lowest bits say of which classes it is.
pub const QUEST: u32 = 0x0100_0800;

impl Kitchen {
    pub fn new(files: Files, logging: Logging) -> Self {
        let folder = env::temp_dir().join(format!("f4-script-frame-{}", process::id()));
        _ = fs::remove_dir_all(&folder);
        Self {
            files,
            requests: Vec::new(),
            later: Later::default(),
            logs: Logs::new(logging, Some(folder.clone())),
            folder,
            travel: Travel::default(),
            finished: Vec::new(),
            aliases: Vec::new(),
            switches: Switches::default(),
        }
    }

    /// What a file of the log has by now, without its first line and without the times.
    pub fn log(&mut self, file: &str) -> String {
        const TIME: &str = "[00/00/0000 - 12:00:00AM] ";
        self.logs.flush();
        let text = self.file(file);
        let (_, entries) = text.split_once('\n').unwrap_or_default();
        entries.strip_prefix(TIME).unwrap_or(entries).replace(&format!("\n{TIME}"), "\n")
    }
}

impl Kitchen {
    /// A whole file of the log, as far as it is written.
    pub fn file(&self, file: &str) -> String {
        fs::read_to_string(self.folder.join("Logs/Script").join(file)).unwrap_or_default()
    }

    /// The names of the files in a folder of the log.
    pub fn files_in(&self, folder: &str) -> Vec<String> {
        let files = fs::read_dir(self.folder.join("Logs/Script").join(folder));
        files.into_iter().flatten().map(|file| file.unwrap().file_name().into_string().unwrap()).collect()
    }
}

impl Drop for Kitchen {
    fn drop(&mut self) {
        _ = fs::remove_dir_all(&self.folder);
    }
}

impl Surroundings for Kitchen {
    fn script(&mut self, class: Name) -> Result<Script, NoScript> {
        let file = self.files.get(&class.to_lowercase()).ok_or(NoScript::Missing)?;
        Ok(Script::read(file).unwrap())
    }

    fn describe(&self, handle: Option<Handle>) -> String {
        format!("{:08X}", handle.map_or(Handle::NONE, Handle::bits))
    }

    fn is_kind(&self, handle: Handle, class: Name) -> Option<bool> {
        if class == Name::new("Quest") {
            return Some(handle == Handle::Form(FormId(QUEST)));
        }
        (class == Name::new(<Pawn as f4_script::Class>::NAME)).then(|| handle.bits() & 1 == 1)
    }
}

impl Host for Kitchen {
    type Deed = Chore;

    fn requests(&mut self) -> &mut Vec<Request> {
        &mut self.requests
    }

    fn later(&mut self) -> &mut Later<Chore> {
        &mut self.later
    }

    fn logs(&mut self) -> &mut Logs {
        &mut self.logs
    }

    fn add_what_is_due(&mut self, clocks: &Clocks) {
        OURS.with_borrow_mut(|diary| {
            let stacks = due(&diary.waiting, clocks);
            diary.act("Spend", clocks.played, "timers", 1);
            diary.waiting.retain(|stack| !stacks.contains(stack));
            let result = Value::Integer(clocks.calendar as i32);
            let returns =
                stacks.into_iter().map(|stack| Request::Return { stack: StackId(stack), value: result.clone() });
            self.requests.extend(returns);
        });
    }

    fn carry_out(&mut self, StackId(stack): StackId, chore: &mut Chore) -> Done {
        if !OURS.with_borrow_mut(|diary| chore.attempt(diary, stack)) {
            return Done::NotYet;
        }
        if let Some(line) = chore.adds {
            self.later.put_off(line, StackId(stack), chore.child()).unwrap();
        }
        if chore.has_waiter { Done::Answer(Value::Integer(chore.answer())) } else { Done::Unnoticed }
    }

    fn finished(&mut self, Finished { ticket, value }: Finished) {
        self.finished.push((ticket.0, value));
    }
}

/// The time of the port.
pub fn now() -> Duration {
    Duration::from_millis(OURS.with_borrow_mut(Diary::look_at_clock))
}

/// Writes down what the game did, as the stand-ins for functions of the original do.
fn note(text: String) {
    OURS.with_borrow_mut(|diary| diary.events.push(text));
}

impl DebugHost for Kitchen {
    fn travel(&mut self) -> &mut Travel {
        &mut self.travel
    }

    fn now(&self) -> Duration {
        now()
    }

    fn go_to(&mut self, goal: Goal<'_>) -> bool {
        match goal {
            Goal::Cell(name) => note(format!("cell {name}")),
            Goal::Reference(_) => return false,
        }
        true
    }

    fn enable_minds(&mut self, is_on: bool) {
        note(format!("minds {is_on}"));
    }

    fn enable_collisions(&mut self, is_on: bool) {
        note(format!("collisions {is_on}"));
    }

    fn enable_detection(&mut self, is_on: bool) {
        self.switches.has_detection = is_on;
        if !is_on {
            note("forget all".into());
        }
    }

    fn enable_menus(&mut self, is_on: bool) {
        self.switches.has_menus = is_on;
    }

    fn set_god_mode(&mut self, is_on: bool) {
        note(format!("god {is_on}"));
    }

    fn show_box(&mut self, text: &str) {
        note(format!("box {text}"));
    }

    fn notify(&mut self, text: &str) {
        note(format!("notice {text}"));
    }

    fn quit(&mut self) {
        self.switches.is_over = true;
    }

    fn aliases(&self, quest: FormId) -> Option<(String, Vec<Filled>)> {
        (quest == FormId(QUEST)).then(|| ("MQ101".into(), self.aliases.clone()))
    }

    fn registrations(&self, _: Scripted) -> Vec<String> {
        vec!["\tone".into(), "\tanother".into()]
    }
}
