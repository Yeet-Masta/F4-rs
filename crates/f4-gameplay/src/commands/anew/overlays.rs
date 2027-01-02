//! Commands that open, change and close panels with text, and those about what the panels show.

use std::{cmp::Reverse, collections::BTreeMap};

use f4_forms::FormId;

use super::{
    DONE, Outcome, PanelKind, Times, Typed, WarningKind, form, place_name, say_switched, things_near, type_of_base,
    write_file,
};
use crate::{Engine, commands::Running};

/// Carries out a command of this file, if it is one.
pub(super) fn carry_out(game: &mut Running<'_>, typed: Typed<'_>) -> Option<Outcome> {
    Some(match typed.name() {
        "ToggleGUIOverlay" | "ToggleDebugText" => {
            let tools = &mut game.engine.tools;
            tools.hides_panels = !tools.hides_panels;
            let is_shown = !tools.hides_panels;
            say_switched(game, typed, is_shown);
            DONE
        }
        "ModifyGUIOverlay" => change_panel(game, typed),
        "SetDebugText" => set_debug_text(game, typed),
        "GetDebugText" => get_debug_text(game, typed),
        "ShowScenegraph" => show_tree(game, typed),
        "AddCustomOverlay" => add_custom(game, typed),
        "SetCustomOverlayForm" => set_custom(game, typed),
        "CloseCustomOverlay" => close_custom(game, typed),
        "SetWarning" => set_warning(game, typed),
        "ResetPerformanceTimers" => {
            game.engine.tools.times = Times::default();
            game.lines.push("Frames are counted anew.".to_owned());
            DONE
        }
        "ExportPerfTrackingData" => {
            let lines = times(&game.engine.tools.times);
            write_file(game, "Times.txt", &lines)
        }
        "StartTrackPlayerDoors" => {
            game.engine.tools.begin_steps();
            say_switched(game, typed, true);
            DONE
        }
        "StopTrackPlayerDoors" => {
            game.engine.tools.notes_doors = false;
            say_switched(game, typed, false);
            DONE
        }
        "CheckPlayerDoors" => list_steps(game, typed),
        name => {
            let kind = panel_of(name)?;
            let is_open = game.engine.tools.toggle_panel(kind);
            say_switched(game, typed, is_open);
            DONE
        }
    })
}

/// The panel that a command opens and closes.
fn panel_of(command: &str) -> Option<PanelKind> {
    Some(match command {
        "CellInfo" => PanelKind::Cell,
        "Actors" => PanelKind::Actors,
        "Timing" => PanelKind::Timing,
        "Warnings" => PanelKind::Warnings,
        "CollisionMesh" => PanelKind::Collision,
        "HavokWorldStep" => PanelKind::PhysicsSteps,
        "TogglePathingInfoFunction" => PanelKind::Paths,
        _ => return None,
    })
}

/// How long frames took, in lines.
pub(super) fn times(times: &Times) -> Vec<String> {
    const MILLISECONDS: f64 = 1000.0;

    let Some(average) = times.average() else { return vec!["No frame was counted yet.".to_owned()] };
    let [average, slowest] = [average, times.slowest].map(|time| time.as_secs_f64());
    let rate = if average > 0.0 { average.recip() } else { 0.0 };
    vec![
        format!("{} frames, {rate:.1} in a second", times.frames),
        format!("{:.1} ms on average, {:.1} ms at most", average * MILLISECONDS, slowest * MILLISECONDS),
    ]
}

/// A panel by its name. If there is none, it says which there are.
fn panel_named(game: &mut Running<'_>, name: &str) -> Option<PanelKind> {
    let found = PanelKind::named(name);
    if found.is_none() {
        let names: Vec<_> = PanelKind::ALL.iter().map(|(_, name)| *name).collect();
        game.lines.push(format!("There is no panel {name}. There are: {}.", names.join(", ")));
    }
    found
}

/// `ModifyGUIOverlay` with a panel, and then `on`, `off`, or `move` and a place. Without more, it opens or closes it.
fn change_panel(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let kind = panel_named(game, typed.text(0)?)?;
    let panels = &mut game.engine.tools.panels;
    match typed.text(1).map(str::to_ascii_lowercase).as_deref() {
        None => {
            game.engine.tools.toggle_panel(kind);
        }
        Some("on") => {
            panels.entry(kind).or_default();
        }
        Some("off") => {
            panels.remove(&kind);
        }
        Some("move") => match (typed.whole(2), typed.whole(3)) {
            (Some(x), Some(y)) => {
                panels.insert(kind, Some([x, y]));
            }
            _ => {
                game.lines.push("Where to? It needs two numbers, from the left and from the top.".to_owned());
                return None;
            }
        },
        Some(other) => {
            game.lines.push(format!("It can be on, off or move, but not {other}."));
            return None;
        }
    }
    let is_open = game.engine.tools.panels.contains_key(&kind);
    say_switched(game, typed, is_open);
    DONE
}

/// `SetDebugText` with a panel and whether it is shown. Without a number, it is.
fn set_debug_text(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let Some(name) = typed.text(0) else { return get_debug_text(game, typed) };
    let kind = panel_named(game, name)?;
    let is_open = typed.whole(1) != Some(0);
    if is_open {
        game.engine.tools.panels.entry(kind).or_default();
    } else {
        game.engine.tools.panels.remove(&kind);
    }
    say_switched(game, typed, is_open);
    DONE
}

/// `GetDebugText`: whether a panel is shown, or which are.
fn get_debug_text(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    if let Some(name) = typed.text(0) {
        let kind = panel_named(game, name)?;
        let is_open = game.engine.tools.panels.contains_key(&kind);
        say_switched(game, typed, is_open);
        return Some(f32::from(u8::from(is_open)));
    }
    let open = PanelKind::ALL.iter().filter(|(kind, _)| game.engine.tools.panels.contains_key(kind));
    let open: Vec<_> = open.map(|(_, name)| *name).collect();
    game.lines.push(if open.is_empty() { "No panel is open.".into() } else { format!("Open: {}", open.join(", ")) });
    DONE
}

/// `ShowScenegraph`: a panel with the nodes of what is selected, or with all that is near. For the same again, it closes.
fn show_tree(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let about = typed.id(game.engine);
    let tools = &mut game.engine.tools;
    let is_same = tools.panels.contains_key(&PanelKind::Tree) && tools.tree_of == about;
    tools.tree_of = about;
    if is_same {
        tools.panels.remove(&PanelKind::Tree);
    } else {
        tools.panels.entry(PanelKind::Tree).or_default();
    }
    say_switched(game, typed, !is_same);
    DONE
}

/// The form that is typed behind a number or a title. Nothing typed is no form, and something wrong is a failure.
fn form_behind(game: &mut Running<'_>, typed: Typed<'_>) -> Option<Option<FormId>> {
    match typed.text(1) {
        Some(text) => form(game, text).map(Some),
        None => Some(None),
    }
}

fn add_custom(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let title = typed.text(0)?.to_owned();
    let about = form_behind(game, typed)?;
    let number = game.engine.tools.add_custom(title, about);
    game.lines.push(format!("{} >> {number}", typed.name()));
    Some(number as f32)
}

fn say_no_custom(game: &mut Running<'_>, number: i32) -> Outcome {
    game.lines.push(format!("There is no overlay {number}."));
    None
}

fn set_custom(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let number = typed.whole(0)?;
    let about = form_behind(game, typed)?;
    let Some(panel) = game.engine.tools.custom.iter_mut().find(|panel| panel.number == number) else {
        return say_no_custom(game, number);
    };
    panel.form = about;
    say_switched(game, typed, about.is_some());
    DONE
}

fn close_custom(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let number = typed.whole(0)?;
    let custom = &mut game.engine.tools.custom;
    let Some(place) = custom.iter().position(|panel| panel.number == number) else {
        return say_no_custom(game, number);
    };
    custom.remove(place);
    say_switched(game, typed, false);
    DONE
}

/// `SetWarning` with a kind of warnings, and 1 to show them. Without a number they are hidden, as the help says.
fn set_warning(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let name = typed.text(0)?;
    let Some(kind) = WarningKind::named(name) else {
        let names: Vec<_> = WarningKind::ALL.iter().map(|(_, name)| *name).collect();
        game.lines.push(format!("There are no warnings {name}. There are: {}.", names.join(", ")));
        return None;
    };
    let is_shown = typed.whole(1).is_some_and(|number| number != 0);
    let hidden = &mut game.engine.tools.hidden_warnings;
    if is_shown {
        hidden.remove(&kind);
    } else {
        hidden.insert(kind);
    }
    say_switched(game, typed, is_shown);
    DONE
}

/// `CheckPlayerDoors`: where the player came out of doors. With a number, only the last ones.
fn list_steps(game: &mut Running<'_>, typed: Typed<'_>) -> Outcome {
    let engine = &*game.engine;
    let steps = engine.tools.steps();
    let most = typed.whole(0).and_then(|number| usize::try_from(number).ok()).unwrap_or(steps.len());
    let shown = steps.iter().enumerate().skip(steps.len().saturating_sub(most));
    let mut lines: Vec<_> = shown
        .map(|(index, (place, position))| {
            let [x, y, z] = position.to_array();
            format!("{}: {} at {x:.0}, {y:.0}, {z:.0}", index + 1, place_name(engine, *place))
        })
        .collect();
    if lines.is_empty() {
        lines.push("No place was noted.".to_owned());
    }
    game.lines.extend(lines);
    DONE
}

/// How many things of each type are near, the most first.
pub(super) fn count_types(engine: &Engine) -> Vec<(String, usize)> {
    let mut counts = BTreeMap::<_, usize>::new();
    for (_, thing) in things_near(engine) {
        let kind = type_of_base(engine, thing).map_or_else(|| "without a base".to_owned(), |tag| tag.to_string());
        *counts.entry(kind).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|(_, count)| Reverse(*count));
    counts
}
