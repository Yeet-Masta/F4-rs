//! Whole things in the world of a cell: bodies that come and go with their cell, wake, rest, and touch others or not.

use f4_physics::{Change, Filter, Physics, engine::Start};

use super::{CellPhysics, Stir};
use crate::body::{Bodies, Leader};

impl CellPhysics {
    /// Brings the bodies of a thing into the world, all in one group. What a cell has from the beginning starts at rest.
    pub fn enter(&mut self, thing: &mut Bodies, start: Start, leader: Leader) {
        let first = thing.first_tied(0).and_then(|first| thing.filter(&self.engine, first));
        let group = first.map_or(0, |first| self.engine.group_for(first));
        thing.enter(&mut self.engine, start, leader, group);
    }

    /// Takes the bodies of a thing out of the world for good, as when its cell goes. What holds or knows them forgets them.
    pub fn leave(&mut self, thing: &mut Bodies) {
        for body in thing.bodies_below(&self.engine, 0) {
            self.springs.retain(|spring| spring.body != body);
            self.flights.remove(body);
        }
        thing.leave(&mut self.engine);
    }

    /// Wakes the bodies of an object and of all below it, or lets them rest until something touches them.
    pub fn stir(&mut self, thing: &Bodies, part: usize, stir: Stir) {
        let change = match stir {
            Stir::Woke => Change::Wake,
            Stir::Rested => Change::Sleep,
        };
        for body in thing.bodies_below(&self.engine, part) {
            self.engine.change(body, change);
        }
    }

    /// Whether any body of an object or of something below it is awake.
    pub fn is_awake(&self, thing: &Bodies, part: usize) -> bool {
        let bodies = thing.bodies_below(&self.engine, part);
        bodies.into_iter().any(|body| self.engine.body(body).is_some_and(|state| state.is_awake))
    }

    /// Lets the bodies of an object and of all below it collide with others, or go through them.
    pub fn set_solid(&mut self, thing: &Bodies, part: usize, is_solid: bool) {
        self.change_filters(thing, part, |filter| Filter { is_off: !is_solid, ..filter });
    }

    /// Puts the bodies of an object and of all below it into another [group](Filter::group), as those of a weapon into that
    /// of who holds it.
    pub fn set_group(&mut self, thing: &Bodies, part: usize, group: u16) {
        self.change_filters(thing, part, |filter| Filter { group, ..filter });
    }

    fn change_filters(&mut self, thing: &Bodies, part: usize, change: impl Fn(Filter) -> Filter) {
        for body in thing.bodies_below(&self.engine, part) {
            if let Some(filter) = self.engine.world().filter(body) {
                self.engine.change(body, Change::Filter(change(filter)));
            }
        }
    }
}
