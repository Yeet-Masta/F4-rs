//! Keeping animations in step, so that the left foot of a walk meets the left foot of a run.
//!
//! Animations can have points for this, which are events with a mark in the file. Between two points that all of them have,
//! each is played as fast as it has to be for all to reach the next point together.

use super::names::EventId;

/// How many points an animation has at most. More are left out.
const MOST_POINTS: usize = 16;

/// Shorter times than this to the next point are too short to divide by.
const SHORTEST: f32 = 0.0001;

/// A point that animations can have in common.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point {
    pub mark: Mark,
    /// In seconds from the start, at the speed of the animation.
    pub time: f32,
}

/// What a point is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    Event(EventId),
    /// The start or the end of the animation, where no point is found.
    Boundary,
}

/// The two points that the time is between, and how far it is from the first to the second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Interval {
    pub start: Point,
    pub end: Point,
    /// From 0 to 1. There is none until the interval was worked out.
    pub part: Option<f32>,
}

/// What a node says about its time, so that others can keep step with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sync {
    points: [Point; MOST_POINTS],
    count: usize,
    /// In seconds. What has no length cannot keep step.
    pub duration: f32,
    pub time: f32,
    /// How fast it has to be played to keep step.
    pub speed: f32,
    pub interval: Interval,
    pub is_cyclic: bool,
    pub is_additive: bool,
}

/// Something that takes part in a blend.
#[derive(Clone, Copy, Debug)]
pub(super) struct Partner<K> {
    /// Who it is.
    pub key: K,
    pub sync: Sync,
    pub weight: f32,
    /// Whether it began just now, so that it can jump to the time of the others.
    pub is_new: bool,
}

const NOWHERE: Point = Point { mark: Mark::Boundary, time: 0.0 };

impl Default for Sync {
    fn default() -> Self {
        Self {
            points: [NOWHERE; MOST_POINTS],
            count: 0,
            duration: 0.0,
            time: 0.0,
            speed: 1.0,
            interval: Interval { start: NOWHERE, end: NOWHERE, part: None },
            is_cyclic: false,
            is_additive: false,
        }
    }
}

/// How far a time is from one to another, from 0 to 1.
fn part_of(time: f32, start: f32, end: f32) -> f32 {
    if end - start > 0.0 { (time - start) / (end - start) } else { 0.0 }
}

impl Sync {
    pub fn points(&self) -> &[Point] {
        &self.points[..self.count]
    }

    pub fn add_point(&mut self, point: Point) {
        if let Some(place) = self.points.get_mut(self.count) {
            *place = point;
            self.count += 1;
        }
    }

    pub fn clear_points(&mut self) {
        self.count = 0;
    }

    /// Nothing can keep step with this any more.
    pub fn give_up(&mut self) {
        self.count = 0;
        self.duration = 0.0;
        self.speed = 1.0;
        self.interval.part = None;
    }

    /// Changes each point.
    pub fn map_points(&mut self, change: impl Fn(EventId) -> EventId) {
        for point in &mut self.points[..self.count] {
            if let Mark::Event(event) = &mut point.mark {
                *event = change(*event);
            }
        }
    }

    /// Lets time pass until the next time that it is worked out from what plays.
    pub fn pass(&mut self, seconds: f32) {
        self.time += seconds;
        if self.duration != 0.0 && self.time > self.duration {
            self.time -= super::variables::whole(self.time / self.duration) as f32 * self.duration;
        }
    }

    /// The first point after a time that is one of `marks`, going round if it is cyclic.
    fn next_point(&self, time: f32, marks: &[Mark]) -> Point {
        let wanted = |point: &&Point| marks.contains(&point.mark);
        let later = self.points().iter().filter(|point| time < point.time).find(wanted);
        if let Some(&point) = later {
            return point;
        }
        let again = self.points().iter().take_while(|point| time >= point.time).find(wanted);
        match again {
            Some(point) if self.is_cyclic => Point { time: point.time + self.duration, ..*point },
            _ => Point { mark: Mark::Boundary, time: self.duration },
        }
    }

    /// The last point before a time that is one of `marks`, going round if it is cyclic.
    fn previous_point(&self, time: f32, marks: &[Mark]) -> Point {
        let wanted = |point: &&Point| marks.contains(&point.mark);
        let earlier = self.points().iter().rev().filter(|point| time > point.time).find(wanted);
        if let Some(&point) = earlier {
            return point;
        }
        let again = self.points().iter().rev().take_while(|point| time <= point.time).find(wanted);
        match again {
            Some(point) if self.is_cyclic => Point { time: point.time - self.duration, ..*point },
            _ => NOWHERE,
        }
    }

    /// Finds the points around the time among those that all have.
    fn place_between(&mut self, common: &[Mark]) {
        self.interval.start = self.previous_point(self.time, common);
        self.interval.end = self.next_point(self.interval.start.time, common);
        self.interval.part = Some(part_of(self.time, self.interval.start.time, self.interval.end.time));
    }

    /// Finds the same points as in `leader`. If it `jumps`, its time becomes the one that fits.
    ///
    /// Says whether it can keep step.
    pub fn follow(&mut self, leader: &Self, jumps: bool) -> bool {
        let Interval { start, end, .. } = leader.interval;
        self.interval.end = if end.mark == Mark::Boundary {
            Point { mark: Mark::Boundary, time: self.duration }
        } else {
            self.next_point(if jumps { 0.0 } else { self.time }, &[end.mark])
        };
        self.interval.start = if start.mark == Mark::Boundary {
            NOWHERE
        } else {
            self.previous_point(if jumps { self.interval.end.time } else { self.time }, &[start.mark])
        };
        if jumps {
            self.jump_to(leader);
        } else if self.time < self.interval.start.time {
            self.interval.start = self.next_point(self.time, &[start.mark]);
            self.interval.end = self.next_point(self.interval.start.time, &[end.mark]);
        }
        self.interval.part = Some(part_of(self.time, self.interval.start.time, self.interval.end.time));
        self.is_cyclic || !leader.is_cyclic || self.interval.end.mark != Mark::Boundary
    }

    /// Takes the time that fits that of `leader`.
    fn jump_to(&mut self, leader: &Self) {
        let (start, end) = (self.interval.start, self.interval.end);
        let (first, last) = (leader.interval.start, leader.interval.end);
        if start.mark == Mark::Boundary && end.mark == Mark::Boundary {
            self.time = start.time + leader.time / leader.duration * (end.time - start.time);
        } else if leader.time > last.time || leader.time < first.time {
            let (from, to) = leader.neighbors();
            self.time = part_of(leader.time, from, to) * (end.time - start.time) + start.time;
        } else if last.mark == Mark::Boundary {
            self.time = (leader.time - first.time) + start.time;
            if self.time > end.time {
                if self.is_cyclic && self.duration > 0.0 {
                    while self.time > self.duration {
                        self.time -= self.duration;
                    }
                    if start.time > self.time {
                        self.interval.start.time = start.time - self.duration;
                    }
                } else {
                    self.time = end.time;
                }
            }
        } else if first.mark == Mark::Boundary {
            self.time = end.time - (last.time - leader.time);
            if self.time < 0.0 {
                if self.is_cyclic && self.duration > 0.0 {
                    while self.time < 0.0 {
                        self.time += self.duration;
                    }
                    if self.time > end.time {
                        self.interval.end.time = self.duration + end.time;
                    }
                } else {
                    self.time = 0.0;
                }
            }
        } else {
            let part = leader.interval.part.unwrap_or_else(|| part_of(leader.time, first.time, last.time));
            self.time = (end.time - start.time) * part + start.time;
        }
        if self.time < 0.0 {
            self.time += self.duration;
            self.interval.start.time += self.duration;
            self.interval.end.time += self.duration;
        }
    }

    /// The times of the points before and after the time, whatever they are.
    fn neighbors(&self) -> (f32, f32) {
        let points = self.points();
        let next = points.iter().position(|point| self.time <= point.time).unwrap_or(points.len());
        let goes_round = self.is_cyclic && !points.is_empty();
        let from = match next.checked_sub(1) {
            Some(previous) => points[previous].time,
            None if goes_round => points[points.len() - 1].time - self.duration,
            None => 0.0,
        };
        let to = match points.get(next) {
            Some(point) => point.time,
            None if goes_round => self.duration + points[0].time,
            None => self.duration,
        };
        (from, to)
    }
}

/// The marks that all have, in the order of the first.
fn common_marks<K>(partners: &[Partner<K>]) -> Vec<Mark> {
    let Some((first, others)) = partners.split_first() else { return Vec::new() };
    let mut common = Vec::new();
    for Point { mark, .. } in first.sync.points() {
        let all_have = others.iter().all(|other| other.sync.points().iter().any(|point| point.mark == *mark));
        if all_have && !common.contains(mark) {
            common.push(*mark);
        }
    }
    common
}

/// Works out how fast each has to be played so that all reach the next point together, and what the blend of them is like.
///
/// Those that cannot keep step lose their length and are taken out. What is left has its new times and speeds.
pub(super) fn keep_step<K: Copy + PartialEq>(partners: &mut Vec<Partner<K>>, blend: &mut Sync) -> Vec<Partner<K>> {
    let mut lost = Vec::new();
    let mut total: f32 = partners.iter().map(|partner| partner.weight).sum();
    if total <= 0.0 {
        blend.give_up();
        blend.time = 0.0;
        return lost;
    }
    let common = common_marks(partners);
    let all_are_new = partners.iter().all(|partner| partner.is_new);
    let leader = if all_are_new && blend.interval.part.is_some() { None } else { Some(heaviest(partners)) };
    let mut lead = leader.map_or(*blend, |index| partners[index].sync);
    lead.place_between(&common);
    if let Some(index) = leader {
        partners[index].sync = lead;
    }
    // From the last to the first, as those that are lost do not change the places of the others then.
    for index in (0..partners.len()).rev().filter(|&index| Some(index) != leader) {
        let jumps = partners[index].is_new;
        if !partners[index].sync.follow(&lead, jumps) {
            partners[index].sync.duration = 0.0;
            lost.push(partners[index]);
        }
    }
    for gone in &lost {
        total -= gone.weight;
    }
    let leader = leader.map(|index| partners[index].key);
    partners.retain(|partner| !lost.iter().any(|gone| gone.key == partner.key));
    if total > 0.0 {
        set_speeds(partners, leader, &mut lead, total);
        if leader.is_some() {
            describe(blend, &lead, &common);
        } else {
            // The blend itself led them, and it loses its points and its place here. The next time, one of them leads.
            *blend = lead;
            blend.clear_points();
            blend.interval.part = None;
        }
    }
    if total <= 0.0 && leader.is_none() {
        *blend = lead;
    }
    lost
}

/// The partner that the others follow: the one with the most weight, if possible one whose place is known.
fn heaviest<K>(partners: &[Partner<K>]) -> usize {
    let (mut heaviest, mut placed) = (0, None);
    let mut most = -1.0;
    for (index, partner) in partners.iter().enumerate() {
        if partner.weight > most {
            (heaviest, most) = (index, partner.weight);
            if partner.sync.interval.part.is_some() {
                placed = Some(index);
            }
        }
    }
    placed.unwrap_or(heaviest)
}

fn set_speeds<K: PartialEq>(partners: &mut [Partner<K>], leader: Option<K>, lead: &mut Sync, total: f32) {
    let left = |partner: &Partner<K>| partner.sync.interval.end.time - partner.sync.time;
    let together = partners.iter().map(|partner| partner.weight * left(partner)).sum::<f32>() / total;
    if together <= SHORTEST || lead.interval.end.mark == Mark::Boundary {
        return;
    }
    for partner in partners {
        let left = left(partner);
        partner.sync.speed = if left == 0.0 { 1.0 } else { left / together };
        if leader.as_ref() == Some(&partner.key) {
            lead.speed = partner.sync.speed;
        }
    }
}

/// Describes a blend by the one that leads it.
fn describe(blend: &mut Sync, lead: &Sync, common: &[Mark]) {
    if lead.speed != 0.0 {
        let points: Vec<_> = lead.points().iter().filter(|point| common.contains(&point.mark)).copied().collect();
        blend.clear_points();
        for point in points {
            blend.add_point(Point { time: point.time / lead.speed, ..point });
        }
        blend.duration = lead.duration / lead.speed;
        blend.time = lead.time / lead.speed;
        blend.interval = lead.interval;
        blend.interval.start.time /= lead.speed;
        blend.interval.end.time /= lead.speed;
    }
    blend.speed = 1.0;
}
