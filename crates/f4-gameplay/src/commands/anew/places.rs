//! Commands that change what is in the world, and those about locations and ways.

use f4_forms::{FormId, Link, projectile::Projectile, world_location::WorldLocation};
use f4_world::ReferenceKey;

use super::{DONE, Outcome, Typed, form, name_of, player, say_switched};
use crate::{Engine, commands::Running, projectile::Design};

/// Carries out a command of this file, if it is one.
pub(super) fn carry_out(game: &mut Running<'_>, typed: Typed<'_>) -> Option<Outcome> {
    Some(match typed.name() {
        "DisableAllMines" => disable_mines(game),
        "KillAllProjectiles" => kill_projectiles(game),
        "SetPersistLocation" => set_location(game, typed),
        "SetLocationRefType" => set_role(game, typed),
        "ShowLocData" => show_location(game, typed),
        "TestPath" => test_path(game, typed),
        _ => return None,
    })
}

/// Everything in the world that is one of a projectile, in the order of its numbers.
fn projectiles(engine: &Engine) -> Vec<(FormId, ReferenceKey, Design)> {
    let forms = &engine.forms;
    let found = engine.references.iter().filter_map(|(key, thing)| {
        let base = Link::<Projectile>::new(thing.base?.id);
        Some((thing.id(), key, Design::new(base, &forms.get(base)?.data, forms)))
    });
    let mut found: Vec<_> = found.collect();
    found.sort_unstable_by_key(|(id, ..)| *id);
    found
}

fn disable_mines(game: &mut Running<'_>) -> Outcome {
    let mut count = 0;
    for (_, key, _) in projectiles(game.engine).into_iter().filter(|(.., design)| design.is_mine()) {
        let references = &mut game.engine.references;
        if let Some(mine) = references.get_mut(key).filter(|mine| !mine.is_disabled()) {
            mine.set_disabled(true);
            references.update_enabled_with(key);
            count += 1;
        }
    }
    game.lines.push(format!("Mines disabled: {count}"));
    DONE
}

fn kill_projectiles(game: &mut Running<'_>) -> Outcome {
    let found = projectiles(game.engine);
    for (_, key, _) in &found {
        game.engine.cells.delete(*key, &mut game.engine.references);
    }
    game.lines.push(format!("Projectiles taken away: {}", found.len()));
    DONE
}

/// `SetPersistLocation`: the location that something belongs to, wherever it is.
fn set_location(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let (about, location) = (typed.about?, typed.link(0)?);
    game.engine.references.extra.roles.entry(about)?.or_default().location = Some(location);
    say_form(game, typed, location.id);
    DONE
}

/// `SetLocationRefType`: what something is for in a location, such as its boss.
fn set_role(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let (about, location, kind) = (typed.about?, typed.link(0)?, typed.link(1)?);
    let role = game.engine.references.extra.roles.entry(about)?.or_default();
    role.location = Some(location);
    if !role.kinds.contains(&kind) {
        role.kinds.push(kind);
    }
    say_form(game, typed, kind.id);
    DONE
}

fn say_form(game: &mut Running<'_>, typed: Typed<'_>, id: FormId) {
    let name = name_of(&game.engine.forms, id);
    game.lines.push(format!("{} >> {name}", typed.name()));
}

/// `ShowLocData`: what is known of a location. Without one, it is that of what is selected, or else of the player.
fn show_location(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let engine = &*game.engine;
    let here = || location_of(engine, typed.about.or_else(|| player(engine))?);
    let Some(location) = typed.link(0).or_else(here) else {
        game.lines.push("There is no location here.".to_owned());
        return None;
    };
    let lines = describe_location(engine, location);
    game.lines.extend(lines);
    DONE
}

/// The location that something belongs to, or that of the cell that it is in.
fn location_of(engine: &Engine, key: ReferenceKey) -> Option<Link<WorldLocation>> {
    let own = engine.references.extra.roles.get(key).and_then(|role| role.location);
    own.or_else(|| engine.forms.get(engine.references.get(key)?.cell?)?.data.location)
}

fn describe_location(engine: &Engine, location: Link<WorldLocation>) -> Vec<String> {
    let forms = &engine.forms;
    let mut lines = vec![name_of(forms, location.id)];
    let Some(location) = forms.get(location) else { return lines };
    let data = &location.data;
    lines.extend(data.title.as_ref().filter(|title| !title.is_empty()).map(|title| format!("Name: {title}")));
    lines.extend(data.parent.map(|parent| format!("Part of: {}", name_of(forms, parent.id))));
    lines.extend(data.marker.map(|marker| format!("Marker: {}, radius {:.0}", name_of(forms, marker.id), data.radius)));
    lines.extend(data.crime_faction.map(|faction| format!("Crimes: {}", name_of(forms, faction.id))));
    lines.extend(data.special_references.iter().filter_map(|special| {
        Some(format!("{}: {}", name_of(forms, special.kind.id), name_of(forms, special.reference.reference?.id)))
    }));
    lines.extend(data.people.iter().map(|unique| format!("Person: {}", name_of(forms, unique.person.id))));
    let roles = &engine.references.extra.roles;
    let mut members: Vec<_> =
        roles.iter().filter(|(_, role)| role.location.is_some_and(|own| own.id == location.id)).collect();
    members.sort_unstable_by_key(|(key, _)| *key);
    lines.push(format!("In the world now: {}", members.len()));
    lines
}

/// `TestPath` with the name or number of something: shows the way there from the player, or no more. Without one, it
/// takes all such ways away. Nobody knows what the number behind it was for.
fn test_path(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let Some(text) = typed.text(0) else {
        game.engine.tools.ways_from_player.clear();
        say_switched(game, typed, false);
        return DONE;
    };
    let goal = form(game, text)?;
    if game.engine.references.key(goal).is_none() {
        game.lines.push(format!("{text} is not in the world now."));
        return None;
    }
    let ways = &mut game.engine.tools.ways_from_player;
    let is_on = ways.insert(goal);
    if !is_on {
        ways.remove(&goal);
    }
    say_switched(game, typed, is_on);
    DONE
}
