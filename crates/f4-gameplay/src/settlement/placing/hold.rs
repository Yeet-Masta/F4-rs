//! How the player holds a thing: where it is in the view, and how it is turned.

use std::f32::consts::TAU;

use f4_core::maths::{
    AngleOrder, Transform, direction,
    rotation::{from_angles, to_angles},
};
use glam::Vec3;

use super::{Footing, Item, Rules, Surroundings};

/// From where the player looks at a thing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Where the camera is.
    pub place: Vec3,
    /// Where it looks, with a length of 1.
    pub direction: Vec3,
    /// How it is turned about the vertical axis, in radians.
    pub heading: f32,
    /// Where the player stands.
    pub player: Vec3,
    /// How high the eyes of the player are.
    pub eyes: f32,
}

/// Where a held thing is in the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    /// How far it is to the left, ahead, and up. As long as it moves with the view, the last one counts downwards.
    pub offset: Vec3,
    /// How it is turned about the vertical axis, in radians, besides the turning of the view.
    pub heading: f32,
    /// How far it was turned last. The original does not forget this, so a thing that was turned stays one step ahead.
    pub turned: f32,
    /// Whether it moves along the ground and straight up, instead of with the view.
    pub is_level: bool,
    /// The middle of its model, in the space of the model. That is what is held, and what it turns around.
    pub middle: Vec3,
    /// Which of the points that are as close it snaps to, from 0 on.
    pub candidate: usize,
    /// How many such points there are.
    pub candidates: usize,
}

impl Default for Hold {
    fn default() -> Self {
        Self {
            offset: Self::AHEAD,
            heading: 0.0,
            turned: 0.0,
            is_level: false,
            middle: Vec3::ZERO,
            candidate: 0,
            candidates: 0,
        }
    }
}

/// Something that is turned only about the vertical axis.
pub(super) fn standing(place: Vec3, heading: f32) -> Transform {
    Transform { rotation: from_angles(AngleOrder::Zxy, Vec3::Z * heading), translation: place, scale: 1.0 }
}

impl View {
    /// To the left, ahead and up, for a thing that is held. Without `is_level`, the last one points down.
    fn axes(&self, is_level: bool) -> [Vec3; 3] {
        let left = direction(Vec3::Z.cross(self.direction));
        if is_level {
            [left, direction(left.cross(Vec3::Z)), Vec3::Z]
        } else {
            [left, self.direction, direction(left.cross(self.direction))]
        }
    }
}

impl Hold {
    /// Where a thing is at first.
    const AHEAD: Vec3 = Vec3::new(0.0, 300.0, 0.0);

    /// Where the middle of the thing is.
    pub fn place(&self, view: &View) -> Vec3 {
        let [left, ahead, up] = view.axes(self.is_level);
        view.place + ahead * self.offset.y + left * self.offset.x + up * self.offset.z
    }

    /// Where the thing itself is, and how it is turned about the vertical axis.
    pub fn pose(&self, view: &View) -> (Vec3, f32) {
        let heading = view.heading + self.heading;
        let place = self.place(view) - standing(Vec3::ZERO, heading).rotation * self.middle;
        self.turn_around_middle(view, place, heading, self.turned)
    }

    /// Turns a thing around its middle by `angle`.
    pub(super) fn turn_around_middle(&self, view: &View, place: Vec3, heading: f32, angle: f32) -> (Vec3, f32) {
        let middle = standing(Vec3::ZERO, heading).rotation * self.middle;
        let turn = standing(Vec3::ZERO, angle).rotation;
        let turned = turn * standing(Vec3::ZERO, heading - view.heading).rotation;
        let heading = to_angles(AngleOrder::Zxy, &turned).z + view.heading;
        (place + middle - turn * middle, heading)
    }

    /// Holds a thing by `place`, so that it does not move.
    pub fn grab(&mut self, view: &View, place: Vec3) {
        let away = place - view.place;
        self.offset = view.axes(self.is_level).map(|axis| axis.dot(away)).into();
    }

    /// Holds a thing in the middle of the view, at least as far away as it is large. `radius` is that of a ball around it.
    pub fn recenter(&mut self, radius: f32, rules: &Rules) {
        self.offset = Self::AHEAD.with_y(rules.farthest.min(Self::AHEAD.y.max(radius * 2.0)));
    }

    /// Moves a new thing away until it can be seen as a whole.
    pub fn push_away(&mut self, radius: f32, rules: &Rules) {
        self.offset.y = rules.farthest.min(self.offset.y.max(radius * 2.0));
    }

    /// Moves between the ways to hold something. `place` is where the thing is held.
    pub fn set_level(&mut self, view: &View, is_level: bool, place: Option<Vec3>) {
        self.is_level = is_level;
        if let Some(place) = place {
            self.grab(view, place);
        }
    }

    /// Moves the thing to the left, or to the right with a negative `amount`, if it may be there.
    pub fn pan<S: Surroundings>(&mut self, held: &Held<'_, S>, amount: f32) {
        self.try_offset(held, self.offset + Vec3::X * (held.rules.move_speed * amount));
    }

    /// Moves the thing up, or down with a negative `amount`, if it may be there.
    pub fn lift<S: Surroundings>(&mut self, held: &Held<'_, S>, amount: f32) {
        self.try_offset(held, self.offset + Vec3::Z * (held.rules.move_speed * amount));
    }

    fn try_offset<S: Surroundings>(&mut self, held: &Held<'_, S>, offset: Vec3) {
        let moved = Self { offset, ..*self };
        if held.can_be_at(moved.place(held.view)) {
            *self = moved;
        }
    }

    /// Turns the thing clockwise, or the other way, by up to one step for an `amount` of 1.
    ///
    /// A thing that is snapped where several points are as close goes to the next point instead if this `is_press`, and
    /// does nothing as long as the key is held.
    pub fn turn(&mut self, is_clockwise: bool, amount: f32, is_press: bool, is_snapped: bool, rules: &Rules) {
        if is_snapped && self.candidates > 1 {
            if is_press {
                let last = self.candidates - 1;
                self.candidate = match is_clockwise {
                    true if self.candidate >= last => 0,
                    true => self.candidate + 1,
                    false => self.candidate.checked_sub(1).unwrap_or(last),
                };
            }
            return;
        }
        let amount = if amount > 0.0 { amount.min(1.0) } else { 0.0 };
        let step = rules.turn_speed.to_radians() * amount;
        self.turned = if is_clockwise { step } else { -step };
        let heading = (self.heading + self.turned) % TAU;
        self.heading = if heading >= 0.0 { heading } else { heading + TAU };
    }
}

/// What has to be known about a held thing to move it by hand.
#[derive(Debug)]
pub struct Held<'a, S: Surroundings> {
    /// What is around it.
    pub around: &'a S,
    /// The thing.
    pub item: &'a Item<'a>,
    /// Where it was in the last picture.
    pub place: Vec3,
    /// The ground that was below it then.
    pub footing: &'a Footing<S::Thing>,
    /// From where the player looks.
    pub view: &'a View,
    /// How building works.
    pub rules: &'a Rules,
}

impl<S: Surroundings> Held<'_, S> {
    /// Whether the thing may be moved to a place: inside the settlement, and not down into the ground.
    fn can_be_at(&self, place: Vec3) -> bool {
        self.stays_above_ground(place) && self.around.is_inside(place)
    }

    fn stays_above_ground(&self, place: Vec3) -> bool {
        let foot = place.z - self.item.foot;
        let Some(ground) = self.footing.height.filter(|_| foot < self.place.z - self.item.foot) else { return true };
        if self.item.sink_depth <= 0.0 {
            foot >= ground
        } else {
            let is_sunk = self.footing.sunk.is_some_and(|sunk| sunk > 0.0);
            !is_sunk || foot <= ground && foot + self.item.foot + self.item.sink_depth > ground
        }
    }
}
