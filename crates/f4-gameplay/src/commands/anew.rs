//! Commands that are empty in the released game.
//!
//! The original has a name, parameters and often a help text for each, but its code only says that it is done. What they do
//! here follows from that help, as there is nothing else to compare with.
//!
//! - Some print something or change the world at once. They are in this file, in [`places`] and in `overlays`.
//! - Most switch something on that stays until it is switched off. That is kept in [`Tools`], a field of
//!   [`Engine`]. Whoever draws asks it in each frame: [`picture`] gives lines and triangles, and [`panels`]
//!   gives text. What these show and [`Engine`] does not have comes through [`Sights`].
//! - The others say in a line why they do nothing: see [`Fate`].
//!
//! Whoever runs the frame calls [`Tools::watch`] in each, so that there are times and doors to show.

mod fate;
mod overlays;
mod panels;
mod pictures;
mod places;
mod sights;
#[cfg(test)]
mod tests;
mod tools;

use std::mem;

use f4_ai::conditions::{ParameterKind, Signature};
use f4_core::name::Name;
use f4_formats::plugin::Tag;
use f4_forms::{FormId, Forms, Link, person::Person};
use f4_script::console::{Argument, Call, World as _};
use f4_world::{ActorKey, Reference, ReferenceKey, cells::Place};

pub use self::{
    fate::Fate,
    panels::{Panel, panels},
    pictures::{Picture, picture},
    sights::{Node, Sights, Solid, Way},
    tools::{Custom, PanelKind, PanelPlace, PictureKind, ShownNodes, Times, Tools, WarningKind},
};
use super::Running;
use crate::{
    Engine,
    scripts::message::{MOST_NUMBERS, with_numbers},
};

/// Carries out a command, and gives back the value that it has in an expression, or nothing if it fails.
pub fn carry_out(game: &mut Running<'_>, call: &Call<'_>) -> Option<f32> {
    let name = &call.command.name;
    match Fate::of(name) {
        Some(Fate::Waits(part)) => {
            game.lines.push(format!("{name} is not there yet: it waits for {part}."));
            return None;
        }
        Some(Fate::HasNoMeaning(reason)) => {
            game.lines.push(format!("{name} does nothing here: {reason}"));
            return Some(0.0);
        }
        None => {}
    }
    if let Some(missing) = call.command.parameters.get(call.arguments.len()).filter(|missing| !missing.is_optional) {
        game.lines.push(format!("{name} needs something else for {}.", missing.name));
        return None;
    }
    let typed = Typed { call, about: call.about.and_then(|id| game.engine.references.key(id)) };
    if call.command.needs_reference && typed.about.is_none() {
        game.lines.push(format!("{name} is only about what is in the world now."));
        return None;
    }
    switch_picture(game, typed)
        .or_else(|| overlays::carry_out(game, typed))
        .or_else(|| places::carry_out(game, typed))
        .or_else(|| tell(game, typed))
        .unwrap_or_else(|| game.not_there_yet(call))
}

/// What came of a command that one of the files knows: its value, or nothing if it failed.
type Outcome = Option<f32>;
const DONE: Outcome = Some(0.0);

/// A command whose reference was looked up.
#[derive(Clone, Copy)]
struct Typed<'a> {
    call: &'a Call<'a>,
    /// What is selected, or stands before the point.
    about: Option<ReferenceKey>,
}

impl<'a> Typed<'a> {
    fn name(self) -> &'a str {
        &self.call.command.name
    }

    fn text(self, place: usize) -> Option<&'a str> {
        match self.call.arguments.get(place)? {
            Argument::Text(text) => Some(text),
            _ => None,
        }
    }

    fn whole(self, place: usize) -> Option<i32> {
        match self.call.arguments.get(place)? {
            Argument::Whole(number) => Some(*number),
            _ => None,
        }
    }

    fn number(self, place: usize) -> Option<f32> {
        match self.call.arguments.get(place)? {
            Argument::Number(number) => Some(*number),
            _ => None,
        }
    }

    fn link<T>(self, place: usize) -> Option<Link<T>> {
        match self.call.arguments.get(place)? {
            Argument::Form(form) => Some(Link::new(form.id)),
            _ => None,
        }
    }

    /// The number of what it is about, for what is kept about a single thing.
    fn id(self, engine: &Engine) -> Option<FormId> {
        engine.references.get(self.about?).map(Reference::id)
    }
}

/// Commands that switch a picture.
fn switch_picture(game: &mut Running<'_>, typed: Typed<'_>) -> Option<Outcome> {
    let kind = match typed.name() {
        "ToggleSafeZone" => PictureKind::SafeZone,
        "ToggleCollisionGeometry" => PictureKind::Collision,
        "ToggleMaterialGeometry" => PictureKind::Materials,
        "ToggleStairsGeometry" => PictureKind::Stairs,
        "ToggleHiResHeightfieldGeometry" => PictureKind::Ground,
        "TogglePrimitives" => PictureKind::Primitives,
        "ToggleMarkers" => PictureKind::Markers,
        "ToggleNavmeshInfo" => PictureKind::MeshInfo,
        "ToggleNavMesh" => {
            let marks_doors = typed.whole(0).is_some_and(|number| number != 0);
            let is_other = mem::replace(&mut game.engine.tools.marks_doors, marks_doors) != marks_doors;
            return Some(switch_or_change(game, typed, PictureKind::NavigationMeshes, is_other));
        }
        "TogglePathLine" => {
            let whose = match typed.text(0).map(|text| form(game, text)) {
                Some(None) => return Some(None),
                Some(found) => found,
                None => None,
            };
            let is_other = mem::replace(&mut game.engine.tools.path_of, whose) != whose;
            return Some(switch_or_change(game, typed, PictureKind::Paths, is_other));
        }
        "ToggleBoundVisGeom" if typed.about.is_none() => PictureKind::Bounds,
        name => return switch_picture_of_one(game, typed, name),
    };
    let is_on = game.engine.tools.toggle_picture(kind);
    say_switched(game, typed, is_on);
    Some(DONE)
}

/// Switches a picture, but one that is on and shows something else now stays on.
fn switch_or_change(game: &mut Running<'_>, typed: Typed<'_>, kind: PictureKind, is_other: bool) -> Outcome {
    let tools = &mut game.engine.tools;
    let is_on = is_other && tools.pictures.contains(&kind) || tools.toggle_picture(kind);
    say_switched(game, typed, is_on);
    DONE
}

/// Commands that switch a picture of a single thing.
fn switch_picture_of_one(game: &mut Running<'_>, typed: Typed<'_>, name: &str) -> Option<Outcome> {
    let id = typed.id(game.engine)?;
    let tools = &mut game.engine.tools;
    let marked = match name {
        "VisualRefPosition" => &mut tools.axes,
        "ShowPivot" => &mut tools.pivots,
        "ToggleBoundVisGeom" => &mut tools.bounds,
        "CalcPathToPoint" => &mut tools.ways_to_player,
        "ShowNodes" | "ShowBones" => return Some(show_nodes(game, typed, id)),
        _ => return None,
    };
    let is_on = marked.insert(id);
    if !is_on {
        marked.remove(&id);
    }
    say_switched(game, typed, is_on);
    Some(DONE)
}

/// `ShowNodes` and `ShowBones`, with the name of one, `All` or `Off`, and how long the axes are.
fn show_nodes(game: &mut Running<'_>, typed: Typed<'_>, id: FormId) -> Outcome {
    let named = typed.text(0).filter(|text| !text.eq_ignore_ascii_case("All"));
    if named.is_some_and(|text| text.eq_ignore_ascii_case("Off")) {
        game.engine.tools.nodes.remove(&id);
        say_switched(game, typed, false);
        return DONE;
    }
    let shown = ShownNodes {
        only_bones: typed.name() == "ShowBones",
        named: named.map(str::to_owned),
        length: typed.number(1).filter(|length| *length > 0.0).unwrap_or(ShownNodes::USUAL_LENGTH),
    };
    game.engine.tools.nodes.insert(id, shown);
    say_switched(game, typed, true);
    DONE
}

/// Commands that print something at once.
fn tell(game: &mut Running<'_>, typed: Typed<'_>) -> Option<Outcome> {
    Some(match typed.name() {
        // Conditions know these two, whatever became of the command.
        "GetIsClassDefault" | "GetClassDefaultMatch" => {
            let answer = game.answer(typed.call);
            answer.and_then(|answer| say_value(game, typed, answer.value))
        }
        "IsInvulnerable" => {
            let value = f32::from(u8::from(typed.about.is_some_and(|about| is_invulnerable(game.engine, about))));
            say_value(game, typed, value)
        }
        "GetPlayerName" => {
            let name = player(game.engine).and_then(|player| title(game.engine, player));
            let line =
                name.map_or_else(|| "The player has no name yet.".to_owned(), |name| format!("The player is {name}."));
            game.lines.push(line);
            DONE
        }
        "PrintAiList" => {
            list_actors(game);
            DONE
        }
        "DumpConditionFunctions" => {
            list_conditions(game);
            DONE
        }
        "ShowWarning" => warn(game, typed),
        "ClearConsole" => {
            game.lines.clear();
            game.engine.tools.wants_empty_console = true;
            DONE
        }
        "BetaComment" | "GameComment" => comment(game, typed),
        _ => return None,
    })
}

fn say_switched(game: &mut Running<'_>, typed: Typed<'_>, is_on: bool) {
    game.lines.push(format!("{} >> {}", typed.name(), if is_on { "On" } else { "Off" }));
}

fn say_value(game: &mut Running<'_>, typed: Typed<'_>, value: f32) -> Outcome {
    game.lines.push(format!("{} >> {value:.2}", typed.name()));
    Some(value)
}

/// Whether nothing can hurt somebody, because of their base or because somebody made it so.
fn is_invulnerable(engine: &Engine, about: ReferenceKey) -> bool {
    /// The flag of a person whom nothing hurts.
    const IS_INVULNERABLE: u32 = 1 << 31;

    let is_ghost = |actor: ActorKey| engine.references.extra.actors.get(actor).is_some_and(|actor| actor.is_ghost);
    let base = engine.references.get(about).and_then(|reference| reference.base);
    let person = base.and_then(|base| engine.forms.get(Link::<Person>::new(base.id)));
    engine.references.actor(about).is_some_and(is_ghost)
        || person.is_some_and(|person| person.data.stats.flags & IS_INVULNERABLE != 0)
}

/// Everybody in the world, those in loaded cells first.
fn list_actors(game: &mut Running<'_>) {
    let engine = &*game.engine;
    let actors = engine.references.iter().filter(|&(key, _)| engine.references.actor(key).is_some());
    let mut actors: Vec<_> = actors.map(|(key, actor)| (!is_near(engine, key), actor.id(), key)).collect();
    actors.sort_unstable_by_key(|&(is_far, id, _)| (is_far, id));
    let near = actors.iter().filter(|(is_far, ..)| !is_far).count();
    let mut lines = vec![format!("{} people are in the world, {near} of them near.", actors.len())];
    lines.extend(actors.iter().map(|&(is_far, _, key)| {
        let state = match engine.references.get(key) {
            Some(actor) if actor.is_disabled() => "disabled",
            _ if is_far => "far away",
            _ => "near",
        };
        format!("{}: {state}, {}", describe(engine, key), where_is(engine, key))
    }));
    game.lines.extend(lines);
}

/// All questions that conditions can ask, with their number and what they want to know.
fn list_conditions(game: &mut Running<'_>) {
    /// No function has a higher number.
    const LAST: u16 = 0x331;

    let lines = (0..=LAST).filter_map(|number| {
        let function = Running::function(number)?;
        let Signature { needs_subject, parameters } = function.signature;
        let parameters: Vec<_> = parameters.into_iter().flatten().map(kind_of_parameter).collect();
        let about = if needs_subject { " about something" } else { "" };
        Some(format!("{number:>3} {} ({}){about}", function.name, parameters.join(", ")))
    });
    game.lines.extend(lines);
}

fn kind_of_parameter(kind: ParameterKind) -> &'static str {
    match kind {
        ParameterKind::Reference => "reference",
        ParameterKind::Form => "form",
        ParameterKind::Text => "text",
        ParameterKind::Number => "number",
    }
}

/// `ShowWarning`: a text with places for numbers, as messages have them.
fn warn(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let text = typed.text(0).unwrap_or_default();
    let mut numbers = [0.0; MOST_NUMBERS];
    for (place, number) in numbers.iter_mut().enumerate() {
        *number = typed.number(place + 1).unwrap_or_default();
    }
    let text = with_numbers(text, numbers).unwrap_or_else(|| text.to_owned());
    game.lines.push(format!("Warning: {text}"));
    game.engine.tools.warn(text);
    DONE
}

/// `BetaComment` about what is selected, and `GameComment` about the game.
fn comment(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let text = typed.text(0).unwrap_or_default();
    let is_about_thing = typed.name() == "BetaComment";
    let (file, line) = match typed.about {
        None if is_about_thing => {
            game.lines.push("Select something first.".to_owned());
            return None;
        }
        Some(about) if is_about_thing => {
            let (what, place) = (describe(game.engine, about), where_is(game.engine, about));
            ("BetaComments.txt", format!("{what}, {place}: {text}"))
        }
        _ => ("GameComments.txt", text.to_owned()),
    };
    write_file(game, file, &[line])
}

/// Adds lines to a file for the player. If there is no folder for that, they are printed, and the command fails.
fn write_file(game: &mut Running<'_>, file: &str, lines: &[String]) -> Outcome {
    if game.files.add_to_file(file, &lines.join("\n")) {
        game.lines.push(format!("Written into {file}."));
        return DONE;
    }
    game.lines.push(format!("{file} cannot be written. This would be in it:"));
    game.lines.extend_from_slice(lines);
    None
}

/// The form that somebody has typed the name or the number of into a text. If there is none, it says so.
fn form(game: &mut Running<'_>, text: &str) -> Option<FormId> {
    let found = id_of(game.engine, text);
    if found.is_none() {
        game.lines.push(format!("There is no form {text}."));
    }
    found
}

fn id_of(engine: &Engine, text: &str) -> Option<FormId> {
    const PLAYER: &str = "player";

    if text.eq_ignore_ascii_case(PLAYER) {
        return Some(Running::PLAYER);
    }
    let named = engine.forms.named(Name::new(text));
    let numbered = || u32::from_str_radix(text, 16).ok().map(FormId);
    let exists = |id: &FormId| engine.references.key(*id).is_some() || engine.forms.type_of(*id).is_some();
    named.or_else(|| numbered().filter(exists))
}

fn player(engine: &Engine) -> Option<ReferenceKey> {
    engine.references.key(Running::PLAYER)
}

/// The name that players see of something in the world.
fn title(engine: &Engine, key: ReferenceKey) -> Option<String> {
    let base = engine.references.get(key)?.base?;
    engine.forms.parts(base.id)?.title.map(str::to_owned)
}

/// The name of something in the world with its number: its own in the editor, or else that of its base.
fn describe(engine: &Engine, key: ReferenceKey) -> String {
    let Some(reference) = engine.references.get(key) else { return "something that is gone".to_owned() };
    let of_base = || engine.forms.name_of(reference.base?.id);
    match engine.forms.name_of(reference.id()).or_else(of_base) {
        Some(name) => format!("{name} ({})", reference.id()),
        None => format!("({})", reference.id()),
    }
}

/// A form by its name in the editor and its number.
fn name_of(forms: &Forms, id: FormId) -> String {
    forms.name_of(id).map_or_else(|| format!("({id})"), |name| format!("{name} ({id})"))
}

/// Where something is, in words.
fn where_is(engine: &Engine, key: ReferenceKey) -> String {
    let Some(reference) = engine.references.get(key) else { return String::new() };
    let [x, y, z] = reference.position.to_array();
    let cell = engine.cells.place(key).map(|place| format!(" in {}", place_name(engine, place)));
    format!("at {x:.0}, {y:.0}, {z:.0}{}", cell.unwrap_or_default())
}

fn place_name(engine: &Engine, place: Place) -> String {
    match place {
        Place::Room(room) => name_of(&engine.forms, room.id),
        Place::Square(world, [x, y]) => format!("{} at {x}, {y}", name_of(&engine.forms, world.id)),
    }
}

/// Whether something is in a cell that is loaded, or in none.
fn is_near(engine: &Engine, key: ReferenceKey) -> bool {
    engine.cells.place(key).is_none_or(|place| engine.cells.nearby().is_loaded(place))
}

/// What is near and not disabled, in the order of its numbers.
fn things_near(engine: &Engine) -> Vec<(ReferenceKey, &Reference)> {
    let things = engine.references.iter().filter(|&(key, thing)| !thing.is_disabled() && is_near(engine, key));
    let mut things: Vec<_> = things.collect();
    things.sort_unstable_by_key(|(_, thing)| thing.id());
    things
}

/// The type of what something is one of.
fn type_of_base(engine: &Engine, thing: &Reference) -> Option<Tag> {
    engine.forms.type_of(thing.base?.id)
}
