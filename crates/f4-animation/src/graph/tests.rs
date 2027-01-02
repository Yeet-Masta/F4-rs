//! Whole graphs, made by hand. That real ones act as in the original is shown by `f4-oracle`.

use std::{collections::HashMap, sync::Arc};

use super::{
    Event, Graph, PlayedClip, Project,
    curve::Curve,
    family::{Family, GraphInfo, Source},
    machines::Machines,
    names::{LocalEvent, LocalVariable, Names},
    node::*,
    project::Properties,
    read::EventFlags,
    variables,
};

const GO: LocalEvent = LocalEvent(0);
const ARRIVED: LocalEvent = LocalEvent(1);
const BACK: LocalEvent = LocalEvent(2);
const NAMES: [&str; 3] = ["Go", "Arrived", "Back"];

/// A graph with a variable `Place`, whose first node is the one that `add` gives.
fn project(add: impl FnOnce(&mut Family) -> LocalNode) -> Project {
    let mut family = Family {
        nodes: Vec::new(),
        root: LocalNode(0),
        graphs: vec![GraphInfo {
            events: (0..NAMES.len() as u32).map(|event| (LocalEvent(event), EventFlags::empty())).collect(),
        }],
        events: Names::default(),
        variables: Names::default(),
        starts: vec![(variables::Kind::Real, 0)],
        properties: Names::default(),
        clips: HashMap::new(),
        machines: Machines::default(),
        added: None,
    };
    for name in NAMES {
        family.events.add(name);
    }
    family.variables.add("Place");
    let root = add(&mut family);
    family.root = node(&mut family, "Graph", Kind::Graph { root });
    family.machines = Machines::of(&family);
    Project {
        family: Arc::new(family),
        listens: Listens::Both,
        properties: Arc::new(Properties::default()),
        mirrored: Arc::default(),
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
        let child = |generator, weight| BlendChild { generator: Some(generator), weight, motion_weight: 1.0 };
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
