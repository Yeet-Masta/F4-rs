//! Our side of a made-up fight.

use std::{cell::RefCell, sync::Arc};

use f4_ai::{
    combat::{
        controller::{Class, PathKey, RequestKey},
        events::Event,
        path::{
            Ask, Body, CombatPath, ComeAlong, Company, Destination, GuideKey, Moment, Mover, Near, Order, Pace,
            PathSettings, Paths, Progress, RequestState, Rules, SearchId, Ticket, Walk, with_path,
        },
        questions::partners::Needs,
        state::Place,
    },
    movement::speed::pace::Quickness,
    packages::places::Space,
};
use f4_forms::{FormId, Link, navmesh};
use f4_navigation::{Allowance, ClosedDoors, Facing, Hazard, HazardKind, Moves, Path};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use glam::Vec3;
use slotmap::{Key, KeyData, SlotMap};

use crate::{
    saves::Kept,
    script::{Asked, Asks, Did, FIGHTER, Look, PEOPLE, Route, Script, Shared, TARGET, bits, points},
};

/// What they are told to go by, and their way, and where the order began.
#[derive(Clone, Debug)]
pub struct Going {
    ticket: Ticket,
    way: Arc<Path>,
    start: Vec3,
}

#[derive(Clone, Debug)]
pub struct Request {
    what: ComeAlong,
    state: RequestState,
    /// How often the partner has it. Who gets it twice has to let go of it twice.
    holders: u32,
}

pub struct Ours {
    pub script: Script,
    pub clock: Clock,
    pub settings: PathSettings,
    pub log: Vec<Did>,
    pub paths: Paths,
    going: [Option<Going>; PEOPLE],
    tickets: u64,
    pub guides: SlotMap<GuideKey, Option<u32>>,
    pub requests: SlotMap<RequestKey, Request>,
    /// The last request that somebody took.
    sent: Option<RequestKey>,
    pub takes_requests: [bool; PEOPLE],
    /// Whether the fighter flies. Then the game copies the order for whoever moves them, each time that they get it.
    pub is_in_air: bool,
    /// Where the last copy begins.
    air_start: Vec3,
    /// What is in the last save, the request in it, and how much room what a search looks for takes there.
    pub saved: RefCell<Kept>,
    pub come_along: Option<RequestKey>,
    pub search_size: usize,
    /// The paths that were loaded, in that order.
    pub loaded: Vec<PathKey>,
}

pub fn actor(number: usize) -> ActorKey {
    KeyData::from_ffi(1 << 32 | (number as u64 + 1)).into()
}

fn number(reference: ReferenceKey) -> usize {
    (reference.data().as_ffi() & 0xffff) as usize - 1
}

/// Which one a key means, unless it is that of nobody.
pub fn index(key: KeyData) -> Option<usize> {
    (key != KeyData::default()).then(|| (key.as_ffi() & 0xffff) as usize - 1)
}

fn who(actor: ActorKey) -> usize {
    (actor.data().as_ffi() & 0xffff) as usize - 1
}

pub fn thing(number: usize) -> ReferenceKey {
    actor(number).into()
}

/// The cell for each space.
pub fn cell(space: usize) -> navmesh::Place {
    navmesh::Place::World { world: Link::new(FormId(space as u32 + 1)), x: 0, y: 0 }
}

fn space_of(place: navmesh::Place) -> usize {
    match place {
        navmesh::Place::World { world, .. } => world.id.0 as usize,
        navmesh::Place::Cell(_) => 0,
    }
}

pub fn space(number: usize) -> Space {
    Space::World(Link::new(FormId(number as u32 + 1)))
}

fn space_number(space: Option<Space>) -> usize {
    space.map_or(0, |space| match space {
        Space::World(world) => world.id.0 as usize,
        Space::Room(_) => unreachable!("there are only worlds here"),
    })
}

impl Ours {
    pub fn new(script: Script, settings: PathSettings) -> Self {
        Self {
            script,
            clock: Clock::default(),
            settings,
            log: Vec::new(),
            paths: Paths::default(),
            going: [const { None }; PEOPLE],
            tickets: 0,
            guides: SlotMap::with_key(),
            requests: SlotMap::with_key(),
            sent: None,
            takes_requests: [true; PEOPLE],
            is_in_air: false,
            air_start: Vec3::ZERO,
            saved: RefCell::default(),
            come_along: None,
            search_size: 0,
            loaded: Vec::new(),
        }
    }

    pub fn add(&mut self, path: CombatPath) -> PathKey {
        self.paths.add(path)
    }

    pub fn act<R>(&mut self, key: PathKey, act: impl FnOnce(&mut CombatPath, &mut Self, &PathSettings) -> R) -> R {
        let settings = self.settings;
        with_path(self, key, |path, scene| act(path, scene, &settings)).expect("nobody removed it")
    }

    pub fn make_guide(&mut self, number: u32) -> GuideKey {
        self.guides.insert(Some(number))
    }

    /// Lets the partner do something with the last request.
    pub fn answer_request(&mut self, state: Option<RequestState>) {
        let sent = if state.is_none() { self.sent.take() } else { self.sent };
        if let Some(request) = sent.and_then(|sent| self.requests.get_mut(sent)) {
            match state {
                Some(state) if request.holders > 0 => request.state = state,
                Some(_) => {}
                None => request.holders = request.holders.saturating_sub(1),
            }
        }
    }

    pub fn last_request(&self) -> Option<u32> {
        self.sent.and_then(|sent| self.requests.get(sent)).filter(|it| it.holders > 0).map(|it| it.state as u32)
    }

    fn give_ticket(&mut self, actor: ActorKey, order: &Order, way: Arc<Path>) -> Ticket {
        self.tickets += 1;
        let ticket = Ticket(self.tickets);
        self.going[who(actor)] = Some(Going { ticket, way, start: order.request.path.start.position });
        ticket
    }

    /// What is in a path, also in its parts.
    pub fn look(&mut self, key: PathKey) -> Look {
        self.act(key, |path, scene, settings| {
            let sharing = path.sharing().cloned().map(|sharing| {
                let parts = sharing.parts().map(|part| part.map(|part| scene.look(part)));
                let request = sharing.request().map(|request| {
                    let Request { what, state, .. } = &scene.requests[request];
                    (*state as u32, who(what.partner), what.distance.to_bits(), what.way.is_some())
                });
                Box::new(Shared {
                    stage: sharing.stage(),
                    partners: sharing
                        .partners()
                        .iter()
                        .map(|partner| index(partner.data()).unwrap_or(usize::MAX))
                        .collect(),
                    way: sharing.way().map(|way| points(way)),
                    lengths: sharing.lengths().map(f32::to_bits),
                    parts,
                    request,
                })
            });
            let target = path.asked().and_then(|(_, destination)| match destination {
                Destination::Thing(target)
                | Destination::Things { target, .. }
                | Destination::Person { target, .. }
                | Destination::Leader { target, .. } => Some((
                    bits(target.near.place.position),
                    space_number(target.near.place.space),
                    target.near.radius.unwrap_or(-1.0).to_bits(),
                    target.thing.map(number),
                )),
                Destination::Nowhere | Destination::Place(_) | Destination::Places(_) => None,
            });
            Look {
                states: [path.state(), path.last_state()],
                pace: path.pace() as u32,
                guides: path.guides().len(),
                asks: path.order().map(asks),
                found: path.found().map(|way| points(way)),
                end: path.end_of_way(scene).map(|(place, _)| bits(place)),
                distance: path.distance(scene, settings).map(f32::to_bits),
                after: path.place_after(150.0, scene, settings).map(bits),
                is_almost_there: path.is_almost_there(scene),
                is_impossible: path.is_impossible(),
                target,
                sharing,
            }
        })
    }

    pub fn guide_class_of(&self, guide: GuideKey) -> Class {
        match self.guides[guide] {
            Some(number) => Class(number),
            None => Class::named("CombatFollowTargetPathController"),
        }
    }

    fn place_path(&mut self, actor: ActorKey, place: Vec3, pace: Pace, rules: Rules) -> PathKey {
        let space = Some(space(self.script.things[who(actor)].space));
        let near = Near { place: Place { position: place, space }, radius: None };
        let path = CombatPath::new(actor, Ask::Walk, Destination::Place(near), Walk::default(), rules);
        let key = self.add(path);
        self.act(key, |path, scene, settings| path.ask(pace, scene, settings));
        key
    }
}

pub fn route(order: &Order) -> Route {
    let path = &order.request.path;
    Route {
        start: bits(path.start.position),
        start_space: space_of(path.start.place),
        start_heading: path.start.heading.map(f32::to_bits),
        goal: bits(path.goal.position),
        goal_space: space_of(path.goal.place),
        goal_radius: path.goal.radius.to_bits(),
        goal_heading: path.goal.facing.map(|facing| match facing {
            Facing::Heading(heading) => heading.to_bits(),
            Facing::Toward(_) => unreachable!("nobody looks at a point here"),
        }),
        has_goal: order.request.has_goal,
        hazards: path
            .hazards
            .iter()
            .map(|Hazard { position, radius, cost, .. }| {
                let [x, y, z] = bits(*position);
                [x, y, z, radius.to_bits(), cost.to_bits()]
            })
            .collect(),
        is_incomplete: path.allowance.contains(Allowance::INCOMPLETE),
        body: [order.walker.radius, order.walker.height, order.float_height].map(f32::to_bits),
        moves: order.walker.moves.bits(),
        opens_doors: order.walker.closed_doors == ClosedDoors::IfAllowed,
        keys: order.keys.map(who),
        ignores: order.ignores.map(who),
        drive: order
            .drive
            .map(|drive| [drive.pace, drive.acceleration, drive.deceleration, drive.turning].map(f32::to_bits)),
    }
}

fn asks(order: &Order) -> Asks {
    Asks {
        route: route(order),
        searched: order.searched.bits(),
        rules: order.rules.bits() as u32,
        target_height: order.request.target_height.to_bits(),
        farthest: order.request.farthest.to_bits(),
        longest: order.request.longest.to_bits(),
        goals: order
            .goals
            .iter()
            .map(|goal| (bits(goal.position), goal.radius.to_bits(), goal.cost.to_bits()))
            .collect(),
        ends_plainly: order.ends_plainly,
    }
}

impl Mover for Ours {
    fn clock(&self) -> Clock {
        self.clock
    }
    fn is_there(&self, actor: ActorKey) -> bool {
        index(actor.data()).is_some_and(|who| self.script.things[who].is_there)
    }
    fn body(&self, actor: ActorKey) -> Option<Body> {
        let it = self.script.things[index(actor.data())?];
        let [acceleration, deceleration, turning] = it.quickness;
        it.is_there.then_some(Body {
            position: it.place,
            place: cell(it.space),
            radius: it.radius,
            path_radius: if it.is_flying { it.fly_radius } else { it.walk_radius },
            walk_radius: it.walk_radius,
            height: it.height,
            float_height: it.float_height,
            moves: Moves::from_bits_retain(it.moves),
            fights_in_water: it.fights_in_water,
            opens_doors: it.opens_doors,
            speed: it.speed,
            is_sprinting: it.is_sprinting,
            heading: it.heading,
            quickness: Quickness { acceleration, deceleration, turning },
            speeds: Some(self.script.speeds),
        })
    }
    fn cell(&self, place: Place) -> navmesh::Place {
        place.space.map_or(navmesh::Place::Cell(None), |space| cell(space_number(Some(space)) - 1))
    }
    fn place(&self, thing: ReferenceKey) -> Option<Place> {
        let it = self.script.things[number(thing)];
        it.is_there.then_some(Place { position: it.place, space: Some(space(it.space)) })
    }
    fn place_later(&self, thing: ReferenceKey, seconds: f32) -> Vec3 {
        let it = self.script.things[number(thing)];
        it.place + Vec3::new(seconds * 10.0, 0.0, 0.0)
    }
    fn distance_squared(&self, actor: ActorKey, thing: ReferenceKey) -> f32 {
        let (from, to) = (self.script.things[who(actor)], self.script.things[number(thing)]);
        if from.space == to.space { (to.place - from.place).length_squared() } else { f32::MAX }
    }
    fn person(&self, thing: ReferenceKey) -> Option<ActorKey> {
        (number(thing) < PEOPLE).then(|| actor(number(thing)))
    }
    fn last_known_place(&self, fighter: ActorKey, target: ActorKey) -> Option<Place> {
        let is_hidden = !self.script.things[who(fighter)].sees_target && who(target) == TARGET;
        let is_known = is_hidden && who(fighter) == FIGHTER && self.script.works(Asked::IsKnown, 0);
        is_known
            .then_some(Place { position: Vec3::new(self.script.frame as f32 * 9.0, 5.0, 6.0), space: Some(space(0)) })
    }
    fn aim_heading(&self, actor: ActorKey) -> f32 {
        self.script.things[who(actor)].aim
    }
    fn float_height(&self, actor: ActorKey) -> f32 {
        self.script.things[who(actor)].float_height
    }
    fn is_on_ceiling(&self, actor: ActorKey) -> bool {
        self.script.things[who(actor)].is_on_ceiling
    }
    fn set_out(&mut self, actor: ActorKey, order: &Order) -> Option<Ticket> {
        if !self.is_there(actor) {
            return None;
        }
        self.log.push(Did::SetOut(who(actor), Box::new(route(order))));
        if who(actor) == FIGHTER && !order.ends_plainly {
            self.air_start = order.request.path.start.position;
        }
        let way = self.script.ways[self.script.answer(Asked::Now, who(actor), 5) as usize].clone();
        self.script.works(Asked::CanSetOut, who(actor)).then(|| self.give_ticket(actor, order, way))
    }
    fn follow(&mut self, actor: ActorKey, order: &Order, way: &Arc<Path>) -> Option<Ticket> {
        if !self.is_there(actor) {
            return None;
        }
        self.log.push(Did::Follow(who(actor), Box::new(route(order)), points(way)));
        Some(self.give_ticket(actor, order, way.clone()))
    }
    fn renew(&mut self, actor: ActorKey, order: &mut Order) -> bool {
        order.request.path.start.position = self.script.things[who(actor)].place;
        self.script.works(Asked::CanRenew, who(actor))
    }
    fn is_worth_retry(&self, _: &Order) -> bool {
        self.script.works(Asked::HasMesh, 0) && self.script.works(Asked::IsAvoided, 0)
    }
    fn unused_start(&self, actor: ActorKey, _: &Order) -> Option<Vec3> {
        let is_unused = self.script.answer(Asked::IsUnused, who(actor), 2) == 0;
        self.going[who(actor)]
            .as_ref()
            .filter(|_| is_unused)
            .map(|going| if self.is_in_air && who(actor) == FIGHTER { self.air_start } else { going.start })
    }
    fn progress(&self, actor: ActorKey, ticket: Ticket) -> Progress {
        if self.going[who(actor)].as_ref().is_none_or(|going| going.ticket != ticket) {
            return Progress::Unknown;
        }
        match progress(&self.script, who(actor)) {
            -1 => Progress::Interrupted,
            0 => Progress::Unknown,
            1 => Progress::Searching,
            2 => Progress::Following,
            _ => Progress::Arrived,
        }
    }
    fn current(&self, actor: ActorKey) -> Option<(Ticket, Arc<Path>)> {
        self.going[who(actor)].as_ref().map(|going| (going.ticket, going.way.clone()))
    }
    fn distance_left(&self, actor: ActorKey) -> Option<f32> {
        (self.script.follows(who(actor)) && self.script.answer(Asked::HasDistance, who(actor), 2) == 0)
            .then_some(77.0 + self.script.frame as f32)
    }
    fn mark(&self, actor: ActorKey) -> Option<f32> {
        self.script.follows(who(actor)).then_some(0.25)
    }
    fn points_left(&self, actor: ActorKey) -> Option<usize> {
        self.script.follows(who(actor)).then(|| self.script.answer(Asked::PointsLeft, who(actor), 4) as usize)
    }
    fn halt(&mut self, actor: ActorKey, deceleration: f32) {
        self.log.push(Did::Halt(who(actor), deceleration.to_bits()));
    }
    fn sprint(&mut self, actor: ActorKey, is_sprinting: bool) {
        self.log.push(Did::Sprint(who(actor), is_sprinting));
    }
    fn is_animated(&self, actor: ActorKey) -> bool {
        self.script.answer(Asked::IsAnimated, who(actor), 20) != 0
    }
    fn search(&mut self, actor: ActorKey, order: &Order) -> Option<SearchId> {
        if who(actor) == FIGHTER && !order.ends_plainly {
            self.air_start = order.request.path.start.position;
        }
        self.log.push(Did::Search(Box::new(route(order))));
        self.script.can_search().then_some(SearchId(0))
    }
    fn take_result(&mut self, _: SearchId) -> Option<Option<Arc<Path>>> {
        if self.script.answer(Asked::Result, 1, 3) == 0 {
            return None;
        }
        Some(self.script.way(Asked::Result, 0).map(|number| self.script.ways[number].clone()))
    }
    fn search_now(&mut self, order: &Order) -> Option<Arc<Path>> {
        self.air_start = order.request.path.start.position;
        self.log.push(Did::SearchNow(Box::new(route(order))));
        self.script.way(Asked::Now, 9).map(|number| self.script.ways[number].clone())
    }
}

/// How far somebody is: -1 to 3, as the game has it.
pub fn progress(script: &Script, who: usize) -> i32 {
    match script.answer(Asked::Progress, who, 6 + 4 * script.calm) {
        0 => -1,
        1 => 0,
        2 | 3 => 1,
        4 => 3,
        _ => 2,
    }
}

impl Company for Ours {
    fn paths(&mut self) -> &mut Paths {
        &mut self.paths
    }
    fn is_fighting(&self, actor: ActorKey) -> bool {
        self.script.things[who(actor)].is_there && self.script.things[who(actor)].is_fighting
    }
    fn tell(&mut self, actor: ActorKey, event: Event) {
        let Event::PathChanged { from, to, .. } = event else { unreachable!("{event:?}") };
        self.log.push(Did::Told(who(actor), from, to));
    }
    fn prepare_path(&mut self, actor: ActorKey, _: &mut CombatPath) -> bool {
        self.script.works(Asked::PreparesPath, who(actor))
    }
    fn prepare_order(&mut self, actor: ActorKey, _: &mut Order) -> bool {
        self.script.works(Asked::PreparesOrder, who(actor))
    }
    fn guide(&mut self, guide: GuideKey, moment: Moment, path: &mut CombatPath) {
        if self.guides[guide].is_none() && moment == Moment::Leaves {
            // As the one of the game does, who can have slowed them down.
            path.reset_speed(self, &self.settings);
        }
        if let Some(number) = self.guides[guide] {
            self.log.push(Did::Guide(
                number,
                match moment {
                    Moment::Joined => "joined",
                    Moment::SetsOut => "sets out",
                    Moment::Frame => "frame",
                    Moment::Ends => "ends",
                    Moment::Fails => "fails",
                    Moment::Leaves => "leaves",
                },
            ));
        }
    }
    fn guide_class(&self, guide: GuideKey) -> Class {
        self.guide_class_of(guide)
    }
    fn guide_behind(&mut self, _: ActorKey, _: f32) -> GuideKey {
        self.guides.insert(None)
    }
    fn partners(&self, _: ActorKey, distance: f32, needs: Needs) -> Vec<ActorKey> {
        // The log is for what one does, and this only asks. So the numbers are in the answer.
        assert_eq!((distance, needs.bits() & 1), (700.0, 1));
        partners(&self.script).into_iter().map(actor).collect()
    }
    fn may_go(&self, actor: ActorKey, _: &Path) -> bool {
        self.script.works(Asked::MayGo, who(actor))
    }
    fn place_near(&self, actor: ActorKey, way: &Path, distance: f32) -> Option<Vec3> {
        place_near(&self.script, who(actor), way.points[0].position, distance)
    }
    fn path_to(&mut self, actor: ActorKey, place: Vec3, pace: Pace, rules: Rules) -> PathKey {
        self.place_path(actor, place, pace, rules)
    }
    fn path_to_goal(&mut self, actor: ActorKey, goal: (Vec3, navmesh::Place), pace: Pace, rules: Rules) -> PathKey {
        self.place_path(actor, goal.0, pace, rules)
    }
    fn path_behind(&mut self, actor: ActorKey, leader: ActorKey, _: f32, pace: Pace, rules: Rules) -> PathKey {
        self.place_path(actor, self.script.things[who(leader)].place, pace, rules)
    }
    fn hazard(&self, actor: ActorKey) -> Hazard {
        let position = self.script.things[who(actor)].place;
        Hazard { position, radius: 50.0, cost: f32::MAX, kind: HazardKind::Blocked }
    }
    fn add_request(&mut self, what: ComeAlong, state: RequestState) -> RequestKey {
        self.requests.insert(Request { what, state, holders: 0 })
    }
    fn way_of_request(&self, request: RequestKey) -> Option<PathKey> {
        self.requests[request].what.way
    }
    fn request_state(&self, request: RequestKey) -> Option<RequestState> {
        let request = &self.requests[request];
        (request.holders > 0).then_some(request.state)
    }
    fn set_request_state(&mut self, request: RequestKey, state: RequestState) {
        self.requests[request].state = state;
    }
    fn send_request(&mut self, partner: ActorKey, request: RequestKey) -> bool {
        self.log.push(Did::Send(who(partner)));
        let takes = self.script.works(Asked::Sends, who(partner));
        if takes {
            self.requests[request].holders += 1;
            self.sent = Some(request);
        }
        takes
    }
    fn start_request(&mut self, request: RequestKey) {
        self.log.push(Did::Begin);
        self.requests[request].state = RequestState::Active;
    }
    fn forget_request(&mut self, _: RequestKey) {}
    fn take_requests(&mut self, actor: ActorKey, takes: bool) {
        self.takes_requests[who(actor)] = takes;
    }
}

/// Who could come along.
pub fn partners(script: &Script) -> Vec<usize> {
    match script.answer(Asked::Partners, 0, 6) {
        0 => vec![],
        1 => vec![2],
        2 | 3 => vec![1],
        4 => vec![1, 2],
        _ => vec![2, 1],
    }
}

/// A place on a way close to somebody.
pub fn place_near(script: &Script, who: usize, start: Vec3, distance: f32) -> Option<Vec3> {
    (script.answer(Asked::IsNear, who, 3) == 0).then(|| start + Vec3::new(distance * 0.5, 10.0, 0.0))
}
