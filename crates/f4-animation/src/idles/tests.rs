use f4_core::name::Name;

use super::{
    Idle, IdleFlags, IdleTrees, Parent, Sequence, Wish,
    interactions::{Files, Graph, GraphEvent, Interaction, Sex, attacks, find, own_graphs, sets_for},
    waiting::{Follows, Waiting},
};
use crate::library::{AnimationSet, GraphId, LabelKind, Races, Role};

const JUMP: char = 'J';

fn graph() -> Name {
    Name::new(r"Actors\Character\Behaviors\Root.hkx")
}

/// An idle with an event below another one.
fn below(parent: u32, previous: Option<u32>) -> Idle<u32, char> {
    Idle {
        graph: Some(graph()),
        event: Some(Name::new("Event")),
        animation: None,
        parent: Some(Parent::Idle(parent)),
        previous,
        flags: IdleFlags::empty(),
        is_deleted: false,
    }
}

/// The first idle of the tree for jumping, without an event.
fn root() -> Idle<u32, char> {
    Idle { event: None, parent: Some(Parent::Action(JUMP)), ..below(0, None) }
}

fn wish<'a>(graphs: &'a [Name], resting: &'a [u32]) -> Wish<'a, u32, char> {
    Wish { graphs, action: JUMP, resting }
}

#[test]
fn idles_follow_the_ones_that_they_name() {
    // 4 comes before 2 and 3 although it is read last, and nothing names what 9 follows.
    let trees = IdleTrees::new([
        (1, root()),
        (2, below(1, Some(4))),
        (3, below(1, Some(2))),
        (9, below(1, Some(77))),
        (4, below(1, None)),
    ]);
    let order = trees.below(1);
    assert_eq!(order.iter().filter(|&&id| id != 9).collect::<Vec<_>>(), [&4, &2, &3]);
    assert!(order.contains(&9));
}

#[test]
fn circles_come_to_an_end() {
    let trees = IdleTrees::new([
        (1, root()),
        (2, below(1, Some(3))),
        (3, below(1, Some(2))),
        (4, below(5, None)),
        (5, below(4, None)),
        (6, below(6, None)),
    ]);
    assert_eq!(trees.below(1).len(), 2);
    assert!(trees.is_possible(4, |_| true) && trees.is_possible(5, |_| true) && trees.is_possible(6, |_| true));
}

#[test]
fn the_deepest_of_the_first_that_fit_is_played() {
    let trees = IdleTrees::new([
        (1, root()),
        (2, below(1, None)),
        (3, below(1, Some(2))),
        (4, below(3, None)),
        (5, below(1, Some(3))),
    ]);
    let graphs = [graph()];
    assert_eq!(trees.choose(&wish(&graphs, &[]), |_| true), Some(2));
    assert_eq!(trees.choose(&wish(&graphs, &[2]), |_| true), Some(4), "2 has to rest");
    assert_eq!(trees.choose(&wish(&graphs, &[]), |id| !matches!(id, 2 | 4)), Some(3));
    assert_eq!(trees.choose(&wish(&graphs, &[]), |id| id != 1), None);
    assert_eq!(trees.all(&graphs, JUMP, |id| id != 2), [3, 4, 5]);
    assert!(!trees.is_possible(4, |id| id != 3));
    assert!(trees.has_action(&graphs, JUMP) && !trees.has_action(&graphs, 'K'));
}

#[test]
fn an_idle_can_end_the_search() {
    let blocking = Idle { event: None, flags: IdleFlags::BLOCKS, ..below(1, None) };
    let trees = IdleTrees::new([(1, root()), (2, blocking), (3, below(1, Some(2)))]);
    assert_eq!(trees.choose(&wish(&[graph()], &[]), |_| true), None);
    assert_eq!(trees.choose(&wish(&[graph()], &[]), |id| id != 2), Some(3));
}

#[test]
fn steps_come_one_after_the_other() {
    let steps = Idle { event: None, flags: IdleFlags::SEQUENCE, ..below(1, None) };
    let trees = IdleTrees::new([(1, root()), (2, steps), (3, below(2, None)), (4, below(2, Some(3)))]);
    let mut sequence = None;
    let graphs = [graph()];
    let mut next = || (trees.next(&mut sequence, &wish(&graphs, &[]), |_| true), sequence);
    assert_eq!(next(), (Some(3), Some(Sequence { idle: 2, next: 1 })));
    assert_eq!(next(), (Some(4), None));
    assert_eq!(next().0, Some(3), "it begins again");
}

#[test]
fn markers_are_for_those_who_can_do_something() {
    let trees = IdleTrees::new([(1, root()), (2, below(1, None)), (3, below(1, Some(2)))]);
    let possible = |knows: u32, holds: u32| -> Vec<u32> {
        trees.possible([1, 2, 3], move |id| id >= knows, move |id| id != holds).collect()
    };
    assert_eq!(possible(0, 0), [2, 3], "1 has no event");
    assert_eq!(possible(3, 0), [3]);
    assert_eq!(possible(0, 1), [0; 0], "all are below 1");
    let is_any = |listed: &[u32]| trees.is_any_possible(listed.to_vec(), |_| false, |_| true);
    assert!(is_any(&[]) && is_any(&[1]) && !is_any(&[1, 2]));
}

#[test]
fn what_waits_goes_on_when_the_graph_says_so() {
    assert_eq!(Follows::after("JumpUp", true), Follows::Waits);
    assert_eq!(Follows::after("na_Turn", true), Follows::AtOnce);
    assert_eq!(Follows::after("JumpUp", false), Follows::Nothing);
    let mut waiting = Waiting::default();
    waiting.add(Name::new("JumpUp"), 1);
    waiting.add(Name::new("JumpUp"), 2);
    assert_eq!(waiting.take("JumpUp"), None);
    assert_eq!(waiting.take("_End"), None);
    assert_eq!(waiting.take("jumpup_end"), Some(2));
    assert!(waiting.is_empty());
}

#[test]
fn a_set_for_a_chair_wants_the_most_labels() {
    let set = |name: &str, labels: &[u32], target_labels: &[u32]| AnimationSet {
        behavior: Name::new(name),
        role: Role::Furniture,
        is_first_person: false,
        labels: labels.to_vec(),
        target_labels: target_labels.to_vec(),
        folders: Vec::new(),
    };
    let mut races = Races::default();
    for set in
        [set("chair", &[], &[1]), set("bar stool", &[], &[1, 2]), set("tired", &[5], &[1]), set("old", &[6], &[1])]
    {
        races.add('h', 'h', set, |_| LabelKind::Other);
    }
    let found = |user: Option<&[u32]>, used: Option<&[u32]>| -> Vec<Name> {
        let sets = sets_for(&races, 'h', Role::Furniture, false, user, used);
        sets.iter().map(|set| set.behavior).collect()
    };
    assert_eq!(found(Some(&[]), Some(&[1])), ["chair"].map(Name::new));
    assert_eq!(found(Some(&[]), Some(&[2, 1])), ["bar stool"].map(Name::new));
    assert_eq!(found(Some(&[5, 6]), Some(&[2, 1])), ["tired", "old"].map(Name::new));
    assert_eq!(found(None, Some(&[1])), ["tired", "old", "chair"].map(Name::new), "whoever it is");
    assert_eq!(found(Some(&[]), None), []);
    assert_eq!(found(None, None).len(), 4);
}

/// Graphs that have a clip for each event, and one folder with one file.
struct OneFile;

impl Files for OneFile {
    fn clip_for(&self, _: Name, event: Name) -> Option<Name> {
        Some(event)
    }

    fn has_clip(&self, graph: GraphId, _: Name, _: Option<Name>) -> bool {
        graph != GraphId(1 << 32 | 3)
    }

    fn exists(&self, path: &str) -> bool {
        path == r"Chair\Sit.hkx"
    }
}

#[test]
fn idles_of_the_body_count_for_what_one_uses() {
    let number = |id: u64| GraphId(1 << 32 | id);
    let graph = |id, idles: &str, folders: &[&str]| Graph {
        id: number(id),
        behavior: Name::new("Behavior"),
        idles: Name::new(idles),
        folders: folders.iter().map(|&folder| folder.to_owned()).collect(),
    };
    let animation = Some(r"$(Subgraph)\Sit.hkx".to_owned());
    let trees = IdleTrees::new([
        (1, Idle { graph: Some(Name::new("Body")), event: Some(Name::new("Sit")), animation, ..root() }),
        (2, Idle { graph: Some(Name::new("Chair")), event: Some(Name::new("Stay")), ..root() }),
    ]);
    let body = graph(1, "Body", &[]);
    let chair = graph(2, "Chair", &["Stool", "Chair"]);
    let clip = |idle, clip: &str, animation: Option<&str>| Interaction {
        idle,
        graph: number(2),
        clip: Name::new(clip),
        animation: animation.map(str::to_owned),
    };
    let found = find(&trees, &[body.clone(), chair.clone()], JUMP, &OneFile, |_| true);
    assert_eq!(found, [clip(1, "Sit", Some(r"Chair\Sit.hkx")), clip(2, "Stay", None)], "the body has no such file");
    let without_clip = Graph { id: number(3), ..chair };
    assert!(find(&trees, &[body, without_clip], JUMP, &OneFile, |_| true).is_empty());
}

#[test]
fn men_and_women_can_have_their_own_graph() {
    let graph = |id| Graph { id: GraphId(id), behavior: graph(), idles: graph(), folders: Vec::new() };
    let (man, woman) = (graph(1), graph(2));
    let ids = |bodies, move_alike, sex| -> Vec<u64> {
        own_graphs(bodies, move_alike, sex).iter().map(|graph| graph.id.0).collect()
    };
    assert_eq!(ids([Some(&man), Some(&woman)], false, None), [1, 2]);
    assert_eq!(ids([Some(&man), Some(&man)], false, None), [1]);
    assert_eq!(ids([Some(&man), Some(&woman)], false, Some(Sex::Female)), [2]);
    assert_eq!(ids([Some(&man), Some(&woman)], true, Some(Sex::Female)), [0; 0]);
    assert_eq!(ids([Some(&man), Some(&woman)], false, Some(Sex::Male)), [1]);
}

#[test]
fn attacks_are_events_with_a_clip() {
    let chair = Graph { id: GraphId(1), behavior: graph(), idles: graph(), folders: Vec::new() };
    let event = |name: &str, clips: &[&str]| GraphEvent {
        name: Name::new(name),
        clips: clips.iter().map(|clip| Name::new(clip)).collect(),
        is_motion_driven: false,
    };
    let events = |_| {
        vec![
            event("meleeStart", &["Swing", "Hit"]),
            event("SYNCATTACKleft", &["Bite"]),
            event("reload", &["Reload"]),
            event("meleeNothing", &[]),
        ]
    };
    let found = attacks(std::slice::from_ref(&chair), events, |_, _| true);
    assert_eq!(found.iter().map(|attack| &*attack.clip).collect::<Vec<_>>(), ["Swing", "Bite"]);
    assert!(attacks(&[chair], events, |_, clip| clip == Name::new("Hit")).is_empty(), "only the first clip counts");
}
