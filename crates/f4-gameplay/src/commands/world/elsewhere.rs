//! What is done by parts of the game that are above this crate.

use f4_core::name::Name;
use f4_forms::Link;
use f4_script::console::Call;
use f4_world::cells::Place;
use glam::Vec3;

use super::{DONE, Given, Running, places::place_of};

/// Something that a command wants from a part of the game that is above this crate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    /// The player comes into a cell, and stands where visitors do.
    Enter(Place),
    /// The player stands at this place, and looks where these angles say, in radians.
    Stand {
        /// The cell that it is in.
        place: Place,
        /// Where their feet are.
        position: Vec3,
        /// How they are turned around each axis.
        angle: Vec3,
    },
    /// Lets the player travel over the map, or not.
    AllowFastTravel(bool),
    /// So many hours go by at once, more than none.
    PassTime(i32),
    /// The radio of the Pip-Boy goes on or off.
    SwitchRadio(bool),
    /// The radio of the Pip-Boy is set to this frequency.
    TuneRadio(f32),
    /// The gamepad shakes.
    Rumble {
        /// How hard the heavy motor and the light one shake, from 0 to 1.
        strengths: [f32; 2],
        /// For how long.
        seconds: f32,
    },
    /// Everything outside is this wet, from 0 to 1, until the weather changes that.
    Wetness(f32),
    /// The rain is this strong, from 0 to 1, until the weather changes that.
    Rain(f32),
    /// The camera shakes.
    ShakeCamera {
        /// How hard, from 0 to 1.
        strength: f32,
        /// For how long. 0 stands for as long as usual.
        seconds: f32,
        /// What shakes it is here, or where the player is.
        from: Option<Vec3>,
    },
}

/// The parts of the game that are above this crate.
pub trait Elsewhere {
    /// Takes a wish to do it as soon as the line is done. Gives it back if nobody can do such things yet.
    fn take(&mut self, wish: Wish) -> Option<Wish>;
}

/// Asks for something, or says that it is not there yet.
pub(super) fn ask(game: &mut Running<'_>, call: &Call<'_>, wish: Wish) -> Option<f32> {
    let is_taken = game.world_parts.elsewhere.as_mut().is_some_and(|elsewhere| elsewhere.take(wish).is_none());
    if is_taken { DONE } else { game.not_there_yet(call) }
}

/// `CenterOnCell name`
pub fn go_to_cell(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let (name, forms) = (Given::to(call).text(0), &game.engine.forms);
    match forms.named(Name::new(name)).and_then(|id| forms.cells.get(id)).map(place_of) {
        Some(place) => ask(game, call, Wish::Enter(place)),
        None => {
            game.lines.push(format!("There is no cell '{name}'."));
            DONE
        }
    }
}

/// The square of a world with these numbers, of which only the lowest half counts.
fn square(given: Given<'_>, places: [usize; 2]) -> [i16; 2] {
    places.map(|place| given.whole(place, 0) as i16)
}

/// `CenterOnExterior east north`, in the world that the player is in, or the first one if they are in a room.
pub fn go_to_square(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let world = game.engine.cells.nearby().world();
    let Some(world) = world.or_else(|| game.engine.forms.worlds.iter().next().map(|world| Link::new(world.id))) else {
        game.lines.push("There is no world.".to_owned());
        return DONE;
    };
    ask(game, call, Wish::Enter(Place::Square(world, square(Given::to(call), [0, 1]))))
}

/// `CenterOnWorld world east north`
pub fn go_to_world(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let given = Given::to(call);
    let Some(world) = given.link(0) else { return DONE };
    ask(game, call, Wish::Enter(Place::Square(world, square(given, [1, 2]))))
}

/// `EnableFastTravel is_allowed`
pub fn allow_fast_travel(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    ask(game, call, Wish::AllowFastTravel(Given::to(call).whole(0, 0) != 0))
}

/// `PassTime hours`. Time does not go back.
pub fn pass_time(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let hours = Given::to(call).whole(0, 0);
    if hours > 0 { ask(game, call, Wish::PassTime(hours)) } else { DONE }
}

/// `PipboyRadio on`, `off` or a frequency
pub fn set_radio(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let typed = Given::to(call).text(0);
    let is_one_of = |words: [&str; 2]| words.iter().any(|word| word.eq_ignore_ascii_case(typed));
    let wish = if is_one_of(["enable", "on"]) {
        Wish::SwitchRadio(true)
    } else if is_one_of(["disable", "off"]) {
        Wish::SwitchRadio(false)
    } else {
        match frequency(typed) {
            Some(frequency) => Wish::TuneRadio(frequency),
            None => return DONE,
        }
    };
    ask(game, call, wish)
}

/// The frequency that somebody typed. Whole numbers below 0 become very large ones, as in the original, where no station
/// is.
fn frequency(typed: &str) -> Option<f32> {
    let number = number_at_start(typed) as f32;
    if number > 0.0 {
        return Some(number);
    }
    let whole = typed.split(['.', 'e', 'E']).next().map_or(0.0, number_at_start) as i32;
    (whole != 0).then_some(whole.cast_unsigned() as f32)
}

/// The number that a text begins with, or 0.
fn number_at_start(text: &str) -> f64 {
    let text = text.trim_ascii_start();
    let is_part = |letter: char| letter.is_ascii_digit() || "+-.eE".contains(letter);
    let end = text.find(|letter| !is_part(letter)).unwrap_or(text.len());
    (1..=end).rev().find_map(|end| text[..end].parse().ok()).unwrap_or_default()
}

/// `SetWetnessLevel wetness`
pub fn wet(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    ask(game, call, Wish::Wetness(Given::to(call).number(0, 0.0)))
}

/// `SetRainLevel strength`
pub fn rain(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    ask(game, call, Wish::Rain(Given::to(call).number(0, 0.0)))
}

/// `SetRumble heavy light seconds`
pub fn shake_gamepad(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let [heavy, light, seconds] = [0, 1, 2].map(|place| Given::to(call).number(place, 0.0));
    ask(game, call, Wish::Rumble { strengths: [heavy, light], seconds })
}

/// `CameraShake strength seconds`. It comes from what the command is about.
pub fn shake_camera(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let given = Given::to(call);
    let strength = given.number(0, 0.5);
    // What is no number counts as nothing.
    let strength = if strength >= 0.0 { strength.min(1.0) } else { 0.0 };
    let about = call.about.and_then(|id| game.engine.references.key(id));
    let from = about.and_then(|key| game.engine.references.get(key)).map(|thing| thing.position);
    ask(game, call, Wish::ShakeCamera { strength, seconds: given.number(1, 0.0), from })
}
