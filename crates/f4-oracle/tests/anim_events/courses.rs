//! Where the clip after an event leads somebody, and when.

use f4_animation::{
    idles::{
        files::{Course, Known},
        interactions::Files,
    },
    library::GraphId,
};
use f4_core::{name::Name, random::Random};
use f4_oracle::game::{Game, game};
use glam::{Quat, Vec3};

use crate::{
    original::{Address, Scrap, Text},
    stage::Stage,
    world::some,
};

/// A clip with its animation, and what a graph would know about it: a `UtilsClipData`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Played {
    clip: Address,
    track: Address,
    _weight_and_speed: [f32; 2],
    _a: u64,
}

fn original(game: &Game, graph: GraphId, behavior: Name, event: Name) -> Option<Scrap<Played>> {
    type Find = unsafe extern "win64" fn(*const u64, *const Text, *const Text, *mut Scrap<Played>) -> bool;
    let mut clips = Scrap::empty();
    // SAFETY: the signature of `GetStoredClipInfoFromEvent`.
    let is_found = unsafe {
        let find: Find = game.function(0x1_407f_fd20);
        find(&graph.0, &Text::new(&event), &Text::new(&behavior), &raw mut clips)
    };
    is_found.then_some(clips)
}

fn original_at(game: &Game, clips: &Scrap<Played>, time: f32) -> Option<(Vec3, Quat)> {
    type At = unsafe extern "win64" fn(*const Scrap<Played>, f32, *mut Vec3, *mut [f32; 4]) -> bool;
    let (mut place, mut turn) = (Vec3::ZERO, [0.0; 4]);
    // SAFETY: the signature of `SumAnimationDataToTime`.
    let is_known = unsafe { game.function::<At>(0x1_407f_fe10)(clips, time, &raw mut place, &raw mut turn) };
    let [w, x, y, z] = turn;
    // The game makes turns only nearly as long as they should be.
    let turn = Quat::from_xyzw(x, y, z, w);
    assert!((turn.length() - 1.0).abs() < 0.002, "{turn}");
    is_known.then(|| (place, turn.normalize()))
}

#[test]
#[ignore = "needs the game and its files"]
fn clips_after_events_lead_to_the_same_place() {
    type Duration = unsafe extern "win64" fn(*const Scrap<Played>) -> f32;
    type EventTime = unsafe extern "win64" fn(*const Scrap<Played>, *const Text, *mut f32, bool) -> bool;

    let mut game = game();
    let stage = Stage::new(&mut game);
    let files = Known { events: &stage.events, clips: &stage.clips, exists: |_: &str| false };
    let mut graphs: Vec<_> = stage.clips.graphs().collect();
    graphs.sort_unstable_by_key(|(id, _)| *id);
    let random = &mut Random::new(37);
    let (mut found, mut missing, mut mirrored, mut turned, mut steps) = (0, 0, 0, 0, 0);
    for (graph, behavior) in some(graphs, 120) {
        for event in stage.events.of(behavior) {
            let theirs = original(&game, graph, behavior, event.name);
            let clip = files.clip_for(behavior, event.name).filter(|&clip| files.has_clip(graph, clip, None));
            assert_eq!(clip.is_some(), theirs.is_some(), "{graph} {event:?}");
            let (Some(clip), Some(theirs)) = (clip, theirs) else {
                missing += 1;
                continue;
            };
            let clip = stage.clips.find(graph, clip, None).unwrap();
            let course = Course(clip);
            // SAFETY: the signature of `GetAnimationEndTime`.
            assert_eq!(course.duration(), unsafe { game.function::<Duration>(0x1_4080_0140)(&raw const theirs) });
            for time in [course.duration(), 0.0, random.unit() * course.duration()] {
                let (place, turn) = course.at(time);
                let (their_place, their_turn) = original_at(&game, &theirs, time).unwrap();
                let is_same = place.abs_diff_eq(their_place, 0.001) && turn.dot(their_turn).abs() > 0.999_999;
                assert!(is_same, "{graph} {event:?} {time}: {place} {turn}, {their_place} {their_turn}");
                turned += usize::from(turn.w.abs() < 0.9);
            }
            // The game's own names of the events for both feet.
            for (foot, name) in [0x1_458d_5310, 0x1_458d_5318].into_iter().enumerate() {
                let mut time = 0.0;
                // SAFETY: the signature of `GetEventTimeFromClipData`.
                let is_there = unsafe {
                    let find: EventTime = game.function(0x1_4080_0120);
                    find(&raw const theirs, game.global(name), &raw mut time, false)
                };
                assert_eq!(course.steps()[foot], is_there.then_some(time));
                steps += usize::from(is_there);
            }
            found += 1;
            mirrored += usize::from(clip.clip.is_mirrored);
        }
    }
    println!("{found} clips, {mirrored} mirrored, {turned} turns, {steps} steps, {missing} events without one");
    assert!(found > 1_000 && turned > 100 && steps > 100 && missing > 10);
}
