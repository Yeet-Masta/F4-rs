//! What panels say.

use std::{collections::BTreeMap, iter};

use f4_forms::{FormId, Link};
use f4_physics::{BodyKey, BodyState, Event, Motion, Physics, Sought};

use super::{
    Node, PanelKind, PanelPlace, Sights, WarningKind, describe, is_near, name_of, overlays, pictures, place_name,
    player, things_near, where_is,
};
use crate::Engine;

/// Text to show over the game.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// What stands above it.
    pub title: String,
    /// Where it is.
    pub place: PanelPlace,
    /// Its lines.
    pub lines: Vec<String>,
}

/// The panels that are open, with what they say at this moment.
pub fn panels(engine: &Engine, sights: &dyn Sights) -> Vec<Panel> {
    let tools = &engine.tools;
    if tools.hides_panels {
        return Vec::new();
    }
    let open = tools.panels.iter().map(|(&kind, &place)| {
        let (title, lines) = match kind {
            PanelKind::Cell => ("Cell", cell(engine)),
            PanelKind::Actors => ("Actors", actors(engine)),
            PanelKind::Timing => ("Timing", overlays::times(&tools.times)),
            PanelKind::Warnings => ("Warnings", warnings(engine)),
            PanelKind::Collision => ("Collision", bodies(engine)),
            PanelKind::PhysicsSteps => ("Physics", physics_steps(engine)),
            PanelKind::Paths => ("Paths", paths(engine, sights)),
            PanelKind::Tree => ("Scene graph", tree(engine, sights)),
        };
        Panel { title: title.to_owned(), place, lines }
    });
    let custom = tools.custom.iter().map(|custom| {
        let lines = custom.form.map_or_else(Vec::new, |form| about_form(engine, form));
        Panel { title: custom.title.clone(), place: None, lines }
    });
    open.chain(custom).collect()
}

fn cell(engine: &Engine) -> Vec<String> {
    let Some(player) = player(engine) else { return vec!["The player is nowhere.".to_owned()] };
    let Some(place) = engine.cells.place(player) else { return vec!["The player is in no cell.".to_owned()] };
    let mut lines = vec![place_name(engine, place), where_is(engine, player)];
    lines.push(format!("{} things in this cell", engine.cells.contents(place).len()));
    lines.extend(overlays::count_types(engine).into_iter().map(|(kind, count)| format!("{count} {kind} near")));
    lines
}

fn actors(engine: &Engine) -> Vec<String> {
    let all = engine.references.iter().filter(|&(key, _)| engine.references.actor(key).is_some());
    let [mut near, mut disabled, mut far] = [0; 3];
    for (key, actor) in all {
        let count = match actor.is_disabled() {
            true => &mut disabled,
            false if is_near(engine, key) => &mut near,
            false => &mut far,
        };
        *count += 1;
    }
    vec![format!("{near} near"), format!("{far} far away"), format!("{disabled} disabled")]
}

fn warnings(engine: &Engine) -> Vec<String> {
    let tools = &engine.tools;
    let mut lines = Vec::new();
    for (kind, _) in WarningKind::ALL.iter().filter(|(kind, _)| !tools.hidden_warnings.contains(kind)) {
        match kind {
            WarningKind::Cells => lines.extend(
                engine
                    .cells
                    .problems
                    .iter()
                    .map(|(place, problem)| format!("{}: {problem}", place_name(engine, *place))),
            ),
            WarningKind::Forms => {
                let problems = engine.forms.problems.len();
                lines.extend((problems > 0).then(|| format!("{problems} records have something wrong")));
            }
            WarningKind::Typed => lines.extend_from_slice(tools.warnings()),
        }
    }
    lines
}

/// All bodies around the player, in the same order each time.
pub(super) fn bodies_near(engine: &Engine, physics: &dyn Physics) -> Vec<(BodyKey, BodyState)> {
    let sought = Sought { layers: Some(u64::MAX), ..Sought::default() };
    let mut keys = Vec::new();
    physics.bodies_in(pictures::around_player(engine), sought, &mut keys);
    keys.into_iter().filter_map(|key| Some((key, physics.body(key)?))).collect()
}

fn bodies(engine: &Engine) -> Vec<String> {
    let Some(physics) = &engine.physics else { return vec!["There is no physics here.".to_owned()] };
    let bodies = bodies_near(engine, &**physics);
    let count = |motion| bodies.iter().filter(|(_, state)| state.motion == motion).count();
    let mut lines = vec![
        format!("{} fixed", count(Motion::Fixed)),
        format!("{} moved by the game", count(Motion::Keyframed)),
        format!("{} that fall", count(Motion::Dynamic)),
    ];
    let mut layers = BTreeMap::<_, usize>::new();
    for (_, state) in &bodies {
        *layers.entry(state.filter.layer).or_default() += 1;
    }
    lines.extend(layers.into_iter().map(|(number, count)| {
        let layer = engine.forms.collision_layers.iter().find(|layer| layer.data.index == u32::from(number));
        let name = layer.map_or_else(|| format!("layer {number}"), |layer| layer.data.name.clone());
        format!("{count} in {name}")
    }));
    lines
}

fn physics_steps(engine: &Engine) -> Vec<String> {
    let Some(physics) = &engine.physics else { return vec!["There is no physics here.".to_owned()] };
    let bodies = bodies_near(engine, &**physics);
    let count = |is_awake| {
        let falling = bodies.iter().filter(|(_, state)| state.motion == Motion::Dynamic);
        falling.filter(|(_, state)| state.is_awake == is_awake).count()
    };
    let [mut hits, mut triggers, mut walkers, mut broken] = [0; 4];
    for event in &engine.physics_events {
        *match event {
            Event::Hit(_) => &mut hits,
            Event::Entered { .. } | Event::Left { .. } => &mut triggers,
            Event::Bumped { .. } | Event::Met { .. } | Event::Changed { .. } => &mut walkers,
            Event::Broke { .. } => &mut broken,
        } += 1;
    }
    vec![
        format!("{} bodies move, {} rest", count(true), count(false)),
        format!("{hits} hits, {triggers} at triggers, {walkers} of people who walk, {broken} broken joints"),
    ]
}

fn paths(engine: &Engine, sights: &dyn Sights) -> Vec<String> {
    let ways = pictures::shown_ways(engine, sights).into_iter().map(|way| {
        let length: f32 = way.corners.windows(2).map(|ends| ends[0].distance(ends[1])).sum();
        format!("{}: {} corners, {length:.0} units", describe(engine, way.walker), way.corners.len())
    });
    let lines: Vec<_> = ways.collect();
    if lines.is_empty() { vec!["Nobody follows a path.".to_owned()] } else { lines }
}

/// The nodes of something, each farther to the right than its parent, or what is near.
fn tree(engine: &Engine, sights: &dyn Sights) -> Vec<String> {
    let Some(about) = engine.tools.tree_of else {
        return things_near(engine).into_iter().map(|(key, _)| describe(engine, key)).collect();
    };
    let Some(thing) = engine.references.key(about) else { return vec!["It is not in the world now.".to_owned()] };
    let nodes = sights.nodes(thing);
    let mut lines = vec![describe(engine, thing)];
    lines.extend(nodes.iter().enumerate().map(|(index, node)| {
        let name = if node.name.is_empty() { "(no name)" } else { &node.name };
        format!("{:indent$}{name}", "", indent = depth(&nodes, index) * 2)
    }));
    lines
}

/// How many nodes are above one, and 1 for the thing itself.
fn depth(nodes: &[Node], index: usize) -> usize {
    let parent = |&index: &usize| nodes.get(index)?.parent;
    // A parent that is not before its child would lead around in a circle.
    iter::successors(Some(index), |index| parent(index).filter(|parent| parent < index)).count()
}

/// What is known about a form, or something in the world.
fn about_form(engine: &Engine, form: FormId) -> Vec<String> {
    let mut lines = vec![name_of(&engine.forms, form)];
    if let Some(key) = engine.references.key(form)
        && let Some(thing) = engine.references.get(key)
    {
        lines.extend(thing.base.map(|base| format!("one of {}", name_of(&engine.forms, base.id))));
        lines.push(where_is(engine, key));
        let [x, y, z] = thing.angle.to_array().map(f32::to_degrees);
        lines.push(format!("turned by {x:.0}, {y:.0}, {z:.0}"));
        lines.extend(thing.is_disabled().then(|| "disabled".to_owned()));
        return lines;
    }
    lines.extend(engine.forms.type_of(form).map(|tag| tag.to_string()));
    if let Some(value) = engine.globals.get(Link::new(form), &engine.calendar, &engine.forms) {
        lines.push(format!("{value:.2}"));
    }
    lines
}
