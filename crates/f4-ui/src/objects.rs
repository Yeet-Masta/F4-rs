//! What the game does with things in a movie: place, size, color and text.
//!
//! Everything goes by the names of ActionScript, so that any player can run it. Angles are in degrees, and sizes and
//! transparency in percent, as in the game's settings.

pub mod color;
pub mod hook;

use std::convert::identity;

use crate::movie::{Calls, Movie, Nobody, Object, Value, screen::Rect};

/// Changes up to this size are not worth telling the movie.
const TOO_SMALL: f32 = 1e-4;

/// What is at a path of names with dots between them, from an object.
///
/// After the first name, one that is not there is skipped, so that `List_mc.Missing` is the list. The original does so,
/// and movies of mods that left out a part were made with it.
pub fn find(movie: &mut dyn Movie, object: &Object, path: &str) -> Value {
    let mut names = path.split('.').filter(|name| !name.is_empty());
    let Some(first) = names.next() else { return Value::Undefined };
    let mut found = movie.member(object, first);
    for name in names {
        let Value::Object(parent) = &found else { break };
        match movie.member(parent, name) {
            Value::Undefined => {}
            value => found = value,
        }
    }
    found
}

/// Takes everything out of a list. It is an `Array` or a `Vector`, and stays the same object, so that whoever has it sees
/// the change.
pub fn clear(movie: &mut dyn Movie, list: &Object) {
    let count = movie.member(list, "length").unsigned();
    if count > 0 {
        movie.invoke(list, "splice", &[0.into(), count.into()], &mut Nobody);
    }
}

/// Adds something to the end of a list.
pub fn push(movie: &mut dyn Movie, list: &Object, value: Value) {
    movie.invoke(list, "push", &[value], &mut Nobody);
}

/// The items of a list, which can also be an object with a `length` and items by number.
pub fn items(movie: &mut dyn Movie, list: &Object) -> Vec<Value> {
    let count = movie.member(list, "length").unsigned();
    (0..count).map(|index| movie.member(list, &index.to_string())).collect()
}

/// Something that a movie shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    object: Object,
    /// Width and height that it had when the game first had it.
    size: [f32; 2],
}

/// Where something is within what it is in, and how it is shown there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// To the right, in pixels of the movie.
    pub x: f32,
    /// Downwards, in pixels of the movie.
    pub y: f32,
    /// Turned to the right, in degrees.
    pub rotation: f32,
    /// Width and height, in percent of its own.
    pub scale: [f32; 2],
    /// From 0, which cannot be seen, to 100.
    pub alpha: f32,
    /// Whether it is switched on.
    pub is_visible: bool,
}

impl Placement {
    /// Changes the transparency, and switches it off when it cannot be seen at all.
    pub fn set_alpha(&mut self, alpha: f32) {
        let snapped = [0.0, 100.0].into_iter().find(|end| (alpha - end).abs() <= TOO_SMALL);
        self.alpha = snapped.unwrap_or(alpha);
        self.is_visible = self.alpha != 0.0;
    }

    /// Makes it so much less transparent, between 0 and 100, and gives the result.
    pub fn change_alpha(&mut self, by: f32) -> f32 {
        self.set_alpha((self.alpha + by).clamp(0.0, 100.0));
        self.alpha
    }
}

/// A horizontal line of something that is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Line {
    /// The lower edge.
    Bottom,
    /// The one in the middle.
    Middle,
    /// The upper edge.
    Top,
}

impl Clip {
    /// Something that is shown, which a script gave to the game.
    pub fn new(movie: &mut dyn Movie, object: Object) -> Self {
        let size = ["width", "height"].map(|name| movie.member(&object, name).number());
        Self { object, size }
    }

    /// What is at a path from the root of the movie.
    pub fn at(movie: &mut dyn Movie, path: &str) -> Option<Self> {
        let object = movie.variable(path).object()?.clone();
        Some(Self::new(movie, object))
    }

    /// What is at a path from here, as by [`find`].
    pub fn part(&self, movie: &mut dyn Movie, path: &str) -> Option<Self> {
        let object = find(movie, &self.object, path).object()?.clone();
        Some(Self::new(movie, object))
    }

    /// Makes something of a class of the movie, and puts it in front of all that is in this. It is in the corner, and not
    /// visible yet.
    pub fn attach(&self, movie: &mut dyn Movie, class: &str, name: &str, game: &mut dyn Calls) -> Option<Self> {
        let object = movie.create_object(Some(class)).object()?.clone();
        movie.set_member(&object, "name", name.into());
        movie.invoke(&self.object, "addChild", &[object.clone().into()], game);
        for (name, value) in [("alpha", 1.0), ("rotation", 0.0), ("x", 0.0), ("y", 0.0)] {
            movie.set_member(&object, name, value.into());
        }
        movie.set_member(&object, "visible", false.into());
        Some(Self::new(movie, object))
    }

    /// Takes out what was [attached](Self::attach).
    pub fn detach(&self, movie: &mut dyn Movie, child: &Self, game: &mut dyn Calls) {
        movie.invoke(&self.object, "removeChild", &[child.object.clone().into()], game);
    }

    /// The object of the movie.
    pub fn object(&self) -> &Object {
        &self.object
    }

    /// Where it is now.
    pub fn placement(&self, movie: &mut dyn Movie) -> Placement {
        let mut number = |name| movie.member(&self.object, name).number();
        let [x, y, rotation] = ["x", "y", "rotation"].map(&mut number);
        let scale = ["scaleX", "scaleY"].map(|name| number(name) * 100.0);
        let alpha = number("alpha") * 100.0;
        let is_visible = movie.member(&self.object, "visible").is_true();
        Placement { x, y, rotation, scale, alpha, is_visible }
    }

    /// Changes where it is. The movie is told only what is different now, as its own animations end for what the game
    /// has placed.
    pub fn place(&self, movie: &mut dyn Movie, change: impl FnOnce(&mut Placement)) {
        let before = self.placement(movie);
        let mut after = before;
        change(&mut after);
        for (name, before, after, to_movie) in [
            ("x", before.x, after.x, identity as fn(f64) -> f64),
            ("y", before.y, after.y, identity),
            ("rotation", before.rotation, after.rotation, within_half_a_turn),
            ("scaleX", before.scale[0], after.scale[0], from_percent),
            ("scaleY", before.scale[1], after.scale[1], from_percent),
            ("alpha", before.alpha, after.alpha, from_percent),
        ] {
            if (after - before).abs() > TOO_SMALL {
                movie.set_member(&self.object, name, to_movie(after.into()).into());
            }
        }
        if after.is_visible != before.is_visible {
            movie.set_member(&self.object, "visible", after.is_visible.into());
        }
    }

    /// The scale in percent that makes it so high, if it keeps its shape.
    pub fn scale_for_height(&self, height: f32) -> f32 {
        height / self.size[1] * 100.0
    }

    /// Moves it up or down until a line of it is at `y` of what it is in.
    pub fn align(&self, movie: &mut dyn Movie, line: Line, y: f32) {
        let bounds = self.bounds(movie, "parent");
        let now = match line {
            Line::Bottom => bounds.bottom,
            Line::Middle => (bounds.top + bounds.bottom) * 0.5,
            Line::Top => bounds.top,
        };
        self.place(movie, |placement| placement.y += y - now);
    }

    /// The smallest rectangle around all that is in it, as `parent`, `root` or another relative of it sees it.
    pub fn bounds(&self, movie: &mut dyn Movie, seen_from: &str) -> Rect {
        let from = match movie.member(&self.object, seen_from) {
            from @ Value::Object(_) => from,
            _ => self.object.clone().into(),
        };
        let Value::Object(bounds) = movie.invoke(&self.object, "getBounds", &[from], &mut Nobody) else {
            return Rect::default();
        };
        let [left, top, right, bottom] =
            ["left", "top", "right", "bottom"].map(|name| movie.member(&bounds, name).number());
        Rect { left, top, right, bottom }
    }

    /// Shows a text. An empty one is shown as a space, so that what is arranged by the text keeps its height.
    pub fn show_text(&self, movie: &mut dyn Movie, text: &str) {
        movie.set_member(&self.object, "text", if text.is_empty() { " " } else { text }.into());
    }

    /// Shows a text with HTML in it. An empty one is shown as a space.
    pub fn show_html(&self, movie: &mut dyn Movie, text: &str) {
        movie.set_member(&self.object, "htmlText", if text.is_empty() { " " } else { text }.into());
    }

    /// Goes to a frame, by its label or its number from 1, and runs from there. If there is no such label, nothing happens.
    pub fn play_from(&self, movie: &mut dyn Movie, frame: impl Into<Value>, game: &mut dyn Calls) {
        self.go_to(movie, "gotoAndPlay", frame.into(), game);
    }

    /// Goes to a frame, by its label or its number from 1, and stays there. If there is no such label, nothing happens.
    pub fn stop_at(&self, movie: &mut dyn Movie, frame: impl Into<Value>, game: &mut dyn Calls) {
        self.go_to(movie, "gotoAndStop", frame.into(), game);
    }

    fn go_to(&self, movie: &mut dyn Movie, function: &str, frame: Value, game: &mut dyn Calls) {
        // Scripts would go to the last frame for a label that is not there.
        if let Value::Text(label) = &frame
            && label.parse::<u32>().is_err()
            && !self.has_label(movie, label)
        {
            return;
        }
        movie.invoke(&self.object, function, &[frame], game);
    }

    fn has_label(&self, movie: &mut dyn Movie, wanted: &str) -> bool {
        let Value::Object(labels) = movie.member(&self.object, "currentLabels") else { return false };
        items(movie, &labels)
            .iter()
            .filter_map(Value::object)
            .any(|label| movie.member(label, "name").text().eq_ignore_ascii_case(wanted))
    }

    /// How little transparent it is for the player's eyes, from 0 to 1: with all that it is in.
    pub fn blended_alpha(&self, movie: &mut dyn Movie) -> f32 {
        self.with_ancestors(movie).iter().map(|object| movie.member(object, "alpha").number()).product()
    }

    /// Whether it and all that it is in are switched on and not fully transparent.
    pub fn is_seen(&self, movie: &mut dyn Movie) -> bool {
        self.with_ancestors(movie).iter().all(|object| {
            movie.member(object, "visible").is_true() && movie.member(object, "alpha").number().abs() > TOO_SMALL
        })
    }

    /// This, what it is in, and so on, up to the stage.
    fn with_ancestors(&self, movie: &mut dyn Movie) -> Vec<Object> {
        let mut objects = vec![self.object.clone()];
        while let Some(parent) = objects.last().and_then(|object| movie.member(object, "parent").object().cloned()) {
            objects.push(parent);
        }
        objects
    }
}

fn from_percent(percent: f64) -> f64 {
    percent / 100.0
}

/// The same direction, from -180 to 180 degrees.
fn within_half_a_turn(degrees: f64) -> f64 {
    let degrees = degrees % 360.0;
    if degrees > 180.0 {
        degrees - 360.0
    } else if degrees < -180.0 {
        degrees + 360.0
    } else {
        degrees
    }
}

#[cfg(test)]
mod tests {
    use super::{Placement, within_half_a_turn};

    const SHOWN: Placement =
        Placement { x: 0.0, y: 0.0, rotation: 0.0, scale: [100.0; 2], alpha: 50.0, is_visible: true };

    #[test]
    fn what_cannot_be_seen_is_switched_off() {
        let mut placement = SHOWN;
        for (alpha, expected, is_visible) in
            [(0.00005, 0.0, false), (99.99995, 100.0, true), (0.5, 0.5, true), (-0.00005, 0.0, false)]
        {
            placement.set_alpha(alpha);
            assert_eq!((placement.alpha, placement.is_visible), (expected, is_visible));
        }
    }

    #[test]
    fn transparency_stays_within_its_limits() {
        let mut placement = SHOWN;
        assert_eq!(placement.change_alpha(20.0), 70.0);
        assert_eq!(placement.change_alpha(50.0), 100.0);
        assert_eq!(placement.change_alpha(-500.0), 0.0);
        assert!(!placement.is_visible);
    }

    #[test]
    fn directions_are_within_half_a_turn() {
        let degrees = [0.0, 180.0, 181.0, -181.0, 540.0, -900.0, 725.0];
        assert_eq!(degrees.map(within_half_a_turn), [0.0, 180.0, -179.0, 179.0, 180.0, -180.0, 5.0]);
    }
}
