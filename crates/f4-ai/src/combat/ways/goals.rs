//! What fighters look for, and what they think of the way there.

use std::fmt::Debug;

use f4_navigation::{Location, TriangleAt};
use glam::Vec3;

use super::{
    costs::{self, Leg},
    search::Spot,
};

/// What a [`Purpose`] says of a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The search goes on.
    GoOn,
    /// This is what the fighter was looking for.
    Arrived,
    /// It will do, if the search finds nothing better.
    WillDo,
    /// It could be good, but it takes a while to find out. So the question comes again, with a higher
    /// [stage](Spot::stage), once it is the turn of this place by the estimate of [`Purpose::rest_at_end`]. It can get
    /// another [label](Spot::label) for that.
    LookCloser(Option<u16>),
    /// The way has to go through here, and the search begins anew.
    Station,
}

/// A place that a [`Purpose`] is asked about.
#[derive(Clone, Copy, Debug)]
pub struct Judged<'a> {
    /// The place.
    pub spot: &'a Spot,
    /// Whether the fighter is there already.
    pub is_start: bool,
    /// Whether an earlier place [will do](Verdict::WillDo).
    pub has_second_best: bool,
}

/// What a fighter looks for.
pub trait Purpose: Debug {
    /// Forgets what the last search found out. There is another one if the way that was found is too narrow.
    fn begin(&mut self) {}

    /// An estimate of what the way costs from here to a goal.
    fn rest(&self, spot: &Spot) -> f32;

    /// The same for a place on a triangle that could be an end, or is worth a [closer look](Verdict::LookCloser). `rest`
    /// is the estimate of the triangle. Without a number less than the greatest one, it is none.
    fn rest_at_end(&self, spot: &Spot, rest: f32) -> f32 {
        let _ = spot;
        rest
    }

    /// Decides about a place whose turn it is. Other places on the same triangle that could be the end of the way go into
    /// `ends`, each with a [label](Spot::label). The question will come for these, too.
    fn judge(&mut self, judged: &Judged<'_>, ends: &mut Vec<(Vec3, u16)>) -> Verdict;

    /// Whether it is the goal of the [request](super::Request) that the fighter wants to get to. Otherwise that says
    /// nothing, and neither does how close one has to get to it.
    fn is_goal_of_request(&self) -> bool {
        false
    }

    /// The exact place of the goal that was found, if that is not simply the last one of the search.
    fn end(&self) -> Option<Vec3> {
        None
    }
}

/// What a fighter thinks of the steps on the way.
pub trait Manner: Debug {
    /// What a step costs that has a usual price. The greatest number stands for what is not possible.
    fn price(&self, leg: &Leg<'_>, usual: f32) -> f32 {
        let _ = leg;
        usual
    }
}

/// Goes the cheapest way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usual;

impl Manner for Usual {}

/// Gets to a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GoTo {
    /// The place, and the triangle that it is on.
    pub place: Vec3,
    /// Nobody gets to a place that is on none.
    pub at: Option<TriangleAt>,
}

impl GoTo {
    /// Gets to a place on a mesh.
    pub fn new(place: Location) -> Self {
        Self { place: place.position, at: Some(place.at) }
    }
}

impl Purpose for GoTo {
    fn rest(&self, spot: &Spot) -> f32 {
        costs::distance(spot.place.position, self.place)
    }

    fn judge(&mut self, judged: &Judged<'_>, _: &mut Vec<(Vec3, u16)>) -> Verdict {
        if self.at == Some(judged.spot.place.at) { Verdict::Arrived } else { Verdict::GoOn }
    }

    fn is_goal_of_request(&self) -> bool {
        true
    }

    fn end(&self) -> Option<Vec3> {
        Some(self.place)
    }
}
