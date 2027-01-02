//! Tells where two players differ.

use std::fmt;

use f4_oracle::player::{Call, Data, Shown};

/// In pixels. Flash rounds the widths of texts to whole ones, and Scaleform to 20ths.
const PLACE: f64 = 0.6;
/// The same for sizes, which Scaleform gets back out of a matrix with 32 bits.
const SCALE: f64 = 1e-3;
const ANGLE: f64 = 0.1;
/// Flash keeps transparency in 256 steps.
const ALPHA: f64 = 1.0 / 256.0 + 1e-6;
/// How many frames a clip of a script may be behind, and then all in it.
const LATE: u32 = 2;

/// Something that the two players show differently.
#[derive(Clone, Debug)]
pub struct Difference {
    /// The names on the way to it, from the stage.
    pub path: String,
    /// What is different, by the name that scripts have for it.
    pub what: &'static str,
    /// What the game's player has.
    pub game: String,
    /// What Ruffle has.
    pub ruffle: String,
    /// How far apart they are, if they are numbers.
    pub distance: f64,
    /// Whether the clip, or one around it, is a frame or two behind the other.
    pub is_late: bool,
}

/// Why a [`Difference`] is no surprise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// Both measure letters a little differently. What is arranged by the width of texts moves by a few pixels.
    Letters,
    /// A text field that grows with its text is two pixels higher in Flash, and so is the area for the mouse around it.
    HeightOfText,
    /// A text of nothing but spaces has no width for Flash.
    Spaces,
    /// The bounds of a shape are a 20th of a pixel wider in Flash.
    Edge,
    /// A clip that a script has made starts one or two frames later in Flash. What its frames change is late with it.
    LateStart,
    /// Text at the bottom of its field, `TextFieldEx.setVerticalAlign`. In Ruffle, it stays at the top.
    BottomOfField,
    /// Text that begins with `<` is no text for Scaleform, but a tag.
    Tag,
    /// Scaleform ends lines with a carriage return, also if a script has used a line feed.
    EndOfLine,
}

impl Difference {
    /// The reason, if it is one that we know.
    pub fn reason(&self) -> Option<Reason> {
        /// A bar of buttons adds up the widths of up to eight texts, each with a pixel at most.
        const LETTERS: f64 = 8.0;
        const WIDTH: f64 = 3.0;
        const HEIGHT: f64 = 2.01;
        /// A space in the largest letters of a menu.
        const SPACE: f64 = 12.0;
        /// A 20th of a pixel in a bar of 40 pixels, drawn at twice its width.
        const EDGE: f64 = 0.0025;
        /// How much a clip fades in so many frames.
        const FADED: f64 = 0.1;

        let is_hit_area = self.path.ends_with(".Sprite");
        match self.what {
            "y" if self.path.contains(".RolloverWidget_mc.") => Some(Reason::BottomOfField),
            "y" if self.path.ends_with(".windowEventMc.descriptionTxt") => Some(Reason::BottomOfField),
            "scaleY" if is_hit_area && self.distance <= HEIGHT => Some(Reason::HeightOfText),
            "x" | "y" if self.distance <= LETTERS => Some(Reason::Letters),
            // The Pip-Boy's names of the tabs beside the chosen one, if there is none.
            "x" if self.path.ends_with("Two") && self.distance <= SPACE => Some(Reason::Spaces),
            "scaleX" if self.path.ends_with("_Meter.Fill_mc") && self.distance <= EDGE => Some(Reason::Edge),
            // These are made of one pixel, so that their scale is their width.
            "scaleX" if is_hit_area && self.distance <= WIDTH => Some(Reason::Letters),
            "scaleX" | "scaleY"
                if ["Border_mc", "bg_mc", ".Background_mc"].iter().any(|name| self.path.ends_with(name)) =>
            {
                (self.distance <= 0.1).then_some(Reason::Letters)
            }
            "scaleX"
                if self.path.contains("BorderRight_mc")
                    || self.path.contains("BracketTopRight_mc")
                    || self.path.ends_with("HorizontalLine_mc") =>
            {
                (self.distance <= 0.5).then_some(Reason::Letters)
            }
            "frame" | "alpha" | "children" if self.is_late => Some(Reason::LateStart),
            "alpha" if self.distance <= FADED => Some(Reason::LateStart),
            "text" if self.ruffle.starts_with("Some(\"<") => Some(Reason::Tag),
            "text" if self.game == self.ruffle.replace("\\n", "\\r") => Some(Reason::EndOfLine),
            _ => None,
        }
    }
}

impl fmt::Display for Difference {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { path, what, game, ruffle, .. } = self;
        write!(formatter, "{path} {what}: {game} {ruffle}")
    }
}

/// What differs between two trees.
pub fn shown(game: &Shown, ruffle: &Shown) -> Vec<Difference> {
    let mut differences = Vec::new();
    compare(game, ruffle, "stage", false, &mut differences);
    differences
}

fn compare(game: &Shown, ruffle: &Shown, path: &str, is_late: bool, differences: &mut Vec<Difference>) {
    // A clip that a script has made is in its first frame for Scaleform, and in none for Flash.
    let frames = [game.frame, ruffle.frame.map(|frame| frame.max(1))];
    let is_late =
        is_late || matches!(frames, [Some(game), Some(ruffle)] if (1..=LATE).contains(&game.abs_diff(ruffle)));
    let mut differ = |what, game: &dyn fmt::Debug, ruffle: &dyn fmt::Debug, distance| {
        let (game, ruffle) = (format!("{game:?}"), format!("{ruffle:?}"));
        differences.push(Difference { path: path.to_owned(), what, game, ruffle, distance, is_late });
    };
    if !is_same_name(&game.name, &ruffle.name) && path != "stage" {
        differ("name", &game.name, &ruffle.name, f64::NAN);
    }
    // Scaleform does not name shapes that change their form in any other way than other shapes.
    if game.class != ruffle.class && !(game.class == "Shape" && ruffle.class == "MorphShape") {
        differ("class", &game.class, &ruffle.class, f64::NAN);
    }
    if game.is_visible != ruffle.is_visible {
        differ("visible", &game.is_visible, &ruffle.is_visible, f64::NAN);
    }
    if game.text != ruffle.text {
        differ("text", &game.text, &ruffle.text, f64::NAN);
    }
    match frames {
        [Some(game), Some(ruffle)] if game != ruffle => differ("frame", &game, &ruffle, game.abs_diff(ruffle).into()),
        [Some(_), None] | [None, Some(_)] => differ("frame", &game.frame, &ruffle.frame, f64::NAN),
        _ => {}
    }
    let [g, r] = [game.place, ruffle.place];
    for (what, game, ruffle, tolerance) in [
        ("x", g.x, r.x, PLACE),
        ("y", g.y, r.y, PLACE),
        ("scaleX", g.scale_x, r.scale_x, SCALE),
        ("scaleY", g.scale_y, r.scale_y, SCALE),
        ("rotation", g.rotation, r.rotation, ANGLE),
        ("alpha", g.alpha, r.alpha, ALPHA),
    ] {
        let distance = (game - ruffle).abs();
        if distance > tolerance || distance.is_nan() {
            differ(what, &game, &ruffle, distance);
        }
    }
    if game.children.len() != ruffle.children.len() {
        let names = |shown: &Shown| shown.children.iter().map(|child| child.name.clone()).collect::<Vec<_>>();
        differ("children", &names(game), &names(ruffle), f64::NAN);
        return;
    }
    for (game, ruffle) in game.children.iter().zip(&ruffle.children) {
        let name = if is_made_up(&game.name) { &game.class } else { &game.name };
        compare(game, ruffle, &format!("{path}.{name}"), is_late, differences);
    }
}

/// Whether the player gave this name to something that has none. Both count them in their own order.
fn is_made_up(name: &str) -> bool {
    name.strip_prefix("instance").is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Whether a thing has the name that it has in the game. Scaleform gives a picture that a script has loaded no name.
fn is_same_name(game: &str, ruffle: &str) -> bool {
    game == ruffle || is_made_up(game) || (game.is_empty() && is_made_up(ruffle))
}

/// The calls of each player that the other does not have, in their order.
pub fn calls<'a>(game: &'a [Call], ruffle: &'a [Call]) -> [Vec<&'a Call>; 2] {
    let without = |calls: &'a [Call], others: &[Call]| {
        let mut others: Vec<_> = others.iter().collect();
        let mut rest = Vec::new();
        for call in calls {
            match others.iter().position(|other| same_call(call, other)) {
                Some(index) => drop(others.remove(index)),
                None => rest.push(call),
            }
        }
        rest
    };
    [without(game, ruffle), without(ruffle, game)]
}

fn same_call(left: &Call, right: &Call) -> bool {
    left.name == right.name
        && left.arguments.len() == right.arguments.len()
        && left.arguments.iter().zip(&right.arguments).all(|(left, right)| same(left, right))
}

/// Whether two values are the same, apart from names that players make up.
pub fn same(left: &Data, right: &Data) -> bool {
    match (left, right) {
        (Data::Shown(left), Data::Shown(right)) => left == right || (is_made_up(left) && is_made_up(right)),
        (Data::Number(left), Data::Number(right)) => (left - right).abs() <= 1e-6 * left.abs().max(1.0),
        (Data::List(left), Data::List(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(left, right)| same(left, right))
        }
        (Data::Object(left), Data::Object(right)) => {
            left.len() == right.len()
                && left.iter().zip(right).all(|((name, left), (other, right))| name == other && same(left, right))
        }
        _ => left == right,
    }
}

#[cfg(test)]
mod tests {
    use f4_oracle::player::Place;

    use super::*;

    fn thing(name: &str, x: f64, children: Vec<Shown>) -> Shown {
        let place = Place { x, y: 0.0, scale_x: 1.0, scale_y: 1.0, rotation: 0.0, alpha: 1.0 };
        let (name, class) = (name.to_owned(), "MovieClip".to_owned());
        Shown { name, class, is_visible: true, place, text: None, frame: Some(1), children }
    }

    fn lines(game: &Shown, ruffle: &Shown) -> Vec<String> {
        shown(game, ruffle).iter().map(ToString::to_string).collect()
    }

    #[test]
    fn names_that_players_make_up_are_not_compared() {
        let ours = thing("root1", 0.0, vec![thing("instance7", 1.0, vec![])]);
        let theirs = thing("root1", 0.0, vec![thing("instance12", 1.0, vec![])]);
        assert_eq!(lines(&theirs, &ours), Vec::<String>::new());
        let named = thing("root1", 0.0, vec![thing("List_mc", 1.0, vec![])]);
        assert_eq!(lines(&named, &ours), [r#"stage.List_mc name: "List_mc" "instance7""#]);
    }

    #[test]
    fn numbers_that_are_none_differ_from_all_others() {
        let [game, ruffle] = [3.0, f64::NAN].map(|x| thing("root1", x, vec![]));
        let differences = shown(&game, &ruffle);
        assert_eq!(differences.iter().map(|difference| difference.what).collect::<Vec<_>>(), ["x"]);
        assert_eq!(differences[0].reason(), None);
    }

    #[test]
    fn small_distances_have_a_reason_and_large_ones_do_not() {
        let at = |x| thing("root1", x, vec![]);
        assert!(shown(&at(0.0), &at(0.5)).is_empty());
        assert_eq!(shown(&at(0.0), &at(2.0))[0].reason(), Some(Reason::Letters));
        assert_eq!(shown(&at(0.0), &at(9.0))[0].reason(), None);
    }

    #[test]
    fn what_is_in_a_late_clip_is_late_with_it() {
        let at = |frame, alpha| {
            let mut child = thing("a", 0.0, vec![]);
            child.place.alpha = alpha;
            Shown { frame: Some(frame), ..thing("root1", 0.0, vec![child]) }
        };
        let reasons = |game: &Shown, ruffle: &Shown| {
            shown(game, ruffle).iter().map(|difference| (difference.what, difference.reason())).collect::<Vec<_>>()
        };
        let late = Some(Reason::LateStart);
        assert_eq!(reasons(&at(5, 1.0), &at(4, 0.0)), [("frame", late), ("alpha", late)]);
        assert_eq!(reasons(&at(5, 1.0), &at(5, 0.0)), [("alpha", None)]);
        assert_eq!(reasons(&at(5, 1.0), &at(1, 0.0)), [("frame", None), ("alpha", None)]);
    }

    #[test]
    fn a_missing_child_is_told_once() {
        let game = thing("root1", 0.0, vec![thing("a", 0.0, vec![]), thing("b", 0.0, vec![])]);
        let ruffle = thing("root1", 0.0, vec![thing("b", 0.0, vec![])]);
        assert_eq!(lines(&game, &ruffle), [r#"stage children: ["a", "b"] ["b"]"#]);
    }

    #[test]
    fn calls_are_matched_in_any_order_and_only_once() {
        let call = |name: &str, number: f64| Call { name: name.to_owned(), arguments: vec![Data::Number(number)] };
        let game = [call("a", 1.0), call("b", 2.0), call("a", 1.0)];
        let ruffle = [call("b", 2.0), call("a", 1.0), call("c", 3.0)];
        assert_eq!(calls(&game, &ruffle), [vec![&call("a", 1.0)], vec![&call("c", 3.0)]]);
    }
}
