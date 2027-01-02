//! Whole graphs, made by hand. That real ones act as in the original is shown by `f4-oracle`.

use std::{collections::HashMap, num::NonZeroU32, sync::Arc};

use super::{
    Behavior, Event, Graph, PlayedClip, Project,
    curve::Curve,
    family::{Family, Source},
    machines::Machines,
    names::{LocalEvent, LocalVariable, Names},
    node::*,
    project::{Body, Properties},
    read::EventFlags,
    variables,
};
use crate::{
    pose::Placement,
    skeleton::{Bone, Skeleton},
};

const GO: LocalEvent = LocalEvent(0);
const ARRIVED: LocalEvent = LocalEvent(1);
const BACK: LocalEvent = LocalEvent(2);
const NAMES: [&str; 3] = ["Go", "Arrived", "Back"];

/// A graph with the variables `Place` and `iState`, whose first node is the one that `add` gives.
fn project(add: impl FnOnce(&mut Family) -> LocalNode) -> Project {
    let mut family = Family {
        nodes: Vec::new(),
        root: LocalNode(0),
        graphs: vec![(0..NAMES.len() as u32).map(|event| (LocalEvent(event), EventFlags::empty())).collect()],
        events: Names::default(),
        variables: Names::default(),
        starts: vec![(variables::Kind::Real, 0), (variables::Kind::Integer, 0)],
        vectors: Vec::new(),
        grips: 0,
        properties: Names::default(),
        clips: HashMap::new(),
        machines: Machines::default(),
        added: None,
    };
    for name in NAMES {
        family.events.add(name);
    }
    family.variables.add("Place");
    family.variables.add("iState");
    let root = add(&mut family);
    family.root = node(&mut family, "Graph", Kind::Graph { root });
    family.machines = Machines::of(&family);
    Project {
        family: Arc::new(family),
        listens: Listens::Both,
        properties: Arc::new(Properties::default()),
        mirrored: Arc::default(),
        body: Arc::new(Body { skeleton: Skeleton::of(Vec::new()), mirror: None, feet: None, hands: None }),
    }
}

fn node(family: &mut Family, name: &str, kind: Kind) -> LocalNode {
    family.add(Node { name: name.into(), graph: 0, bindings: Bindings::default(), kind })
}

/// A clip that repeats an animation of a length.
fn clip(family: &mut Family, name: &str, duration: f32) -> LocalNode {
    let settings =
        ClipSettings { start_time: 0.0, speed: 1.0, enforced_duration: 0.0, user_part: 0.0, cropped: [0.0; 2] };
    let clip = Clip {
        animation: format!(r"Animations\{name}.hkt").into(),
        is_chosen_outside: false,
        settings,
        play: Play::Repeat,
        flags: ClipFlags::empty(),
        triggers: Box::default(),
    };
    let clip = node(family, name, Kind::Clip(clip));
    family.clips.insert(clip, Arc::new(Source { duration, ..Source::default() }));
    clip
}

fn fade(family: &mut Family, duration: f32) -> LocalNode {
    let way = TransitionKind::Fade {
        duration,
        start_part: 0.0,
        flags: FadeFlags::empty(),
        end: FadeEnd::AfterDuration,
        curve: Curve::Linear,
    };
    node(family, "Fade", Kind::Transition(Transition { way, to_self: ToSelf::Continue, listens: None }))
}

fn way(event: LocalEvent, to: i32, effect: Option<LocalNode>, flags: WayFlags) -> Way {
    let never = Window { enter_event: None, exit_event: None, enter_time: 0.0, exit_time: 0.0 };
    Way {
        event: Some(event),
        condition: None,
        effect,
        to,
        from_nested: 0,
        to_nested: 0,
        priority: 0,
        flags,
        trigger: never,
        begin: never,
    }
}

fn state(id: i32, name: &str, generator: LocalNode, ways: Vec<Way>) -> State {
    State {
        id,
        name: name.into(),
        generator: Some(generator),
        is_enabled: true,
        probability: 1.0,
        enter: Box::default(),
        exit: Box::default(),
        ways: ways.into(),
        tag: None,
    }
}

fn machine(family: &mut Family, name: &str, states: Vec<State>, wildcards: Vec<Way>) -> LocalNode {
    let machine = Machine {
        states: states.into(),
        wildcards: wildcards.into(),
        start: Start::Default,
        start_state: 1,
        restart: Restart::Stays,
        changed: Signal::default(),
        return_event: None,
        random_event: None,
        higher_event: None,
        lower_event: None,
        state_variable: None,
        wraps_around: false,
        most_transitions: 32,
    };
    node(family, name, Kind::Machine(machine))
}

fn weights(graph: &Graph) -> Vec<(String, f32, f32)> {
    let short = |clip: PlayedClip| (clip.name, clip.weight, clip.time);
    graph.clips().into_iter().map(short).collect()
}

fn played(name: &str, weight: f32, time: f32) -> (String, f32, f32) {
    (name.to_owned(), weight, time)
}

#[test]
fn an_event_leads_to_another_state() {
    let project = project(|family| {
        let (stand, walk, fade) = (clip(family, "Stand", 4.0), clip(family, "Walk", 1.0), fade(family, 0.5));
        let mut walks = state(2, "Walks", walk, Vec::new());
        walks.enter = [Signal { event: Some(ARRIVED), payload: Some(Payload("here".into())) }].into();
        let stands = state(1, "Stands", stand, vec![way(GO, 2, Some(fade), WayFlags::empty())]);
        machine(family, "Legs", vec![stands, walks], Vec::new())
    });
    let mut graph = Graph::new(&project, 1);
    assert_eq!(graph.step(0.25), []);
    assert_eq!(weights(&graph), [played("Stand", 1.0, 0.25)]);

    assert!(!graph.send("Back"), "nothing waits for it");
    assert!(!graph.send("Jump"), "nobody knows it");
    assert!(graph.send("GO"), "case does not matter");
    assert_eq!(graph.step(0.125), [Event { name: "Arrived".into(), payload: "here".into() }]);
    // The newer one comes first. A quarter of the fade is over.
    assert_eq!(weights(&graph), [played("Walk", 0.25, 0.125), played("Stand", 0.75, 0.375)]);
    let [legs] = graph.states().try_into().unwrap();
    assert_eq!((legs.machine.as_str(), legs.name.as_str(), legs.id), ("Legs", "Walks", 2));
    assert_eq!((legs.time, legs.transitions), (0.125, 1));

    graph.step(0.5);
    graph.step(0.0);
    assert_eq!(graph.states()[0].transitions, 0);
    assert_eq!(weights(&graph), [played("Walk", 1.0, 0.625)]);
}

/// A transition that counts everywhere leads into a state machine within another one, which is not active yet.
#[test]
fn an_event_leads_into_a_state_that_is_further_in() {
    let project = project(|family| {
        let [rest, lie, sit] = ["Rest", "Lie", "Sit"].map(|name| clip(family, name, 1.0));
        let inner = vec![state(1, "Lies", lie, Vec::new()), state(2, "Sits", sit, Vec::new())];
        let inner = machine(family, "Inner", inner, vec![way(GO, 2, None, WayFlags::IS_GLOBAL)]);
        let back = way(BACK, 1, None, WayFlags::IS_LOCAL);
        machine(
            family,
            "Outer",
            vec![state(1, "Rests", rest, Vec::new()), state(7, "In", inner, Vec::new())],
            vec![back],
        )
    });
    let mut graph = Graph::new(&project, 1);
    graph.step(0.25);
    assert_eq!(weights(&graph), [played("Rest", 1.0, 0.25)]);
    assert!(graph.send("Go"));
    let states: Vec<_> = graph.states().into_iter().map(|state| (state.machine, state.id)).collect();
    assert_eq!(states, [("Inner".to_owned(), 2), ("Outer".to_owned(), 7)]);
    graph.step(0.25);
    assert_eq!(weights(&graph), [played("Sit", 1.0, 0.25)]);
    assert!(graph.send("Back"));
    assert_eq!(graph.states().len(), 1);
}

#[test]
fn a_variable_chooses_between_two_of_a_line() {
    let project = project(|family| {
        let [slow, fast, fastest] = ["Slow", "Fast", "Fastest"].map(|name| clip(family, name, 1.0));
        let child = |generator, weight| BlendChild {
            generator: Some(generator),
            weight,
            motion_weight: 1.0,
            mask: Mask::default(),
        };
        let blend = node(
            family,
            "Speeds",
            Kind::Blend(Blend {
                children: [child(slow, 0.0), child(fastest, 30.0), child(fast, 10.0)].into(),
                place: 0.0,
                ends: [0.0; 2],
                leader: None,
                flags: BlendFlags::IS_LINE,
                finds_pose: None,
            }),
        );
        let binding = Binding {
            member: Member::BlendPlace,
            source: super::node::Source::Variable(LocalVariable(0)),
            kind: variables::Kind::Real,
            is_output: false,
        };
        family.nodes[blend.0 as usize].bindings = Bindings { all: [binding].into(), has_output: false };
        blend
    });
    let mut graph = Graph::new(&project, 1);
    graph.step(0.0);
    let names = |graph: &Graph| weights(graph).into_iter().map(|(name, weight, _)| (name, weight)).collect::<Vec<_>>();
    assert_eq!(names(&graph), [("Slow".to_owned(), 1.0)]);
    assert!(graph.set_real("place", 25.0));
    assert!(!graph.set_real("speed", 25.0));
    graph.step(0.0);
    assert_eq!(names(&graph), [("Fastest".to_owned(), 0.75), ("Fast".to_owned(), 0.25)]);
    graph.set_real("place", 99.0);
    graph.step(0.0);
    assert_eq!(names(&graph), [("Fastest".to_owned(), 1.0)]);
}

#[test]
fn clips_keep_quiet_about_some_events() {
    let project = project(|family| {
        // Of the events in the animation, the graph has to know them, and clips may have to keep quiet about them.
        family.graphs[0].insert(BACK, EventFlags::IS_SILENT);
        family.graphs[0].remove(&GO);
        let stand = clip(family, "Stand", 1.0);
        let notes = [(0.25, GO, None), (0.25, ARRIVED, None), (0.25, BACK, None)].into();
        family.clips.insert(stand, Arc::new(Source { duration: 1.0, is_additive: false, notes, animation: None }));
        stand
    });
    let events = Graph::new(&project, 1).step(0.5);
    assert_eq!(events, [Event { name: "Arrived".into(), payload: String::new() }]);
}

#[test]
fn what_is_added_does_not_change_how_fast_others_play() {
    let times = |is_additive| {
        let project = project(|family| {
            family.graphs[0].insert(GO, EventFlags::IS_MARK);
            let children = [("Walk", 2.0), ("Breathe", 1.0)].map(|(name, duration)| {
                let clip = clip(family, name, duration);
                let is_additive = is_additive && name == "Breathe";
                family.clips.insert(
                    clip,
                    Arc::new(Source { duration, is_additive, notes: [(duration, GO, None)].into(), animation: None }),
                );
                BlendChild { generator: Some(clip), weight: 0.5, motion_weight: 1.0, mask: Mask::default() }
            });
            let blend = Blend {
                children: children.into(),
                place: 0.0,
                ends: [0.0; 2],
                leader: None,
                flags: BlendFlags::KEEPS_STEP,
                finds_pose: None,
            };
            node(family, "Both", Kind::Blend(blend))
        });
        let mut graph = Graph::new(&project, 1);
        graph.step(0.75);
        graph.clips().iter().map(|clip| clip.time).collect::<Vec<_>>()
    };
    // Both reach their ends together: after the mean of both lengths, or after that of the walk.
    assert_eq!(times(false), [1.0, 0.5]);
    assert_eq!(times(true), [0.75, 0.375]);
}

#[test]
fn a_choice_can_be_made_once_for_all() {
    let chosen = |can_change| {
        let project = project(|family| {
            let generators = ["One", "Two"].map(|name| Some(clip(family, name, 1.0))).into();
            let choice =
                node(family, "Choice", Kind::Selector(Selector { generators, selected: 1, can_change, effect: None }));
            let binding = Binding {
                member: Member::Selected,
                source: super::node::Source::Variable(LocalVariable(1)),
                kind: variables::Kind::Integer,
                is_output: false,
            };
            family.nodes[choice.0 as usize].bindings = Bindings { all: [binding].into(), has_output: false };
            family.starts[1].1 = 1;
            choice
        });
        let mut graph = Graph::new(&project, 1);
        let before = weights(&graph)[0].0.clone();
        graph.set_integer("iState", 0);
        graph.step(0.0);
        [before, weights(&graph)[0].0.clone()]
    };
    assert_eq!(chosen(true), ["Two", "One"]);
    assert_eq!(chosen(false), ["Two", "Two"]);
}

/// Something with a modifier, which is on as long as `iState` is not 0.
fn modified(family: &mut Family, generator: LocalNode, modifier: Modifier) -> LocalNode {
    let modifier = node(family, "Modifier", Kind::Modifier { is_enabled: true, modifier });
    let binding = Binding {
        member: Member::IsEnabled,
        source: super::node::Source::Variable(LocalVariable(1)),
        kind: variables::Kind::Integer,
        is_output: false,
    };
    family.nodes[modifier.0 as usize].bindings = Bindings { all: [binding].into(), has_output: false };
    family.starts[1].1 = 1;
    node(family, "Modified", Kind::Modified { generator: Some(generator), modifier: Some(modifier) })
}

fn signal(event: LocalEvent) -> Signal {
    Signal { event: Some(event), payload: None }
}

/// Whether an alarm of half a second rings in steps that take `seconds`, with the modifier on or off.
fn rings(ends_when_off: bool, steps: [(i32, f32); 4]) -> [bool; 4] {
    let project = project(|family| {
        let stand = clip(family, "Stand", 4.0);
        let alarm = Modifier::Alarm { after: 0.5, sent: signal(ARRIVED), repeats: false, ends_when_off };
        modified(family, stand, alarm)
    });
    let mut graph = Graph::new(&project, 1);
    steps.map(|(is_on, seconds)| {
        graph.set_integer("iState", is_on);
        !graph.step(seconds).is_empty()
    })
}

#[test]
fn a_modifier_that_was_off_begins_again() {
    let steps = [(1, 0.375), (0, 0.25), (1, 0.375), (1, 0.375)];
    assert_eq!(rings(true, steps), [false, false, false, true]);
}

#[test]
fn some_modifiers_go_on_where_they_were() {
    let steps = [(1, 0.375), (0, 0.25), (1, 0.375), (1, 0.375)];
    assert_eq!(rings(false, steps), [false, false, true, false]);
    // One that rang does not ring again.
    assert_eq!(rings(false, [(1, 0.625), (0, 0.25), (1, 0.625), (1, 0.625)]), [true, false, false, false]);
}

/// Each time that the event comes, the machine goes one state up, and the event is sent once more.
#[test]
fn events_that_lead_to_themselves_come_to_an_end() {
    let project = project(|family| {
        let states = (1..=20).map(|id| {
            let stand = clip(family, "Stand", 1.0);
            state(id, "Step", stand, Vec::new())
        });
        let states = states.collect();
        let stairs = machine(family, "Stairs", states, Vec::new());
        if let Kind::Machine(machine) = &mut family.nodes[stairs.0 as usize].kind {
            machine.higher_event = Some(GO);
        }
        let again = Modifier::EveryNth {
            wanted: Some(GO),
            sent: signal(GO),
            count: 1,
            least: 1,
            period: Some(NonZeroU32::MIN),
        };
        modified(family, stairs, again)
    });
    let mut graph = Graph::new(&project, 1);
    graph.send("Go");
    // Once for what was sent, and five times for what came of it.
    assert_eq!(graph.states()[0].id, 7);
}

#[test]
fn of_two_that_matter_as_much_the_one_that_need_not_wait_is_taken() {
    let project = project(|family| {
        let [stand, sit, walk] = ["Stand", "Sit", "Walk"].map(|name| clip(family, name, 4.0));
        let ways = vec![way(GO, 2, None, WayFlags::BEGINS_AT_END), way(GO, 3, None, WayFlags::empty())];
        let others = [state(2, "Sits", sit, Vec::new()), state(3, "Walks", walk, Vec::new())];
        let states = [state(1, "Stands", stand, ways)].into_iter().chain(others).collect();
        machine(family, "Legs", states, Vec::new())
    });
    let mut graph = Graph::new(&project, 1);
    graph.step(0.25);
    assert!(graph.send("Go"));
    assert_eq!(graph.states()[0].name, "Walks");
}

/// Something plays between two others: it takes a quarter of a second to come, and as long to go.
#[test]
fn something_can_play_between_two_states() {
    let project = project(|family| {
        let [stand, rise, walk] =
            [("Stand", 4.0), ("Rise", 1.0), ("Walk", 2.0)].map(|(name, duration)| clip(family, name, duration));
        let through =
            TransitionKind::Through { generator: Some(rise), fade_in: 0.25, fade_out: 0.25, keeps_step: false };
        let through = Transition { way: through, to_self: ToSelf::Continue, listens: None };
        let through = node(family, "Rises", Kind::Transition(through));
        let stands = state(1, "Stands", stand, vec![way(GO, 2, Some(through), WayFlags::empty())]);
        machine(family, "Legs", vec![stands, state(2, "Walks", walk, Vec::new())], Vec::new())
    });
    let mut graph = Graph::new(&project, 1);
    graph.step(0.5);
    assert!(graph.send("Go"));
    let mut after = |seconds| {
        graph.step(seconds);
        graph.clips().into_iter().map(|clip| (clip.name, clip.time)).collect::<Vec<_>>()
    };
    let at = |name: &str, time: f32| (name.to_owned(), time);
    // What it leads to is there already, but waits at its start.
    assert_eq!(after(0.125), [at("Stand", 0.625), at("Rise", 0.125), at("Walk", 0.0)]);
    assert_eq!(after(0.375), [at("Rise", 0.5), at("Walk", 0.0)]);
    assert_eq!(after(0.375), [at("Walk", 0.0), at("Rise", 0.875)]);
    after(0.125);
    assert_eq!(after(0.125), [at("Walk", 0.25)]);
}

/// What plays between two states can play already. Then it begins again, even if what the transition leads to would go on.
#[test]
fn what_plays_between_begins_again() {
    let time_after = |to_self| {
        let project = project(|family| {
            let [rise, walk] = [("Rise", 2.0), ("Walk", 2.0)].map(|(name, duration)| clip(family, name, duration));
            let between =
                TransitionKind::Through { generator: Some(rise), fade_in: 0.25, fade_out: 0.25, keeps_step: false };
            let rises = node(family, "Rises", Kind::Transition(Transition { way: between, to_self, listens: None }));
            let lies = state(1, "Lies", rise, vec![way(GO, 2, Some(rises), WayFlags::empty())]);
            machine(family, "Legs", vec![lies, state(2, "Walks", walk, Vec::new())], Vec::new())
        });
        let mut graph = Graph::new(&project, 1);
        graph.step(0.5);
        assert!(graph.send("Go"));
        graph.step(0.125);
        graph.clips().into_iter().find(|clip| clip.name == "Rise").map(|clip| clip.time)
    };
    let times = [ToSelf::Continue, ToSelf::IfCyclic, ToSelf::Blend, ToSelf::Reset].map(time_after);
    assert_eq!(times, [Some(0.125); 4]);
}

/// A graph with a pose gives the same events as one without, and without animations everything stays at rest.
#[test]
fn a_pose_changes_nothing_else() {
    let mut project = project(|family| {
        let stand = clip(family, "Stand", 4.0);
        let alarm = Modifier::Alarm { after: 0.5, sent: signal(ARRIVED), repeats: false, ends_when_off: false };
        modified(family, stand, alarm)
    });
    let bone = |x| Bone {
        name: f4_core::name::Name::new("Bone"),
        parent: None,
        rest: Placement { translation: glam::Vec3::splat(x), ..Placement::IDENTITY },
        is_position_locked: false,
    };
    project.body =
        Arc::new(Body { skeleton: Skeleton::of(vec![bone(1.0), bone(2.0)]), mirror: None, feet: None, hands: None });
    let (mut seen, mut unseen) = (Graph::new(&project, 1), Graph::new(&project, 1));
    for _ in 0..4 {
        let played = seen.play(0.25);
        assert_eq!(played.events, unseen.step(0.25));
        assert_eq!((played.motion, played.pose), (Placement::IDENTITY, project.skeleton().rest_pose()));
    }
    assert_eq!(seen.clips(), unseen.clips());
}

#[test]
fn the_state_with_the_highest_priority_counts_for_the_character() {
    let project = project(|family| {
        let mut tagged = |name: &str, state_of_all, priority| {
            let [with, without] = ["With", "Without"].map(|name| clip(family, name, 1.0));
            let mut first = state(1, "First", with, vec![way(GO, 2, None, WayFlags::empty())]);
            first.tag = Some(Tag { state: state_of_all, priority });
            if priority == 1 {
                first.ways = Box::default();
            }
            machine(family, name, vec![first, state(2, "Second", without, Vec::new())], Vec::new())
        };
        let machines = [tagged("Low", 5, 1), tagged("High", 7, 2)];
        let child = |generator| BlendChild {
            generator: Some(generator),
            weight: 1.0,
            motion_weight: 1.0,
            mask: Mask::default(),
        };
        let blend = Blend {
            children: machines.map(child).into(),
            place: 0.0,
            ends: [0.0; 2],
            leader: None,
            flags: BlendFlags::empty(),
            finds_pose: None,
        };
        node(family, "Both", Kind::Blend(blend))
    });
    let mut graph = Graph::new(&project, 1);
    graph.step(0.25);
    assert_eq!(graph.integer("iState"), Some(7));
    assert!(graph.send("Go"));
    assert_eq!(graph.integer("iState"), Some(5));
}

#[test]
fn graphs_within_themselves_are_refused() {
    let mut family = Arc::unwrap_or_clone(project(|family| clip(family, "Stand", 1.0)).family);
    let first = node(&mut family, "First", Kind::Rest);
    let second = node(&mut family, "Second", Kind::Wrapper { child: Some(first) });
    assert!(family.check_depth().is_ok());
    family.nodes[first.0 as usize].kind = Kind::Wrapper { child: Some(second) };
    assert!(family.check_depth().is_err());

    family.nodes[first.0 as usize].kind = Kind::Rest;
    let mut last = second;
    for _ in 0..1000 {
        last = node(&mut family, "Deeper", Kind::Wrapper { child: Some(last) });
    }
    assert!(family.check_depth().is_err());
}

/// A graph that others can be added to, and one such graph with a clip of this name, which `Go` leads to.
fn with_place_for_others() -> Project {
    project(|family| {
        let rest = clip(family, "Rest", 1.0);
        let place = node(family, "Others", Kind::Added { rest });
        family.added = Some(place);
        place
    })
}

fn other(name: &str) -> Behavior {
    let other = project(|family| {
        let clip = clip(family, name, 1.0);
        machine(family, name, vec![state(1, name, clip, Vec::new())], vec![way(GO, 1, None, WayFlags::IS_GLOBAL)])
    });
    Behavior(other.family)
}

fn playing(graph: &mut Graph) -> Vec<String> {
    graph.step(0.25);
    weights(graph).into_iter().map(|(name, ..)| name).collect()
}

#[test]
fn graphs_come_and_go_while_others_play() {
    let mut graph = Graph::new(&with_place_for_others(), 1);
    let [walk, rifle, pistol] = ["Walk", "Rifle", "Pistol"].map(other);
    assert!(graph.takes_others());
    assert_eq!(playing(&mut graph), ["Rest"]);
    assert!(!graph.send("Go"));
    assert!(graph.add(&walk) && graph.add(&rifle));
    // Both know the event, and the last one gets it.
    assert!(graph.send("Go"));
    assert_eq!(playing(&mut graph), ["Rifle"]);
    assert!(graph.is_playing(&rifle) && !graph.is_playing(&walk));

    // It goes on although it was taken away, but nothing leads to it any more.
    assert!(graph.remove(&rifle));
    assert!(!graph.remove(&rifle));
    assert_eq!(playing(&mut graph), ["Rifle"]);
    assert!(graph.send("Go"));
    assert_eq!(playing(&mut graph), ["Walk"]);
    assert!(!graph.is_playing(&rifle));

    // Another one takes its place.
    assert!(graph.add(&pistol));
    assert_eq!(graph.parts.len(), 3);
    assert!(graph.send("Go"));
    assert_eq!(playing(&mut graph), ["Pistol"]);
}

#[test]
fn a_graph_stays_for_all_who_want_it() {
    let mut graph = Graph::new(&with_place_for_others(), 1);
    let walk = other("Walk");
    assert!(graph.add(&walk) && graph.add(&walk));
    assert!(graph.remove(&walk));
    assert!(graph.send("Go"));
    assert_eq!(playing(&mut graph), ["Walk"]);
    assert!(graph.remove(&walk));
    // Somebody wants it again before it has ended.
    assert!(graph.add(&walk));
    assert_eq!(graph.parts.len(), 2);
    assert!(graph.remove(&walk) && !graph.remove(&walk));
}

#[test]
fn graphs_without_a_place_take_no_others() {
    let mut graph = Graph::new(&project(|family| clip(family, "Rest", 1.0)), 1);
    let walk = other("Walk");
    assert!(!graph.takes_others() && !graph.add(&walk) && !graph.remove(&walk) && !graph.is_playing(&walk));
}
