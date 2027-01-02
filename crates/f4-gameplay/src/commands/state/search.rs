//! Commands that look for something by its name.

use f4_formats::plugin::Tag;
use f4_forms::{
    FormId, FormType, Forms, Link,
    global::Global,
    placed::{PlacedObject, PlacedPerson},
};
use f4_script::console::{Call, Command};

use super::{form, say, text, whole};
use crate::{commands::Running, commands::answers::Knowledge};

/// What [`help`] looks among, by the number that one types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Among {
    Everything,
    Commands,
    Globals,
    Forms,
    /// The settings, which the released game does not list, and numbers that mean nothing.
    Nothing,
}

impl Among {
    fn numbered(number: i32) -> Self {
        match number {
            0 => Self::Everything,
            1 => Self::Commands,
            3 => Self::Globals,
            4 => Self::Forms,
            _ => Self::Nothing,
        }
    }

    fn has(self, other: Self) -> bool {
        self == Self::Everything || self == other
    }
}

/// Lists commands, global variables and forms whose names contain a text. Without one, all commands.
pub(super) fn help(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let (wanted, kind) = (text(call, 0), text(call, 2));
    let among = Among::numbered(whole(call, 1).unwrap_or_default());
    if among.has(Among::Commands) {
        let commands = game.lent.commands?;
        let (script, console): (Vec<_>, Vec<_>) = commands.iter().partition(|command| !command.id.is_for_console());
        for (title, commands) in [
            ("----CONSOLE COMMANDS--------------------", console),
            ("----SCRIPT FUNCTIONS--------------------", script),
        ] {
            say(game, title)?;
            let names = |command: &Command| {
                [&command.help, &command.name, &command.short_name].iter().any(|text| contains(text, wanted))
            };
            game.lines.extend(commands.into_iter().filter(|command| names(command)).map(described));
        }
    }
    if wanted.is_empty() {
        return Some(());
    }
    if among.has(Among::Globals) {
        say(game, "----GLOBAL VARIABLES--------------------")?;
        for (name, value) in globals(game) {
            if contains(&name, wanted) {
                say(game, &format!("{name} = {value:.2}"))?;
            }
        }
    }
    if among.has(Among::Forms) {
        list_forms(game, wanted, kind);
    }
    say(game, "usage: help <matchstring> <filter> <form type>")?;
    say(game, "filters: 0-all 1-functions, 2-settings, 3-globals, 4-other forms")?;
    say(game, "form type is 4 characters and is ignored unless the filter is 4.")
}

/// Whether a text has another one in it, in any case of A to Z. All texts have the empty one.
fn contains(text: &str, wanted: &str) -> bool {
    text.to_ascii_lowercase().contains(&wanted.to_ascii_lowercase())
}

/// A command with its short name and its help, as far as it has them.
fn described(command: &Command) -> String {
    let Command { name, short_name, help, .. } = command;
    let short_name = if short_name.is_empty() { String::new() } else { format!(" ({short_name})") };
    let help = if help.is_empty() { String::new() } else { format!(" -> {help}") };
    format!("{name}{short_name}{help}")
}

/// The names of all global variables and what they are now, in the order of the plugins.
fn globals(game: &Running<'_>) -> Vec<(String, f32)> {
    let globals = game.engine.forms.globals.iter();
    let value = |global| f4_script::console::World::global(game, global);
    globals.map(|global| (name_of(global.name), value(global.id))).collect()
}

/// The name of a form for the editor, or nothing.
pub(super) fn name_of(name: Option<f4_core::name::Name>) -> String {
    name.map_or_else(String::new, |name| name.to_string())
}

/// Lists all global variables with their values.
pub(super) fn show_globals(game: &mut Running<'_>) -> Option<()> {
    say(game, "--- Global Variables -----------------------------")?;
    for (name, value) in globals(game) {
        say(game, &format!("{name} = {value:.4}"))?;
    }
    Some(())
}

/// Something with a number, as searches see it.
#[derive(Clone, Debug)]
struct Entry {
    id: FormId,
    kind: Tag,
    /// Its name for the editor, or for what is in the world that of what it is one of.
    name: String,
}

/// Lists forms by their names, or by what players call them if they have none.
fn list_forms(game: &mut Running<'_>, wanted: &str, kind: &str) {
    let forms = &game.engine.forms;
    let is_wanted = |entry: &Entry| {
        let title = if entry.name.is_empty() { forms.title(entry.id).unwrap_or_default() } else { &entry.name };
        // An unknown type counts as none, as in the original.
        let is_of_kind = !is_type(kind) || is_named(entry.kind, kind);
        entry.kind != Global::TAG && is_of_kind && contains(title, wanted)
    };
    let all = all_forms(forms).into_iter().chain(all_references(game));
    let (mut cells, mut others): (Vec<_>, Vec<_>) =
        all.filter(is_wanted).partition(|entry| is_outside(forms, entry.id));
    for entries in [&mut cells, &mut others] {
        // The letters of a type are compared as a number, so the last one counts most.
        entries
            .sort_by_cached_key(|entry| (u32::from_le_bytes(entry.kind.0), entry.name.to_ascii_lowercase(), entry.id));
    }
    let line =
        |Entry { id, kind, name }: &Entry| format!("{kind}: {name} ({id}) '{}'", forms.title(*id).unwrap_or_default());
    let mut lines = vec!["----OTHER FORMS--------------------".to_owned()];
    lines.extend(others.iter().map(line));
    if !cells.is_empty() {
        lines.push("----EXTERIOR CELLS--------------------".to_owned());
        lines.extend(cells.iter().map(line));
    }
    game.lines.extend(lines);
}

/// Whether a form is a cell that is not a room.
fn is_outside(forms: &Forms, id: FormId) -> bool {
    forms.cells.get(id).is_some_and(|cell| !cell.data.is_room())
}

/// Whether these are the letters of a type, in any case.
fn is_named(kind: Tag, letters: &str) -> bool {
    kind.0.eq_ignore_ascii_case(letters.as_bytes())
}

/// Whether there are forms of a type with these letters.
fn is_type(letters: &str) -> bool {
    let Ok(letters) = <[u8; 4]>::try_from(letters.to_ascii_uppercase().into_bytes()) else { return false };
    let tag = Tag(letters);
    Forms::has_type(tag) || [PlacedObject::TAG, PlacedPerson::TAG].contains(&tag)
}

/// Lists forms whose names contain a text. With two arguments, the first one is the type.
pub(super) fn find_form(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let (kind, wanted) = match (text(call, 0), text(call, 1)) {
        (wanted, "") => (None, wanted),
        (kind, wanted) => (Some(kind), wanted),
    };
    let mut found = all_forms(&game.engine.forms);
    found.retain(|entry| {
        let is_of_kind = kind.is_none_or(|kind| is_named(entry.kind, kind));
        is_of_kind && !entry.name.is_empty() && contains(&entry.name, wanted)
    });
    found.sort_by_cached_key(|entry| (entry.kind.0, entry.name.to_ascii_lowercase(), entry.id));
    game.lines.extend(found.iter().map(|Entry { id, kind, name }| format!("{kind} {name}({id})")));
    Some(())
}

/// Lists what is in a list of forms.
pub(super) fn show_form_list(game: &mut Running<'_>, call: &Call<'_>) -> Option<()> {
    let Some(list) = form(call, 0) else { return Some(()) };
    let forms = &game.engine.forms;
    let entries = &forms.get(Link::<f4_forms::list::FormList>::new(list))?.data.forms;
    let entries: Vec<_> = entries.iter().flatten().map(|entry| entry.id).collect();
    let name = Knowledge::name(game, list);
    // What scripts add to lists is not in the engine yet.
    let mut lines = vec![format!("FormList '{name}' ({list}) contains {} forms and 0 temp forms:", entries.len())];
    for entry in entries {
        let kind = forms.type_of(entry).map_or_else(String::new, |kind| format!("{kind} "));
        lines.push(format!("-({entry}) : {kind}'{}'", Knowledge::name(game, entry)));
    }
    game.lines.extend(lines);
    Some(())
}

/// What is in the world, by the names of what these things are.
fn all_references(game: &Running<'_>) -> Vec<Entry> {
    let references = game.engine.references.iter();
    let entry = |(key, reference): (_, &f4_world::Reference)| {
        let base = reference.base.and_then(|base| game.engine.forms.title(base.id));
        let kind = if game.engine.references.actor(key).is_some() { PlacedPerson::TAG } else { PlacedObject::TAG };
        Entry { id: reference.id(), kind, name: base.unwrap_or_default().to_owned() }
    };
    references.map(entry).collect()
}

/// Goes through the tables of [`Forms`], which has no list of all forms.
macro_rules! all_forms {
    ($($table:ident)*) => {
        /// All forms of plugins, and those that the game itself defines.
        fn all_forms(forms: &Forms) -> Vec<Entry> {
            fn add<T: FormType>(found: &mut Vec<Entry>, table: &f4_forms::store::Table<T>) {
                let entry = |form: &f4_forms::Form<T>| Entry { id: form.id, kind: T::TAG, name: name_of(form.name) };
                found.extend(table.iter().map(entry));
            }
            let mut found = Vec::new();
            $(add(&mut found, &forms.$table);)*
            found
        }
    };
}
all_forms! {
    actions actor_values addon_nodes art_objects associations attraction_rules camera_paths camera_shots
    classes collision_layers colors components damage_types debris effect_shaders equip_slots explosions
    factions globals god_rays hazards image_modifiers image_spaces impact_sets impacts keywords lens_flares
    lighting_templates lists location_ref_types material_swaps material_types movement_types outfits
    precipitation projectiles reference_effects relationships misc_items keys books holotapes doors
    containers movable_statics magic_effects spells enchantments leveled_items leveled_characters
    leveled_spells people races perks ingestibles ingredients parts naming_rules recipes ammo weapons armor
    armor_models activators flora furniture terminals statics sound_categories placed_sounds sound_mappings
    sound_tags footsteps footstep_sets dialogue_branches encounter_zones zooms animation_objects
    default_objects aim_models splines sound_snapshots reverbs acoustic_spaces effect_chains climates
    ground_textures grasses trees reference_groups cover_materials idle_markers head_parts messages lights
    static_collections pack_ins loading_screens combat_styles music_types music_tracks talking_activators
    story_branches story_events story_quests idles waters body_parts default_object_lists weathers regions
    locations worlds navigation_maps cells topics quests packages answers scenes sound_outputs sounds
    texture_sets transforms voices
}
