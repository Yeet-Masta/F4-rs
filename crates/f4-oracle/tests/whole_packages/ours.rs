//! Our side: how the made-up world and the person in it answer what procedures ask.

use std::rc::Rc;

use f4_ai::{
    conversation::steps::{SayStep, SeekTalk, TalkStep, orders::SayOrders},
    detection::{Awareness, BodyPart},
    life::{Flight, Gun, Movement},
    packages::{
        places::{Area, Kind, Presence, Space, Spot, Surroundings},
        rules::{flags::Manner, objects::ObjectKind},
        tree::{
            Outcome,
            guard::{
                Others,
                flee::Doorway,
                suspicion::{Bearing, Strangers},
                watch::Guard,
            },
            live::{Animation, Posture, Purpose},
            use_object::{
                activation::{Thing, WayIn},
                doors::{Guest, Room},
                idles::CannotAct,
                magic::{CastProblem, Grip, Hand, Progress},
                search::{Candidate, Item, Sort},
                weapon::{Action, AttackStep, Blow, Held, Slot},
            },
            walk::{
                follow::LeadingPerson,
                order::{OnWay, WayKey, Where},
                patrol::Post,
                wander::Search,
                warp::Patience,
            },
            whole::{
                Deed, Errand, Facts, Found, Hands, Journey, Legs, Magic, Mind, Seats, Speech, Warp, World as Around,
            },
        },
    },
};
use f4_core::random::Random;
use f4_forms::{
    Any, FormId, Forms, Link,
    cell::Cell,
    faction::Faction,
    furnishing::IdleMarker,
    idle::Idle,
    keyword::{Action as ActionRecord, Keyword},
    quest::Quest,
    world::World,
};
use f4_navigation::{Path, PathPoint, follow::track::Mark};
use f4_world::{ReferenceKey, furniture::Place};
use glam::Vec3;

use crate::{
    answers,
    events::Event,
    forms,
    scene::{COUNT, FIRST_ID, ME, PLAYER, Scene, key, number},
    ways::{self, Ways},
};

impl Surroundings for Scene {
    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        self.stands_for(id).map(key)
    }
    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        Some(FormId(FIRST_ID + number(reference) as u32))
    }
    fn presence(&self, reference: ReferenceKey) -> Option<Presence> {
        Scene::presence(self, number(reference))
    }
    fn linked(&self, reference: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        answers::linked(self, number(reference)).map(key)
    }
    fn origin(&self, _: ReferenceKey) -> Option<Spot> {
        Some(self.start())
    }
    fn package_start(&self, _: ReferenceKey) -> Spot {
        self.start()
    }
    fn alias(&self, _: Link<Quest>, alias: u32) -> Option<ReferenceKey> {
        self.stands_for(FormId(alias + 7)).map(key)
    }
    fn alias_member(&self, _: Link<Quest>, alias: u32, index: u32) -> Option<ReferenceKey> {
        (index < 2).then(|| self.stands_for(FormId(alias + 7 + index)).map(key)).flatten()
    }
    fn alias_marker(&self, _: Link<Quest>, alias: u32) -> Option<ReferenceKey> {
        self.stands_for(FormId(alias + 7)).map(key)
    }
    fn space(&self, cell: Link<Cell>) -> Option<Space> {
        Some(Space::Room(cell))
    }
    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        Vec3::ZERO
    }
    fn land(&self, world: Link<World>) -> Link<World> {
        world
    }
    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        None
    }
    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        None
    }
}

impl Others for Scene {
    fn player(&self) -> ReferenceKey {
        key(PLAYER)
    }
    fn is_dead(&self, reference: ReferenceKey) -> bool {
        self.things[number(reference)].is_dead
    }
}

impl Strangers for Scene {
    fn bearing(&self, person: ReferenceKey) -> Bearing {
        answers::bearing(self, number(person))
    }
    fn has_keyword(&self, person: ReferenceKey, _: Link<Keyword>) -> bool {
        answers::has_keyword(self, number(person))
    }
    fn faction_rank(&self, person: ReferenceKey, _: Link<Faction>) -> Option<i32> {
        answers::faction_rank(self, number(person))
    }
    fn holder(&self, thing: ReferenceKey) -> Option<ReferenceKey> {
        answers::holder(self, number(thing)).map(key)
    }
    fn is_owned(&self, thing: ReferenceKey) -> bool {
        answers::is_owned(self, number(thing))
    }
    fn is_owner(&self, thing: ReferenceKey, person: ReferenceKey) -> bool {
        answers::may_use(self, number(thing), number(person), false)
    }
}

impl Around for Scene {
    fn forms(&self) -> &Forms {
        forms::forms()
    }
    fn thing(&self, reference: ReferenceKey) -> Option<Thing> {
        let thing = Scene::thing(self, reference)?;
        Some(Thing {
            is_deleted: thing.is_deleted,
            is_disabled: thing.is_disabled,
            is_dead: thing.is_dead,
            is_loaded: true,
            is_perch: false,
            is_power_armor: false,
            resists_fetching: false,
        })
    }
    fn posture(&self, who: ReferenceKey) -> Posture {
        answers::posture(self, number(who))
    }
    fn is_mounted(&self, who: ReferenceKey) -> bool {
        answers::is_mounted(self, number(who))
    }
    fn is_in_combat(&self, who: ReferenceKey) -> bool {
        answers::is_in_combat(self, number(who))
    }
    fn can_move(&self, who: ReferenceKey) -> bool {
        answers::can_move(self, number(who))
    }
    fn room_around(&self, reference: ReferenceKey) -> f32 {
        answers::room_around(self, number(reference))
    }
    fn leading(&self, leader: ReferenceKey, _: ReferenceKey) -> Option<LeadingPerson> {
        answers::leading(self, number(leader))
    }
    fn follows_escort(&self, who: ReferenceKey, _: ReferenceKey) -> bool {
        answers::follows_escort(self, number(who))
    }
    fn is_cell_private(&self, _: ReferenceKey) -> bool {
        answers::is_cell_private(self)
    }
    fn is_sky_marker(&self, reference: ReferenceKey) -> bool {
        answers::is_sky_marker(self, number(reference))
    }
    fn post(&self, point: ReferenceKey) -> Option<Post> {
        answers::post(self, number(point))
    }
    fn items(&self, _: ReferenceKey) -> Vec<Item> {
        Vec::new()
    }
    fn count_items(&self, _: ReferenceKey, _: Link<Any>) -> i32 {
        0
    }
    fn people(&self) -> Vec<ReferenceKey> {
        (ME..COUNT).filter(|&number| self.things[number].kind == Kind::Actor).map(key).collect()
    }
    fn references_in(&self, _: &Area) -> Vec<ReferenceKey> {
        Vec::new()
    }
    fn objects_near(&self, _: Vec3, _: f32, _: Kind) -> Vec<ReferenceKey> {
        Vec::new()
    }
    fn doors_near(&self, _: Vec3, _: f32, who: ReferenceKey) -> Vec<Doorway> {
        let doorway = |door| Doorway {
            door: key(door),
            is_locked: answers::is_locked(self, door),
            is_own: answers::may_use(self, door, number(who), false),
            has_key: answers::has_key(self, door),
        };
        answers::doors(self).into_iter().map(doorway).collect()
    }
    fn is_locked(&self, object: ReferenceKey) -> bool {
        answers::is_locked(self, number(object))
    }
    fn purpose(&self, _: ReferenceKey) -> Option<Purpose> {
        None
    }
    fn idle_marker(&self, _: ReferenceKey) -> Option<&IdleMarker> {
        None
    }
    fn room(&self, _: &Area) -> Option<Room> {
        None
    }
    fn water_height(&self, position: Vec3) -> f32 {
        answers::water_height(self, position)
    }
    fn factions_of(&self, _: ReferenceKey) -> Vec<Link<Faction>> {
        Vec::new()
    }
    fn factions_of_owner(&self, _: ReferenceKey) -> Option<Vec<Link<Faction>>> {
        None
    }
    fn are_friends(&self, _: Link<Faction>, _: Link<Faction>) -> bool {
        false
    }
    fn is_magic(&self, _: Link<Any>) -> bool {
        false
    }
    fn is_item(&self, _: Link<Any>) -> bool {
        false
    }
    fn is_stopped(&self) -> bool {
        false
    }
    fn is_player_talking(&self) -> bool {
        answers::is_player_talking(self)
    }
    fn is_busy(&self) -> bool {
        answers::is_busy(self)
    }
    fn usual_food(&self) -> Option<Link<Any>> {
        None
    }
}

/// The person here.
pub struct Us {
    pub scene: Rc<Scene>,
    pub manner: Manner,
    pub random: Random,
    pub events: Vec<Event>,
    pub ways: Ways,
    /// Whether their body turns to where their head looks.
    pub turns_to_look: bool,
    /// How they fly since something in this frame changed it.
    pub flight: Option<Flight>,
    pub door_timer: f32,
    /// Whether they escort the player, and whether their package is complete.
    pub counts_as_escort: bool,
    pub is_complete: bool,
    /// What they look for, and the two ways that they measure.
    pub searches: Vec<u32>,
    pub measures: [u32; 2],
}

impl Us {
    fn did(&mut self, what: &'static str, numbers: &[f32]) {
        self.events.push(Event::Did(what, numbers.to_vec()));
    }

    /// Notes something that is not always possible, and says whether it is now.
    fn tries(&mut self, what: &'static str, about: &[u32], one_in: u32) -> bool {
        self.did(what, &about.iter().map(|&number| number as f32).collect::<Vec<_>>());
        self.scene.is(what, about, one_in)
    }
}

impl Us {
    /// What was asked for in this frame can be changed until its end.
    pub fn finish(&mut self) {
        for event in &mut self.events {
            if let Event::Go(journey, way @ 1..) = event {
                **journey = self.ways.journeys[*way as usize - 1].clone().expect("what was asked for");
                journey.keeps_speed = self.ways.paces.contains_key(way);
            }
        }
    }
}

impl Mind for Us {
    fn manner(&self) -> &Manner {
        &self.manner
    }
    fn manner_mut(&mut self) -> &mut Manner {
        &mut self.manner
    }
    fn facts(&self) -> Facts {
        let flight = self.flight.unwrap_or(self.scene.facts.flight);
        Facts { turns_to_look: self.turns_to_look, flight, ..self.scene.facts.clone() }
    }
    fn best_food(&self) -> Option<Link<Any>> {
        None
    }
    fn is_restored(&self) -> bool {
        false
    }
    fn random(&mut self) -> &mut Random {
        &mut self.random
    }
    fn act(&mut self, deed: Deed) {
        match &deed {
            Deed::TakeWay(way) => self.ways.current = ways::number(*way),
            Deed::ForgetWay => self.ways.current = 0,
            // To note the same leader twice makes no difference. Each side does it at other places.
            Deed::Follow(_) if self.events.last() == Some(&Event::Deed(deed.clone())) => return,
            Deed::CountAsEscort(counts) => {
                self.counts_as_escort = *counts;
                return;
            }
            Deed::Complete => {
                self.is_complete = true;
                return;
            }
            // This is a part of what was asked for, and compared with that.
            Deed::SetPace(pace) => {
                self.ways.paces.insert(self.ways.current, *pace);
                return;
            }
            Deed::ForgetSearches => {
                self.searches.clear();
                return;
            }
            Deed::BeginFlight(flight) | Deed::SetFlight(flight) => self.flight = Some(*flight),
            // The game does these by itself. Whether it does the same is compared after the frame.
            Deed::FollowHead => {
                self.turns_to_look = true;
                return;
            }
            Deed::StopWatching => self.turns_to_look = false,
            Deed::Watch { target, while_in, until_in } => {
                let [while_in, until_in] = [while_in, until_in].map(|area| f32::from(u8::from(area.is_some())));
                return self.did("watch", &[number(*target) as f32, while_in, until_in]);
            }
            Deed::Warn(warning) => {
                let Guard { warned_area, guarded_area, attacked_area, warning_place } = warning.guard;
                let areas = Box::new([guarded_area, warning_place, warned_area, attacked_area]);
                let about = warning.thing.map(number);
                let suspects = warning.suspects.is_some();
                return self.events.push(Event::Warns(Some(number(warning.person)), about, suspects, areas));
            }
            _ => {}
        }
        self.events.push(Event::Deed(deed));
    }
    fn known(&self) -> Vec<ReferenceKey> {
        answers::known(&self.scene).into_iter().map(key).collect()
    }
    fn notice(&mut self, who: ReferenceKey) -> Option<Awareness> {
        self.did("notice", &[number(who) as f32]);
        answers::awareness(&self.scene, number(who))
    }
    fn guest(&self, _: ReferenceKey) -> Option<Guest> {
        None
    }
    fn sees(&mut self, who: ReferenceKey) -> bool {
        answers::sees(&self.scene, number(who))
    }
    fn would_attack(&self, who: ReferenceKey) -> bool {
        answers::would_attack(&self.scene, number(who))
    }
    fn would_fight_back(&self, who: ReferenceKey) -> bool {
        answers::would_fight_back(&self.scene, number(who))
    }
    fn protect(&mut self, leader: ReferenceKey) -> bool {
        self.tries("protect", &[number(leader) as u32], 3)
    }
    fn can_greet_player(&self) -> bool {
        false
    }
    fn can_wake_player(&self) -> bool {
        false
    }
    fn may_warn(&self) -> bool {
        answers::may_warn(&self.scene)
    }
    fn finds_warning(&mut self, leader: ReferenceKey) -> bool {
        self.tries("find words", &[number(leader) as u32], 4)
    }
    fn warn(&mut self) {
        self.did("warn", &[]);
    }
    fn stop_to_warn(&mut self) {
        self.did("stop to warn", &[]);
    }
    fn turn_locks(&mut self, _: &Area, _: bool) {}
    fn warn_to_leave(&mut self, _: ReferenceKey, _: &Area) {}
    fn may_look_around(&self) -> bool {
        false
    }
    fn count_look(&mut self) {}
    fn candidate(&self, _: ReferenceKey) -> Candidate {
        Candidate {
            is_absent: true,
            base: None,
            leveled_base: None,
            sort: Sort::Other,
            is_own: false,
            is_free: false,
            suits_child: true,
            count: 0,
            distance: 0.0,
            holds_items: false,
            shares_faction: None,
        }
    }
    fn may_use(&self, _: ReferenceKey, _: bool) -> bool {
        false
    }
    fn can_interact(&self, _: ReferenceKey) -> bool {
        false
    }
    fn is_offered(&self, _: ReferenceKey) -> bool {
        false
    }
    fn play_use(&mut self, _: ReferenceKey) -> bool {
        false
    }
    fn activate(&mut self, _: ReferenceKey, _: Option<Link<Any>>, _: i32) -> bool {
        false
    }
    fn possible_idles(&self, _: ReferenceKey) -> Vec<Link<Idle>> {
        Vec::new()
    }
    fn has_idle_for(&self, _: ReferenceKey) -> bool {
        false
    }
    fn play(&mut self, _: Option<Link<Idle>>) -> bool {
        false
    }
    fn play_eating(&mut self, _: Link<Any>) -> bool {
        false
    }
    fn act_out(&mut self, _: Link<ActionRecord>) -> Result<Option<Link<Idle>>, CannotAct> {
        Err(CannotAct)
    }
    fn head(&self) -> Option<(Vec3, f32)> {
        None
    }
    fn turns_to(&self) -> Option<Vec3> {
        None
    }
    fn door_timer(&mut self) -> &mut f32 {
        &mut self.door_timer
    }
}

impl Legs for Us {
    fn way(&self) -> Option<WayKey> {
        (self.ways.current != 0).then(|| ways::key(self.ways.current))
    }
    fn on_way(&self) -> OnWay {
        self.ways.on_way(&self.scene)
    }
    fn journey(&self, way: WayKey) -> Option<&Journey> {
        self.ways.journeys.get(ways::number(way) as usize - 1)?.as_ref()
    }
    fn journey_mut(&mut self, way: WayKey) -> Option<&mut Journey> {
        self.ways.journeys.get_mut(ways::number(way) as usize - 1)?.as_mut()
    }
    fn is_only_turning(&self, _: Option<WayKey>) -> bool {
        false
    }
    fn is_place_search(&self, _: WayKey) -> bool {
        false
    }
    fn destination(&self) -> Option<Vec3> {
        None
    }
    fn may_search(&mut self) -> bool {
        self.did("may search", &[]);
        !self.ways.ask_again(&self.scene, "may search", 4)
    }
    fn has_time_to_search(&mut self) -> bool {
        answers::has_time_to_search(&self.scene)
    }
    fn count_search(&mut self) {
        self.did("count search", &[]);
    }
    fn go(&mut self, mut journey: Journey, again: Option<WayKey>) -> (WayKey, bool) {
        // This is as always for people in the game.
        journey.may_end_early.get_or_insert(true);
        assert!(again.is_none());
        let is_refused = self.ways.ask_again(&self.scene, "go", 8);
        let keeps_speed = journey.keeps_speed;
        let way = if is_refused { self.ways.add(Some(journey.clone())) } else { self.ways.go(Some(journey.clone())) };
        if keeps_speed {
            self.ways.paces.insert(way, self.scene.facts.pace);
        }
        self.events.push(Event::Go(Box::new(journey), if is_refused { 0 } else { way }));
        (ways::key(way), !is_refused)
    }
    fn go_soon(&mut self, mut journey: Journey, seconds: f32) -> (WayKey, bool) {
        journey.may_end_early.get_or_insert(true);
        let is_refused = self.ways.ask_again(&self.scene, "go", 8);
        let way = self.ways.add(Some(journey.clone()));
        if !is_refused {
            self.ways.late = way;
        }
        self.events.push(Event::GoSoon(Box::new(journey), seconds, if is_refused { 0 } else { way }));
        (ways::key(way), !is_refused)
    }
    fn take_late_way(&mut self) {
        self.did("take way", &[]);
        if answers::is_late_way_found(&self.scene) && self.ways.late != 0 {
            self.ways.current = std::mem::take(&mut self.ways.late);
        }
    }
    fn go_far(&mut self, target: ReferenceKey) -> bool {
        self.tries("go far", &[number(target) as u32], 4)
    }
    fn go_straight(&mut self, _: &[ReferenceKey]) -> Option<WayKey> {
        None
    }
    fn search_place(&mut self, search: &Search) -> WayKey {
        let on_road = match search.on_road {
            None => 0.0,
            Some(true) => 1.0,
            Some(false) => 2.0,
        };
        let Vec3 { x, y, z } = search.center;
        self.did("search", &[x, y, z, search.most_distance, search.least_distance, on_road]);
        ways::key(self.ways.go(None))
    }
    fn found_place(&self, search: WayKey) -> Option<Vec3> {
        answers::found_place(&self.scene, ways::number(search))
    }
    fn turn(&mut self, heading: f32, tolerance: f32) -> bool {
        self.did("turn", &[heading, tolerance]);
        true
    }
    fn look_for(&mut self, mut journey: Journey) -> WayKey {
        journey.may_end_early.get_or_insert(true);
        let way = self.ways.add(Some(journey.clone()));
        self.searches.push(way);
        self.events.push(Event::LooksFor(Box::new(journey), way));
        ways::key(way)
    }
    fn answer(&mut self, search: Option<WayKey>) -> Option<(WayKey, Option<Found>)> {
        let scene = Rc::clone(&self.scene);
        let is_ready = |&way: &u32| {
            search.is_none_or(|search| search == ways::key(way)) && answers::search_result(&scene, way).is_some()
        };
        let way = self.searches.remove(self.searches.iter().position(is_ready)?);
        let points = answers::search_result(&scene, way)?;
        let found = points.map(|points| Found {
            path: Path { points: points.to_vec(), ..Path::default() },
            starts: vec![(scene.place_of(ME).position, None)],
        });
        Some((ways::key(way), found))
    }
    fn change_to(&mut self, journey: Journey, path: Option<Path>, joins_at: Option<Mark>) -> WayKey {
        let count = path.map_or(0, |path| path.points.len()) as u32;
        let way = self.ways.go(Some(journey.clone()));
        self.events.push(Event::ChangesTo(Box::new(journey), count, joins_at, way));
        ways::key(way)
    }
    fn had_time(&self) -> bool {
        answers::had_time(&self.scene)
    }
    fn points(&self) -> &[PathPoint] {
        if self.ways.current == 0 { &[] } else { answers::points(&self.scene, self.ways.current) }
    }
    fn place_on_way(&self) -> Mark {
        answers::place_on_way(&self.scene, self.ways.current)
    }
    fn closest_on_way(&self, position: Vec3) -> Option<(Mark, Vec3)> {
        answers::closest_on_way(&self.scene, self.ways.current, position)
    }
    fn after(&self, distance: f32) -> Option<(Vec3, Vec3)> {
        answers::after(&self.scene, self.ways.current, distance)
    }
    fn way_left(&self) -> Option<f32> {
        answers::way_left(&self.scene, self.ways.current)
    }
    fn way_end(&self) -> Option<Vec3> {
        answers::way_end(&self.scene, self.ways.current)
    }
    fn way_pace(&self) -> f32 {
        self.ways.paces.get(&self.ways.current).copied().unwrap_or(0.0)
    }
    fn can_go_straight_to(&self, position: Vec3) -> bool {
        answers::can_go_straight_to(&self.scene, position)
    }
    fn can_get_behind(&self, door: ReferenceKey) -> bool {
        answers::can_get_behind(&self.scene, number(door))
    }
    fn rough_distance(&self, from: ReferenceKey, goal: Where) -> f32 {
        answers::rough_distance(self.scene.things[number(from)].position, goal.position)
    }
    fn distance_through_doors(&self, _: ReferenceKey) -> Option<f32> {
        None
    }
    fn measure(&mut self, other: ReferenceKey, goal: Where, radius: Option<f32>) {
        for who in [ME, number(other)] {
            let (start, goal) = (self.scene.things[who].position, goal.position);
            self.did("measure", &[start.x, start.y, goal.x, goal.y, radius.unwrap_or(f32::MAX)]);
        }
        self.measures = [(); 2].map(|()| self.ways.add(None));
    }
    fn measured(&mut self) -> Option<[Option<f32>; 2]> {
        let result = |way| answers::search_result(&self.scene, way);
        let length = |way| Some(result(way)?.map(|_| answers::length(&self.scene, way)));
        let [own, other] = self.measures.map(length);
        Some([own?, other?])
    }
    fn movement_for(&self, errand: Errand) -> Movement {
        answers::movement_for(&self.scene, errand)
    }
    fn mount(&mut self, rides: bool) -> bool {
        self.did("mount", &[f32::from(rides)]);
        self.ways.ask_again(&self.scene, "mount", 10)
    }
    fn warp_to(&mut self, reference: ReferenceKey, kind: Warp) -> bool {
        self.did("warp to", &[number(reference) as f32, f32::from(kind == Warp::Alone)]);
        true
    }
    fn catch_up(&mut self, _: &mut Patience) -> bool {
        self.did("catch up", &[]);
        self.ways.ask_again(&self.scene, "catch up", 8)
    }
    fn behind_others(&self) -> f32 {
        0.0
    }
    fn keep_post(&mut self, point: ReferenceKey) {
        self.did("keep", &[number(point) as f32]);
    }
    fn is_post_free(&mut self, point: ReferenceKey) -> bool {
        !self.scene.is("post is taken", &[number(point) as u32], 8)
    }
    fn take_post(&mut self, point: ReferenceKey) -> bool {
        !self.tries("take", &[number(point) as u32], 10)
    }
    fn give_back_post(&mut self, point: ReferenceKey) {
        self.did("give back", &[number(point) as f32]);
    }
}

impl Seats for Us {
    fn choose_place(&mut self, _: bool) -> bool {
        false
    }
    fn way_in(&self) -> WayIn {
        WayIn { has_idle: false, position: Vec3::ZERO, heading: 0.0, keeps_walking: false }
    }
    fn ways_in(&self, _: ReferenceKey) -> Vec<Place<Animation>> {
        Vec::new()
    }
    fn ways_out(&self, _: ReferenceKey) -> Vec<u32> {
        Vec::new()
    }
    fn user_of_place(&self, _: ReferenceKey, _: u32, _: bool) -> Option<ReferenceKey> {
        None
    }
    fn free_place(&self, _: ReferenceKey, _: bool) -> Option<u32> {
        None
    }
    fn use_free_place(&mut self, _: ReferenceKey) -> Option<u32> {
        None
    }
    fn reserve(&mut self, _: ReferenceKey, _: u32, _: bool) -> bool {
        false
    }
    fn reserve_free(&mut self, _: ReferenceKey) -> Option<u32> {
        None
    }
    fn completes_group(&self, _: ReferenceKey) -> bool {
        false
    }
    fn can_use(&self, _: ReferenceKey) -> bool {
        false
    }
    fn is_for_fights(&self, _: ReferenceKey) -> bool {
        false
    }
    fn can_mount(&self, _: ReferenceKey) -> bool {
        false
    }
    fn ride_at_once(&mut self) {}
    fn has_room_to_leave_armor(&self) -> bool {
        false
    }
    fn could_use_without_armor(&self, _: Option<ReferenceKey>) -> bool {
        false
    }
}

impl Hands for Us {
    fn aim_at(&mut self, _: ReferenceKey, _: Option<BodyPart>, _: f32) -> bool {
        false
    }
    fn sneak(&mut self, _: bool) {}
    fn first_slot(&self) -> Slot {
        Slot(0)
    }
    fn in_slot(&self, _: Slot) -> Option<Held> {
        None
    }
    fn slots(&self) -> Vec<Slot> {
        Vec::new()
    }
    fn carried(&self, _: ObjectKind) -> Option<Link<Any>> {
        None
    }
    fn has(&self, _: Option<Link<Any>>, _: ObjectKind) -> bool {
        false
    }
    fn equip(&mut self, _: Link<Any>) -> bool {
        false
    }
    fn unequip(&mut self, _: Slot) -> bool {
        false
    }
    fn attack_step(&self, _: ReferenceKey, _: Slot) -> AttackStep {
        AttackStep::None
    }
    fn attack(&mut self, _: Action, _: Option<ReferenceKey>, _: Slot) -> bool {
        false
    }
    fn gun(&self) -> Gun {
        Gun::default()
    }
    fn can_hold_gun(&self, _: Gun) -> bool {
        false
    }
    fn can_shoot(&self, _: Slot) -> bool {
        false
    }
    fn has_ammo(&self, _: Slot) -> bool {
        false
    }
    fn choose_ammo(&mut self, _: Slot) {}
    fn is_empty(&self, _: Slot) -> bool {
        false
    }
    fn is_charged(&self, _: Slot) -> bool {
        false
    }
    fn can_strike(&self) -> bool {
        false
    }
    fn blows(&self, _: Slot) -> Vec<Blow> {
        Vec::new()
    }
    fn has_action_points(&self) -> bool {
        false
    }
    fn blow_cost(&self, _: usize, _: Slot) -> f32 {
        0.0
    }
    fn choice_chance(&self, _: usize, _: ReferenceKey) -> f32 {
        0.0
    }
    fn would_hit(&self, _: usize, _: ReferenceKey, _: f32) -> bool {
        false
    }
    fn is_blocking(&self) -> bool {
        false
    }
}

impl Magic for Us {
    fn grip(&self, _: Link<Any>) -> Option<Grip> {
        None
    }
    fn is_held(&self, _: Link<Any>) -> bool {
        false
    }
    fn charge_seconds(&self, _: Link<Any>) -> f32 {
        0.0
    }
    fn choose_spell(&mut self, _: ObjectKind, _: bool) -> (Option<Link<Any>>, CastProblem) {
        (None, CastProblem(0))
    }
    fn in_hand(&self, _: Hand) -> Option<Link<Any>> {
        None
    }
    fn take_into(&mut self, _: Link<Any>, _: Hand, _: bool) {}
    fn progress(&self, _: Hand) -> Progress {
        Progress::Idle
    }
    fn is_casting(&self, _: Hand) -> bool {
        false
    }
    fn join_hands(&mut self, _: Hand, _: bool) {}
    fn skip_checks(&mut self, _: Hand) {}
    fn cast(&mut self, _: Link<Any>, _: ReferenceKey, _: Hand) -> bool {
        false
    }
    fn cast_with_both(&mut self, _: ReferenceKey) -> bool {
        false
    }
    fn release(&mut self, _: Hand) -> bool {
        false
    }
    fn interrupt(&mut self, _: Hand) {}
}

impl Speech for Us {
    fn seek_talk(&mut self, _: &mut SeekTalk) -> Outcome {
        Outcome::Continues
    }
    fn end_talk(&mut self, _: &SeekTalk) {}
    fn talk(&mut self, _: &mut TalkStep) -> Outcome {
        Outcome::Continues
    }
    fn say(&mut self, _: &mut SayStep, _: &SayOrders) -> Outcome {
        Outcome::Continues
    }
}
