//! Commands that change things, places, weather and time.
//!
//! | Module | Commands |
//! |---|---|
//! | [`things`] | Where something is, how large it is, and whether it is there at all |
//! | [`locks`] | Locks |
//! | [`markers`] | What the map shows |
//! | [`places`] | Cells and locations |
//! | [`sky`] | Weather |
//! | [`game`] | Numbers, lists and globals |
//! | [`elsewhere`] | What is done by parts of the game that are above this crate |
//!
//! Some commands change what [`Engine`](crate::Engine) does not have yet. Whoever has it lends it in [`Parts`].

use f4_forms::{FormId, Link};
use f4_script::console::{Argument, Call};
use f4_world::{ReferenceKey, places::Places};

use super::Running;
use crate::{quests::Quests, scripts::form_list::AddedForms};

pub mod elsewhere;
mod game;
mod locks;
mod markers;
mod places;
mod sky;
mod things;

pub use elsewhere::{Elsewhere, Wish};

/// Parts of the running game that [`Engine`](crate::Engine) does not have. A command whose part is missing says that it
/// is not there yet.
#[derive(Default)]
pub struct Parts<'g> {
    /// What changes about locations.
    pub places: Option<&'g mut Places>,
    /// The quests, which hear of what happens.
    pub quests: Option<&'g mut Quests>,
    /// What scripts added to lists.
    pub lists: Option<&'g mut AddedForms>,
    /// What is above this crate.
    pub elsewhere: Option<&'g mut dyn Elsewhere>,
}

/// What a command gives back that has nothing to say. Most of them succeed even if there was nothing to do.
const DONE: Option<f32> = Some(0.0);

/// Carries out a command, and gives back the value that it has in an expression, or nothing if it fails.
pub fn carry_out(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    match &*call.command.name {
        "SetPos" => things::set_position(game, call),
        "ModPos" => things::move_along(game, call),
        "SetAngle" => things::set_angle(game, call),
        "ModAngle" => things::turn(game, call),
        "SetScale" => things::set_scale(game, call),
        "ModScale" => things::change_scale(game, call),
        "Enable" => things::enable(game, call),
        "Disable" => things::disable(game, call),
        "MarkForDelete" => things::delete(game, call),
        "MoveToMarker" => things::move_to(game, call),
        "SetLinkedRef" => things::link(game, call),
        "SetDestroyed" => things::set_destroyed(game, call),
        "SetIgnoreFriendlyHits" => things::ignore_friendly_hits(game, call),

        "Lock" => locks::lock(game, call),
        "UnLock" => locks::unlock(game, call),

        "AddToMap" => markers::show(game, call),
        "ShowAllMapMarkers" => markers::show_all(game, call),

        "SetCellPublicFlag" => places::set_public(game, call),
        "SetCellFullName" => places::rename(game, call),
        "ResetInterior" => places::reset(game, call),
        "SetLocationCleared" => places::set_cleared(game, call),
        "SetKeywordDataForLocation" => places::set_value(game, call),
        "LinkLocations" => places::link(game, call),

        "SetWeather" => sky::change_weather(game, call),
        "ForceWeather" => sky::set_weather(game, call),
        "ReleaseWeatherOverride" => sky::release_weather(game),
        "SetWetnessLevel" => elsewhere::wet(game, call),
        "SetRainLevel" => elsewhere::rain(game, call),

        "Sqrt" => game::square_root(call),
        "Log" => game::logarithm(call),
        "Abs" => game::size(call),
        "ModPCMiscStat" => game::change_statistic(game, call),
        "AddFormToFormList" => game::add_to_list(game, call),
        "RevertFormList" => game::revert_list(game, call),
        "SetINISetting" => game::change_setting(game, call),
        "CreateEvent" => game::tell_story(game, call),
        "ExitGame" => game::play_credits(game),

        "CenterOnCell" => elsewhere::go_to_cell(game, call),
        "CenterOnExterior" => elsewhere::go_to_square(game, call),
        "CenterOnWorld" => elsewhere::go_to_world(game, call),
        "EnableFastTravel" => elsewhere::allow_fast_travel(game, call),
        "PassTime" => elsewhere::pass_time(game, call),
        "PipboyRadio" => elsewhere::set_radio(game, call),
        "SetRumble" => elsewhere::shake_gamepad(game, call),
        "CameraShake" => elsewhere::shake_camera(game, call),

        // They read what was typed, and nothing else is left of them in the released game.
        "EnterTrigger"
        | "SavePCFace"
        | "SetAllReachable"
        | "SetBroadcastState"
        | "SetNoAvoidance"
        | "ShowLockpickMenu"
        | "ShowLockpickMenuDebug"
        | "StartMisterSandMan" => {
            game.lines.push(format!("{} does nothing in the released game.", call.command.name));
            DONE
        }
        // What they are for does not exist here.
        "PurgeCellBuffers" => has_no_meaning(game, "Cells that nobody needs are never kept here."),
        "SetAudioMultithreading" => has_no_meaning(game, "Sound always has a thread of its own here."),
        "CopySaves" => has_no_meaning(game, "Only consoles have another place for saves."),

        _ => game.not_there_yet(call),
    }
}

fn has_no_meaning(game: &mut Running<'_>, line: &str) -> Option<f32> {
    game.lines.push(line.to_owned());
    DONE
}

/// What was typed behind a command, by its place. Whatever is left out is what the command takes then.
#[derive(Clone, Copy)]
struct Given<'a>(&'a [Argument]);

impl<'a> Given<'a> {
    fn to(call: &Call<'a>) -> Self {
        Self(call.arguments)
    }

    fn whole(self, place: usize, otherwise: i32) -> i32 {
        match self.0.get(place) {
            Some(&Argument::Whole(number)) => number,
            _ => otherwise,
        }
    }

    fn number(self, place: usize, otherwise: f32) -> f32 {
        match self.0.get(place) {
            Some(&Argument::Number(number)) => number,
            _ => otherwise,
        }
    }

    fn text(self, place: usize) -> &'a str {
        match self.0.get(place) {
            Some(Argument::Text(text)) => text,
            _ => "",
        }
    }

    /// A form, whose type was compared with the parameter when the line was compiled. Somebody can type `0` for none.
    fn form(self, place: usize) -> Option<FormId> {
        match self.0.get(place) {
            Some(Argument::Form(found)) => Some(found.id),
            _ => None,
        }
    }

    fn link<T>(self, place: usize) -> Option<Link<T>> {
        self.form(place).map(Link::new)
    }
}

/// The place of the axis that a command begins with in the numbers of a vector. Without one, the console says so.
fn axis(game: &mut Running<'_>, call: &Call<'_>) -> Option<usize> {
    let found = match call.arguments.first() {
        Some(Argument::Axis(letter)) => "XYZ".find(*letter),
        _ => None,
    };
    if found.is_none() {
        game.lines.push(format!("{} needs an axis: X, Y or Z.", call.command.name));
    }
    found
}

/// What a command is about, if that is in the world now. Otherwise the console says so.
fn subject(game: &mut Running<'_>, call: &Call<'_>) -> Option<ReferenceKey> {
    let found = call.about.and_then(|id| game.engine.references.key(id));
    if found.is_none() {
        game.lines.push(format!("{} needs something that is in the world now.", call.command.name));
    }
    found
}
