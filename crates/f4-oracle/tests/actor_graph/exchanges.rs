//! Graphs that are added to somebody and taken away while they move.

use std::{collections::BTreeSet, env};

use f4_animation::{
    graph::{Behavior, Graph, Project},
    library::{AnimationSet, Role},
};
use f4_core::random::Random;
use f4_forms::FormId;
use f4_oracle::{game::game, havok::Character};

use super::world::{Label, world};

const PERSON: &str = r"Actors\Character\RaiderProject.hkx";
const SEED: u32 = 77;
/// `HumanRace`.
const HUMAN: FormId = FormId(0x1_3746);

/// What one run did, as nothing would be compared if nothing happened.
#[derive(Debug, Default)]
struct Happened {
    added: usize,
    removed: usize,
    removed_while_playing: usize,
    used_events: usize,
    machines: BTreeSet<String>,
}

/// Sets of people for walking and for weapons, of different graphs and folders.
fn sets() -> Vec<&'static AnimationSet<Label>> {
    let world = world();
    let all = world.races.sets_of(HUMAN).filter(|set| !set.is_first_person);
    let (walks, others): (Vec<_>, Vec<_>) = all.partition(|set| set.role == Role::Movement);
    let weapons: Vec<_> = others.into_iter().filter(|set| set.role == Role::Weapon).collect();
    // A few of each, far apart in the list.
    let some = |sets: Vec<&'static AnimationSet<Label>>, count: usize| {
        let step = sets.len() / count;
        sets.into_iter().step_by(step).take(count).collect::<Vec<_>>()
    };
    [some(walks, 2), some(weapons, 4)].concat()
}

fn ours_after(graph: &mut Graph, seconds: f32) -> Vec<String> {
    let events = graph.step(seconds);
    let events = events.iter().map(|event| format!("event {} {}", event.name, event.payload));
    let mut lines: Vec<_> = events.collect();
    lines.extend(graph.states().iter().map(|state| {
        format!("state {} {} {} {:?} {}", state.machine, state.id, state.name, state.time, state.transitions)
    }));
    lines.extend(graph.clips().iter().map(|clip| {
        format!("clip {} {:?} {:?} {:?} {:?}", clip.name, clip.speed, clip.weight, clip.motion_weight, clip.time)
    }));
    lines.into_iter().map(|line| line.to_ascii_lowercase()).collect()
}

fn theirs_after(character: &mut Character, seconds: f32) -> Vec<String> {
    character.forget_removed();
    let events = character.step(seconds);
    let events = events.iter().map(|event| format!("event {} {}", event.name, event.payload));
    let mut lines: Vec<_> = events.collect();
    lines.extend(character.states().iter().map(|state| {
        format!("state {} {} {} {:?} {}", state.machine, state.id, state.name, state.time, state.transitions)
    }));
    lines.extend(character.clips().iter().map(|clip| {
        format!("clip {} {:?} {:?} {:?} {:?}", clip.name, clip.speed, clip.weight, clip.motion_weight, clip.time)
    }));
    lines.into_iter().map(|line| line.to_ascii_lowercase()).collect()
}

#[test]
#[ignore = "needs the game"]
fn graphs_take_each_others_place_as_in_the_game() {
    const STEPS: usize = 1200;
    let mut game = game();
    game.behaviors();
    let mut happened = Happened::default();
    let runs = env::var("F4_GRAPH_RUNS").map_or(3, |runs| runs.parse().expect("F4_GRAPH_RUNS is a number"));
    for run in 0..runs {
        let dice = game.random(SEED + run).number();
        let behaviors = game.behaviors();
        let files = &mut |path: &str| Ok(behaviors.file(&format!(r"Meshes\{path}")));
        let project = Project::load(PERSON, files).unwrap();
        let mut theirs = behaviors.character(PERSON).unwrap();
        let mut ours = Graph::new(&project, dice);
        let sets: Vec<_> = sets()
            .into_iter()
            .map(|set| {
                let folders: Vec<&str> = set.folders.iter().map(String::as_str).collect();
                (set, Behavior::load(&set.behavior, &folders, files).unwrap(), folders)
            })
            .collect();
        // Who has a graph gives it back as often as they asked for it, and no more: the game counts below 0 then.
        let mut held = vec![Vec::new(); sets.len()];
        let mut random = Random::new(run);
        let entrances: Vec<_> = ours.events().filter(|event| event.starts_with("g_")).map(str::to_owned).collect();
        let events: Vec<_> = ours.events().map(str::to_owned).collect();
        for step in 0..STEPS {
            if step < 3 || random.below(12) == 0 {
                let which = random.below(sets.len() as u32) as usize;
                let (set, behavior, folders) = &sets[which];
                if random.below(5) < 3 {
                    held[which].push(theirs.add_graph(&set.behavior, folders).unwrap());
                    assert!(ours.add(behavior));
                    happened.added += 1;
                } else if let Some(number) = held[which].pop() {
                    happened.removed_while_playing += usize::from(ours.is_playing(behavior));
                    assert!(ours.remove(behavior) && theirs.remove_graph(number), "run {run}, step {step}: {set:?}");
                    happened.removed += 1;
                }
            }
            if random.below(3) == 0 {
                let from = if random.below(2) == 0 { &entrances } else { &events };
                let event = &from[random.below(from.len() as u32) as usize];
                let is_used = ours.send(event);
                assert_eq!(is_used, theirs.send(event), "run {run}, step {step}: {event}");
                happened.used_events += usize::from(is_used);
            }
            let seconds = [1.0 / 60.0, 1.0 / 30.0, 0.2][random.below(3) as usize];
            let (after, expected) = (ours_after(&mut ours, seconds), theirs_after(&mut theirs, seconds));
            let differ: Vec<_> = after.iter().zip(&expected).filter(|(ours, theirs)| ours != theirs).collect();
            assert!(
                differ.is_empty() && after.len() == expected.len(),
                "run {run}, step {step}, {} lines and {}: {differ:#?}",
                after.len(),
                expected.len()
            );
            happened.machines.extend(ours.states().into_iter().map(|state| state.machine));
        }
    }
    assert!(happened.added > 100 && happened.removed > 60 && happened.removed_while_playing > 10, "{happened:?}");
    assert!(happened.used_events > 200 && happened.machines.len() > 20, "{happened:?}");
}
