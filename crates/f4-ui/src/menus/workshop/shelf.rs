//! The row of models in front of the picture, which slides when the player goes through the tree.

use std::f32::consts::{FRAC_PI_2, TAU};

use f4_core::maths::{
    Transform,
    rotation::{AngleOrder, from_angles},
};
use f4_forms::FormId;
use glam::{Mat3, Vec2};

use super::{
    Side,
    host::{Row, Shape, WorkshopSettings},
    icons::Exhibit,
};
use crate::models::view::View;

/// Something that stands in the row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Model {
    /// The form that has the model.
    pub form: FormId,
    /// Where it is, how it is turned, and how large it is.
    pub place: Transform,
    /// How little transparent it is.
    pub opacity: f32,
}

/// A movement that begins fast and becomes slower.
#[derive(Clone, Copy, Debug, Default)]
struct Slide {
    /// How far from its place the row begins.
    distance: f32,
    /// How many milliseconds it takes, and how many have passed.
    length: f32,
    passed: f32,
    /// Whether the picture was drawn in which it ended.
    is_over: bool,
}

impl Slide {
    /// How far from its place the row is.
    fn offset(&self) -> f32 {
        if self.is_over || self.passed >= self.length {
            return 0.0;
        }
        self.distance * (1.0 - (self.passed / self.length * FRAC_PI_2).sin())
    }

    /// Goes on. Says whether it moved until now.
    fn pass(&mut self, milliseconds: f32) -> bool {
        let was_moving = !self.is_over;
        self.passed += milliseconds;
        self.is_over = self.passed >= self.length;
        was_moving
    }
}

#[derive(Clone, Copy, Debug)]
struct Standing {
    exhibit: Exhibit,
    /// How far it was turned.
    angle: f32,
    opacity: f32,
}

impl Standing {
    fn is_at(&self, place: (usize, usize)) -> bool {
        (self.exhibit.row, self.exhibit.column) == place
    }
}

/// See the module.
#[derive(Debug, Default)]
pub(super) struct Shelf {
    /// What is there, and then what waits for its model.
    shown: Vec<Standing>,
    waiting: Vec<Exhibit>,
    vertical: Slide,
    sideways: Slide,
    /// To which side the player went last, since they were in another row.
    last_side: Option<Side>,
    /// The row of the player, and what is chosen there.
    row: usize,
    chosen: usize,
}

/// How far rows and things are apart.
const STEP: f32 = 170.0;
/// The size of the picture for which the places here are.
const PICTURE: Vec2 = Vec2::new(1920.0, 1080.0);

impl Shelf {
    /// Where in a row the chosen thing is, and how far from the left edge each place is.
    const MIDDLE: usize = 5;
    const PLACES: [f32; 11] = [115.0, 285.0, 455.0, 625.0, 795.0, 962.0, 1130.0, 1295.0, 1465.0, 1630.0, 1835.0];
    const DOWN: f32 = 895.0;

    /// Lets time pass for the rows. Says whether they moved until now.
    pub fn slide(&mut self, seconds: f32) -> bool {
        let milliseconds = seconds * 1000.0;
        [self.vertical.pass(milliseconds), self.sideways.pass(milliseconds)].contains(&true)
    }

    /// Turns the chosen thing.
    pub fn turn(&mut self, angle: f32) {
        let chosen = (self.row, self.chosen);
        if let Some(standing) = self.shown.iter_mut().find(|standing| standing.is_at(chosen)) {
            standing.angle = (standing.angle + angle).rem_euclid(TAU);
        }
    }

    /// Goes to the row above, or back to the one before. If there is none, only what was done in this row is forgotten.
    pub fn change_row(&mut self, way: Option<Way>, settings: &WorkshopSettings) {
        if let Some(way) = way {
            let distance = if way == Way::Deeper { -STEP } else { STEP };
            self.vertical = Slide { distance, length: settings.slide_time, ..Slide::default() };
        }
        self.sideways = Slide::default();
        self.last_side = Some(Side::Left);
    }

    /// Goes to another thing in the row.
    pub fn change_column(&mut self, side: Side, settings: &WorkshopSettings) {
        let distance = if side == Side::Left { -STEP } else { STEP };
        self.sideways = Slide { distance, length: settings.slide_time, ..Slide::default() };
        self.last_side = Some(side);
    }

    /// Puts things into the rows. Those that are there already stay. Gives the forms whose models are needed.
    pub fn fill(
        &mut self,
        rows: &[Row],
        row: usize,
        exhibits: &[Exhibit],
        opacity: impl Fn(&Exhibit) -> f32,
    ) -> Vec<FormId> {
        self.row = row;
        self.chosen = rows.get(row).map_or(0, |row| row.chosen);
        self.shown.retain(|standing| exhibits.contains(&standing.exhibit));
        for standing in &mut self.shown {
            standing.opacity = opacity(&standing.exhibit);
        }
        let is_missing = |exhibit: &&Exhibit| self.shown.iter().all(|standing| standing.exhibit != **exhibit);
        self.waiting = exhibits.iter().filter(is_missing).copied().collect();
        self.waiting.iter().map(|exhibit| exhibit.form).collect()
    }

    /// Shows the models that came meanwhile. Says whether there are any.
    pub fn arrive(&mut self, has_model: impl Fn(FormId) -> bool, opacity: impl Fn(&Exhibit) -> f32) -> bool {
        let count = self.waiting.len();
        let arrived = self.waiting.extract_if(.., |exhibit| has_model(exhibit.form));
        self.shown.extend(arrived.map(|exhibit| Standing { opacity: opacity(&exhibit), exhibit, angle: 0.0 }));
        self.waiting.len() < count
    }

    /// Whether the chosen thing is shown.
    pub fn shows_chosen(&self) -> bool {
        self.shown.iter().any(|standing| standing.is_at((self.row, self.chosen)))
    }

    /// Where a place of the row of the player is in the picture, if one sees it.
    fn spot(&self, column: usize) -> Option<Vec2> {
        // After a step to the right, the row begins one place further right.
        let (middle, seen) = match self.last_side {
            Some(Side::Right) => (Self::MIDDLE + 1, 2..=10),
            Some(Side::Left) => (Self::MIDDLE, 1..=9),
            None => (Self::MIDDLE, 0..=10),
        };
        let place = (middle + column).checked_sub(self.chosen).filter(|place| seen.contains(place))?;
        let is_right = self.last_side == Some(Side::Right);
        let right = Self::PLACES.get(place)? + self.sideways.offset() - if is_right { STEP } else { 0.0 };
        Some(Vec2::new(right, Self::DOWN + self.vertical.offset()))
    }

    /// The models that one sees now. `shape` is what is known of the model of a form.
    pub fn models(
        &self,
        shape: impl Fn(FormId) -> Option<Shape>,
        (view, size): (View, [u32; 2]),
        settings: &WorkshopSettings,
    ) -> Vec<Model> {
        let here = self.shown.iter().filter(|standing| standing.exhibit.row == self.row);
        here.filter_map(|standing| {
            let spot = self.spot(standing.exhibit.column)? / PICTURE * Vec2::new(size[0] as f32, size[1] as f32);
            let Shape { middle, preview } = shape(standing.exhibit.form)?;
            let preview = preview?;
            let distance = preview.position.length() * settings.distance;
            let rotation = from_angles(AngleOrder::Xyz, preview.rotation) * Mat3::from_rotation_z(standing.angle);
            // The middle of the model is at the spot, and not its origin.
            let scale = preview.scale.abs();
            let translation = view.behind_pixel(spot, size, distance) - rotation * (middle * scale);
            let place = Transform { rotation, translation, scale };
            Some(Model { form: standing.exhibit.form, place, opacity: standing.opacity })
        })
        .collect()
    }
}

/// From where the player comes to a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// From the row before.
    Deeper,
    /// From the row behind it.
    Back,
}
