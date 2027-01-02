//! An item that a menu shows, and that the player turns, moves and brings nearer.

mod hand;
mod kept;

use std::{cmp::Ordering, collections::HashSet, mem};

use f4_core::{
    maths::{
        Sphere, Transform,
        rotation::{AngleOrder, from_angles, to_angles},
    },
    name::Name,
    settings,
};
use f4_forms::transform::Transform as Preview;
use glam::{Mat3, Vec2, Vec3};

pub use self::{
    hand::{Control, Hand},
    kept::{Kept, Need},
};
use super::view::View;

settings! {
    /// How things are shown in menus, and how they feel in the hand.
    pub struct ShowcaseSettings {
        /// Whether things are shown at all.
        is_on: bool = Ini("bShowInventory3D:Interface", true),
        /// How far to the right the middle of things is, as part of the picture, if the menu does not say it.
        right: f32 = Ini("fInventory3DItemScreenPosX:Interface", 0.5),
        /// The same from the upper edge down.
        down: f32 = Ini("fInventory3DItemScreenPosY:Interface", 0.5),
        /// How fast a stick turns things, in radians per second.
        stick_speed: f32 = Ini("fInventory3DItemRotSpeed:Interface", 1.5),
        /// How many times as far the mouse turns things as it turns the view of the player, see [`MouseSettings`].
        mouse_speed: f32 = Ini("fInventory3DItemRotMouseSpeed:Interface", 5.0),
        /// Where the left and the lower edge are for a thing that is moved, as part of the picture.
        first_edge: f32 = Ini("fInventory3DMinScreenThreshold:Interface", 0.25),
        /// Where the right and the upper edge are for it.
        last_edge: f32 = Ini("fInventory3DMaxScreenThreshold:Interface", 0.7),
        /// How much nearer a thing can come, as a negative number, if its form does not change that.
        nearest: f32 = Ini("fInspectModeMinZoomDistance:Interface", -42.5),
        /// How much farther away it can go.
        farthest: f32 = Ini("fInspectModeMaxZoomDistance:Interface", 42.5),
    }

    /// How far the mouse turns the view of the player, in radians for each pixel: the speed and one of the factors.
    /// Things in menus follow it, but not the setting that turns up and down around.
    pub struct MouseSettings {
        /// The speed, which the player chooses.
        speed: f32 = Preferences("fMouseHeadingSensitivity:Controls", 0.03),
        /// The factor for the sides.
        sideways: f32 = Ini("fMouseHeadingXScale:Controls", 0.021),
        /// The factor for up and down.
        upwards: f32 = Ini("fMouseHeadingYScale:Controls", 0.021),
    }
}

/// Where in the picture a thing is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// The place to the right and down, as parts of the picture.
    pub at: Vec2,
    /// How many times as far away it is as its form says.
    pub distance: f32,
}

/// What one has to know of a thing to show it.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The sphere around its model, seen from the origin of the model.
    pub bounds: Sphere,
    /// The place that the model has in its file. It counts only if its form does not say how it is shown.
    pub own_place: Transform,
    /// How its form wants to be shown.
    pub preview: Option<Preview>,
    /// Whether the player can turn it. Lamps do not turn.
    pub can_turn: bool,
}

/// A thing that is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    item: Item,
    /// Where it is, how it is turned, and how large it is.
    place: Transform,
    /// How it was turned at first.
    first_turn: Mat3,
    /// How far the middle can be moved to the left and down, and to the right and up.
    edges: [Vec2; 2],
    /// The part of its model that shines.
    chosen_part: Option<u8>,
}

/// What the next thing takes over from the one before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum TakenOver {
    #[default]
    Nothing,
    /// How far it was turned around the axis from top to bottom.
    Turn(f32),
    /// Where it is, and how it was turned at first.
    Place(Transform, Mat3),
}

/// Shows one thing at a time in front of a menu.
///
/// A menu asks for a thing with [`ask`](Self::ask). When its model is there, [`show`](Self::show) puts it before the
/// camera, where the hands of the player [move](Self::feel) it. [`transform`](Self::transform) says where it is to be
/// drawn.
#[derive(Clone, Debug)]
pub struct Showcase<Id> {
    /// How things feel.
    pub settings: ShowcaseSettings,
    /// How far the mouse turns them.
    pub mouse: MouseSettings,
    /// Where things are shown.
    pub spot: Spot,
    /// How large things are. 1 is the size of their model.
    pub scale: f32,
    /// Whether the middle of things is at the spot, and not the origin of their model.
    pub is_centered: bool,
    /// Whether the hands of the player do nothing to it, as the menu has its own use for them.
    pub ignores_hands: bool,
    /// The camera before which it is.
    pub view: View,
    /// How large the picture is, in pixels.
    pub size: [u32; 2],
    models: Kept<Id>,
    shown: Option<Shown>,
    taken_over: TakenOver,
    /// Who does not want it to be seen at the moment.
    hidden_by: HashSet<Name>,
    /// Whether the mouse holds it.
    is_held: bool,
}

impl<Id: Clone + PartialEq> Showcase<Id> {
    /// A showcase with nothing in it, for a picture of so many pixels.
    pub fn new(settings: ShowcaseSettings, view: View, size: [u32; 2]) -> Self {
        Self {
            spot: Spot { at: Vec2::new(settings.right, settings.down), distance: 1.0 },
            settings,
            mouse: MouseSettings::default(),
            scale: 1.0,
            is_centered: false,
            ignores_hands: false,
            view,
            size,
            models: Kept::default(),
            shown: None,
            taken_over: TakenOver::Nothing,
            hidden_by: HashSet::new(),
            is_held: false,
        }
    }

    /// Wants a thing to be shown. What was shown goes, and the answer says whether the model of the new one has to be
    /// loaded before [`show`](Self::show).
    pub fn ask(&mut self, id: Id) -> Need {
        if !self.settings.is_on {
            return Need::Nothing;
        }
        self.shown = None;
        self.models.ask(id)
    }

    /// Puts the thing before the camera that was asked for last, as its model is there. A model for which nobody waits
    /// any more changes nothing. Gives back a model that is not needed any more.
    pub fn show(&mut self, id: &Id, item: Item) -> Option<Id> {
        if !self.models.is_wanted(id) {
            return None;
        }
        let gone = self.models.arrive(id.clone());
        self.place(item);
        gone
    }

    /// Shows nothing any more. The models stay for a while.
    pub fn clear(&mut self) {
        self.models.forget_wish();
        self.shown = None;
        self.taken_over = TakenOver::Nothing;
    }

    /// Ends it, and gives back all models that it kept.
    pub fn close(&mut self) -> Vec<Id> {
        self.clear();
        self.models.let_go()
    }

    fn place(&mut self, item: Item) {
        let taken_over = mem::take(&mut self.taken_over);
        let own = Transform { rotation: Mat3::IDENTITY, ..item.own_place };
        let first = match (&item.preview, taken_over) {
            (Some(preview), TakenOver::Nothing | TakenOver::Turn(_)) => Transform {
                rotation: from_angles(AngleOrder::Xyz, preview.rotation),
                translation: preview.position,
                scale: self.scale.abs(),
            },
            _ => own,
        };
        let mut shown =
            Shown { item, place: first, first_turn: first.rotation, edges: [Vec2::ZERO; 2], chosen_part: None };
        if self.is_centered {
            // What the form says about the place to the side does not count then.
            shown.place.translation.x = -shown.middle().x;
            shown.edges = self.edges(&shown);
        }
        if let TakenOver::Turn(angle) = taken_over {
            shown.turn(Vec2::new(angle, 0.0));
        }
        if let TakenOver::Place(place, first_turn) = taken_over {
            shown.place = Transform { scale: shown.place.scale, ..place };
            shown.first_turn = first_turn;
        } else {
            let size = Vec2::new(self.size[0] as f32, self.size[1] as f32);
            let place = &mut shown.place.translation;
            let spot = self.view.behind_pixel(self.spot.at * size, self.size, place.length() * self.spot.distance);
            *place = Vec3::new(place.x + spot.x, spot.y, place.z + spot.z);
        }
        // Nothing begins behind the camera.
        shown.place.translation.y = shown.place.translation.y.abs();
        self.shown = Some(shown);
    }

    /// How far the thing can be moved before it is too near to an edge of the picture, if it is as near as it can come.
    fn edges(&self, shown: &Shown) -> [Vec2; 2] {
        /// As far as one looks for an edge.
        const FAR: f32 = 2048.0;
        let zoom = self.settings.nearest * shown.zoom()[1];
        let start = shown.place.translation + Vec3::new(0.0, zoom, 0.0);
        // The original looks at the middle of the thing only, as nobody tells it how large it is.
        let seen = |offset: Vec3| self.view.in_picture(start + offset, self.size).unwrap_or(Vec2::ZERO);
        let right = |offset| seen(Vec3::new(offset, 0.0, 0.0)).x;
        let up = |offset| seen(Vec3::new(0.0, 0.0, offset)).y;
        let ShowcaseSettings { first_edge, last_edge, .. } = self.settings;
        let first = Vec2::new(find([-FAR, 0.0], first_edge, right), find([-FAR, 0.0], first_edge, up));
        let last = Vec2::new(find([0.0, FAR], last_edge, right), find([0.0, FAR], last_edge, up));
        let start = Vec2::new(start.x, start.z);
        [start + first, start + last]
    }

    /// The thing that is shown.
    pub fn shown(&self) -> Option<&Shown> {
        self.shown.as_ref()
    }

    /// Where the thing is, how it is turned, and how large it is.
    pub fn transform(&self) -> Option<Transform> {
        self.shown.as_ref().map(|shown| shown.place)
    }

    /// Lets the next thing be turned as this one is, as in lists of items.
    pub fn keep_turn(&mut self) {
        if let Some(shown) = &self.shown {
            let angle = |turn: &Mat3| to_angles(AngleOrder::Zyx, turn).z;
            self.taken_over = TakenOver::Turn(angle(&shown.place.rotation) - angle(&shown.first_turn));
        }
    }

    /// Lets the next thing be where this one is and turned like it, as for the same weapon with another part.
    pub fn keep_place(&mut self) {
        if let Some(shown) = &self.shown {
            self.taken_over = TakenOver::Place(shown.place, shown.first_turn);
        }
    }

    /// Moves the thing to the right and up, by so many times the radius of the sphere around it. It stays away from the
    /// edges of the picture.
    pub fn pan(&mut self, by: Vec2) {
        let Some(shown) = &mut self.shown else { return };
        let bounds = shown.bounds();
        let offset = bounds.center.x - shown.place.translation.x;
        let [first, last] = shown.edges;
        let place = &mut shown.place.translation;
        let moved = bounds.radius * by + Vec2::new(place.x, place.z);
        place.x = moved.x.max(first.x - offset).min(last.x - offset);
        place.z = moved.y.max(first.y).min(last.y);
    }

    /// Moves the thing away from the camera, or nearer with a negative number.
    pub fn zoom(&mut self, by: f32) {
        if let Some(shown) = &mut self.shown {
            shown.place.translation.y += by * shown.place.scale;
        }
    }

    /// How much nearer, as a negative number, and how much farther away the player can bring the thing at a workbench.
    pub fn zoom_limits(&self) -> [f32; 2] {
        let [out, near] = self.shown.as_ref().map_or(Preview::default().zoom, Shown::zoom);
        [self.settings.nearest * near, -self.settings.farthest * out]
    }

    /// Turns the thing around its middle: around the axis from top to bottom, and then towards the camera. Both in
    /// radians. It turns only a little at a time.
    pub fn turn(&mut self, by: Vec2) {
        if let Some(shown) = &mut self.shown {
            shown.turn(by);
        }
    }

    /// Lets a part of the thing shine, by the number that its triangles have, or none.
    pub fn choose_part(&mut self, part: Option<u8>) {
        if let Some(shown) = &mut self.shown {
            shown.chosen_part = part;
        }
    }

    /// Hides the thing for somebody, until they call [`reveal`](Self::reveal).
    pub fn hide(&mut self, by: Name) {
        self.hidden_by.insert(by);
    }

    /// Somebody does not want it hidden any more.
    pub fn reveal(&mut self, by: Name) {
        self.hidden_by.remove(&by);
    }

    /// Whether nobody hides it. The stage has to know, see [`Stage::shows_thing`](super::Stage::shows_thing).
    pub fn is_seen(&self) -> bool {
        self.hidden_by.is_empty()
    }
}

impl Shown {
    /// The part of its model that shines.
    pub fn chosen_part(&self) -> Option<u8> {
        self.chosen_part
    }

    /// The sphere around it.
    pub fn bounds(&self) -> Sphere {
        self.item.bounds.transformed(&self.place)
    }

    /// Its middle, seen from its origin.
    fn middle(&self) -> Vec3 {
        self.bounds().center - self.place.translation
    }

    fn zoom(&self) -> [f32; 2] {
        self.item.preview.as_ref().map_or(Preview::default().zoom, |preview| preview.zoom)
    }

    fn turn(&mut self, by: Vec2) {
        /// The most at a time, in radians.
        const MOST: f32 = 0.08;
        if !self.item.can_turn {
            return;
        }
        let by = by.clamp(Vec2::splat(-MOST), Vec2::splat(MOST));
        let turn = from_angles(AngleOrder::Zyx, Vec3::new(-by.y, 0.0, by.x));
        let middle = self.middle();
        self.place.rotation = turn * self.place.rotation;
        self.place.translation += middle - turn * middle;
    }
}

/// Where a growing function reaches an edge, to half a unit.
fn find([mut low, mut high]: [f32; 2], edge: f32, value: impl Fn(f32) -> f32) -> f32 {
    const PRECISION: f32 = 1.0;
    while high - low > PRECISION {
        let middle = (low + high) * 0.5;
        match value(middle).partial_cmp(&edge) {
            Some(Ordering::Less) => low = middle,
            Some(Ordering::Greater) => high = middle,
            _ => return middle,
        }
    }
    (low + high) * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [u32; 2] = [1600, 900];

    fn showcase() -> Showcase<u32> {
        let view = View::new(None, false, &super::super::view::CameraSettings::default());
        Showcase::new(ShowcaseSettings::default(), view, SIZE)
    }

    /// Something 100 units away whose middle is not its origin.
    fn item() -> Item {
        Item {
            bounds: Sphere { center: Vec3::new(4.0, 0.0, 2.0), radius: 5.0 },
            own_place: Transform::IDENTITY,
            preview: Some(Preview { position: Vec3::Y * 100.0, ..Preview::default() }),
            can_turn: true,
        }
    }

    #[test]
    fn a_menu_waits_for_the_model_that_it_asked_for_last() {
        let mut showcase = showcase();
        assert_eq!(showcase.ask(1), Need::Load);
        assert_eq!(showcase.ask(2), Need::Load);
        assert_eq!(showcase.show(&1, item()), None);
        assert!(showcase.shown().is_none(), "nobody wants the first any more");
        showcase.show(&2, item());
        assert!(showcase.shown().is_some());
        assert_eq!(showcase.ask(2), Need::Ready);
        showcase.clear();
        showcase.show(&2, item());
        assert!(showcase.shown().is_none());
        assert_eq!(showcase.close(), [2]);

        showcase.settings.is_on = false;
        assert_eq!(showcase.ask(3), Need::Nothing);
    }

    #[test]
    fn the_last_seven_models_stay() {
        let mut showcase = showcase();
        let mut show = |id| {
            let need = showcase.ask(id);
            (need, showcase.show(&id, item()))
        };
        for id in 0..7 {
            assert_eq!(show(id), (Need::Load, None));
        }
        // What is shown again counts as new.
        assert_eq!(show(0), (Need::Ready, None));
        assert_eq!(show(7), (Need::Load, Some(1)));
        assert_eq!(showcase.close(), [2, 3, 4, 5, 6, 0, 7]);
    }

    #[test]
    fn things_turn_around_their_middle_a_little_at_a_time() {
        let mut showcase = showcase();
        showcase.ask(1);
        showcase.show(&1, item());
        let before = showcase.shown().unwrap().bounds().center;
        showcase.turn(Vec2::new(1.0, 0.0));
        let turned = showcase.transform().unwrap();
        assert!((turned.rotation.x_axis.y.abs() - 0.08_f32.sin()).abs() < 1e-5, "{turned:?}");
        assert!(!turned.translation.abs_diff_eq(Vec3::Y * 100.0, 0.1));
        assert!(showcase.shown().unwrap().bounds().center.abs_diff_eq(before, 1e-3));

        showcase.ask(2);
        showcase.show(&2, Item { can_turn: false, ..item() });
        showcase.turn(Vec2::ONE);
        assert_eq!(showcase.transform().unwrap().rotation, Mat3::IDENTITY);
    }

    #[test]
    fn hands_turn_only_what_they_hold() {
        let mut showcase = showcase();
        showcase.ask(1);
        showcase.show(&1, item());
        let turn = |showcase: &Showcase<u32>| showcase.transform().unwrap().rotation;
        assert!(!showcase.feel(Hand::Mouse([10, 0]), 0.1));
        assert_eq!(turn(&showcase), Mat3::IDENTITY);
        assert!(showcase.feel(Hand::Hold(true), 0.1));
        assert!(showcase.feel(Hand::Mouse([10, 0]), 0.1));
        // 10 pixels, 0.03 and 0.021 for each, and 5 times as fast.
        let by_mouse = turn(&showcase);
        assert!((by_mouse.x_axis.y.abs() - 0.0315_f32.sin()).abs() < 1e-5, "{by_mouse}");
        // The stick goes mostly up, so the thing does not turn sideways.
        assert!(showcase.feel(Hand::Stick(Vec2::new(0.1, 0.5)), 0.02));
        assert!((by_mouse.x_axis - turn(&showcase).x_axis).length() < 1e-3);
        assert!((turn(&showcase).z_axis.z - 0.015_f32.cos()).abs() < 1e-6);
    }

    #[test]
    fn a_gamepad_has_only_its_stick() {
        let mut showcase = showcase();
        let all = [Control::RightStick, Control::ButtonOrMouse, Control::Other];
        let listens = |showcase: &Showcase<u32>, has_gamepad| all.map(|one| showcase.listens_to(one, has_gamepad));
        assert_eq!(listens(&showcase, true), [true, false, false]);
        assert_eq!(listens(&showcase, false), [true, true, false]);
        showcase.ignores_hands = true;
        assert_eq!(listens(&showcase, false), [false; 3]);
    }

    #[test]
    fn everybody_who_hides_it_has_to_reveal_it() {
        let mut showcase = showcase();
        let [one, other] = ["One", "Other"].map(Name::new);
        showcase.hide(one);
        showcase.hide(other);
        showcase.reveal(one);
        assert!(!showcase.is_seen());
        showcase.reveal(other);
        assert!(showcase.is_seen());
    }

    #[test]
    fn the_part_that_shines_belongs_to_one_thing() {
        let mut showcase = showcase();
        showcase.ask(1);
        showcase.show(&1, item());
        showcase.choose_part(Some(3));
        assert_eq!(showcase.shown().unwrap().chosen_part(), Some(3));
        showcase.ask(2);
        showcase.show(&2, item());
        assert_eq!(showcase.shown().unwrap().chosen_part(), None);
    }
}
