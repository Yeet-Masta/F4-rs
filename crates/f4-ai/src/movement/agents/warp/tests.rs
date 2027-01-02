use f4_forms::{Link, form::FormId};
use f4_navigation::{Footing, PathPoint, Stop};

use super::*;

fn room() -> Place {
    Place::Cell(Some(Link::new(FormId(0x800))))
}

/// A floor at height 0, or none.
struct Flat {
    is_there: bool,
}

impl Floor for Flat {
    fn is_on_mesh(&self, _: Vec3, _: Place, _: Moves) -> bool {
        self.is_there
    }

    fn height(&self, _: Vec3, _: Place, _: Moves) -> Option<f32> {
        self.is_there.then_some(0.0)
    }

    fn middle(&self, _: Vec3, _: Place) -> Option<Vec3> {
        Some(Vec3::splat(7.0))
    }

    fn closest(&self, position: Vec3, _: Place, _: Moves) -> Option<Vec3> {
        Some(position)
    }
}

/// The box of something in the middle of the screen.
const ON_SCREEN: [Vec3; 2] = [Vec3::splat(0.1), Vec3::splat(0.2)];

const FLOOR: Flat = Flat { is_there: true };
const NO_FLOOR: Flat = Flat { is_there: false };

fn traveler(x: f32) -> Traveler {
    let (position, moves) = (Vec3::X * x, Moves::WALK);
    Traveler { position, afloat: position, place: room(), moves, swims: false, radius: 30.0, height: 120.0 }
}

/// A straight path to the east.
fn path(places: &[f32], outcome: Outcome) -> Path {
    let at = |&x: &f32| PathPoint {
        footing: Footing::Unknown,
        position: Vec3::X * x,
        tangent: Vec3::ZERO,
        is_in_water: false,
        action: None,
        is_not_loaded: false,
    };
    let stop =
        |x: f32| Stop { position: Vec3::X * x, place: room(), mesh: None, triangle: None, is_exact: true, door: None };
    let ends = [places[0], places[places.len() - 1]];
    Path { stops: ends.map(stop).to_vec(), loaded: Some(0..=1), points: places.iter().map(at).collect(), outcome }
}

/// Somebody who has failed this often, and the last searches.
fn fail(warp: &mut Warp, times: usize, x: f32) -> Option<Searches> {
    let start = Start { position: Vec3::X * x, place: room(), heading: None };
    let request = Request::new(start, Destination::new(Vec3::X * 1000.0, room()));
    let walker = Walker::default();
    let failure = Failure { request: &request, walker: &walker, path: None, may_warp: true };
    let settings = WarpSettings::default();
    (0..times).fold(None, |_, _| warp.fail(&failure, &traveler(x), &Crowd::default(), &FLOOR, &settings))
}

fn frame(found: Option<Found<'_>>) -> Frame<'_> {
    Frame { seconds: 1.0, is_talking: false, is_seen: true, angles: Vec3::Z, found }
}

fn next(warp: &mut Warp, frame: &Frame<'_>, floor: &Flat) -> Option<Arrival> {
    warp.next(frame, &traveler(0.0), |_| ON_SCREEN, floor, &WarpSettings::default())
}

#[test]
fn searches_begin_after_three_failures_in_one_place() {
    let mut warp = Warp::default();
    assert_eq!(fail(&mut warp, 2, 0.0), None);
    assert_eq!(fail(&mut warp, 2, 51.0), None);
    let searches = fail(&mut warp, 1, 51.0).unwrap();
    assert_eq!((searches.back.request.start.position.x, searches.back.request.goal.position.x), (1000.0, 51.0));
    assert_eq!((searches.ahead.walker.radius, searches.ahead.request.goal.position.x), (5.0, 1000.0));
    assert_eq!(fail(&mut warp, 9, 51.0), None);
}

#[test]
fn they_get_to_the_path_when_nobody_looks_or_after_a_while() {
    let (back, ahead) = (path(&[1000.0, 500.0, 0.0], Outcome::Complete), path(&[0.0, 1000.0], Outcome::Complete));
    let begin = || {
        let mut warp = Warp::default();
        let round = fail(&mut warp, 3, 0.0).unwrap().round;
        let found = Found { round, back: &back, ahead: &ahead };
        assert_eq!(next(&mut warp, &frame(Some(found)), &FLOOR), None);
        assert_eq!(warp.stage(), Stage::Waits);
        warp
    };
    let mut warp = begin();
    assert_eq!([(); 3].map(|()| next(&mut warp, &frame(None), &FLOOR)), [None; 3]);
    let arrival = next(&mut warp, &frame(None), &FLOOR).unwrap();
    assert!((arrival.spot.position.x - 100.0).abs() <= 1.0, "{arrival:?}");

    let hidden = Frame { is_seen: false, ..frame(None) };
    let arrival = begin().next(
        &hidden,
        &traveler(0.0),
        |_| [Vec3::splat(2.0), Vec3::splat(3.0)],
        &FLOOR,
        &WarpSettings::default(),
    );
    assert!(arrival.is_some());

    // Another path keeps them where they are, until it fails as well.
    let mut warp = begin();
    warp.begin_path(false);
    assert_eq!([(); 5].map(|()| next(&mut warp, &frame(None), &FLOOR)), [None; 5]);
    assert_eq!(fail(&mut warp, 1, 0.0), None);
    assert!(next(&mut warp, &frame(None), &FLOOR).is_some());
}

#[test]
fn nobody_goes_where_even_the_thin_do_not_get() {
    let (back, ahead) = (path(&[1000.0, 0.0], Outcome::Complete), path(&[0.0, 10.0], Outcome::Incomplete));
    let stage_on = |floor: &Flat| {
        let mut warp = Warp::default();
        let round = fail(&mut warp, 3, 0.0).unwrap().round;
        next(&mut warp, &frame(Some(Found { round, back: &back, ahead: &ahead })), floor);
        (warp.stage(), warp.destination.position)
    };
    assert_eq!(stage_on(&FLOOR), (Stage::Idle, Vec3::MAX));
    assert_eq!(stage_on(&NO_FLOOR), (Stage::Waits, Vec3::splat(7.0)));
}

#[test]
fn results_of_earlier_searches_do_not_count() {
    let complete = path(&[0.0, 1000.0], Outcome::Complete);
    let mut warp = Warp::default();
    let round = fail(&mut warp, 3, 0.0).unwrap().round;
    warp.end_path(false);
    fail(&mut warp, 3, 0.0).unwrap();
    let found = Found { round, back: &complete, ahead: &complete };
    next(&mut warp, &frame(Some(found)), &FLOOR);
    assert_eq!(warp.stage(), Stage::Searches);
}

#[test]
fn what_is_below_the_middle_of_the_screen_does_not_count() {
    assert!(is_on_screen(ON_SCREEN));
    assert!(!is_on_screen([Vec3::new(0.1, -0.5, 0.1), Vec3::new(0.2, -0.1, 0.2)]));
}

#[test]
fn the_cell_is_that_of_the_new_place() {
    let world = Link::new(FormId(0x3c));
    let place = place_around(Vec3::new(-1.0, 4096.0, 9.0), Place::World { world, x: 5, y: 5 });
    assert_eq!(place, Place::World { world, x: -1, y: 1 });
    assert_eq!(place_around(Vec3::splat(9999.0), room()), room());
}
