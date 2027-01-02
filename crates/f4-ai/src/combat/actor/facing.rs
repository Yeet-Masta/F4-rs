//! Where somebody aims, and from where they shoot and look.
//!
//! The body has angles about all three axes, and the arms aim away from it. How far they do is known from the
//! movements. Angles are in radians: a heading goes clockwise from north, and somebody who looks up has a negative
//! angle up and down.

use f4_core::maths;
use glam::{Vec2, Vec3};

use crate::combat::questions::directions::{along_aim, with_body};

/// How somebody stands and aims.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Facing {
    /// How the body is turned about each axis.
    pub body: Vec3,
    /// The heading of the body, and how far up or down the eyes look.
    pub look: Vec2,
    /// How far the movements let the arms aim away from the body, to the left and up. Each is missing if there are no
    /// such movements.
    pub arms: [Option<f32>; 2],
    /// Whether nothing ever moves the body. The model of everybody else stands upright, however the body is turned.
    pub is_immobile: bool,
    /// Whether it is the player, who sees through their own eyes. Then the arms aim where the eyes look.
    pub is_first_person: bool,
}

impl Facing {
    /// How the arms aim away from the body, if that is known.
    pub fn arms(&self) -> Option<Vec2> {
        if self.is_first_person {
            return Some(Vec2::new(0.0, self.look.y));
        }
        let [heading, rise] = self.arms;
        Some(-Vec2::new(heading?, rise?))
    }

    /// Whether the body stands upright. Those who crawl on walls do not.
    fn is_upright(&self) -> bool {
        self.body.x == 0.0 && self.body.y == 0.0
    }

    /// The direction in which somebody who does not stand upright aims.
    fn aim_of_tilted(&self) -> Option<Vec3> {
        Some(with_body(self.body, along_aim(self.arms()?)))
    }

    /// The heading in which somebody aims.
    pub fn heading(&self) -> f32 {
        if self.is_upright() {
            return self.body.z - self.arms[0].unwrap_or(0.0);
        }
        self.aim_of_tilted().map_or(self.body.z, |aim| maths::heading(aim).unwrap_or(0.0))
    }

    /// How far up or down somebody aims.
    pub fn rise(&self) -> f32 {
        if self.is_first_person {
            return self.look.y;
        }
        if self.is_upright() {
            return self.body.x - self.arms[1].unwrap_or(0.0);
        }
        self.aim_of_tilted().map_or(self.body.x, |aim| -aim.z.clamp(-1.0, 1.0).asin())
    }

    /// The direction in which the model of somebody aims, as a unit vector. For those who do not stand upright, it is
    /// another one than that of [`heading`](Self::heading) and [`rise`](Self::rise).
    pub fn aim(&self) -> Vec3 {
        let model = if self.is_immobile { self.body } else { Vec3::new(0.0, 0.0, self.body.z) };
        self.arms().map_or_else(|| along_aim(self.look), |arms| with_body(model, along_aim(arms)))
    }

    /// The heading in which somebody wants to aim. `goal` is the way from them to what they turn to, if that is a
    /// place or a thing.
    pub fn wanted_heading(&self, goal: Option<Vec3>) -> f32 {
        goal.and_then(maths::heading).unwrap_or_else(|| self.heading())
    }
}

/// How far the arms can aim away from the body, as the movements say it in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ArmLimits {
    /// Whether the movements let the arms aim at all.
    pub can_aim: bool,
    /// Whether they say that the arms aim now. Some creatures have no such word and always aim.
    pub aims_now: Option<bool>,
    /// To the left and to the right.
    pub sides: [Option<f32>; 2],
    /// Down and up.
    pub heights: [Option<f32>; 2],
}

impl ArmLimits {
    fn is_aiming(&self) -> bool {
        self.can_aim && self.aims_now.unwrap_or(true)
    }

    /// How far the arms reach to the left and to the right, in radians.
    pub fn reach(&self) -> Option<[f32; 2]> {
        let [left, right] = self.sides;
        self.is_aiming().then_some([left?.to_radians(), right?.to_radians()])
    }

    /// The same, and also how far they reach down and up.
    pub fn whole_reach(&self) -> Option<[[f32; 2]; 2]> {
        let [down, up] = self.heights;
        Some([self.reach()?, [down?.to_radians(), up?.to_radians()]])
    }
}

/// From where a weapon shoots while somebody stands in one way. The animations say so, for some directions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MuzzlePlaces {
    /// The place for somebody who aims straight ahead.
    pub ahead: Vec3,
    /// The places for other directions.
    pub around: Option<MuzzleGrid>,
}

/// Places of a muzzle for directions at even distances, in the order of the first one, and then of the second one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MuzzleGrid {
    /// The first direction, to the right and up, in degrees.
    pub first: Vec2,
    /// How far apart two directions are, in degrees.
    pub step: Vec2,
    /// How many directions there are up and down for each one to the side.
    pub rows: usize,
    /// The places, with all rows of a side together.
    pub places: Vec<Vec3>,
}

impl MuzzlePlaces {
    /// Where the muzzle is from the feet of somebody, as seen from their body, while the arms aim away from it.
    /// `is_mirrored` is for those who hold the weapon on the other side.
    pub fn place(&self, arms: Vec2, is_mirrored: bool) -> Vec3 {
        let side = if is_mirrored { -1.0 } else { 1.0 };
        let around = self.around.as_ref().and_then(|grid| grid.place(Vec2::new(side * arms.x, -arms.y)));
        let place = around.unwrap_or(self.ahead);
        Vec3 { x: place.x * side, ..place }
    }

    /// The same for the player who sees through their own eyes, which are at `eyes` of their height. What they hold
    /// moves with their look.
    pub fn place_before_eyes(&self, arms: Vec2, is_mirrored: bool, eyes: f32, own_height: f32) -> Vec3 {
        if self.around.is_some() {
            return self.place(arms, is_mirrored);
        }
        let from_eyes = self.ahead - Vec3::Z * eyes;
        let place = with_body(Vec3::new(arms.y, 0.0, arms.x), from_eyes) + Vec3::Z * own_height;
        Vec3 { x: if is_mirrored { -place.x } else { place.x }, ..place }
    }
}

impl MuzzleGrid {
    /// The place for a direction in radians, between the four nearest ones.
    fn place(&self, direction: Vec2) -> Option<Vec3> {
        let columns = self.places.len().checked_div(self.rows)?;
        let [(column, next_column, across), (row, next_row, along)] = [
            nearest((direction.x.to_degrees() - self.first.x) / self.step.x, columns),
            nearest((direction.y.to_degrees() - self.first.y) / self.step.y, self.rows),
        ];
        let at = |column: usize, row: usize| self.places.get(column * self.rows + row).copied();
        let mix = |from: Vec3, to: Vec3, part: f32| from * (1.0 - part) + to * part;
        let low = mix(at(column, row)?, at(next_column, row)?, across);
        let high = mix(at(column, next_row)?, at(next_column, next_row)?, across);
        Some(mix(low, high, along))
    }
}

/// The two nearest of `count` places for a position among them, and how far it is from the first to the second.
fn nearest(position: f32, count: usize) -> (usize, usize, f32) {
    let last = count.saturating_sub(1);
    // Everything before the first place and what is no number at all counts as the first one.
    let first = (position.max(0.0) as usize).min(last);
    (first, (first + 1).min(last), (position - first as f32).clamp(0.0, 1.0))
}

/// Places of a body while somebody stands in one way, from their feet and as seen from their body. The animations say
/// so. A place without any distance is not known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StancePlaces(pub [Vec3; 3]);

/// One of the [`StancePlaces`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Spot {
    /// The one that says how high somebody stands.
    Height = 0,
    /// The second one. What it is for is not known.
    Second = 1,
    /// From where somebody looks.
    Eyes = 2,
}

impl StancePlaces {
    /// Where a spot is from the feet, as seen from the body.
    pub fn place(&self, spot: Spot, is_mirrored: bool) -> Option<Vec3> {
        let place = self.0[spot as usize];
        let side = if is_mirrored { -1.0 } else { 1.0 };
        (place != Vec3::ZERO).then_some(Vec3 { x: place.x * side, ..place })
    }

    /// How high a spot is.
    pub fn height(&self, spot: Spot) -> f32 {
        self.0[spot as usize].z
    }
}

/// From where somebody would look in the world, who stands there in some way. `usual_height` is that of the eyes if the
/// animations do not say it.
pub fn eyes(places: Option<&StancePlaces>, is_mirrored: bool, usual_height: f32, feet: Vec3, body: Vec3) -> Vec3 {
    let known = places.and_then(|places| places.place(Spot::Eyes, is_mirrored));
    in_world(known.unwrap_or(Vec3::Z * usual_height), feet, body)
}

/// Turns a place of somebody's body into one of the world.
pub fn in_world(place: Vec3, feet: Vec3, body: Vec3) -> Vec3 {
    with_body(body, place) + feet
}
