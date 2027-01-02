//! Answers that follow from the files: where a graph begins, where an event leads, how long an animation is and how
//! something stands that no animation moves.

use std::collections::HashSet;

use f4_formats::hkx::{Class, Object, Packfile, Value};
use f4_oracle::{
    game::game,
    havok::{Behaviors, Bone},
};
use glam::{Quat, Vec3};

use super::{
    STEP,
    files::{
        beside, contents, duration, event_name, first, graph_of, integer, link, list, objects, projects, real, state,
        text,
    },
    load, playing, state_of,
};

/// The state machine at the root of a graph, if it always begins in the state that it names.
fn root_machine<'a>(file: &'a Packfile) -> Option<Object<'a>> {
    const AS_NAMED: i32 = 0;
    let machine = link(first(file, "hkbBehaviorGraph")?, "rootGenerator")?;
    let begins_as_named = machine.class_name() == "hkbStateMachine"
        && integer::<i32>(machine, "startStateMode") == AS_NAMED
        && link(machine, "startStateIdSelector").is_none()
        && link(machine, "variableBindingSet").is_none();
    begins_as_named.then_some(machine)
}

/// Calls `check` for each project that the game loads and whose graph has such a state machine at its root. Adds up the
/// numbers that it gives, which say how much was checked.
fn each_root(behaviors: Behaviors, check: impl Fn(&str, &Packfile, Object) -> usize) -> usize {
    let loaded = projects(behaviors).into_iter().filter(|project| behaviors.character(project).is_some());
    loaded
        .filter_map(|project| {
            let data = contents(behaviors, &graph_of(behaviors, project));
            let file = Packfile::read(&data).unwrap();
            root_machine(&file).map(|machine| check(project, &file, machine))
        })
        .sum()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn graphs_begin_in_their_first_state() {
    let game = &mut *game();
    let behaviors = game.behaviors();
    let checked = each_root(behaviors, |project, _, machine| {
        let mut character = load(behaviors, project, &[]);
        character.step(0.0);
        let states = character.states();
        let first = integer(machine, "startStateId");
        let found = state_of(&states, &text(machine, "name")).map(|state| (state.id, &*state.name));
        assert_eq!(found, Some((first, &*text(state(machine, first), "name"))), "{project}");
        1
    });
    assert!(checked > 300, "only {checked} graphs");
}

/// Only for graphs in which nothing has set variables yet, as modifiers do.
#[test]
#[ignore = "needs the game's executable and files"]
fn variables_begin_with_the_values_of_the_file() {
    let game = &mut *game();
    let behaviors = game.behaviors();
    let is_modifier = |class| Class::find(class).is_some_and(|class| class.is_a("hkbModifier"));
    let checked = each_root(behaviors, |project, file, _| {
        let character = load(behaviors, project, &[]);
        if character.nodes().iter().any(|node| is_modifier(node.class)) {
            return 0;
        }
        // State machines write the number of their state into these.
        let machines = file.objects().filter(|object| object.class_name() == "hkbStateMachine");
        let written: HashSet<i32> = machines.map(|machine| integer(machine, "syncVariableIndex")).collect();
        let values = link(first(file, "hkbBehaviorGraphData").unwrap(), "variableInitialValues").unwrap();
        let names = list(first(file, "hkbBehaviorGraphStringData").unwrap(), "variableNames").iter();
        let variables = (0..).zip(names.zip(objects(values, "wordVariableValues")));
        let mut checked = 0;
        for (_, (name, value)) in variables.filter(|(index, _)| !written.contains(index)) {
            let Value::Text(Some(name)) = name else { panic!("{project} has a variable without a name") };
            let expected: i32 = integer(value, "value");
            assert_eq!(character.integer(&name), Some(expected), "{project}, {name}");
            let real = character.real(&name).map(f32::to_bits);
            assert_eq!(real, Some(expected.cast_unsigned()), "{project}, {name}");
            checked += 1;
        }
        checked
    });
    assert!(checked > 500, "only {checked} variables");
}

/// Sends each event that leads on from the first state of a graph.
#[test]
#[ignore = "needs the game's executable and files"]
fn events_lead_where_the_file_says() {
    /// Transitions that wait for something else than the event, are off, or count only from some states below.
    const SPECIAL: i32 = 0x1 | 0x2 | 0x10 | 0x20 | 0x1000;

    let game = &mut *game();
    let behaviors = game.behaviors();
    let checked = each_root(behaviors, |project, file, machine| {
        let Some(transitions) = link(state(machine, integer(machine, "startStateId")), "transitions") else { return 0 };
        let plain = objects(transitions, "transitions").filter(|transition| {
            integer::<i32>(*transition, "flags") & SPECIAL == 0 && link(*transition, "condition").is_none()
        });
        let mut checked = 0;
        for transition in plain {
            let Some(event) = event_name(file, integer(transition, "eventId")) else { continue };
            let mut character = load(behaviors, project, &[]);
            character.step(0.0);
            assert!(character.send(&event), "{project} does not know what to do with {event}");
            let next = integer(transition, "toStateId");
            let states = character.states();
            let found = state_of(&states, &text(machine, "name")).map(|state| state.id);
            assert_eq!(found, Some(next), "{project}, {event}");

            let said = character.step(0.0);
            let on_enter = link(state(machine, next), "enterNotifyEvents");
            for event in on_enter.into_iter().flat_map(|events| objects(events, "events")) {
                let name = event_name(file, integer(event, "id")).unwrap();
                assert!(
                    said.iter().any(|event| event.name.eq_ignore_ascii_case(&name)),
                    "{project} does not say {name}"
                );
                checked += 1;
            }
            checked += 1;
        }
        checked
    });
    assert!(checked > 300, "only {checked} events");
}

/// Graphs that begin with a single animation play it once, and then stay at its end.
#[test]
#[ignore = "needs the game's executable and files"]
fn animations_end_when_their_file_does() {
    const ONCE: i32 = 0;
    /// The game adds up the steps, each of which is rounded.
    const TOLERANCE: f32 = 1e-4;

    let game = &mut *game();
    let behaviors = game.behaviors();
    let checked = each_root(behaviors, |project, _, machine| {
        let clip = link(state(machine, integer(machine, "startStateId")), "generator").unwrap();
        if clip.class_name() != "hkbClipGenerator"
            || integer::<i32>(clip, "mode") != ONCE
            || link(clip, "variableBindingSet").is_some()
        {
            return 0;
        }
        let left_out = real(clip, "cropStartAmountLocalTime") + real(clip, "cropEndAmountLocalTime");
        let end = duration(behaviors, &beside(project, &text(clip, "animationName"))) - left_out;
        let (start, speed) = (real(clip, "startTime"), real(clip, "playbackSpeed"));
        let mut character = load(behaviors, project, &[]);
        for step in 1..=((end / STEP) as usize + 5) {
            character.step(STEP);
            let clips = character.clips();
            let time = playing(&clips, &text(clip, "name")).unwrap_or_else(|| panic!("{project} plays {clips:?}")).time;
            let expected = (start + step as f32 * STEP * speed).min(end);
            assert!((time - expected).abs() < TOLERANCE, "{project}, step {step}: {time} instead of {expected}");
        }
        1
    });
    assert_eq!(checked, 8, "animations");
}

/// A radroach without the graph for its movements has no animation, and stands as its skeleton says.
#[test]
#[ignore = "needs the game's executable and files"]
fn what_nothing_moves_stands_as_its_skeleton() {
    const SIZE_OF_PLACE: usize = 48;
    /// The game makes the length of rotations 1 again, which changes their last bits.
    const TOLERANCE: f32 = 1e-6;

    let game = &mut *game();
    let behaviors = game.behaviors();
    let mut character = load(behaviors, r"Actors\Radroach\RadroachProject.hkx", &[]);
    character.step(STEP);
    assert_eq!(character.clips(), []);

    let data = contents(behaviors, r"Actors\Radroach\CharacterAssets\skeleton.hkx");
    let file = Packfile::read(&data).unwrap();
    let skeleton = first(&file, "hkaSkeleton").unwrap();
    let names = objects(skeleton, "bones").map(|bone| text(bone, "name"));
    let places = list(skeleton, "referencePose").bytes().as_chunks::<SIZE_OF_PLACE>().0;
    let expected = names.zip(places).map(|(name, place)| {
        let numbers: Vec<_> = place.as_chunks().0.iter().copied().map(f32::from_le_bytes).collect();
        Bone {
            name,
            translation: Vec3::from_slice(&numbers),
            rotation: Quat::from_slice(&numbers[4..]),
            scale: Vec3::from_slice(&numbers[8..]),
        }
    });
    let pose = character.pose();
    assert_eq!(pose.len(), places.len());
    for (bone, expected) in pose.iter().zip(expected) {
        let is_same = bone.name == expected.name
            && bone.translation == expected.translation
            && bone.rotation.abs_diff_eq(expected.rotation, TOLERANCE)
            && bone.scale == expected.scale;
        assert!(is_same, "{bone:?} instead of {expected:?}");
    }
}
