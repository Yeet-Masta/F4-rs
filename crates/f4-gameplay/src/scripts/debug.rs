//! Functions of `Debug`, for whoever writes scripts: logs, messages, and switches for parts of the game.

mod logs;
mod travel;

use std::{sync::Arc, time::Duration};

use f4_core::name::Name;
use f4_forms::FormId;
use f4_script::{
    Call, Class, Handle, Natives, Object, Scripted, Waiting,
    native::Severity,
    profile::{Order, Watched},
};

pub use self::{
    logs::{Logging, Logs, WallTime},
    travel::{Goal, Travel},
};
use super::frame::Host;

/// `ScriptName Debug Native Hidden`
pub enum Debug {}

impl Class for Debug {
    const NAME: &'static str = "Debug";
}

/// `Scriptname Quest extends Form Native Hidden`
enum Quest {}

impl Class for Quest {
    const NAME: &'static str = "Quest";
}

/// `Scriptname ObjectReference extends Form Native Hidden`
enum ObjectReference {}

impl Class for ObjectReference {
    const NAME: &'static str = "ObjectReference";
}

/// What these functions need of the game, besides what the [frame](super::frame) does.
pub trait DebugHost: Host {
    /// Who travels for a script.
    fn travel(&mut self) -> &mut Travel;

    /// The time since any moment that stays the same, as the player's clock has it.
    fn now(&self) -> Duration;

    /// Begins to put the player somewhere. Returns whether there is such a place. A name of a cell is never refused.
    fn go_to(&mut self, goal: Goal<'_>) -> bool;

    /// Lets actors think, or stand where they are.
    fn enable_minds(&mut self, is_on: bool);

    /// Lets the player be stopped by what is in the way, or go through all of it.
    fn enable_collisions(&mut self, is_on: bool);

    /// Lets actors notice each other. If not, those near the player and the player also forget whom they have noticed.
    fn enable_detection(&mut self, is_on: bool);

    /// Shows menus, or nothing of them.
    fn enable_menus(&mut self, is_on: bool);

    /// Makes the player invulnerable.
    fn set_god_mode(&mut self, is_on: bool);

    /// Shows a box with a text and a button, above everything else.
    fn show_box(&mut self, text: &str);

    /// Shows a text in the corner.
    fn notify(&mut self, text: &str);

    /// Ends the program.
    fn quit(&mut self);

    /// The name of a quest in the editor, and what fills its aliases, if there is such a quest.
    fn aliases(&self, quest: FormId) -> Option<(String, Vec<Filled>)>;

    /// What a script has asked to be told, a line for each, as the original's log has them after a tab.
    fn registrations(&self, script: Scripted) -> Vec<String>;
}

/// What fills an alias of a quest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filled {
    /// The name of the alias.
    pub alias: String,
    /// Whether it is for a location, and not for references.
    pub is_location: bool,
    /// The name in the editor of what is in it, and its number. Of several references, it is the first.
    pub with: Option<(String, FormId)>,
}

impl Filled {
    fn text(&self) -> String {
        let kind = if self.is_location { "LOC" } else { "REF" };
        let with = match &self.with {
            Some((name, form)) => format!("'{name}' ({:08X})", form.0),
            None => "NONE".into(),
        };
        format!("{kind} '{}' -> {with}", self.alias)
    }
}

/// Adds the functions of this class.
pub fn add_to<E: DebugHost + 'static>(natives: &mut Natives<E>) {
    natives
        .class::<Debug>()
        .function("CenterOnCell", center_on_cell)
        .function("CenterOnCellAndWait", center_on_cell_and_wait)
        .function("PlayerMoveToAndWait", move_player_and_wait)
        .function("CloseUserLog", close_user_log)
        .function("DumpAliasData", dump_aliases)
        .function("DumpEventRegistrations", dump_registrations)
        .function("EnableAI", |_: &mut Call<'_>, game: &mut E, is_on: bool| game.enable_minds(is_on))
        .function("EnableCollisions", |_: &mut Call<'_>, game: &mut E, is_on: bool| game.enable_collisions(is_on))
        .function("EnableDetection", |_: &mut Call<'_>, game: &mut E, is_on: bool| game.enable_detection(is_on))
        .function("EnableMenus", |_: &mut Call<'_>, game: &mut E, is_on: bool| game.enable_menus(is_on))
        .function("GetConfigName", |_: &mut Call<'_>, _: &mut E| Arc::<str>::from(CONFIGURATION))
        .function("GetPlatformName", |_: &mut Call<'_>, _: &mut E| Arc::<str>::from(PLATFORM))
        .function("GetVersionNumber", |_: &mut Call<'_>, _: &mut E| Arc::<str>::from(VERSION))
        .function("MessageBox", |_: &mut Call<'_>, game: &mut E, text: Arc<str>| game.show_box(&text))
        .function("Notification", notify)
        .function("OpenUserLog", |_: &mut Call<'_>, game: &mut E, name: Arc<str>| {
            game.logs().open_user(Name::new(&name))
        })
        .function("QuitGame", |_: &mut Call<'_>, game: &mut E| game.quit())
        .function("SetGodMode", |_: &mut Call<'_>, game: &mut E, is_on: bool| game.set_god_mode(is_on))
        // In the released game, it does nothing.
        .function("ShowRefPosition", |_: &mut Call<'_>, _: &mut E, _: Option<Object<ObjectReference>>| ())
        .function("StartScriptProfiling", |call: &mut Call<'_>, _: &mut E, name: Arc<str>| {
            call.profile(Order::Begin(Watched::Class(Name::new(&name))));
        })
        .function("StartStackProfiling", |call: &mut Call<'_>, _: &mut E| {
            call.profile(Order::Begin(Watched::Stack(call.stack())));
        })
        .function("StartStackRootProfiling", |call: &mut Call<'_>, _: &mut E, name: Arc<str>, on: Option<Scripted>| {
            call.profile(Order::Begin(begun(&name, on)));
        })
        .function("StopScriptProfiling", |call: &mut Call<'_>, _: &mut E, name: Arc<str>| {
            call.profile(Order::End(Watched::Class(Name::new(&name))));
        })
        .function("StopStackProfiling", |call: &mut Call<'_>, _: &mut E| {
            call.profile(Order::End(Watched::Stack(call.stack())));
        })
        .function("StopStackRootProfiling", |call: &mut Call<'_>, _: &mut E, name: Arc<str>, on: Option<Scripted>| {
            call.profile(Order::End(begun(&name, on)));
        })
        .function("Trace", trace)
        .function("TraceFunction", trace_function)
        .function("TraceStack", trace_stack)
        .function("TraceUser", trace_user)
        .immediate(&[
            "CloseUserLog",
            "DumpAliasData",
            "DumpEventRegistrations",
            "GetConfigName",
            "GetPlatformName",
            "GetVersionNumber",
            "OpenUserLog",
            "StartScriptProfiling",
            "StartStackProfiling",
            "StartStackRootProfiling",
            "StopScriptProfiling",
            "StopStackProfiling",
            "StopStackRootProfiling",
            "Trace",
            "TraceFunction",
            "TraceStack",
            "TraceUser",
        ]);
}

/// What the original says about itself, with its quotation marks. Scripts may compare it.
const CONFIGURATION: &str = "\"Release Final\"";
const PLATFORM: &str = "Target File Unknown";
const VERSION: &str = "1.10.163.0";

/// `Function CenterOnCell(string asCellName) native global`
fn center_on_cell<E: DebugHost>(call: &mut Call<'_>, game: &mut E, name: Arc<str>) {
    if name.is_empty() {
        call.complain(Severity::Error, "Cannot center on a cell with no name");
    } else {
        game.go_to(Goal::Cell(&name));
    }
}

/// `float Function CenterOnCellAndWait(string asCellName) native global`. It gives how many seconds that took.
fn center_on_cell_and_wait<E: DebugHost>(call: &mut Call<'_>, game: &mut E, name: Arc<str>) -> Option<Waiting<f32>> {
    Some(travel::begin(call, game, Goal::Cell(&name)))
}

/// `float Function PlayerMoveToAndWait(string asDestRef) native global`, with the name of a reference in the editor.
fn move_player_and_wait<E: DebugHost>(call: &mut Call<'_>, game: &mut E, name: Arc<str>) -> Option<Waiting<f32>> {
    Some(travel::begin(call, game, Goal::Reference(&name)))
}

/// `Function CloseUserLog(string asLogName) native global`
fn close_user_log<E: DebugHost>(_: &mut Call<'_>, game: &mut E, name: Arc<str>) {
    game.logs().close_user(Name::new(&name));
}

/// `Function DumpAliasData(Quest akQuest) native global`, which writes into a log of its own.
fn dump_aliases<E: DebugHost>(call: &mut Call<'_>, game: &mut E, quest: Option<Object<Quest>>) {
    let form = quest.and_then(|quest| match quest.handle {
        Handle::Form(form) => Some(form),
        Handle::Alias { .. } | Handle::Item { .. } | Handle::Effect { .. } | Handle::InputLayer(_) => None,
    });
    let Some((form, (name, aliases))) = form.and_then(|form| Some((form, game.aliases(form)?))) else {
        call.complain(Severity::Error, "Cannot dump a None quest's aliases to the log");
        return;
    };
    game.logs().write_aliases(&format!("QUEST '{name}' ({:08X})", form.0));
    for alias in aliases {
        game.logs().write_aliases(&alias.text());
    }
}

/// `Function DumpEventRegistrations(ScriptObject akScript) native global`
fn dump_registrations<E: DebugHost>(call: &mut Call<'_>, game: &mut E, script: Option<Scripted>) {
    let Some(script) = script else {
        call.complain(Severity::Error, "Cannot dump a None script's event registrations to the log");
        return;
    };
    if script.handle.is_none() {
        return;
    }
    let on = game.describe(script.handle);
    call.say(format!("Event registrations for [{} <{on}>]:", script.class));
    for line in game.registrations(script) {
        call.say(line);
    }
}

/// `Function Notification(string asNotificationText) native global`
fn notify<E: DebugHost>(_: &mut Call<'_>, game: &mut E, text: Arc<str>) {
    if !text.is_empty() {
        game.notify(&text);
    }
}

/// Stacks that begin with a function of a class, on one thing or on any.
fn begun(class: &str, on: Option<Scripted>) -> Watched {
    Watched::Begun { class: Name::new(class), on: on.and_then(|script| script.handle) }
}

/// `Function Trace(string asTextToPrint, int aiSeverity = 0) native global`. The severity only has to be one that there
/// is: the log does not show it.
fn trace<E: DebugHost>(call: &mut Call<'_>, game: &mut E, text: Arc<str>, severity: u32) {
    if severity_of(call, game, severity).is_some() {
        call.say(&*text);
    }
}

/// `Function TraceFunction(string asTextToPrint, int aiSeverity = 0) native global`, which adds what called it.
fn trace_function<E: DebugHost>(call: &mut Call<'_>, game: &mut E, text: Arc<str>, severity: u32) {
    if severity_of(call, game, severity).is_some() {
        call.say_with_caller(&*text);
    }
}

/// `Function TraceStack(string asTextToPrint = "Tracing stack on request", int aiSeverity = 0) native global`
fn trace_stack<E: DebugHost>(call: &mut Call<'_>, game: &mut E, text: Arc<str>, severity: u32) {
    if let Some(severity) = severity_of(call, game, severity) {
        call.complain(severity, &*text);
    }
}

/// `bool Function TraceUser(string asUserLog, string asTextToPrint, int aiSeverity = 0) native global`. It gives whether
/// the log is open.
fn trace_user<E: DebugHost>(call: &mut Call<'_>, game: &mut E, log: Arc<str>, text: Arc<str>, severity: u32) -> bool {
    severity_of(call, game, severity).is_some() && game.logs().write_user(Name::new(&log), &text)
}

/// How bad a script says that something is, or nothing if it is not to be written.
fn severity_of(call: &mut Call<'_>, game: &mut impl DebugHost, number: u32) -> Option<Severity> {
    if !game.logs().has_traces() {
        return None;
    }
    let severity = match number {
        0 => Severity::Info,
        1 => Severity::Warning,
        2 => Severity::Error,
        _ => {
            call.complain(Severity::Error, format!("Trace error severity is out of range: {number}"));
            return None;
        }
    };
    Some(severity)
}
