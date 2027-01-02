//! What our menus do with things in a movie comes out the same in both players: two movies of the same file, one in each.
//!
//! That it is also what the game does is shown by the tests in `scaleform/objects.rs`, with the game's player.

use f4_flash::Flash;
use f4_ui::{
    Calls, Movie, Object, Value,
    movie::{
        Nobody,
        screen::{Fit, Rect, SafeZone, Screen, Stage},
    },
    objects::{
        self, Clip, Line,
        color::{Backdrop, Color, Colored, Frame, GameColors, Tint},
    },
};
use proptest::{prelude::*, test_runner::TestRunner};

use crate::{
    both::{OurFiles, with_scaleform},
    player::Running,
};

const HUD: &str = "Interface/HUDMenu.swf";

/// A movie in the game's player and the same one in ours.
pub struct Pair {
    pub theirs: Running,
    pub ours: Flash,
}

/// A player of movies.
pub trait Player: Stage + Sized {
    /// Lets `game` answer also what a script calls because a value is set.
    fn answer<R>(&mut self, game: &mut dyn Calls, action: impl FnOnce(&mut Self) -> R) -> R;
}

impl Player for Running {
    fn answer<R>(&mut self, game: &mut dyn Calls, action: impl FnOnce(&mut Self) -> R) -> R {
        self.answering(game, action)
    }
}

impl Player for Flash {
    fn answer<R>(&mut self, game: &mut dyn Calls, action: impl FnOnce(&mut Self) -> R) -> R {
        self.answering(game, action)
    }
}

/// Runs something with Scaleform and the files of the game.
pub fn with_files<R>(action: impl FnOnce(&OurFiles) -> R) -> R {
    with_scaleform(|_, files| action(files))
}

impl Pair {
    /// Opens a movie in both, and lets it run for some frames.
    pub fn open(files: &OurFiles, path: &str) -> Self {
        let mut pair = Self { theirs: Running::open(path), ours: files.open_movie(path) };
        for _ in 0..5 {
            pair.theirs.advance(1.0 / 30.0, &mut Nobody);
            pair.ours.advance(1.0 / 30.0, &mut Nobody);
        }
        pair
    }

    /// What can be read in one and not in the other, the game's first.
    ///
    /// This leaves out how large things are, as lines within others that are scaled are measured differently.
    pub fn differences(&mut self, tolerance: &Tolerance) -> Vec<String> {
        let (theirs, ours) = (read_all(&mut self.theirs), read_all(&mut self.ours));
        if theirs.len() != ours.len() {
            return vec![format!("{} and {} readings", theirs.len(), ours.len())];
        }
        let mut name = Value::Undefined;
        let mut differences = Vec::new();
        for (theirs, ours) in theirs.iter().zip(&ours) {
            if theirs.0 == "name" {
                name = theirs.1.clone();
            }
            if !matches!(theirs.0, "width" | "height") && !is_same_within(tolerance, theirs, ours) {
                differences.push(format!("{} of {:?}: {:?} {:?}", theirs.0, name.text(), theirs.1, ours.1));
            }
        }
        differences
    }
}

/// The root and all that is shown in it, in the same order for the same movie.
pub fn all_shown(movie: &mut dyn Movie) -> Vec<Object> {
    let root = movie.variable("root1").object().expect("the movie has a root").clone();
    let mut found = vec![root];
    let mut next = 0;
    while let Some(object) = found.get(next).cloned() {
        for index in 0..movie.member(&object, "numChildren").unsigned() {
            let child = movie.invoke(&object, "getChildAt", &[index.into()], &mut Nobody);
            found.extend(child.object().cloned());
        }
        next += 1;
    }
    found
}

/// Something that can be read about a thing in a movie, with its name.
type Reading = (&'static str, Value);

/// All that can be read about something that is shown.
fn read(movie: &mut dyn Movie, object: &Object) -> Vec<Reading> {
    const NAMES: [&str; 10] =
        ["name", "x", "y", "rotation", "scaleX", "scaleY", "alpha", "visible", "currentFrame", "numChildren"];
    const COLORS: [&str; 8] = [
        "redMultiplier",
        "greenMultiplier",
        "blueMultiplier",
        "alphaMultiplier",
        "redOffset",
        "greenOffset",
        "blueOffset",
        "alphaOffset",
    ];

    let mut values: Vec<_> = NAMES.iter().map(|name| (*name, movie.member(object, name))).collect();
    // What has no name gets one when it is first asked for, so that such names say nothing.
    if values[0].1 == Value::Null || values[0].1.text().starts_with("instance") {
        values[0].1 = Value::Undefined;
    }
    // The ends of lines are others.
    let text = movie.member(object, "text");
    values
        .push(("text", if text == Value::Undefined { text } else { text.text().replace('\n', "\r").as_str().into() }));
    if !has_text(movie, object) {
        values.extend(["width", "height"].map(|name| (name, movie.member(object, name))));
    }
    let colors = objects::find(movie, object, "transform.colorTransform");
    let colors = colors.object().expect("what is shown has colors");
    values.extend(COLORS.iter().map(|name| (*name, movie.member(colors, name))));
    if let Value::Object(filters) = movie.member(object, "filters") {
        values.push(("filters", movie.member(&filters, "length")));
    }
    values
}

/// Whether something is a text, or has one in it.
fn has_text(movie: &mut dyn Movie, object: &Object) -> bool {
    if movie.member(object, "text") != Value::Undefined {
        return true;
    }
    (0..movie.member(object, "numChildren").unsigned()).any(|index| {
        let child = movie.invoke(object, "getChildAt", &[index.into()], &mut Nobody);
        child.object().is_some_and(|child| has_text(movie, child))
    })
}

/// Whether something has a width and a height, and all that it is in. Otherwise the players differ in some points that
/// nobody can see.
fn has_size(movie: &mut dyn Movie, object: &Object) -> bool {
    let mut next = Some(object.clone());
    while let Some(object) = next {
        if movie.member(&object, "width").number() == 0.0 || movie.member(&object, "height").number() == 0.0 {
            return false;
        }
        next = movie.member(&object, "parent").object().cloned();
    }
    true
}

fn read_all(movie: &mut dyn Movie) -> Vec<Reading> {
    all_shown(movie).iter().flat_map(|object| read(movie, object)).collect()
}

/// Whether both are the same as far as one can see. Our player has places in whole 20ths of a pixel.
fn is_same(theirs: &Reading, ours: &Reading) -> bool {
    is_same_within(&EXACT, theirs, ours)
}

/// How far apart numbers can be.
pub struct Tolerance {
    /// So many 20ths of a pixel for places.
    pub steps: f32,
    /// This share of any number.
    pub share: f32,
}

/// Scaleform gets back places and sizes out of a matrix with 32 bits.
pub const EXACT: Tolerance = Tolerance { steps: 1.0, share: 1e-5 };

/// What is placed by the size of something has the rounding of that size in it, times its scale. It is most for thin lines.
const MEASURED: Tolerance = Tolerance { steps: 10.0, share: 5e-2 };

fn is_same_within(tolerance: &Tolerance, (name, theirs): &Reading, (_, ours): &Reading) -> bool {
    /// A little more than a 20th of a pixel.
    const STEP: f32 = 0.0501;

    let distance = match *name {
        // A clip that a script has made is in its first frame for Scaleform, and in none for Ruffle. Its next ones come
        // later then, too.
        "currentFrame" => 1.0,
        // Movies set sizes in such steps as well.
        "x" | "y" | "scaleX" | "scaleY" => STEP * tolerance.steps,
        // These are measured for things without text, with the lines around them.
        "width" | "height" => 3.0 + theirs.number().abs() * MEASURED.share,
        "rotation" => 1e-2,
        // Ruffle has 256 steps of colors, once the transparency was set.
        "alpha" | "redMultiplier" | "greenMultiplier" | "blueMultiplier" | "alphaMultiplier" => 1.0 / 256.0 + 1e-6,
        _ => 0.0,
    };
    if is_number(theirs) && is_number(ours) {
        let (theirs, ours) = (theirs.number(), ours.number());
        return (theirs - ours).abs() <= distance + theirs.abs() * tolerance.share || theirs == ours;
    }
    theirs == ours
}

fn is_number(value: &Value) -> bool {
    matches!(value, Value::Integer(_) | Value::Unsigned(_) | Value::Number(_))
}

/// Something that the game does with a thing in a movie.
#[derive(Clone, Debug)]
enum Change {
    Place([f32; 2]),
    Rotation(f32),
    Scale([f32; 2]),
    Alpha(f32),
    AlphaBy(f32),
    Visible(bool),
    ScaleToHeight(f32),
    Align(Line, f32),
    Text(&'static str),
    Html(&'static str),
    Paint(Tint, f32),
    /// It gets a color after the movie gave it filters and brighter colors.
    PaintOver(Tint),
}

impl Change {
    fn make(&self, movie: &mut dyn Movie, object: &Object, colors: &GameColors) {
        let clip = Clip::new(movie, object.clone());
        match self {
            Self::Place([x, y]) => clip.place(movie, |placement| (placement.x, placement.y) = (*x, *y)),
            Self::Rotation(degrees) => clip.place(movie, |placement| placement.rotation = *degrees),
            Self::Scale(scale) => clip.place(movie, |placement| placement.scale = *scale),
            Self::Alpha(alpha) => clip.place(movie, |placement| placement.set_alpha(*alpha)),
            Self::AlphaBy(by) => clip.place(movie, |placement| {
                placement.change_alpha(*by);
            }),
            Self::Visible(is_visible) => clip.place(movie, |placement| placement.is_visible = *is_visible),
            Self::ScaleToHeight(height) => {
                let scale = clip.scale_for_height(*height);
                clip.place(movie, |placement| placement.scale = [scale; 2]);
            }
            Self::Align(line, y) => clip.align(movie, *line, *y),
            Self::Text(text) => clip.show_text(movie, text),
            Self::Html(text) => clip.show_html(movie, text),
            Self::Paint(tint, brightness) => Colored::new(movie, clip, colors).paint(movie, *tint, *brightness, colors),
            Self::PaintOver(tint) => {
                decorate(movie, object);
                Colored::new(movie, clip, colors).paint(movie, *tint, 1.0, colors);
            }
        }
    }

    /// Whether it asks the movie how large something is.
    fn measures(&self) -> bool {
        matches!(self, Self::ScaleToHeight(_) | Self::Align(..))
    }
}

/// Lets something glow, and makes all of its colors brighter, as movies can do and the game takes away.
fn decorate(movie: &mut dyn Movie, object: &Object) {
    let glow = movie.construct("flash.filters.GlowFilter", &[]);
    let filters = movie.create_array(&[glow]);
    movie.set_member(object, "filters", filters);
    let offsets = [1.0, 1.0, 1.0, 1.0, 10.0, 20.0, 30.0, 40.0].map(Value::Number);
    let brighter = movie.construct("flash.geom.ColorTransform", &offsets);
    if let Value::Object(transform) = movie.member(object, "transform") {
        movie.set_member(&transform, "colorTransform", brighter);
    }
}

fn percent() -> impl Strategy<Value = f32> {
    prop_oneof![1.0..200.0_f32, prop::sample::select(vec![0.0, 100.0, 50.0])]
}

fn place() -> impl Strategy<Value = f32> {
    prop_oneof![-2000.0..2000.0_f32, prop::sample::select(vec![0.0, 0.05, -0.05, 12.34])]
}

fn any_color() -> impl Strategy<Value = Color> {
    prop::array::uniform3(0.0..=1.0_f32)
}

pub fn any_colors() -> impl Strategy<Value = GameColors> {
    prop::array::uniform3(any_color()).prop_map(|[hud, chosen, warning]| GameColors {
        hud,
        chosen,
        warning,
        ..GameColors::default()
    })
}

fn any_tint() -> impl Strategy<Value = Tint> {
    let known = vec![Tint::White, Tint::Hud, Tint::Chosen, Tint::PowerArmor, Tint::Warning, Tint::OtherWarning];
    prop_oneof![prop::sample::select(known), any_color().prop_map(Tint::Own)]
}

fn any_change() -> impl Strategy<Value = Change> {
    let text = || prop::sample::select(vec!["", "Hello", "<b>Bold</b> text", "$CANCEL", "Ünïcode Ж", "two\nlines"]);
    let line = prop::sample::select(vec![Line::Bottom, Line::Middle, Line::Top]);
    prop_oneof![
        prop::array::uniform2(place()).prop_map(Change::Place),
        (-720.0..720.0_f32).prop_map(Change::Rotation),
        prop::array::uniform2(percent()).prop_map(Change::Scale),
        percent().prop_map(Change::Alpha),
        (-150.0..150.0_f32).prop_map(Change::AlphaBy),
        any::<bool>().prop_map(Change::Visible),
        (1.0..500.0_f32).prop_map(Change::ScaleToHeight),
        (line, place()).prop_map(|(line, y)| Change::Align(line, y)),
        text().prop_map(Change::Text),
        text().prop_map(Change::Html),
        (any_tint(), 0.0..2.0_f32).prop_map(|(tint, brightness)| Change::Paint(tint, brightness)),
        any_tint().prop_map(Change::PaintOver),
    ]
}

/// Runs a test with so many random values.
pub fn check<S: Strategy>(count: u32, values: &S, mut test: impl FnMut(S::Value) -> Result<(), TestCaseError>) {
    let config = ProptestConfig { cases: count, failure_persistence: None, ..ProptestConfig::default() };
    let test = std::cell::RefCell::new(&mut test);
    let result = TestRunner::new(config).run(values, |value| (test.borrow_mut())(value));
    result.unwrap_or_else(|failure| panic!("{failure}"));
}

#[test]
#[ignore = "needs the game's executable and files"]
fn things_change_in_the_same_way() {
    let changes = prop::collection::vec((any::<prop::sample::Index>(), any_change()), 1..40);
    with_files(|files| {
        check(40, &(any_colors(), changes), |(colors, changes)| {
            let Pair { mut theirs, mut ours } = Pair::open(files, HUD);
            let (their_things, our_things) = (all_shown(&mut theirs), all_shown(&mut ours));
            let mut is_measured = false;
            prop_assert!(their_things.len() > 200);
            prop_assert_eq!(their_things.len(), our_things.len());
            for (index, change) in &changes {
                let (their_thing, our_thing) = (index.get(&their_things), index.get(&our_things));
                let is_text = theirs.member(their_thing, "text") != Value::Undefined;
                // Scaleform and Ruffle measure letters a little differently.
                let is_measured_alike = !has_text(&mut theirs, their_thing) && has_size(&mut theirs, their_thing);
                // Text that is turned has its margin elsewhere.
                let is_turned_text = matches!(change, Change::Rotation(_)) && is_text;
                if change.measures() && !is_measured_alike || is_turned_text {
                    continue;
                }
                change.make(&mut theirs, their_thing, &colors);
                change.make(&mut ours, our_thing, &colors);
                let (theirs, ours) = (read(&mut theirs, their_thing), read(&mut ours, our_thing));
                // The rounding of a size stays in all that comes after it.
                is_measured |= change.measures();
                let tolerance = if is_measured || is_text { &MEASURED } else { &EXACT };
                let different =
                    theirs.iter().zip(&ours).find(|(theirs, ours)| !is_same_within(tolerance, theirs, ours));
                prop_assert!(different.is_none(), "after {change:?}: {different:?}");
            }
            let different = Pair { theirs, ours }.differences(&MEASURED);
            prop_assert!(different.is_empty(), "in the end: {different:?}");
            Ok(())
        });
    });
}

/// Goes to a frame of a clip, by its number or a label that is in it, and gives where it is two frames later.
fn go(movie: &mut dyn Movie, clip: &Clip, label: bool, plays: bool) -> Option<(String, u32)> {
    let target = if label {
        let labels = movie.member(clip.object(), "currentLabels").object()?.clone();
        let last = objects::items(movie, &labels).pop()?;
        movie.member(last.object()?, "name").text().to_uppercase().as_str().into()
    } else {
        Value::Unsigned(movie.member(clip.object(), "totalFrames").unsigned().div_ceil(2))
    };
    if plays {
        clip.play_from(movie, target.clone(), &mut Nobody);
    } else {
        clip.stop_at(movie, target.clone(), &mut Nobody);
    }
    for _ in 0..2 {
        movie.advance(1.0 / 30.0, &mut Nobody);
    }
    Some((format!("{target:?}"), movie.member(clip.object(), "currentFrame").unsigned()))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn clips_go_to_the_same_frames() {
    with_files(|files| {
        let Pair { mut theirs, mut ours } = Pair::open(files, HUD);
        let things = all_shown(&mut theirs).into_iter().zip(all_shown(&mut ours));
        let mut count = 0;
        for (their_thing, our_thing) in things.collect::<Vec<_>>() {
            // These blink when the game plays them from `Start`. Ours does it, and the game's player stays at that frame in
            // tests, also for a script's `play`. The reason is not known.
            let is_meter = &*theirs.member(&their_thing, "name").text() == "MeterBarInternal_mc";
            // Single frames go nowhere.
            if theirs.member(&their_thing, "totalFrames").unsigned() < 2 || !has_size(&mut theirs, &their_thing) {
                continue;
            }
            let clips = (Clip::new(&mut theirs, their_thing), Clip::new(&mut ours, our_thing));
            for (label, plays) in [(false, false), (true, false), (false, true), (true, true)] {
                if plays && is_meter {
                    continue;
                }
                let their_frame = go(&mut theirs, &clips.0, label, plays);
                let our_frame = go(&mut ours, &clips.1, label, plays);
                let name = theirs.member(clips.0.object(), "name").text();
                assert_eq!(their_frame, our_frame, "{name}, label {label}, plays {plays}");
                count += usize::from(their_frame.is_some());
            }
        }
        assert!(count > 50, "only {count}");
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn movies_are_on_the_same_part_of_the_screen() {
    /// A thousandth of a pixel of 1280.
    const TOLERANCE: f32 = 1e-3;

    let size = prop_oneof![
        prop::array::uniform2(200..5000_u32),
        prop::sample::select(vec![[1024, 768], [1280, 800], [1680, 1050], [1920, 1080], [640, 481]]),
    ];
    let fit = prop::sample::select(vec![Fit::AsMade, Fit::ShowAll, Fit::Stretch, Fit::Fill]);
    with_files(|files| {
        let Pair { mut theirs, mut ours } = Pair::open(files, HUD);
        let things = [all_shown(&mut theirs).swap_remove(40), all_shown(&mut ours).swap_remove(40)];
        check(200, &(size, prop::option::of(0.25..=1.0_f32), fit), |(size, letterbox, fit)| {
            let view = Screen { size, drawn: [1.0; 2], letterbox }.view(&SafeZone::default());
            let edges = |Rect { left, top, right, bottom }| [left, top, right, bottom];
            let mut frames = Vec::new();
            for (movie, thing) in [&mut theirs as &mut dyn Look, &mut ours].into_iter().zip(&things) {
                let visible = movie.look(&view, fit);
                let clip = Clip::new(movie, thing.clone());
                let mut colored = Colored::new(movie, clip, &GameColors::default());
                colored.paint(movie, Tint::White, 1.0, &GameColors::default());
                colored.shade(Backdrop::Hud, 1.0, &GameColors::default());
                let area = colored.colored_areas(movie, &Frame { visible, view });
                let place = area.first().map(|area| edges(area.place));
                frames.push((edges(visible), place));
            }
            for (theirs, ours) in frames[0].0.iter().zip(frames[1].0) {
                prop_assert!((theirs - ours).abs() <= TOLERANCE * theirs.abs().max(1.0), "{frames:?}");
            }
            prop_assert_eq!(frames[0].1.is_some(), frames[1].1.is_some());
            for (theirs, ours) in frames[0].1.iter().flatten().zip(frames[1].1.iter().flatten()) {
                prop_assert!((theirs - ours).abs() <= TOLERANCE, "{frames:?}");
            }
            Ok(())
        });
    });
}

/// A [`Stage`] of either player.
trait Look: Movie {
    /// Shows the movie there, and gives the part of it that can be seen.
    fn look(&mut self, view: &f4_ui::movie::screen::View, fit: Fit) -> Rect;
}

impl<M: Stage> Look for M {
    fn look(&mut self, view: &f4_ui::movie::screen::View, fit: Fit) -> Rect {
        self.set_fit(fit);
        self.set_view(view);
        self.visible_frame()
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn paths_lead_to_the_same_things() {
    with_files(|files| {
        let Pair { mut theirs, mut ours } = Pair::open(files, HUD);
        for path in [
            "",
            "root",
            "_root.RightMeters_mc.name",
            "_level0.RightMeters_mc.name",
            "root1.RightMeters_mc.name",
            "root.RightMeters_mc.ActionPointMeter_mc.x",
            "root..RightMeters_mc",
            "root.RightMeters_mc..x",
            "root.RightMeters_mc.",
            "root.",
            ".root1",
            "stage.stageWidth",
            "stage.root1.numChildren",
            "stageWidth",
            "RightMeters_mc",
            "root.Missing",
            "root.Missing.x",
            "root.RightMeters_mc.Missing",
            "root.RightMeters_mc.Missing.x",
            "root.RightMeters_mc.x.y",
            "root.RightMeters_mc.x.y.z",
            "root.RightMeters_mc.transform.Missing",
            "root.RightMeters_mc.transform.Missing.x",
            "root1.stage.numChildren",
            "BackgroundAlpha",
            "flash.geom.Point",
            "Array",
            "flash.ui.Keyboard.ENTER",
        ] {
            let (theirs, ours) = (theirs.variable(path), ours.variable(path));
            match (&theirs, &ours) {
                (Value::Object(_), Value::Object(_)) => {}
                _ => assert!(is_same(&("", theirs.clone()), &("", ours.clone())), "{path}: {theirs:?} {ours:?}"),
            }
        }
    });
}

/// Does the same with both players, and wants the same value.
fn compare(pair: &mut Pair, what: &str, mut action: impl FnMut(&mut dyn Movie) -> Value) {
    let (theirs, ours) = (action(&mut pair.theirs), action(&mut pair.ours));
    assert!(is_same(&("", theirs.clone()), &("", ours.clone())), "{what}: {theirs:?} {ours:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn values_come_back_the_same() {
    with_files(|files| {
        let mut pair = Pair::open(files, HUD);
        let numbers = [0.5, -7.0, 1e10, 4_294_967_295.0, 1e300, 0.25].map(Value::Number);
        let others = [
            Value::Undefined,
            Value::Null,
            true.into(),
            false.into(),
            i32::MIN.into(),
            i32::MAX.into(),
            0x8000_0000_u32.into(),
            u32::MAX.into(),
            "".into(),
            "Ünïcode Ж 😀".into(),
        ];
        for value in numbers.into_iter().chain(others) {
            compare(&mut pair, "a variable", |movie| {
                let object = movie.create_object(None).object().unwrap().clone();
                movie.set_member(&object, "value", value.clone());
                movie.member(&object, "value")
            });
            compare(&mut pair, "an item", |movie| {
                let array = movie.create_array(&[7.into(), value.clone()]).object().unwrap().clone();
                assert_eq!(movie.elements(&array).len(), 2);
                movie.elements(&array).swap_remove(1)
            });
            compare(&mut pair, "as text", |movie| {
                let array = movie.create_array(std::slice::from_ref(&value)).object().unwrap().clone();
                movie.invoke(&array, "join", &["".into()], &mut Nobody)
            });
        }
        // `NaN` is not equal to itself.
        for movie in [&mut pair.theirs as &mut dyn Movie, &mut pair.ours] {
            let array = movie.create_array(&[f64::NAN.into()]).object().unwrap().clone();
            assert!(movie.elements(&array)[0].number().is_nan());
        }
    });
}

/// The height of something that has none is infinitely many percent of its own.
#[test]
#[ignore = "needs the game's executable and files"]
fn places_that_are_no_numbers_change_nothing() {
    with_files(|files| {
        let mut pair = Pair::open(files, HUD);
        for name in ["x", "y", "scaleX", "scaleY", "rotation", "alpha"] {
            let infinite = if name.starts_with("scale") { f64::INFINITY } else { f64::NAN };
            for number in [f64::NAN, infinite, -infinite] {
                compare(&mut pair, &format!("{name} {number}"), |movie| {
                    let thing = movie.variable("root.RightMeters_mc").object().unwrap().clone();
                    movie.set_member(&thing, name, 0.5.into());
                    movie.set_member(&thing, name, number.into());
                    movie.member(&thing, name)
                });
            }
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn what_has_no_size_takes_no_room() {
    with_files(|files| {
        let mut pair = Pair::open(files, HUD);
        for name in ["scaleX", "scaleY"] {
            for scale in [0.0, 3.0] {
                for size in ["width", "height"] {
                    compare(&mut pair, &format!("{size} with {name} {scale}"), |movie| {
                        let meter = movie.variable("root.LeftMeters_mc.HPMeter_mc").object().unwrap().clone();
                        for index in 0..movie.member(&meter, "numChildren").unsigned() {
                            let part = movie.invoke(&meter, "getChildAt", &[index.into()], &mut Nobody);
                            movie.set_member(part.object().unwrap(), name, scale.into());
                        }
                        // Letters are measured a little differently.
                        movie.member(&meter, size).number().round().into()
                    });
                }
            }
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn objects_and_lists_are_the_same() {
    with_files(|files| {
        let mut pair = Pair::open(files, HUD);
        for class in ["Array", "Vector.<Object>", "Vector.<int>"] {
            compare(&mut pair, class, |movie| {
                let list = movie.create_object(Some(class)).object().unwrap().clone();
                for number in [3, 1, 2] {
                    objects::push(movie, &list, number.into());
                }
                let sum: u32 = objects::items(movie, &list).iter().map(Value::unsigned).sum();
                objects::clear(movie, &list);
                (sum * 10 + movie.member(&list, "length").unsigned()).into()
            });
        }
        compare(&mut pair, "a class with arguments", |movie| {
            let point = movie.construct("flash.geom.Point", &[3.into(), 4.into()]);
            movie.member(point.object().unwrap(), "length")
        });
        // The game's player prints something then, which tests cannot do. By its code, there is nothing as well.
        assert_eq!(pair.ours.create_object(Some("no.Such")), Value::Undefined);
        assert_eq!(pair.ours.take_messages().len(), 1);
        compare(&mut pair, "a function that is missing", |movie| {
            let root = movie.variable("root").object().unwrap().clone();
            movie.invoke(&root, "missing", &[1.into()], &mut Nobody)
        });
        compare(&mut pair, "a variable with the name of a child", |movie| {
            let root = movie.variable("root").object().unwrap().clone();
            movie.set_member(&root, "RightMeters_mc", 7.into());
            movie.variable("root.RightMeters_mc.name")
        });
        compare(&mut pair, "a variable that only can be read", |movie| {
            let root = movie.variable("root").object().unwrap().clone();
            movie.set_member(&root, "numChildren", 7.into());
            movie.member(&root, "numChildren")
        });
        for class in ["QuestMarker", "DoorMarker"] {
            compare(&mut pair, class, |movie| {
                let parent = Clip::at(movie, "root1.RightMeters_mc").unwrap();
                let before = all_shown(movie).len();
                let child = parent.attach(movie, class, "New_mc", &mut Nobody).expect("the movie has the class");
                // What is shown cannot be replaced by a variable of its name.
                movie.set_member(parent.object(), "New_mc", 7.into());
                let found = Clip::at(movie, "root1.RightMeters_mc.New_mc").unwrap();
                assert_eq!(found.object(), child.object(), "{class}");
                let with_child = all_shown(movie).len();
                parent.detach(movie, &child, &mut Nobody);
                assert_eq!(all_shown(movie).len(), before);
                (with_child as u32).into()
            });
        }
    });
}

/// Writes down what a movie calls, and works with the movie before it answers.
#[derive(Default)]
struct Writing {
    heard: Vec<String>,
    depth: u32,
}

impl Calls for Writing {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        const DEEPEST: u32 = 5;

        let text: Vec<_> = arguments.iter().map(|argument| argument.integer().to_string()).collect();
        self.heard.push(format!("{function}({})", text.join(",")));
        self.depth += 1;
        if self.depth < DEEPEST {
            let inner = movie.create_function("inner").object().unwrap().clone();
            let next = [Value::Null, (self.depth * 2).into()];
            return movie.invoke(&inner, "call", &next, self).integer().wrapping_add(1).into();
        }
        100.into()
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn calls_go_back_and_forth_the_same() {
    with_files(|files| {
        let mut pair = Pair::open(files, HUD);
        let mut heard = Vec::new();
        compare(&mut pair, "calls within calls", |movie| {
            let mut game = Writing::default();
            let outer = movie.create_function("outer").object().unwrap().clone();
            let result = movie.invoke(&outer, "apply", &[Value::Null], &mut game);
            heard.push(std::mem::take(&mut game.heard));
            result
        });
        assert_eq!(heard[0], ["outer()", "inner(2)", "inner(4)", "inner(6)", "inner(8)"]);
        assert_eq!(heard[0], heard[1]);
    });
}
