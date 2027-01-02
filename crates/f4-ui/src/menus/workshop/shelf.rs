//! The row of models in front of the picture, which slides when the player goes through the tree.

use std::f32::consts::{PI, TAU};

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
    /// Where the row begins and ends, in [steps](STEP).
    from: f32,
    to: f32,
    /// How many milliseconds it takes, and how many have passed.
    length: f32,
    passed: f32,
    /// Whether the picture is still to be drawn in which it ends.
    is_moving: bool,
}

impl Slide {
    /// A movement to the next step, or from it, in so many milliseconds.
    fn new([from, to]: [f32; 2], length: f32) -> Self {
        Self { from, to, length, passed: 0.0, is_moving: true }
    }

    /// Where the row is, in steps.
    fn place(&self) -> f32 {
        if !self.is_moving || self.passed >= self.length {
            return self.to;
        }
        let part = self.passed / self.length;
        let share = ((PI - part * PI) * 0.5).cos().clamp(0.0, 1.0);
        (self.to - self.from) * share + self.from
    }

    /// Goes on. Says whether it moved until now.
    fn pass(&mut self, milliseconds: f32) -> bool {
        let was_moving = self.is_moving;
        self.passed += milliseconds;
        self.is_moving = was_moving && self.passed < self.length;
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
    /// Whether this is for what is chosen in a row. One that has moved up because of another without a picture is not in
    /// the middle, and does not count.
    fn is_chosen(&self, row: usize, chosen: usize) -> bool {
        let Exhibit { row: of_row, place, column, .. } = self.exhibit;
        (of_row, place, column) == (row, chosen, chosen)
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
/// What part of the picture a pixel is, for the size of the picture for which the places here are.
const PIXEL: Vec2 = Vec2::new(1.0 / 1920.0, 1.0 / 1080.0);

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

    /// The glass is there, so that one begins to see the rows. Models wait for the next picture.
    pub fn begin(&mut self) {
        self.vertical = Slide::new([0.0, 1.0], 0.0);
    }

    /// Turns the chosen thing.
    pub fn turn(&mut self, angle: f32) {
        let (row, chosen) = (self.row, self.chosen);
        if let Some(standing) = self.shown.iter_mut().find(|standing| standing.is_chosen(row, chosen)) {
            standing.angle = (standing.angle + angle).rem_euclid(TAU);
        }
    }

    /// Goes to the row above, or back to the one before. If there is none, only what was done in this row is forgotten.
    pub fn change_row(&mut self, way: Option<Way>, settings: &WorkshopSettings) {
        if let Some(way) = way {
            let steps = if way == Way::Deeper { [0.0, 1.0] } else { [1.0, 0.0] };
            self.vertical = Slide::new(steps, settings.slide_time);
        }
        self.sideways = Slide::new([1.0, 0.0], 0.0);
        self.last_side = Some(Side::Left);
    }

    /// Goes to another thing in the row.
    pub fn change_column(&mut self, side: Side, settings: &WorkshopSettings) {
        let steps = if side == Side::Left { [1.0, 0.0] } else { [0.0, 1.0] };
        self.sideways = Slide::new(steps, settings.slide_time);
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

    /// Whether something waits for its model.
    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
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
        self.shown.iter().any(|standing| standing.is_chosen(self.row, self.chosen))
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
        // The other way, the row begins one step higher.
        let down = if self.vertical.to == 0.0 { Self::DOWN } else { Self::DOWN - STEP };
        Some(Vec2::new(Self::PLACES.get(place)? - self.sideways.place() * STEP, down + self.vertical.place() * STEP))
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
            let spot = self.spot(standing.exhibit.column)? * (Vec2::new(size[0] as f32, size[1] as f32) * PIXEL);
            let Shape { middle, preview } = shape(standing.exhibit.form)?;
            let preview = preview?;
            let distance = preview.position.length() * settings.distance;
            let rotation = from_angles(AngleOrder::Xyz, preview.rotation) * Mat3::from_rotation_z(-standing.angle);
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

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, transform::Transform as Preview};
    use glam::{Mat3, Vec2, Vec3};

    use super::{Shelf, Way};
    use crate::{
        menus::workshop::{
            Shape, Side, WorkshopSettings,
            host::{Place, Row},
            icons::Exhibit,
        },
        models::view::{CameraSettings, View},
    };

    const SIZE: [u32; 2] = [1920, 1080];

    /// A shelf with this many things in its only row, which all have models.
    fn shelf(count: usize, chosen: usize) -> Shelf {
        let rows = [Row { places: vec![Place::default(); count], chosen }];
        let exhibits: Vec<_> =
            (0..count).map(|column| Exhibit { form: FormId(column as u32), row: 0, place: column, column }).collect();
        let mut shelf = Shelf::default();
        assert_eq!(shelf.fill(&rows, 0, &exhibits, |_| 1.0).len(), count);
        assert!(shelf.arrive(|_| true, |_| 0.5) && !shelf.arrive(|_| true, |_| 0.5));
        shelf
    }

    /// Where in the picture the things are, by their numbers.
    fn spots(shelf: &Shelf) -> Vec<(u32, Vec2)> {
        let view = View::new(None, false, &CameraSettings::default());
        let preview = Preview { position: Vec3::Y * 40.0, ..Preview::default() };
        let shape = Shape { middle: Vec3::ZERO, preview: Some(preview) };
        let models = shelf.models(|_| Some(shape.clone()), (view, SIZE), &WorkshopSettings::default());
        let spot = |point| {
            let part = view.in_picture(point, SIZE).unwrap();
            Vec2::new(part.x * 1920.0, (1.0 - part.y) * 1080.0).round()
        };
        models.iter().map(|model| (model.form.0, spot(model.place.translation))).collect()
    }

    #[test]
    fn the_chosen_thing_is_in_the_middle() {
        let shelf = shelf(20, 7);
        let spots = spots(&shelf);
        assert_eq!(spots[5], (7, Vec2::new(962.0, 895.0)));
        // Five on each side, and no more.
        assert_eq!((spots[0].0, spots[10].0, spots.len()), (2, 12, 11));
    }

    #[test]
    fn rows_slide_into_their_places() {
        let settings = WorkshopSettings::default();
        let mut shelf = shelf(3, 1);
        shelf.change_row(Some(Way::Deeper), &settings);
        let down = |shelf: &Shelf| spots(shelf)[1].1.y;
        assert_eq!(down(&shelf), 725.0);
        // After a third of the time, half of the way is done: it is the sine of 30 degrees.
        assert!(shelf.slide(settings.slide_time / 3_000.0));
        assert!((down(&shelf) - 810.0).abs() <= 1.0);
        assert!(shelf.slide(1.0));
        assert_eq!(down(&shelf), 895.0);
        assert!(!shelf.slide(0.1), "the last picture of it was drawn");

        shelf.change_row(Some(Way::Back), &settings);
        assert_eq!(down(&shelf), 1065.0);
    }

    #[test]
    fn a_step_to_the_right_begins_where_the_thing_was() {
        let mut shelf = shelf(3, 1);
        shelf.change_column(Side::Right, &WorkshopSettings::default());
        assert_eq!(spots(&shelf)[1].1.x, 1130.0);
        shelf.slide(1.0);
        assert_eq!(spots(&shelf)[1].1.x, 960.0);
    }

    #[test]
    fn only_the_chosen_thing_turns() {
        let mut shelf = shelf(2, 1);
        shelf.turn(1.0);
        let shape = Shape { middle: Vec3::ZERO, preview: Some(Preview::default()) };
        let view = (View::new(None, false, &CameraSettings::default()), SIZE);
        let models = shelf.models(|_| Some(shape.clone()), view, &WorkshopSettings::default());
        let turned: Vec<_> = models.iter().map(|model| model.place.rotation != Mat3::IDENTITY).collect();
        assert_eq!(turned, [false, true]);
    }
}
