//! What somebody does on a way, worked out by hand.

use std::f32::consts::{FRAC_PI_2, PI};

use f4_forms::{FormId, Link, navigation::Navigation, navmesh::Place};
use f4_navigation::{ClosedDoors, Facing, Hazard, Moves, Preference, Surface, avoid::others::Courtesy, follow::Course};
use f4_save::{Text, actor::Attention};
use glam::{Mat3, Vec2, Vec3};

use super::{
    crash::{self, Site},
    doors::{AtDoor, Opener, fades_before},
    facing::{FacingSettings, Head},
    flight::{Action, Deed, Flying, Journey, Landing, Maneuver, Who},
    goer::{self, Goal, Goer, Keys, Rider, Stopping},
    jail::{Companion, JailOrder},
    news::{Collision, LegSignal, NewPath, NewsSettings, OnNewPath, Push},
    on_mesh::{self, Distant, Follows, MeshWalkSettings},
    safe_place::{Advice, Area, Finder, Lost, Rescue, Stroll},
    spot::{Ground, KnownSpot, Stance, is_over_water, is_too_narrow},
};
use crate::{
    life::{Flight, Interacting, Posture},
    movement::{
        agents::saved::Spot,
        body::{Nature, angles::Tilt},
        controller::{
            Errand, Terms,
            messages::{Delivery, Legs},
        },
        speed::pace::Quickness,
    },
};

fn room() -> Place {
    Place::Cell(Some(Link::new(FormId(9))))
}

fn person() -> Goer {
    let nature = Nature { walks: true, ..Nature::default() };
    Goer {
        position: Vec3::new(10.0, 20.0, 30.0),
        place: room(),
        nature,
        moves: goer::moves(nature, true, false),
        flight: Flight::None,
        path_radius: goer::path_radius(40.0),
        flight_radius: 300.0,
        height: 128.0,
        float_height: 0.0,
        angle_tolerance: Some(5.0),
        opens_doors: true,
        pace: 1.5,
        quickness: Quickness { acceleration: 3.0, deceleration: 4.0, turning: 5.0 },
        rider: Rider::None,
        ignored_player: None,
        follows_player: false,
        exits: Vec::new(),
        tries: 3,
    }
}

#[test]
fn requests_say_who_goes() {
    let goer = person();
    let errand = goer.errand(&Goal::new(Vec3::X, room()), Vec::new());
    let (request, walker, task) = (&errand.search.request, &errand.search.walker, &errand.task);
    assert_eq!((request.start.position, request.goal.radius, request.tries), (goer.position, 35.0, 3));
    assert_eq!((request.preference, request.goal.facing), (Preference::Seek, None));
    assert_eq!((walker.radius, walker.height, walker.moves), (25.0, 128.0, Moves::WALK | Moves::SWIM));
    assert_eq!(walker.closed_doors, ClosedDoors::IfAllowed);
    assert_eq!(task.facing_tolerance, 5_f32.to_radians());
    assert_eq!((task.usual.pace, task.usual.acceleration, task.deceleration), (1.5, 3.0, 4.0));
    assert_eq!((task.float_height, errand.turn_acceleration), (None, 5.0));
    assert_eq!((errand.terms, goer.keys()), (Terms::MAY_WARP, Keys::Own));

    // Somebody who floats with a rider, and somebody who flies.
    let nature = Nature { floats: true, avoids_roads: true, ..Nature::default() };
    let floats = Goer { nature, float_height: 90.0, rider: Rider::Known(FormId(5)), ..person() };
    let errand = Goer { ignored_player: Some(FormId(0x14)), opens_doors: false, ..floats }
        .errand(&Goal { radius: Some(8.0), heading: Some(1.0), ..Goal::new(Vec3::X, room()) }, Vec::new());
    assert_eq!(errand.search.request.preference, Preference::Avoid);
    assert_eq!(errand.search.walker.closed_doors, ClosedDoors::Avoid);
    assert_eq!(errand.search.request.goal.radius, 8.0);
    assert_eq!(errand.search.request.goal.facing, Some(Facing::Heading(1.0)));
    assert_eq!(errand.task.float_height, Some(90.0));
    assert_eq!(errand.others.courtesy, Courtesy::Except(vec![FormId(5), FormId(0x14)]));
    let flies = Goer { flight: Flight::Cruising, angle_tolerance: Some(0.0), follows_player: true, ..person() };
    let journey = Journey::to(&flies, &Goal::new(Vec3::X, room()));
    assert_eq!((journey.errand.task.radius, journey.maneuver), (300.0, Some(Maneuver::Cruise)));
    // Nobody can be more exact than a degree.
    assert_eq!(journey.errand.task.facing_tolerance, 1_f32.to_radians());
    assert_eq!(flies.keys(), Keys::OfPlayer);
}

#[test]
fn people_stop_and_ask_again() {
    let goer = person();
    let halt = goer.halt(0.5);
    assert_eq!((halt.task.goal.position, halt.task.goal.radius), (goer.position, f32::MAX));
    assert_eq!((halt.task.usual.pace, halt.task.deceleration), (2.0, 2.0));
    assert_eq!(halt.others.courtesy, Courtesy::None);
    let way = goer.errand(&Goal::new(Vec3::X, room()), Vec::new());
    assert!(goer::has_to_brake(Some(&way), true, false));
    assert!(!goer::has_to_brake(Some(&way), false, false));
    assert!(goer::has_to_brake(None, false, true));
    assert!(!goer::has_to_brake(Some(&halt), true, true));
    assert_eq!(Stopping::of(true, Flight::Perching, None), Stopping::Brakes);
    assert_eq!(Stopping::of(true, Flight::None, Some(Flight::Cruising)), Stopping::FliesOn);
    assert_eq!(Stopping::of(false, Flight::Cruising, None), Stopping::ForgetsPath);
    assert!(goer::leaves_by_exit(true, Interacting::Yes, Flight::None, true));
    assert!(!goer::leaves_by_exit(true, Interacting::Yes, Flight::Perching, true));

    assert_eq!(goer.errand_at(&Goal::new(Vec3::X, room()), 1.1), None);
    let slow = goer.errand_at(&Goal::new(Vec3::X, room()), 0.5).unwrap();
    assert_eq!((slow.task.usual.pace, slow.others.pace, slow.turn), (0.5, Some(0.5), Vec3::splat(0.5)));

    let again = goer::anew(&way, Vec3::Y, Place::Cell(None));
    assert_eq!((again.task.start, again.search.request.start.heading), (Vec3::Y, None));
    let mut renewed = way;
    goer::renew(&mut renewed, Vec3::Y, Place::Cell(None), 0.25);
    assert_eq!((renewed.task.start, renewed.search.request.start.heading), (Vec3::Y, Some(0.25)));
}

#[test]
fn flying_has_consequences() {
    let mut flying = Flying {
        heading: 1.0,
        is_in_world: true,
        pitch: Some(0.5),
        dies_on_ground: true,
        cuts_ground: true,
        is_obstacle: true,
        passengers: vec![FormId(3)],
        ..Flying::default()
    };
    assert_eq!(flying.change(Flight::None), []);
    let passenger = Who::Passenger(FormId(3));
    let up = [
        Deed::Fly(Flight::TakingOff),
        Deed::SetAirborne(true),
        Deed::EnterSky(Who::Flyer),
        Deed::EnterSky(passenger),
        Deed::Turn(Vec3::new(0.5, 0.0, 1.0)),
        Deed::PutOffDeath,
        Deed::FreeGround,
    ];
    assert_eq!(flying.change(Flight::TakingOff), up);
    assert_eq!(flying.change(Flight::Landing), [Deed::Fly(Flight::Landing), Deed::SetAirborne(true)]);
    // Who has landed dies as usual, but nobody says so again.
    let down = [
        Deed::Fly(Flight::None),
        Deed::SetAirborne(false),
        Deed::LeaveSky(Who::Flyer),
        Deed::LeaveSky(passenger),
        Deed::CutGround,
    ];
    assert_eq!(flying.change(Flight::None), down);

    let posture = Posture { may_fly: true, ..Posture::default() };
    assert!(Flying::can_fly(true, false, &posture, 1.0));
    assert!(!Flying::can_fly(true, false, &posture, 0.0));
    assert!(Flying::is_in_the_way(true, true, Flight::None) && !Flying::is_in_the_way(true, true, Flight::Perching));
}

#[test]
fn people_land_and_hover_where_the_way_ends() {
    let name = Text(b"LandHard".as_slice().into());
    let goal = Goal { heading: Some(2.0), ..Goal::new(Vec3::X, room()) };
    let landing = Landing::from_number(2);
    let maneuver = Maneuver::Land { animation: Some(name.clone()), ground: Vec3::Y, landing };
    let journey = Journey { errand: person().errand(&goal, Vec::new()), maneuver: Some(maneuver) };
    assert_eq!((journey.landing(), landing.number(), journey.is_take_off(false)), (landing, 2, false));
    let mut flying =
        Flying { flight: Flight::Cruising, has_furniture: true, carries_player: true, ..Flying::default() };
    let land = |action: Action, animation| Deed::Play { action, animation, target: None, or_else: None };
    let deeds = [
        Deed::Fly(Flight::Landing),
        Deed::SetAirborne(true),
        Deed::EndAnimationAt(Vec3::Y, Some(2.0)),
        Deed::SitDown,
        Deed::Appear(Vec3::X, 2.0),
        land(Action::Stop, Some(name)),
        Deed::EndFastTravel,
    ];
    assert_eq!(flying.arrive(&journey), deeds);

    let hover = Maneuver::Hover { animation: None, position: Vec3::Z };
    let journey = Journey { errand: person().errand(&Goal::new(Vec3::X, room()), Vec::new()), maneuver: Some(hover) };
    let or_else = Some(Flight::Hovering);
    let play = Deed::Play { action: Action::StartHover, animation: None, target: None, or_else };
    assert_eq!(flying.arrive(&journey), [Deed::EndAnimationAt(Vec3::Z, None), play]);
    flying.flight = Flight::Hovering;
    let here = Deed::EndAnimationAt(Vec3::ZERO, Some(0.0));
    assert_eq!(flying.arrive(&Journey::take_off(&person())), [here, land(Action::StopHover, None)]);
}

#[test]
fn who_cannot_fly_falls_to_the_ground() {
    assert!(crash::can_fall(Some(Attention::MiddleHigh), Some(false)));
    assert!(!crash::can_fall(Some(Attention::MiddleLow), Some(false)));
    assert!(!crash::can_fall(Some(Attention::High), None));
    let site = Site { player: Vec3::new(5000.0, 100.0, 70.0), corner: Some(Vec2::new(4096.0, 0.0)) };
    let crash = crash::fall(&person(), 0.0, true, None, site, |at| (at.x == 4096.0).then_some(-12.0));
    assert!(crash.gets_package && !crash.forgets_path);
    let ground = Vec3::new(4096.0, 0.0, -12.0);
    assert_eq!((crash.errand.task.goal.position, crash.errand.task.goal.radius), (ground, f32::MAX));
    let ends: Vec<_> = crash.course.path.points.iter().map(|point| point.position).collect();
    assert_eq!(ends, [person().position, ground]);
    assert!(crash.course.is_valid());
}

/// Whoever opens a door, which works or does not.
struct Hands {
    plays: bool,
    opens: bool,
    did: Vec<&'static str>,
}

impl Opener for Hands {
    fn play_opening(&mut self) -> bool {
        self.did.push("play");
        self.plays
    }

    fn open(&mut self) -> bool {
        self.did.push("open");
        self.opens
    }

    fn note_failure(&mut self) {
        self.did.push("fail");
    }

    fn forget_path(&mut self) {
        self.did.push("forget");
    }
}

#[test]
fn doors_are_opened_or_end_the_way() {
    let go = |at: AtDoor, plays, opens| {
        let mut hands = Hands { plays, opens, did: Vec::new() };
        (at.go_through(&mut hands), hands.did)
    };
    let near = AtDoor { is_near: true, leads_elsewhere: true, ..AtDoor::default() };
    assert_eq!(go(near, true, false), (Delivery::GoesOn, vec!["play"]));
    assert_eq!(go(near, false, false), (Delivery::Ends, vec!["play", "open", "fail"]));
    assert_eq!(go(AtDoor { is_hidden: true, ..near }, true, true), (Delivery::GoesOn, vec!["open"]));
    assert_eq!(go(AtDoor { leads_player: true, ..near }, true, true), (Delivery::Ends, vec!["play", "forget"]));
    assert_eq!(go(AtDoor { is_opening: true, ..near }, true, true), (Delivery::GoesOn, vec![]));
    assert!(fades_before(0.1, true) && !fades_before(0.0, true) && !fades_before(9.0, false));
}

#[test]
fn news_on_the_way_have_consequences() {
    let path = NewPath { thinks: true, leaves_locked_room: true, must_warn: Some(FormId(4)), ..NewPath::default() };
    assert_eq!(path.deeds(), [OnNewPath::LockRoom, OnNewPath::Warn(FormId(4)), OnNewPath::BeginWatching]);
    let seated = NewPath { thinks: true, uses_furniture: true, needs_start: true, ..NewPath::default() };
    assert_eq!(seated.deeds(), [OnNewPath::BeginWatching, OnNewPath::GetUp]);
    assert_eq!(NewPath { is_near: true, ..seated }.deeds(), [OnNewPath::BeginWatching]);

    let settings = NewsSettings::default();
    let collision = Collision {
        way: Vec3::X,
        heading: 0.5,
        speed: 600.0,
        is_bumped: false,
        gets_aside: false,
        is_player: true,
        other_sprints: false,
        follows_player: false,
    };
    let stumble = collision.stumble(&settings).unwrap();
    assert_eq!((stumble.direction, stumble.push), (FRAC_PI_2 - 0.5, Some(Push::Large)));
    let friend = Collision { follows_player: true, is_bumped: true, ..collision }.stumble(&settings).unwrap();
    assert_eq!((friend.push, friend.reaction), (None, Some(Push::Small)));
    assert_eq!(Collision { way: Vec3::Z, ..collision }.stumble(&settings), None);

    let signal = LegSignal::of(Legs::Keep(PI));
    assert_eq!((signal.action, signal.variable), (53, Some(("iSyncFreezeDirection", 2))));
    assert_eq!(LegSignal::of(Legs::Turn).holds_events, None);
}

#[test]
fn heads_and_companions() {
    let settings = FacingSettings::default();
    let head = Head { position: Vec3::ZERO, heading: 0.0, speed: 0.0, is_out_of_reach: true };
    // That is 45 degrees to the right.
    let side = Vec3::new(1.0, 1.0, 0.0);
    assert!(!head.looks_at(side, &settings));
    assert!(Head { speed: 5.0, ..head }.looks_at(side, &settings));
    assert!(Head { is_out_of_reach: false, ..head }.looks_at(-side, &settings));
    // The short way between two headings counts.
    assert!(Head { heading: -3.1, ..head }.looks_at(Vec3::new(0.01, -1.0, 0.0), &settings));

    let friend = Companion { follows_player: true, ..Companion::default() };
    assert_eq!(friend.order(true), Some(JailOrder::GoThroughDoor));
    assert_eq!(friend.order(false), None);
    let waits = Companion { waits: true, package_waits: true, distance_inside: Some(199.0), ..Companion::default() };
    assert_eq!(waits.order(true), Some(JailOrder::StopWaiting));
    assert_eq!(Companion { distance_inside: Some(200.0), ..waits }.order(true), None);
}

/// Meshes that are a floor at height 0, where strolls lead a fixed way.
#[derive(Default)]
struct Floor {
    advice: Advice,
    strolls: Vec<Stroll>,
}

impl Finder for Floor {
    fn way_out(&mut self) -> Option<Vec3> {
        None
    }

    fn path(&mut self, _: &Errand) -> Option<Course> {
        None
    }

    fn advice(&mut self) -> Advice {
        self.advice
    }

    fn on_mesh(&mut self, position: Vec3, _: Moves, _: f32, _: f32) -> Option<Vec3> {
        Some(position.with_z(0.0))
    }

    fn stroll(&mut self, stroll: &Stroll) -> Option<Vec3> {
        self.strolls.push(*stroll);
        // Roads are far away here.
        Some(stroll.from + Vec3::X * if stroll.only_roads { 1000.0 } else { 50.0 })
    }

    fn closest(&mut self, _: Vec3, position: Vec3) -> Option<Vec3> {
        Some(position.with_z(0.0))
    }

    fn is_loaded(&mut self, _: Vec3) -> bool {
        true
    }

    fn room(&mut self, from: Vec3, _: f32, _: f32, _: Moves, hazards: &[Hazard]) -> Option<Vec3> {
        Some(from + Vec3::Y * hazards.len() as f32)
    }
}

#[test]
fn people_get_to_where_they_can_stand() {
    let goer = person();
    let lost = Lost {
        goer: &goer,
        heading: 1.0,
        radius: 20.0,
        swims: true,
        is_seated: false,
        can_move: true,
        fights: false,
        is_posted: false,
        begins_in_furniture: false,
        is_covered: false,
        errand: None,
        others: &[],
        player: Some(super::safe_place::Neighbor { position: Vec3::ZERO, radius: 20.0 }),
    };
    let mut floor = Floor::default();
    // To the floor, and a step away for the player.
    assert_eq!(lost.rescue(false, &mut floor), Some(Rescue::Stand(Vec3::new(10.0, 21.0, 0.0), 1.0)));
    assert_eq!(Lost { is_seated: true, ..lost.clone() }.rescue(true, &mut floor), None);
    assert_eq!(Lost { can_move: false, ..lost.clone() }.rescue(false, &mut floor), None);

    let area = Area { center: Some(Vec3::ZERO), radius: Some(100.0), only_roads: true, ..Area::default() };
    floor.advice = Advice::Begin(area);
    assert_eq!(lost.rescue(false, &mut floor), Some(Rescue::Stand(Vec3::new(50.0, 1.0, 0.0), 1.0)));
    // First on roads and without swimming, and then anywhere.
    let asked: Vec<_> = floor.strolls.iter().map(|stroll| (stroll.only_roads, stroll.moves)).collect();
    assert_eq!(asked, [(true, Moves::WALK), (false, Moves::WALK | Moves::SWIM)]);
    assert_eq!(floor.strolls[0].distance, [50.0, 100.0]);
    floor.advice = Advice::Stay;
    assert_eq!(lost.rescue(false, &mut floor), None);

    let nature = Nature { floats: true, ..Nature::default() };
    let floats = Goer { nature, float_height: 40.0, ..person() };
    let float = Lost { goer: &floats, ..lost };
    assert_eq!(float.rescue(false, &mut floor), Some(Rescue::Float(Vec3::new(10.0, 20.0, 40.0))));
}

/// One triangle at height 0 that has room for everybody below 200.
struct Triangle {
    surface: Surface,
    loading: u32,
    searches: std::cell::Cell<u32>,
}

impl Ground for Triangle {
    fn find(&self, stance: &Stance) -> Spot {
        self.searches.set(self.searches.get() + 1);
        Spot { mesh: Some(Link::new(FormId(1))), triangle: Some(0), ..Spot::new(stance.position, room()) }
    }

    fn span(&self, _: &Spot) -> Option<[f32; 2]> {
        Some([0.0, 200.0])
    }

    fn rise(&self, spot: &Spot, position: Vec3) -> Option<f32> {
        (spot.triangle.is_some() && position.x < 100.0).then_some(-position.z)
    }

    fn surface(&self, _: &Spot) -> Option<Surface> {
        Some(self.surface)
    }

    fn loading(&self, _: Link<Navigation>) -> Option<u32> {
        Some(self.loading)
    }
}

#[test]
fn triangles_are_remembered_until_somebody_leaves_them() {
    let mut ground = Triangle { surface: Surface::WATER, loading: 1, searches: 0.into() };
    let mut known = KnownSpot::default();
    let mut at = |position, ground: &Triangle| {
        known.get(&Stance::new(position, Moves::WALK, 5.0), ground);
        ground.searches.get()
    };
    assert_eq!(at(Vec3::ZERO, &ground), 1);
    assert_eq!([at(Vec3::ZERO, &ground), at(Vec3::X * 50.0, &ground), at(Vec3::new(50.0, 0.0, 64.0), &ground)], [1; 3]);
    assert_eq!(at(Vec3::new(50.0, 1.0, 65.0), &ground), 2);
    assert_eq!(at(Vec3::X * 100.0, &ground), 3);
    // Somebody who stands still there is only looked for again once the mesh is another one.
    assert_eq!(at(Vec3::X * 100.0, &ground), 3);
    ground.loading = 2;
    assert_eq!(at(Vec3::X * 100.0, &ground), 4);

    let wet = Stance::new(Vec3::ZERO, Moves::LARGE, 5.0);
    assert!(is_over_water(&wet, &ground) && !is_over_water(&Stance::new(Vec3::Z * 5.0, Moves::LARGE, 5.0), &ground));
    ground.surface = Surface::NOT_FOR_LARGE;
    assert!(is_too_narrow(&wet, &Spot::default(), &ground));
    assert!(!is_too_narrow(&wet, &Spot { triangle: Some(0), ..Spot::default() }, &ground));
}

#[test]
fn who_is_far_away_walks_on_meshes() {
    let settings = MeshWalkSettings::default();
    let hidden = Distant {
        is_on_ground: true,
        is_on_moving_thing: false,
        stays_on_mesh: false,
        is_visible: false,
        distance_squared: 2049.0 * 2049.0,
    };
    assert!(hidden.uses_mesh(&settings) && !Distant { is_visible: true, ..hidden }.uses_mesh(&settings));
    assert!(Distant { stays_on_mesh: true, distance_squared: 0.0, ..hidden }.uses_mesh(&settings));
    assert_eq!(on_mesh::step(Vec3::Z, Vec3::X, Some(7.0), false), Some(Vec3::new(1.0, 0.0, 7.0)));
    assert_eq!(on_mesh::step(Vec3::Z, Vec3::X, Some(7.0), true), Some(Vec3::new(1.0, 0.0, 1.0)));
    assert_eq!(on_mesh::velocity(Vec3::ZERO, Vec3::X, 0.5), Vec3::X * 2.0);
    assert_eq!(on_mesh::velocity(Vec3::ZERO, Vec3::X, 0.0), Vec3::ZERO);

    let slope = Vec3::new(0.0, 0.6, 0.8);
    let now = Tilt { pitch: 0.1, roll: 0.2 };
    let tilt = Follows { pitch: true, roll: false }.tilt(now, slope, Mat3::IDENTITY);
    assert_eq!((tilt.pitch, tilt.roll), (0.6, 0.2));
    let eased = on_mesh::ease(now, tilt);
    assert!((eased.pitch - 0.25).abs() < 1e-6);
}
