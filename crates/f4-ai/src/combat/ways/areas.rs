//! Where a fighter may be, and where they like to be.

use f4_core::maths::Sphere;
use glam::Vec3;

use crate::combat::shapes::{Group, Member, Shape, Solid};

/// A shape in which a fighter may or should be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    /// The shape with its number. One that is forbidden is where they may or should *not* be.
    pub member: Member,
    /// Whether they only like it there. Otherwise they have to stay inside.
    pub is_preferred: bool,
}

/// The areas of a request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Areas {
    /// All of them, in the order in which they were added.
    pub all: Vec<Area>,
}

impl Areas {
    /// Adds an area. Others with the same number go away if it `is_only`.
    pub fn add(&mut self, area: Area, is_only: bool) {
        if is_only {
            self.remove(area.member.id);
        }
        self.all.push(area);
    }

    /// Takes away all areas with a number.
    pub fn remove(&mut self, id: u16) {
        self.all.retain(|area| area.member.id != id);
    }

    /// Adds the first area with a number that somebody else has, or all of them for the number 0.
    pub fn add_from(&mut self, others: &Self, id: u16) {
        if id == 0 {
            self.all.extend(&others.all);
        } else {
            self.all.extend(others.all.iter().find(|area| area.member.id == id));
        }
    }

    /// Whether somebody with this radius may be at a place.
    pub fn allow(&self, place: Vec3, radius: f32) -> bool {
        self.of_kind(false).fits_all(&ball(place, radius))
    }

    /// Whether somebody with this radius likes to be at a place. One area that they like is enough.
    pub fn prefer(&self, place: Vec3, radius: f32) -> bool {
        self.of_kind(true).fits_any(&ball(place, radius))
    }

    fn of_kind(&self, is_preferred: bool) -> Group {
        let areas = self.all.iter().filter(|area| area.is_preferred == is_preferred);
        Group { members: areas.map(|area| area.member).collect() }
    }
}

fn ball(center: Vec3, radius: f32) -> Shape {
    Solid::Ball(Sphere { center, radius }).into()
}
