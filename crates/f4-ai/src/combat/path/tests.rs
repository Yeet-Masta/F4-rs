//! Walks without the game. Those that are compared with it are in `f4-oracle`.

use std::{cell::RefCell, sync::Arc};

use f4_formats::Result;
use f4_forms::{FormId, Link, navmesh};
use f4_navigation::{Footing, Hazard, HazardKind, Moves, Outcome, Path, PathPoint, Stop};
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;
use slotmap::{KeyData, SlotMap};

use super::{
    Ask, AskKind, Body, CombatPath, ComeAlong, Company, Destination, GuideKey, Kind, Moment, Mover, Near, Order, Pace,
    PathSettings, Paths, Progress, RequestState, Rules, SavedPaths, SearchId, Target, Ticket, Walk, with_path,
};
use crate::{
    combat::{
        controller::{Class, Loaded, PathKey, RequestKey, Saved, Thing, Things},
        events::{Event, PathState},
        questions::partners::Needs,
        state::Place,
    },
    movement::speed::pace::Quickness,
    packages::places::Space,
};

const GOAL: Vec3 = Vec3::new(1000.0, 0.0, 0.0);

fn actor(number: u64) -> ActorKey {
    KeyData::from_ffi(1 << 32 | number).into()
}

fn fighter() -> ActorKey {
    actor(1)
}

fn partner() -> ActorKey {
    actor(2)
}

fn world() -> navmesh::Place {
    navmesh::Place::World { world: Link::new(FormId(1)), x: 0, y: 0 }
}

fn straight(from: Vec3, to: Vec3) -> Arc<Path> {
    let point = |position| PathPoint {
        footing: Footing::Unknown,
        position,
        tangent: to - from,
        is_in_water: false,
        action: None,
        is_not_loaded: false,
    };
    Arc::new(Path {
        stops: vec![Stop::at(from, world()), Stop::at(to, world())],
        loaded: Some(0..=1),
        points: vec![point(from), point(to)],
        outcome: Outcome::Complete,
    })
}

/// A fighter and somebody who can come along, on an empty plain.
struct Plain {
    clock: Clock,
    places: [Vec3; 2],
    /// Whether whoever moves the fighter takes orders, and whether anybody searches for ways.
    takes_orders: bool,
    can_search: bool,
    progress: Progress,
    partner_is_ready: bool,
    partner_agrees: bool,
    /// What everybody heard of the fighter's path.
    told: Vec<PathState>,
    searches: Vec<Arc<Path>>,
    current: Option<(Ticket, Arc<Path>)>,
    orders: u64,
    paths: Paths,
    guides: SlotMap<GuideKey, ()>,
    requests: SlotMap<RequestKey, (ComeAlong, RequestState)>,
    /// The orders and ways in a save.
    saved_orders: RefCell<Vec<(Order, Option<Ticket>)>>,
    saved_ways: RefCell<Vec<Arc<Path>>>,
}

impl Plain {
    fn new() -> Self {
        Self {
            clock: Clock::default(),
            places: [Vec3::ZERO, Vec3::new(0.0, 80.0, 0.0)],
            takes_orders: true,
            can_search: true,
            progress: Progress::Following,
            partner_is_ready: true,
            partner_agrees: true,
            told: Vec::new(),
            searches: Vec::new(),
            current: None,
            orders: 0,
            paths: Paths::default(),
            guides: SlotMap::with_key(),
            requests: SlotMap::with_key(),
            saved_orders: RefCell::default(),
            saved_ways: RefCell::default(),
        }
    }

    fn act<R>(&mut self, path: PathKey, act: impl FnOnce(&mut CombatPath, &mut Self, &PathSettings) -> R) -> R {
        with_path(self, path, |path, plain| act(path, plain, &PathSettings::default())).unwrap()
    }

    /// Lets somebody want to go to the goal.
    fn wish(&mut self, destination: Destination, walk: Walk, rules: Rules) -> PathKey {
        let path = self.paths.add(CombatPath::new(fighter(), Ask::Walk, destination, walk, rules));
        self.act(path, |path, plain, settings| path.ask(Pace::Run, plain, settings));
        path
    }

    /// Lets so many frames pass, of a tenth of a second.
    fn pass(&mut self, path: PathKey, frames: usize) -> PathState {
        for _ in 0..frames {
            self.clock.advance(0.1);
            self.act(path, |path, plain, settings| path.update(plain, settings));
        }
        self.paths.get(path).unwrap().state()
    }

    fn give(&mut self, way: Arc<Path>) -> Option<Ticket> {
        self.orders += 1;
        self.takes_orders.then(|| self.current.insert((Ticket(self.orders), way)).0)
    }
}

fn goal() -> Destination {
    Destination::Place(Near { place: Place { position: GOAL, space: None }, radius: None })
}

fn shared() -> Walk {
    Walk { is_shared: true, is_covered: false }
}

fn index(actor: ActorKey) -> usize {
    usize::from(actor != fighter())
}

impl Mover for Plain {
    fn clock(&self) -> Clock {
        self.clock
    }
    fn is_there(&self, actor: ActorKey) -> bool {
        actor == fighter() || actor == partner()
    }
    fn body(&self, actor: ActorKey) -> Option<Body> {
        self.is_there(actor).then(|| Body {
            position: self.places[index(actor)],
            place: world(),
            radius: 20.0,
            path_radius: 20.0,
            walk_radius: 20.0,
            height: 120.0,
            float_height: 0.0,
            moves: Moves::empty(),
            fights_in_water: false,
            opens_doors: true,
            speed: 0.0,
            is_sprinting: false,
            heading: 0.0,
            quickness: Quickness { acceleration: 1.0, deceleration: 1.0, turning: 1.0 },
            speeds: None,
        })
    }
    fn cell(&self, _: Place) -> navmesh::Place {
        world()
    }
    fn place(&self, thing: ReferenceKey) -> Option<Place> {
        let number = [fighter(), partner()].iter().position(|actor| ReferenceKey::from(*actor) == thing)?;
        Some(Place { position: self.places[number], space: None })
    }
    fn place_later(&self, thing: ReferenceKey, _: f32) -> Vec3 {
        self.place(thing).map_or(Vec3::ZERO, |place| place.position)
    }
    fn distance_squared(&self, actor: ActorKey, thing: ReferenceKey) -> f32 {
        self.place(thing).map_or(f32::MAX, |place| (place.position - self.places[index(actor)]).length_squared())
    }
    fn person(&self, _: ReferenceKey) -> Option<ActorKey> {
        None
    }
    fn last_known_place(&self, _: ActorKey, _: ActorKey) -> Option<Place> {
        None
    }
    fn aim_heading(&self, _: ActorKey) -> f32 {
        0.0
    }
    fn float_height(&self, _: ActorKey) -> f32 {
        0.0
    }
    fn is_on_ceiling(&self, _: ActorKey) -> bool {
        false
    }
    fn set_out(&mut self, actor: ActorKey, order: &Order) -> Option<Ticket> {
        if !self.is_there(actor) {
            return None;
        }
        self.give(straight(order.request.path.start.position, order.request.path.goal.position))
    }
    fn follow(&mut self, _: ActorKey, _: &Order, way: &Arc<Path>) -> Option<Ticket> {
        self.give(way.clone())
    }
    fn renew(&mut self, actor: ActorKey, order: &mut Order) -> bool {
        order.request.path.start.position = self.places[index(actor)];
        true
    }
    fn is_worth_retry(&self, _: &Order) -> bool {
        true
    }
    fn unused_start(&self, _: ActorKey, _: &Order) -> Option<Vec3> {
        None
    }
    fn progress(&self, _: ActorKey, ticket: Ticket) -> Progress {
        if self.current.as_ref().is_some_and(|current| current.0 == ticket) { self.progress } else { Progress::Unknown }
    }
    fn current(&self, _: ActorKey) -> Option<(Ticket, Arc<Path>)> {
        self.current.clone()
    }
    fn distance_left(&self, _: ActorKey) -> Option<f32> {
        None
    }
    fn mark(&self, _: ActorKey) -> Option<f32> {
        None
    }
    fn points_left(&self, _: ActorKey) -> Option<usize> {
        None
    }
    fn halt(&mut self, _: ActorKey, _: f32) {}
    fn sprint(&mut self, _: ActorKey, _: bool) {}
    fn is_animated(&self, _: ActorKey) -> bool {
        self.progress == Progress::Following
    }
    fn search(&mut self, _: ActorKey, order: &Order) -> Option<SearchId> {
        self.searches.push(straight(order.request.path.start.position, order.request.path.goal.position));
        self.can_search.then(|| SearchId(self.searches.len() as u64 - 1))
    }
    fn take_result(&mut self, search: SearchId) -> Option<Option<Arc<Path>>> {
        Some(Some(self.searches[search.0 as usize].clone()))
    }
    fn search_now(&mut self, _: &Order) -> Option<Arc<Path>> {
        None
    }
}

impl Company for Plain {
    fn paths(&mut self) -> &mut Paths {
        &mut self.paths
    }
    fn is_fighting(&self, actor: ActorKey) -> bool {
        actor == fighter() || self.partner_is_ready
    }
    fn tell(&mut self, _: ActorKey, event: Event) {
        let Event::PathChanged { to, .. } = event else { panic!("{event:?}") };
        self.told.push(to);
    }
    fn prepare_path(&mut self, _: ActorKey, _: &mut CombatPath) -> bool {
        true
    }
    fn prepare_order(&mut self, _: ActorKey, _: &mut Order) -> bool {
        true
    }
    fn guide(&mut self, _: GuideKey, _: Moment, _: &mut CombatPath) {}
    fn guide_class(&self, _: GuideKey) -> Class {
        Class(7)
    }
    fn guide_behind(&mut self, _: ActorKey, _: f32) -> GuideKey {
        self.guides.insert(())
    }
    fn partners(&self, _: ActorKey, _: f32, _: Needs) -> Vec<ActorKey> {
        vec![partner()]
    }
    fn may_go(&self, _: ActorKey, _: &Path) -> bool {
        true
    }
    fn place_near(&self, actor: ActorKey, _: &Path, distance: f32) -> Option<Vec3> {
        // All ways here lead along the same line.
        let place = self.places[index(actor)];
        (place.y.abs() <= distance).then(|| Vec3::new(place.x, 0.0, 0.0))
    }
    fn path_to(&mut self, actor: ActorKey, place: Vec3, pace: Pace, rules: Rules) -> PathKey {
        let near = Near { place: Place { position: place, space: None }, radius: None };
        let path = CombatPath::new(actor, Ask::Walk, Destination::Place(near), Walk::default(), rules);
        let path = self.paths.add(path);
        self.act(path, |path, plain, settings| path.ask(pace, plain, settings));
        path
    }
    fn path_to_goal(&mut self, actor: ActorKey, goal: (Vec3, navmesh::Place), pace: Pace, rules: Rules) -> PathKey {
        self.path_to(actor, goal.0, pace, rules)
    }
    fn path_behind(&mut self, actor: ActorKey, leader: ActorKey, _: f32, pace: Pace, rules: Rules) -> PathKey {
        self.path_to(actor, self.places[index(leader)], pace, rules)
    }
    fn hazard(&self, actor: ActorKey) -> Hazard {
        Hazard { position: self.places[index(actor)], radius: 50.0, cost: f32::MAX, kind: HazardKind::Blocked }
    }
    fn add_request(&mut self, request: ComeAlong, state: RequestState) -> RequestKey {
        self.requests.insert((request, state))
    }
    fn way_of_request(&self, request: RequestKey) -> Option<PathKey> {
        self.requests.get(request)?.0.way
    }
    fn request_state(&self, request: RequestKey) -> Option<RequestState> {
        self.requests.get(request).map(|request| request.1)
    }
    fn set_request_state(&mut self, request: RequestKey, state: RequestState) {
        self.requests[request].1 = state;
    }
    fn send_request(&mut self, _: ActorKey, _: RequestKey) -> bool {
        self.partner_agrees
    }
    fn start_request(&mut self, request: RequestKey) {
        self.requests[request].1 = RequestState::Active;
    }
    fn forget_request(&mut self, _: RequestKey) {}
    fn take_requests(&mut self, _: ActorKey, _: bool) {}
}

#[test]
fn a_path_waits_and_goes_until_the_fighter_is_there() {
    let mut plain = Plain::new();
    let path = plain.wish(goal(), Walk::default(), Rules::empty());
    plain.progress = Progress::Searching;
    plain.act(path, |path, plain, settings| path.start(plain, settings));
    assert_eq!(plain.pass(path, 3), PathState::Building);
    plain.progress = Progress::Following;
    assert_eq!(plain.pass(path, 3), PathState::Following);
    let left = plain.act(path, |path, plain, settings| path.distance(plain, settings));
    assert_eq!(left, Some(1000.0));
    plain.progress = Progress::Arrived;
    assert_eq!(plain.pass(path, 1), PathState::Completed);
    assert_eq!(plain.told, [PathState::Building, PathState::Following, PathState::Completed]);
}

#[test]
fn who_follows_somebody_goes_on_at_the_end() {
    let mut plain = Plain::new();
    let path = plain.wish(goal(), Walk::default(), Rules::GOES_ON);
    plain.progress = Progress::Arrived;
    plain.act(path, |path, plain, settings| path.start(plain, settings));
    assert_eq!(plain.pass(path, 5), PathState::Following);
}

#[test]
fn a_path_is_tried_again_as_long_as_the_patience_lasts() {
    let mut plain = Plain::new();
    plain.takes_orders = false;
    let path = plain.wish(goal(), Walk::default(), Rules::empty());
    plain.paths.get_mut(path).unwrap().set_patience(1.0);
    plain.act(path, |path, plain, settings| path.start(plain, settings));
    assert_eq!(plain.pass(path, 1), PathState::Retrying);
    // Another try every quarter of a second, which is every third frame.
    assert_eq!(plain.pass(path, 3), PathState::Building);
    assert_eq!(plain.orders, 2);
    assert_eq!(plain.pass(path, 20), PathState::Failed);
    assert_eq!(plain.orders, 4);

    // Without patience, there is no other try.
    let path = plain.wish(goal(), Walk::default(), Rules::empty());
    plain.act(path, |path, plain, settings| path.start(plain, settings));
    assert_eq!(plain.pass(path, 1), PathState::Failed);
}

#[test]
fn a_way_can_be_known_before_anybody_goes() {
    let mut plain = Plain::new();
    let path = plain.wish(goal(), Walk::default(), Rules::empty());
    plain.act(path, |path, plain, _| path.queue(plain));
    assert_eq!(plain.pass(path, 1), PathState::Built);
    assert_eq!(plain.orders, 0);
    assert_eq!(plain.paths.get(path).unwrap().found().unwrap().points[1].position, GOAL);
    plain.act(path, |path, plain, settings| path.start(plain, settings));
    assert_eq!(plain.pass(path, 1), PathState::Following);
}

#[test]
fn a_refused_search_leaves_no_old_way() {
    let mut plain = Plain::new();
    let path = plain.wish(goal(), Walk::default(), Rules::empty());
    plain.act(path, |path, plain, _| path.queue(plain));
    plain.pass(path, 1);
    plain.can_search = false;
    plain.act(path, |path, plain, settings| path.restart(plain, settings));
    plain.act(path, |path, plain, _| path.queue(plain));
    assert!(plain.paths.get(path).unwrap().found().is_none());
}

#[test]
fn a_path_follows_who_moves() {
    let mut plain = Plain::new();
    let target = Target::new(partner().into(), Place { position: plain.places[1], space: None }, None);
    let path = plain.wish(Destination::Thing(target), Walk::default(), Rules::empty());
    plain.act(path, |path, plain, settings| path.start(plain, settings));
    plain.pass(path, 20);
    assert_eq!(plain.orders, 1);
    plain.places[1].x = 500.0;
    plain.pass(path, 20);
    assert_eq!(plain.orders, 2);
    assert_eq!(plain.paths.get(path).unwrap().order().unwrap().request.path.goal.position, plain.places[1]);
}

#[test]
fn a_partner_beside_the_way_waits_there() {
    let mut plain = Plain::new();
    plain.places[1] = Vec3::new(400.0, 50.0, 0.0);
    let path = plain.wish(goal(), shared(), Rules::NEEDS_PARTNER);
    plain.act(path, |path, plain, settings| path.start(plain, settings));
    plain.pass(path, 3);
    let sharing = plain.paths.get(path).unwrap().sharing().unwrap();
    assert_eq!((sharing.stage(), sharing.partner()), (PathState::Following, Some(partner())));
    // First to where the partner is.
    let meeting = sharing.parts()[0].unwrap();
    assert_eq!(plain.paths.get(meeting).unwrap().found().unwrap().points[1].position, Vec3::new(400.0, 0.0, 0.0));
    plain.places[0] = Vec3::new(400.0, 0.0, 0.0);
    plain.progress = Progress::Arrived;
    plain.pass(path, 1);
    plain.progress = Progress::Following;
    assert_eq!(plain.pass(path, 5), PathState::Following);
    let sharing = plain.paths.get(path).unwrap().sharing().unwrap();
    assert_eq!(sharing.parts(), [None; 3]);
    assert!(plain.requests.values().all(|request| request.1 == RequestState::Active));
}

#[test]
fn without_a_partner_the_fighter_goes_alone_or_not_at_all() {
    for (rules, last) in [(Rules::empty(), PathState::Following), (Rules::NEEDS_PARTNER, PathState::Failed)] {
        for (is_ready, agrees) in [(true, false), (false, true)] {
            let mut plain = Plain::new();
            (plain.partner_is_ready, plain.partner_agrees) = (is_ready, agrees);
            let path = plain.wish(goal(), shared(), rules);
            plain.act(path, |path, plain, settings| path.start(plain, settings));
            assert_eq!(plain.pass(path, 30), last, "{rules:?}, {is_ready}, {agrees}");
        }
    }
}

/// Somebody starts a path again whose own way is not known yet. The original calls itself then until it crashes.
#[test]
fn who_starts_twice_searches_again() {
    let mut plain = Plain::new();
    let path = plain.wish(goal(), shared(), Rules::empty());
    plain.act(path, |path, plain, settings| path.start(plain, settings));
    plain.act(path, |path, plain, settings| path.start(plain, settings));
    assert_eq!(plain.searches.len(), 2);
    plain.partner_is_ready = false;
    assert_eq!(plain.pass(path, 10), PathState::Following);
}

/// The partner waits beside the way, and does not want to any more.
#[test]
fn who_is_left_by_the_partner_goes_on_alone() {
    for (rules, last) in [
        (Rules::NEEDS_PARTNER | Rules::CAN_LOSE_PARTNER, PathState::Following),
        (Rules::NEEDS_PARTNER, PathState::Failed),
    ] {
        let mut plain = Plain::new();
        plain.places[1] = Vec3::new(400.0, 50.0, 0.0);
        let path = plain.wish(goal(), shared(), rules);
        plain.act(path, |path, plain, settings| path.start(plain, settings));
        plain.pass(path, 3);
        for request in plain.requests.values_mut() {
            request.1 = RequestState::Failed;
        }
        assert_eq!(plain.pass(path, 10), last, "{rules:?}");
        if last == PathState::Following {
            assert_eq!(plain.current.as_ref().unwrap().1.points[1].position, GOAL);
        }
    }
}

#[test]
fn a_path_of_an_animation_ends_with_it() {
    let mut plain = Plain::new();
    let path = plain.paths.add(CombatPath::animated(fighter(), GOAL, Rules::empty()));
    assert_eq!(plain.pass(path, 5), PathState::Following);
    assert_eq!(plain.act(path, |path, plain, _| path.end_of_way(plain)).unwrap().0, GOAL);
    plain.progress = Progress::Arrived;
    assert_eq!(plain.pass(path, 1), PathState::Completed);
}

impl Things for Plain {
    fn id(&self, reference: ReferenceKey) -> FormId {
        FormId(if reference == fighter().into() { 1 } else { 2 })
    }
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.actor(id).map(Into::into)
    }
    fn actor(&self, id: FormId) -> Option<ActorKey> {
        (id.0 == 1 || id.0 == 2).then(|| actor(id.0.into()))
    }
    fn space(&self, _: FormId) -> Option<Space> {
        None
    }
    fn class(&self, thing: Thing) -> Class {
        let Thing::Path(path) = thing else { panic!("{thing:?}") };
        self.paths.get(path).unwrap().class()
    }
    fn save(&self, thing: Thing, saved: &mut Saved, clock: Clock, writer: &mut Writer<'_>) {
        let Thing::Path(path) = thing else { panic!("{thing:?}") };
        self.paths.get(path).unwrap().save(self, saved, clock, writer);
    }
    fn create(&mut self, class: Class) -> Option<Thing> {
        CombatPath::of_class(class, fighter()).map(|path| Thing::Path(self.paths.add(path)))
    }
    fn load(&mut self, thing: Thing, loaded: &mut Loaded, clock: Clock, reader: &mut Reader<'_>) -> Result<()> {
        let Thing::Path(key) = thing else { panic!("{thing:?}") };
        let mut path = self.paths.get(key).unwrap().clone();
        path.load(self, loaded, clock, reader)?;
        *self.paths.get_mut(key).unwrap() = path;
        Ok(())
    }
}

/// Writes the number of something that was put into a list.
fn save_number(number: Option<usize>, writer: &mut Writer<'_>) {
    writer.bytes(number.map_or(0, |number| number as u32).to_le_bytes());
}

impl SavedPaths for Plain {
    fn save_order(&self, order: Option<&Order>, ticket: Option<Ticket>, writer: &mut Writer<'_>) {
        let orders = &mut *self.saved_orders.borrow_mut();
        orders.extend(order.map(|order| (order.clone(), ticket)));
        save_number(order.map(|_| orders.len()), writer);
    }
    fn load_order(&mut self, reader: &mut Reader<'_>) -> Result<Option<(Order, Option<Ticket>)>> {
        let number: u32 = reader.read()?;
        Ok(number.checked_sub(1).map(|number| self.saved_orders.borrow()[number as usize].clone()))
    }
    fn save_way(&self, way: Option<&Path>, writer: &mut Writer<'_>) {
        let ways = &mut *self.saved_ways.borrow_mut();
        ways.extend(way.map(|way| Arc::new(way.clone())));
        save_number(way.map(|_| ways.len()), writer);
    }
    fn load_way(&mut self, reader: &mut Reader<'_>) -> Result<Option<Arc<Path>>> {
        let number: u32 = reader.read()?;
        Ok(number.checked_sub(1).map(|number| self.saved_ways.borrow()[number as usize].clone()))
    }
    fn save_goal(&self, goal: &f4_navigation::Destination, writer: &mut Writer<'_>) {
        goal.position.to_array().iter().for_each(|number| writer.bytes(number.to_le_bytes()));
    }
    fn load_goal(&mut self, reader: &mut Reader<'_>) -> Result<f4_navigation::Destination> {
        Ok(f4_navigation::Destination::new(Vec3::from_array(reader.read()?), world()))
    }
    fn save_search(&self, _: &CombatPath, _: Clock, _: &mut Writer<'_>) {}
    fn load_search(&mut self, _: AskKind, _: Clock, _: &mut Reader<'_>) -> Result<()> {
        Ok(())
    }
    fn save_guides(&self, _: &[GuideKey], _: &mut Saved, _: Clock, _: &mut Writer<'_>) {}
    fn load_guides(&mut self, _: &mut Loaded, _: Clock, _: &mut Reader<'_>) -> Result<Vec<GuideKey>> {
        Ok(Vec::new())
    }
    fn save_cover(&self, _: &CombatPath, _: &mut Saved, _: Clock, _: &mut Writer<'_>) {}
    fn load_cover(&mut self, _: &mut Loaded, _: Clock, _: &mut Reader<'_>) -> Result<()> {
        Ok(())
    }
}

fn save(plain: &Plain, path: PathKey) -> Vec<u8> {
    plain.saved_orders.borrow_mut().clear();
    plain.saved_ways.borrow_mut().clear();
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    plain.save(Thing::Path(path), &mut Saved::default(), plain.clock, &mut writer);
    writer.finish()
}

fn load(plain: &mut Plain, class: Class, data: &[u8]) -> Result<PathKey> {
    let numbers = FormNumbers::default();
    let mut reader = Reader::new(data, &numbers, 24);
    let Some(Thing::Path(key)) = plain.create(class) else { panic!("{class:?}") };
    let clock = plain.clock;
    plain.load(Thing::Path(key), &mut Loaded::default(), clock, &mut reader)?;
    reader.finish()?;
    Ok(key)
}

/// Every kind can be saved and loaded before anything is known of it.
#[test]
fn all_kinds_come_back_from_saves() {
    let mut plain = Plain::new();
    for kind in Kind::all() {
        let path = CombatPath::of_class(kind.class(), fighter()).unwrap();
        assert_eq!(path.kind(), Some(kind));
        let key = plain.paths.add(path);
        let data = save(&plain, key);
        let loaded = load(&mut plain, kind.class(), &data).unwrap();
        assert_eq!(plain.paths.get(loaded).unwrap().kind(), Some(kind));
        assert_eq!(save(&plain, loaded), data, "{kind:?}");
        for end in 0..data.len() {
            assert!(load(&mut plain, kind.class(), &data[..end]).is_err(), "{kind:?}, {end}");
        }
    }
}

#[test]
fn who_was_looking_for_a_way_goes_on_after_loading() {
    let mut plain = Plain::new();
    for walk in [Walk::default(), shared()] {
        let path = plain.wish(goal(), walk, Rules::empty());
        plain.act(path, |path, plain, _| path.queue(plain));
        let data = save(&plain, path);
        let class = plain.paths.get(path).unwrap().class();
        let loaded = load(&mut plain, class, &data).unwrap();
        plain.act(loaded, |path, plain, _| path.resume_search(plain));
        assert_eq!(plain.pass(loaded, 10), PathState::Built);
        plain.act(loaded, |path, plain, settings| path.start(plain, settings));
        assert_eq!(plain.pass(loaded, 10), PathState::Following);
    }
}

#[test]
fn a_path_whose_actor_is_gone_does_nothing() {
    let mut plain = Plain::new();
    let path = plain.wish(goal(), Walk::default(), Rules::empty());
    let mut data = save(&plain, path);
    // The number of somebody who is not there.
    data[2] = 9;
    let class = plain.paths.get(path).unwrap().class();
    let loaded = load(&mut plain, class, &data).unwrap();
    plain.act(loaded, |path, plain, settings| path.start(plain, settings));
    assert_eq!(plain.pass(loaded, 3), PathState::Failed);
    assert_eq!(plain.orders, 0);
}
