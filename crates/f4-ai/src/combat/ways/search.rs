//! The search over the triangles of the meshes: step by step, always going on from where the whole way looks cheapest.

use std::collections::HashMap;

use f4_navigation::{
    Allowance, ClosedDoors, EdgeAt, EdgeKind, Location, Meshes, Moves, Passage, PathBuilder, Queue, Surface, TriangleAt,
};
use glam::Vec3;

use super::{
    Request, SearchSettings,
    costs::{self, Leg},
    goals::{Judged, Manner, Purpose, Verdict},
};

/// A place that a search has come to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// The triangle, and the place on it.
    pub place: Location,
    /// How long the way there is.
    pub walked: f32,
    /// What a [`Purpose`] has written on it, such as the number of a place to hide.
    pub label: u16,
    /// How often a [`Purpose`] has asked for a [closer look](Verdict::LookCloser) at it.
    pub stage: u8,
    /// Whether it is in an area in which the fighter likes to be.
    pub is_preferred: bool,
    /// Whether the search has gone on from it. It does so only once, even if it finds a cheaper way there later.
    pub is_done: bool,
}

/// A step of a search.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// Where it leads.
    pub spot: Spot,
    /// What the way from the start costs.
    pub cost: f32,
    /// An estimate of what the rest costs.
    pub rest: f32,
    /// The edge over which it leads, seen from the triangle before. Those who come through a tunnel cross none.
    pub edge: Option<EdgeAt>,
    /// The number of the step before. A start has none.
    pub before: Option<usize>,
}

/// How one gets from one place of a way to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    /// Over this edge, seen from the triangle before.
    Edge(EdgeAt),
    /// To the middle of the same triangle, to dig in there.
    Aside,
    /// Under the ground.
    Tunnel,
}

/// The triangles of a way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// The places, beginning with the start. There is one on each triangle.
    pub spots: Vec<Spot>,
    /// What is between them.
    pub links: Vec<Link>,
    /// Places that the way has to go through exactly, such as those where somebody digs in.
    pub stations: Vec<Spot>,
}

impl Found {
    /// Lets another way follow on this one.
    pub(super) fn append(&mut self, mut next: Self) {
        self.spots.append(&mut next.spots);
        self.links.append(&mut next.links);
        self.stations.append(&mut next.stations);
    }

    /// Makes the way lead from its end to its start.
    pub(super) fn turn_around(&mut self, meshes: &Meshes) {
        self.spots.reverse();
        self.links.reverse();
        for link in &mut self.links {
            if let Link::Edge(edge) = link {
                *edge = meshes.other_side(*edge).unwrap_or(*edge);
            }
        }
    }

    /// Lets the way go through the middle of the triangle in which a tunnel begins. Whoever stands on it goes there
    /// first.
    pub(super) fn dig_in_the_middle(&mut self, meshes: &Meshes) {
        let Some(mut number) = self.links.iter().position(|&link| link == Link::Tunnel) else { return };
        let middle = meshes.center(self.spots[number].place.at);
        if number == 0 && self.spots[0].place.position != middle {
            let start = self.spots[0];
            self.spots.insert(0, start);
            self.links.insert(0, Link::Aside);
            self.stations.push(start);
            number = 1;
        }
        let spot = &mut self.spots[number];
        spot.place.position = middle;
        self.stations.push(*spot);
    }
}

/// How a search ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It found what it was looking for.
    Found,
    /// It did not.
    Failed,
}

/// A search of somebody who fights.
#[derive(Debug)]
pub struct Search<'a> {
    pub(super) request: &'a Request,
    pub(super) ground: PathBuilder<'a>,
    pub(super) settings: &'a SearchSettings,
    /// Edges that were too narrow in an earlier try.
    pub(super) narrow: &'a [EdgeAt],
    /// Whether it looks for a way from the goals to the start. Then ledges lead upward.
    pub(super) is_backward: bool,
    steps: Vec<Step>,
    /// The steps to each triangle since the last station.
    by_triangle: HashMap<u32, usize>,
    queue: Queue,
    /// The step that it goes on from.
    current: Option<usize>,
    /// The first step since the last station.
    first: Option<usize>,
    /// The step with the least estimate for the rest. Once the search is over, this is the goal.
    best: Option<usize>,
    /// A step that will do if nothing better comes.
    second_best: Option<usize>,
    stations: Vec<Spot>,
    /// What a tunnel costs, if the fighter digs.
    tunnel_cost: Option<f32>,
    /// Whether it has looked for tunnels already.
    pub(super) has_dug: bool,
}

/// A triangle beside the current one.
#[derive(Clone, Copy, Debug)]
struct Neighbor {
    place: Location,
    edge: Option<EdgeAt>,
}

impl<'a> Search<'a> {
    /// A search that has no start yet. The goal is there if it is known.
    pub(super) fn new(
        request: &'a Request,
        goal: Option<Vec3>,
        ground: PathBuilder<'a>,
        settings: &'a SearchSettings,
        narrow: &'a [EdgeAt],
    ) -> Self {
        Self {
            request,
            ground,
            settings,
            narrow,
            is_backward: false,
            steps: Vec::new(),
            by_triangle: HashMap::new(),
            queue: Queue::default(),
            current: None,
            first: None,
            best: None,
            second_best: None,
            stations: Vec::new(),
            tunnel_cost: settings.tunnel_cost(request, goal),
            has_dug: false,
        }
    }

    /// All steps in the order in which they were made, such as for showing them to somebody who looks for an error.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    fn meshes(&self) -> &'a Meshes {
        self.ground.meshes
    }

    /// The number of a triangle among all meshes.
    ///
    /// As in every search of the original, two meshes whose forms have the same last four digits are the same.
    fn number(&self, at: TriangleAt) -> u32 {
        self.meshes().id(at.mesh()).0 << 16 | u32::from(at.triangle())
    }

    /// A place that the search comes to for the first time.
    fn spot(&self, place: Location) -> Spot {
        let is_preferred = self.request.areas.prefer(place.position, self.ground.walker.radius);
        Spot { place, walked: 0.0, label: 0, stage: 0, is_preferred, is_done: false }
    }

    /// Forgets to which triangles it has come. What was found up to now stays as the way to the next start.
    pub(super) fn start_over(&mut self) {
        self.by_triangle.clear();
        self.queue = Queue::default();
        (self.current, self.first, self.best) = (None, None, None);
    }

    /// Adds a place to begin at, with what it costs to begin there.
    pub(super) fn add_start(&mut self, place: Location, cost: f32, purpose: &dyn Purpose) {
        let spot = self.spot(place);
        self.add_start_spot(spot, cost, purpose);
    }

    fn add_start_spot(&mut self, spot: Spot, cost: f32, purpose: &dyn Purpose) -> Option<usize> {
        let rest = purpose.rest(&spot);
        let known = self.steps.len();
        let added = self.add(Step { spot, cost, rest, edge: None, before: None });
        match added {
            Some(number) if number == known => self.queue.push(number, rest + cost),
            // The original loses the first of two starts on one triangle if the second one costs less, and that one, too.
            Some(number) => self.queue.remove(number),
            None => {}
        }
        self.first = self.first.or(added);
        added
    }

    /// Begins again at one place, with steps along an old way that leads through others. They are so cheap that the new way
    /// only leaves the old one if it is clearly better.
    pub(super) fn follow_old(
        &mut self,
        start: Location,
        others: &[Location],
        purpose: &dyn Purpose,
        manner: &dyn Manner,
    ) {
        self.start_over();
        let Some(mut last) = self.add_start_spot(self.spot(start), 0.0, purpose) else { return };
        for &next in others {
            match self.go_straight(last, next, self.settings.on_old_way, purpose, manner) {
                Ok(end) => last = end,
                Err(_) => break,
            }
        }
    }

    /// Begins at one place, with steps straight to another one. Gives the triangles on the way, without the last one but with
    /// the edge that leads there, or nothing if the way is not open.
    pub(super) fn go_along(
        &mut self,
        start: Location,
        end: Location,
        purpose: &dyn Purpose,
        manner: &dyn Manner,
    ) -> Option<Found> {
        let first = self.add_start_spot(self.spot(start), 0.0, purpose)?;
        let last = self.go_straight(first, end, 1.0, purpose, manner).ok()?;
        let mut found = self.way_to(last);
        found.spots.pop();
        Some(found)
    }

    /// Adds steps straight from the one before to a place, for a part of their price. Gives the last one, as an error if it
    /// does not get there.
    fn go_straight(
        &mut self,
        before: usize,
        goal: Location,
        part: f32,
        purpose: &dyn Purpose,
        manner: &dyn Manner,
    ) -> Result<usize, usize> {
        let start = self.steps[before].spot.place;
        if start.at == goal.at {
            return Ok(before);
        }
        let meshes = self.meshes();
        let (mut last, mut is_there) = (before, false);
        // Where the ray ends does not matter, only what it crosses.
        let _ = meshes.go_straight(start, goal.position, |crossing| {
            let at = crossing.to.triangle();
            is_there = at == goal.at;
            let middle = meshes.center(at);
            let position = if is_there {
                goal.position
            } else {
                meshes
                    .crossing(crossing.from_edge, [start.position, goal.position])
                    .map_or(middle, |position| position + (middle - position) * self.settings.inside)
            };
            last = self.step_along(last, (crossing.from_edge, Location { at, position }), part, purpose, manner);
            !is_there
        });
        if is_there { Ok(last) } else { Err(last) }
    }

    /// Adds a step over an edge for a part of its price, or finds the one to the same triangle that is as cheap.
    fn step_along(
        &mut self,
        before: usize,
        (edge, place): (EdgeAt, Location),
        part: f32,
        purpose: &dyn Purpose,
        manner: &dyn Manner,
    ) -> usize {
        let from = self.steps[before];
        let spot = self.spot(place);
        let length = costs::distance(place.position, from.spot.place.position);
        let price = self.price(&from.spot, &spot, length, manner).min(self.settings.most).max(0.0);
        let cost = price * part + from.cost;
        let known = self.steps.len();
        let rest = purpose.rest(&spot);
        match self.add(Step { spot, cost, rest, edge: Some(edge), before: Some(before) }) {
            Some(number) if number == known => {
                self.queue.push(number, rest + cost);
                number
            }
            Some(number) => {
                // As with two starts on one triangle, the original loses it.
                self.queue.remove(number);
                (self.steps[number].edge, self.steps[number].before) = (Some(edge), Some(before));
                number
            }
            None => self.by_triangle.get(&self.number(place.at)).copied().unwrap_or(before),
        }
    }

    /// Adds a step, or improves the one to the same triangle. Gives nothing if that one is as cheap.
    fn add(&mut self, step: Step) -> Option<usize> {
        let triangle = self.number(step.spot.place.at);
        if let Some(&known) = self.by_triangle.get(&triangle) {
            let old = &mut self.steps[known];
            if step.cost >= old.cost {
                return None;
            }
            old.cost = step.cost;
            return Some(known);
        }
        self.steps.push(step);
        self.by_triangle.insert(triangle, self.steps.len() - 1);
        Some(self.steps.len() - 1)
    }

    /// Goes on until it comes to a goal, or there is nowhere to go on from. Says whether it came to a goal.
    fn run(&mut self, purpose: &mut dyn Purpose, manner: &dyn Manner) -> bool {
        self.begin();
        while let Some(current) = self.current {
            if self.is_goal(current, purpose, manner) {
                self.best = Some(current);
                return true;
            }
            // A station may have begun a new part of the search.
            if let Some(current) = self.current {
                self.go_on_from(current, purpose, manner);
            }
            self.current = self.queue.pop();
        }
        false
    }

    /// Takes the cheapest start.
    fn begin(&mut self) {
        if self.current.is_none() {
            self.current = self.queue.pop();
            self.best = self.current;
        }
    }

    /// Asks whether this is what the fighter is looking for, and does what the answer asks for.
    fn is_goal(&mut self, current: usize, purpose: &mut dyn Purpose, manner: &dyn Manner) -> bool {
        let Step { spot, rest, before, .. } = self.steps[current];
        let mut ends = Vec::new();
        let judged = Judged { spot: &spot, is_start: before.is_none(), has_second_best: self.second_best.is_some() };
        let verdict = purpose.judge(&judged, &mut ends);
        for (place, label) in ends {
            self.add_end(current, place, label, purpose, manner);
        }
        match verdict {
            Verdict::GoOn => {}
            Verdict::Arrived => return true,
            Verdict::WillDo => self.second_best = Some(current),
            Verdict::LookCloser(label) => {
                let step = &mut self.steps[current];
                step.spot.label = label.unwrap_or(step.spot.label);
                let rest = purpose.rest_at_end(&step.spot, rest);
                if rest < f32::MAX {
                    step.rest = rest;
                    step.spot.stage = step.spot.stage.wrapping_add(1);
                    let estimate = step.rest + step.cost;
                    self.queue.push(current, estimate);
                }
            }
            Verdict::Station => self.add_station(current, purpose),
        }
        false
    }

    /// Begins anew at a place that the way has to go through.
    fn add_station(&mut self, number: usize, purpose: &dyn Purpose) {
        let Step { spot, edge, before, .. } = self.steps[number];
        self.start_over();
        if let Some(start) = self.add_start_spot(spot, 0.0, purpose) {
            (self.steps[start].edge, self.steps[start].before) = (edge, before);
        }
        self.stations.push(spot);
        self.begin();
    }

    /// Adds a place on the current triangle as a possible end of the way.
    fn add_end(&mut self, current: usize, place: Vec3, label: u16, purpose: &dyn Purpose, manner: &dyn Manner) {
        let here = self.steps[current];
        // The way comes straight from the triangle before.
        let from_number = here.before.unwrap_or(current);
        let from = self.steps[from_number];
        let radius = self.ground.walker.radius;
        let is_preferred = self.request.areas.prefer(here.spot.place.position, radius) || here.spot.is_preferred;
        let place = Location { at: here.spot.place.at, position: place };
        let mut spot = Spot { place, label, is_preferred, is_done: true, ..here.spot };
        let liked = if here.spot.is_preferred { self.settings.preferred } else { 1.0 };
        let rest = purpose.rest_at_end(&spot, here.rest) * liked;
        if rest >= f32::MAX {
            return;
        }
        let length = costs::distance(place.position, from.spot.place.position);
        let cost = self.price(&from.spot, &spot, length, manner);
        if cost >= f32::MAX {
            return;
        }
        spot.walked = from.spot.walked + length;
        spot.stage = spot.stage.wrapping_add(1);
        let step = Step { spot, cost: from.cost + cost, rest, edge: here.edge, before: Some(from_number) };
        // It does not stand for its triangle, as other places there can be ends too.
        self.steps.push(step);
        self.queue.push(self.steps.len() - 1, step.rest + step.cost);
    }

    /// Steps to all triangles to which one gets from the current one.
    fn go_on_from(&mut self, current: usize, purpose: &dyn Purpose, manner: &dyn Manner) {
        let neighbors = if self.steps[current].spot.is_done { Vec::new() } else { self.neighbors(current) };
        let better: Vec<_> =
            neighbors.into_iter().filter_map(|neighbor| self.step_to(current, neighbor, purpose, manner)).collect();
        self.steps[current].spot.is_done = true;
        for number in better {
            self.follow(number, current);
        }
    }

    /// Lets a step come after the current one, and gives it a new place in the queue.
    fn follow(&mut self, number: usize, current: usize) {
        let least = self.steps[current].cost;
        let step = &mut self.steps[number];
        if least > step.cost {
            step.cost = least;
        }
        step.before = Some(current);
        let (rest, estimate) = (step.rest, step.rest + step.cost);
        self.queue.push(number, estimate);
        if self.best.is_none_or(|best| rest < self.steps[best].rest) {
            self.best = Some(number);
        }
    }

    fn neighbors(&mut self, current: usize) -> Vec<Neighbor> {
        let Step { spot: Spot { place: here, .. }, before, .. } = self.steps[current];
        let mut neighbors = self.tunnels(here);
        let before = before.map(|before| self.steps[before].spot.place.at);
        for edge in here.at.edges() {
            let Some(behind) = self.meshes().other_side(edge) else { continue };
            if before == Some(behind.triangle()) || self.narrow.contains(&edge) || !self.can_cross(edge, behind) {
                continue;
            }
            let position = self.place_behind(here.position, behind);
            if self.request.areas.allow(position, self.ground.walker.radius) {
                neighbors.push(Neighbor { place: Location { at: behind.triangle(), position }, edge: Some(edge) });
            }
        }
        neighbors
    }

    /// Where a way goes on behind an edge: right behind the point of the edge that is closest to the place before.
    fn place_behind(&self, before: Vec3, behind: EdgeAt) -> Vec3 {
        /// The square of the length of edges that are so short that it does not matter.
        const SHORTEST: f32 = 0.0001;
        let meshes = self.meshes();
        let [start, end] = meshes.ends(behind);
        let edge = end - start;
        let length_squared = edge.dot(edge);
        let part = (before - start).dot(edge) / if length_squared > SHORTEST { length_squared } else { SHORTEST };
        let closest = start + edge * part.clamp(0.0, 1.0);
        closest + (meshes.center(behind.triangle()) - closest) * self.settings.inside
    }

    /// Whether the fighter can go through an edge and be on the triangle behind it.
    fn can_cross(&self, edge: EdgeAt, behind: EdgeAt) -> bool {
        let forbidden = if self.is_backward { EdgeKind::LedgeDown } else { EdgeKind::LedgeUp };
        self.meshes().edge_kind(edge) != Some(forbidden) && can_be_on(&self.ground, behind.triangle())
    }

    /// Steps to a triangle beside the current one, if that is allowed and no way there is known that is as cheap.
    fn step_to(
        &mut self,
        current: usize,
        neighbor: Neighbor,
        purpose: &dyn Purpose,
        manner: &dyn Manner,
    ) -> Option<usize> {
        let Neighbor { place, edge } = neighbor;
        let from = self.steps[current];
        let &Request { farthest, longest, ref path, .. } = self.request;
        if farthest < f32::MAX && costs::distance_squared(place.position, path.start.position) > farthest * farthest {
            return None;
        }
        let length = costs::distance(place.position, from.spot.place.position);
        let walked = length + from.spot.walked;
        if walked > longest {
            return None;
        }
        let spot = Spot { walked, ..self.spot(place) };
        let cost = match edge {
            Some(_) => self.price(&from.spot, &spot, length, manner),
            None => self.tunnel_cost.unwrap_or(f32::MAX),
        };
        if cost >= f32::MAX {
            return None;
        }
        let rest = purpose.rest(&spot);
        let number = self.add(Step { spot, cost: cost + from.cost, rest, edge, before: None })?;
        // If it was there already, only the way to it is new.
        let step = &mut self.steps[number];
        step.edge = edge;
        (step.spot.place.position, step.spot.walked) = (place.position, walked);
        Some(number)
    }

    fn price(&self, from: &Spot, to: &Spot, length: f32, manner: &dyn Manner) -> f32 {
        let leg = Leg { from, to, length };
        let usual = costs::price(&leg, self.request, self.is_backward, self.settings);
        manner.price(&leg, usual)
    }

    /// The triangles in which somebody can come out who digs in here. Only the first place where that is possible
    /// counts, as all others are behind it.
    fn tunnels(&mut self, here: Location) -> Vec<Neighbor> {
        let PathBuilder { meshes, walker, .. } = self.ground;
        if self.has_dug || self.tunnel_cost.is_none() || !meshes.is_soft(here.at) {
            return Vec::new();
        }
        self.has_dug = true;
        let all = meshes.all().flat_map(|(mesh, _)| meshes.triangles(mesh));
        let is_way_out =
            |&at: &TriangleAt| at != here.at && meshes.is_soft(at) && walker.moves.can_be_on(meshes.surface(at));
        let places = all.filter(is_way_out).map(|at| Location { at, position: meshes.center(at) });
        let is_allowed = |place: &Location| self.request.areas.allow(place.position, walker.radius);
        places.filter(is_allowed).map(|place| Neighbor { place, edge: None }).collect()
    }

    /// Looks for the goal. Gives the way there, or if there is none the one that gets closest, and how it ended.
    pub(super) fn find(
        &mut self,
        purpose: &mut dyn Purpose,
        manner: &dyn Manner,
        goal_radius: f32,
    ) -> (Outcome, Found) {
        let mut outcome = Outcome::Failed;
        let mut found = Found::default();
        if self.first.is_none() {
            return (outcome, found);
        }
        let mut last = None;
        if self.run(purpose, manner) {
            (outcome, last) = (Outcome::Found, self.best);
        } else {
            if self.request.path.allowance.contains(Allowance::INCOMPLETE) {
                last = self.best;
            }
            if self.second_best.is_some() {
                (outcome, last) = (Outcome::Found, self.second_best);
            }
        }
        if let Some(last) = last {
            found = self.way_to(last);
        }
        if outcome == Outcome::Found && !self.end_at(purpose.end(), goal_radius, &mut found) {
            outcome = Outcome::Failed;
        }
        (outcome, found)
    }

    /// Lets the way end at the exact place of the goal. Says whether the fighter may be there.
    fn end_at(&self, end: Option<Vec3>, goal_radius: f32, found: &mut Found) -> bool {
        if let [first, last] = found.spots[..]
            && first.place.at == last.place.at
        {
            found.links.clear();
        }
        let Some(end) = end else { return true };
        if let [only] = found.spots[..] {
            found.spots.push(only);
        }
        let radius = self.ground.walker.radius;
        if !self.request.areas.allow(end, radius) || is_blocked(&self.ground, end, goal_radius) {
            return false;
        }
        if let Some(last) = found.spots.last_mut() {
            last.place.position = end;
        }
        true
    }

    fn way_to(&self, last: usize) -> Found {
        let mut step = &self.steps[last];
        let mut found = Found { stations: self.stations.clone(), ..Found::default() };
        while let Some(before) = step.before {
            found.spots.push(step.spot);
            found.links.push(step.edge.map_or(Link::Tunnel, Link::Edge));
            step = &self.steps[before];
        }
        found.spots.push(step.spot);
        found.spots.reverse();
        found.links.reverse();
        found
    }
}

/// Whether a fighter can be on a triangle. They ask for each door that is closed there.
pub(super) fn can_be_on(ground: &PathBuilder<'_>, at: TriangleAt) -> bool {
    let PathBuilder { meshes, walker, surroundings, settings, .. } = ground;
    let surface = meshes.surface(at);
    let has = |flag| surface.contains(flag);
    let moves = |moves: Moves| walker.moves.intersects(moves);
    let is_dry = !surface.intersects(Surface::WATER | Surface::FLOATING_ONLY);
    let is_possible = !(has(Surface::NOT_FOR_LARGE) && walker.is_large(settings)
        || has(Surface::WATER) && !moves(Moves::SWIM | Moves::FLOAT)
        || has(Surface::FLOATING_ONLY) && !moves(Moves::FLOAT)
        || is_dry && !moves(Moves::WALK));
    let opens_doors = || {
        walker.closed_doors == ClosedDoors::IfAllowed
            && meshes.doors_on(at).iter().all(|&door| surroundings.passage(door) != Passage::Locked)
    };
    is_possible && (!has(Surface::CLOSED_DOOR) || opens_doors())
}

/// Whether something that stands on the meshes, such as furniture, is in the way of somebody who wants to stop at a
/// place.
pub(super) fn is_blocked(ground: &PathBuilder<'_>, place: Vec3, radius: f32) -> bool {
    ground.meshes.all().any(|(_, mesh)| {
        ground.surroundings.obstacles(mesh).iter().any(|thing| {
            let distance_squared = costs::distance_squared(place, thing.center);
            distance_squared < thing.radius * thing.radius && distance_squared.sqrt() + thing.radius > radius
        })
    })
}
