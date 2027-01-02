//! Our half of menus does with things in a movie what the game does: two movies of the same file run side by side in the
//! game's player. The game's functions change one, and ours the other.

mod buttons;
mod player;

use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_void},
    ptr,
    sync::Mutex,
};

use f4_oracle::{game::game, scaleform::Files};
use f4_ui::{
    Movie, Object, Value,
    movie::{
        self, Nobody,
        screen::{Fit, Rect, SafeZone, Screen, Stage},
    },
    objects::{
        self, Clip, Line,
        color::{self, Area, Backdrop, Color, Colored, Frame, GameColors, Tint},
    },
};
use proptest::{prelude::*, test_runner::TestRunner};

use self::player::{Block, Raw, Replaced, Running, original};

const INTERFACE: &str = "Fallout4 - Interface.ba2";
const HUD: &str = r"Interface\HUDMenu.swf";

/// Runs something with Scaleform, and with what tells things in movies that a color is different.
fn with_scaleform<R>(action: impl FnOnce() -> R) -> R {
    game().with_scaleform(Files::open(&[INTERFACE]), |_| {
        // SAFETY: the signature of `InitSDM` for the singleton `BSTGlobalEvent`, which makes it if it is not there.
        unsafe { original::<unsafe extern "win64" fn()>(0x1_41b1_b4f0)() };
        action()
    })
}

/// Opens a movie, and lets it run for some frames.
fn open(path: &str) -> Running {
    let mut movie = Running::open(path);
    for _ in 0..5 {
        movie.advance(1.0 / 30.0, &mut Nobody);
    }
    movie
}

/// The root and all that is shown in it, in the same order for the same movie.
fn all_shown(movie: &mut Running) -> Vec<Object> {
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

/// All that can be read about something that is shown. What has no name gets one when it is first asked for, so that such
/// names say nothing.
fn read(movie: &mut Running, object: &Object) -> Vec<Reading> {
    const NAMES: [&str; 14] = [
        "name",
        "x",
        "y",
        "rotation",
        "scaleX",
        "scaleY",
        "alpha",
        "visible",
        "width",
        "height",
        "currentFrame",
        "text",
        "htmlText",
        "numChildren",
    ];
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
    if values[0].1 == Value::Null || values[0].1.text().starts_with("instance") {
        values[0].1 = Value::Undefined;
    }
    let colors = objects::find(movie, object, "transform.colorTransform");
    let colors = colors.object().expect("what is shown has colors");
    values.extend(COLORS.iter().map(|name| (*name, movie.member(colors, name))));
    if let Value::Object(filters) = movie.member(object, "filters") {
        values.push(("filters", movie.member(&filters, "length")));
    }
    values
}

/// Everything that a movie shows.
fn read_all(movie: &mut Running) -> Vec<Reading> {
    all_shown(movie).iter().flat_map(|object| read(movie, object)).collect()
}

/// What is not the same, ours first.
///
/// Width and height can be two 20ths of a pixel apart, as text in a thing can be beside its place by [`take_rounding`].
fn differences(ours: &[Reading], theirs: &[Reading]) -> Vec<(&'static str, Value, Value)> {
    const TWO_TWIPS: f32 = 0.1001;

    if ours.len() != theirs.len() {
        let counts = [ours, theirs].map(|readings| Value::Integer(readings.len() as i32));
        let [ours, theirs] = counts;
        return vec![("number of readings", ours, theirs)];
    }
    let is_different = |((name, ours), (_, theirs)): &(&Reading, &Reading)| match *name {
        "width" | "height" => (ours.number() - theirs.number()).abs() > TWO_TWIPS,
        _ => ours != theirs,
    };
    let pairs = ours.iter().zip(theirs).filter(is_different);
    pairs.map(|((name, ours), (_, theirs))| (*name, ours.clone(), theirs.clone())).collect()
}

/// A `BSGFxShaderFXTarget` of the game, for something in a movie.
struct Target(Box<Block<0xe0>>);

/// What the game draws with a color or a backdrop, a `UIShaderFXInfo`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C, align(16))]
struct Info {
    /// Left, right, top, bottom.
    place: [f32; 4],
    part: [f32; 4],
    /// The last one is how little transparent it is.
    backdrop: [f32; 4],
    /// The same.
    color: [f32; 4],
    brightness: f32,
    flags: u32,
    unused: [u32; 2],
}

const _: () = assert!(size_of::<Info>() == 0x50);

/// A `BSTArray`
#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct List<T> {
    items: *mut T,
    capacity: u32,
    unused: u32,
    count: u32,
}

impl Target {
    /// Where it has the parts that are colored by themselves.
    const PARTS: usize = 0x90;

    fn new(movie: &mut Running, object: &Object) -> Self {
        let value = movie.raw(&object.clone().into());
        let mut block = Block::zeroed();
        // SAFETY: the signature of the constructor that takes a value.
        unsafe {
            original::<unsafe extern "win64" fn(*mut c_void, *const Raw)>(0x1_420f_1770)(block.address(), &value);
        }
        Self(block)
    }

    /// Calls a function of the class.
    ///
    /// # Safety
    ///
    /// It must have no other arguments.
    unsafe fn call(&mut self, address: usize) {
        // SAFETY: the caller vouches for it.
        unsafe { original::<unsafe extern "win64" fn(*mut c_void)>(address)(self.0.address()) };
    }

    /// Runs something while there is a `BSGFxDisplayObjectScopedUpdate` for it.
    fn update<R>(&mut self, action: impl FnOnce(*mut c_void) -> R) -> R {
        let mut update = Block::<0x1e0>::zeroed();
        // SAFETY: the signatures of the constructor and the destructor.
        unsafe {
            original::<unsafe extern "win64" fn(*mut c_void, *mut c_void)>(0x1_4210_dbe0)(
                update.address(),
                self.0.address(),
            );
            let result = action(update.address());
            original::<unsafe extern "win64" fn(*mut c_void)>(0x1_4210_dd70)(update.address());
            result
        }
    }

    /// Changes one number of where it is.
    ///
    /// # Safety
    ///
    /// The address must be that of a function of the update that takes a number.
    unsafe fn set(&mut self, address: usize, number: f32) {
        self.update(|update| {
            // SAFETY: the caller vouches for it.
            unsafe { original::<unsafe extern "win64" fn(*mut c_void, f32)>(address)(update, number) };
        });
    }

    /// Lets the game have these as the parts of this.
    fn set_parts(&mut self, parts: &mut [*mut c_void]) {
        let count = parts.len() as u32;
        self.0.write(Self::PARTS, List { items: parts.as_mut_ptr(), capacity: count, unused: 0, count });
    }

    /// What it and its parts give to the renderer: colors, and then backdrops.
    fn areas(&mut self) -> [Vec<Info>; 2] {
        let none = List::<Info> { items: ptr::null_mut(), capacity: 0, unused: 0, count: 0 };
        let mut lists = [none; 2];
        let [colors, backdrops] = &mut lists;
        // SAFETY: the signature of `AppendShaderFXInfos`, which adds to two empty lists.
        unsafe {
            original::<unsafe extern "win64" fn(*mut c_void, *mut List<Info>, *mut List<Info>)>(0x1_420f_1bf0)(
                self.0.address(),
                colors,
                backdrops,
            );
            lists.map(|list| (0..list.count as usize).map(|index| list.items.add(index).read()).collect())
        }
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        // Its parts are ours.
        self.set_parts(&mut []);
        self.0.write::<usize>(Self::PARTS, 0);
        // SAFETY: the destructor.
        unsafe { self.call(0x1_420f_16d0) };
    }
}

/// Gives the game these colors, which tells everything that has one.
fn set_colors(colors: &GameColors) {
    let all: [Color; 8] = [
        colors.hud,
        colors.chosen,
        colors.power_armor,
        colors.warning,
        colors.other_warning,
        colors.chosen_background,
        colors.power_armor_background,
        colors.hud_background,
    ];
    // SAFETY: the signature of `SetGameColors`.
    unsafe { original::<unsafe extern "win64" fn(*const [Color; 8])>(0x1_420f_1f40)(&all) };
}

fn number_of(tint: Tint) -> u32 {
    match tint {
        Tint::White => 1,
        Tint::Hud => 2,
        Tint::Chosen => 3,
        Tint::PowerArmor => 4,
        Tint::Warning => 5,
        Tint::OtherWarning => 6,
        Tint::Own(_) => 7,
    }
}

/// Something that the game does with a thing in a movie.
#[derive(Clone, Debug)]
enum Change {
    X(f32),
    Y(f32),
    Rotation(f32),
    Width(f32),
    Height(f32),
    Alpha(f32),
    AlphaBy(f32),
    Visible(bool),
    ScaleToHeight(f32),
    Align(Line, f32),
    Text(String),
    Html(String),
    Play(u32),
    Stop(u32),
    PlayFromLabel(String),
    StopAtLabel(String),
    Paint(Tint, f32),
    Warn(bool),
    PaintBytes([u8; 3], f32),
    Recolor(GameColors),
    /// It gets a color after the movie gave it filters and brighter colors.
    PaintOver(Tint),
}

impl Change {
    fn by_game(&self, movie: &mut Running, object: &Object) {
        type WithNumber = unsafe extern "win64" fn(*mut c_void, u32);
        type WithText = unsafe extern "win64" fn(*mut c_void, *const c_char);

        let mut target = Target::new(movie, object);
        let address = target.0.address();
        let text = |text: &str| CString::new(text).unwrap();
        // SAFETY: the signatures of `BSGFxDisplayObject`, `BSGFxDisplayObjectScopedUpdate` and `BSGFxShaderFXTarget`.
        unsafe {
            match self {
                Self::X(x) => target.set(0x1_4210_ddb0, *x),
                Self::Y(y) => target.set(0x1_4210_ddf0, *y),
                Self::Rotation(degrees) => target.set(0x1_4210_de30, *degrees),
                Self::Width(percent) => target.set(0x1_4210_de70, *percent),
                Self::Height(percent) => target.set(0x1_4210_deb0, *percent),
                Self::Alpha(alpha) => target.set(0x1_4210_def0, *alpha),
                Self::AlphaBy(by) => target.set(0x1_4210_e3b0, *by),
                Self::Visible(is_visible) => target.update(|update| {
                    original::<unsafe extern "win64" fn(*mut c_void, bool)>(0x1_4210_dfb0)(update, *is_visible);
                }),
                Self::ScaleToHeight(height) => target.set(0x1_4210_e1a0, *height),
                Self::Align(line, y) => target.update(|update| {
                    let line = match line {
                        Line::Bottom => 0,
                        Line::Middle => 1,
                        Line::Top => 2,
                    };
                    original::<unsafe extern "win64" fn(*mut c_void, u32, f32)>(0x1_4210_e230)(update, line, *y);
                }),
                Self::Text(shown) => original::<WithText>(0x1_4210_d680)(address, text(shown).as_ptr()),
                Self::Html(shown) => original::<WithText>(0x1_4210_d730)(address, text(shown).as_ptr()),
                Self::Play(frame) => original::<WithNumber>(0x1_4210_d640)(address, *frame),
                Self::Stop(frame) => original::<WithNumber>(0x1_4210_d660)(address, *frame),
                Self::PlayFromLabel(label) => original::<WithText>(0x1_4210_d600)(address, text(label).as_ptr()),
                Self::Warn(is_warning) => {
                    original::<unsafe extern "win64" fn(*mut c_void, bool)>(0x1_420f_1d40)(address, *is_warning);
                }
                Self::StopAtLabel(label) => original::<WithText>(0x1_4210_d620)(address, text(label).as_ptr()),
                Self::Paint(Tint::Own(color), brightness) => {
                    type Paint = unsafe extern "win64" fn(*mut c_void, *const Color, f32);
                    original::<Paint>(0x1_420f_1de0)(address, color, *brightness);
                }
                Self::Paint(tint, brightness) => {
                    type Paint = unsafe extern "win64" fn(*mut c_void, u32, f32);
                    original::<Paint>(0x1_420f_1d90)(address, number_of(*tint), *brightness);
                }
                Self::PaintBytes([red, green, blue], brightness) => {
                    type Paint = unsafe extern "win64" fn(*mut c_void, u8, u8, u8, f32);
                    original::<Paint>(0x1_420f_1e00)(address, *red, *green, *blue, *brightness);
                }
                Self::Recolor(colors) => {
                    original::<unsafe extern "win64" fn(*mut c_void, u32, f32)>(0x1_420f_1d90)(address, 3, 0.5);
                    set_colors(colors);
                }
                Self::PaintOver(tint) => {
                    decorate(movie, object);
                    Self::Paint(*tint, 1.0).by_game(movie, object);
                }
            }
        }
    }

    fn by_us(&self, movie: &mut Running, object: &Object, colors: &mut GameColors) {
        let clip = Clip::new(movie, object.clone());
        match self {
            Self::X(x) => clip.place(movie, |placement| placement.x = *x),
            Self::Y(y) => clip.place(movie, |placement| placement.y = *y),
            Self::Rotation(degrees) => clip.place(movie, |placement| placement.rotation = *degrees),
            Self::Width(percent) => clip.place(movie, |placement| placement.scale[0] = *percent),
            Self::Height(percent) => clip.place(movie, |placement| placement.scale[1] = *percent),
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
            Self::Play(frame) => clip.play_from(movie, *frame, &mut Nobody),
            Self::Stop(frame) => clip.stop_at(movie, *frame, &mut Nobody),
            Self::PlayFromLabel(label) => clip.play_from(movie, &**label, &mut Nobody),
            Self::Warn(is_warning) => {
                let tint = if *is_warning { Tint::Warning } else { Tint::Hud };
                Colored::new(movie, clip, colors).paint(movie, tint, 1.0, colors);
            }
            Self::StopAtLabel(label) => clip.stop_at(movie, &**label, &mut Nobody),
            Self::Paint(tint, brightness) => Colored::new(movie, clip, colors).paint(movie, *tint, *brightness, colors),
            Self::PaintBytes(bytes, brightness) => {
                let tint = Tint::Own(color::from_bytes(*bytes));
                Colored::new(movie, clip, colors).paint(movie, tint, *brightness, colors);
            }
            Self::Recolor(new) => {
                let mut colored = Colored::new(movie, clip, colors);
                colored.paint(movie, Tint::Chosen, 0.5, colors);
                *colors = *new;
                colored.recolor(movie, colors);
            }
            Self::PaintOver(tint) => {
                decorate(movie, object);
                Self::Paint(*tint, 1.0).by_us(movie, object, colors);
            }
        }
    }
}

/// Lets something glow, and makes all of its colors brighter, as movies can do and the game takes away.
fn decorate(movie: &mut Running, object: &Object) {
    let glow = movie.construct("flash.filters.GlowFilter", &[]);
    let filters = movie.create_array(&[glow]);
    movie.set_member(object, "filters", filters);
    let offsets = [1.0, 1.0, 1.0, 1.0, 10.0, 20.0, 30.0, 40.0].map(Value::Number);
    let brighter = movie.construct("flash.geom.ColorTransform", &offsets);
    if let Value::Object(transform) = movie.member(object, "transform") {
        movie.set_member(&transform, "colorTransform", brighter);
    }
}

/// Numbers of ordinary size, and those at which something changes.
fn percent() -> impl Strategy<Value = f32> {
    prop_oneof![
        -50.0..200.0_f32,
        prop::sample::select(vec![0.0, 100.0, 0.00005, 99.99995, 0.0002, -0.00005, 100.00005, 50.0]),
    ]
}

fn place() -> impl Strategy<Value = f32> {
    prop_oneof![-2000.0..2000.0_f32, prop::sample::select(vec![0.0, 0.05, -0.05, 12.34, 0.00005])]
}

fn any_color() -> impl Strategy<Value = Color> {
    prop::array::uniform3(0.0..=1.0_f32)
}

fn any_colors() -> impl Strategy<Value = GameColors> {
    prop::array::uniform8(any_color()).prop_map(
        |[
            hud,
            chosen,
            power_armor,
            warning,
            other_warning,
            hud_background,
            chosen_background,
            power_armor_background,
        ]| {
            GameColors {
                hud,
                chosen,
                power_armor,
                warning,
                other_warning,
                hud_background,
                chosen_background,
                power_armor_background,
            }
        },
    )
}

fn any_tint() -> impl Strategy<Value = Tint> {
    let known = vec![Tint::White, Tint::Hud, Tint::Chosen, Tint::PowerArmor, Tint::Warning, Tint::OtherWarning];
    prop_oneof![prop::sample::select(known), any_color().prop_map(Tint::Own)]
}

fn any_change() -> impl Strategy<Value = Change> {
    let text = || prop::sample::select(vec!["", "Hello", "<b>Bold</b> text", "$CANCEL", "Ünïcode Ж", "two\nlines"]);
    let line = prop::sample::select(vec![Line::Bottom, Line::Middle, Line::Top]);
    let label = prop::sample::select(vec!["rollOn", "fadeIn", "FLASHING", "Pulse", "Start", "nowhere", "3", "3x", ""]);
    prop_oneof![
        place().prop_map(Change::X),
        place().prop_map(Change::Y),
        prop_oneof![-720.0..720.0_f32, prop::sample::select(vec![180.0, -180.0, 540.0, 360.0])]
            .prop_map(Change::Rotation),
        percent().prop_map(Change::Width),
        percent().prop_map(Change::Height),
        percent().prop_map(Change::Alpha),
        (-150.0..150.0_f32).prop_map(Change::AlphaBy),
        any::<bool>().prop_map(Change::Visible),
        (1.0..500.0_f32).prop_map(Change::ScaleToHeight),
        (line, place()).prop_map(|(line, y)| Change::Align(line, y)),
        text().prop_map(|text| Change::Text(text.to_owned())),
        text().prop_map(|text| Change::Html(text.to_owned())),
        (1..40_u32).prop_map(Change::Play),
        (1..40_u32).prop_map(Change::Stop),
        label.clone().prop_map(|label| Change::PlayFromLabel(label.to_owned())),
        label.prop_map(|label| Change::StopAtLabel(label.to_owned())),
        any::<bool>().prop_map(Change::Warn),
        (any_tint(), 0.0..2.0_f32).prop_map(|(tint, brightness)| Change::Paint(tint, brightness)),
        (any::<[u8; 3]>(), 0.0..2.0_f32).prop_map(|(bytes, brightness)| Change::PaintBytes(bytes, brightness)),
        any_colors().prop_map(Change::Recolor),
        any_tint().prop_map(Change::PaintOver),
    ]
}

/// The game calculates some places by another way than scripts, and comes out a 20th of a pixel beside ours: for text,
/// which has a margin, and for what it aligns by its edges. Nobody sees that, so ours takes it over from theirs, for all
/// that follows to be the same.
fn take_rounding(ours: &mut Running, our_thing: &Object, theirs: &mut Running, their_thing: &Object, is_aligned: bool) {
    const TWIP: f32 = 0.0501;

    if ours.member(our_thing, "text") != Value::Undefined || is_aligned {
        take_over(["x", "y"], ours, our_thing, theirs, their_thing, |_| TWIP);
    }
}

/// Lets ours have numbers of theirs, if they are not further apart than this.
fn take_over(
    names: [&str; 2],
    ours: &mut Running,
    our_thing: &Object,
    theirs: &mut Running,
    their_thing: &Object,
    tolerance: impl Fn(f32) -> f32,
) {
    for name in names {
        let (our_number, their_number) = (ours.member(our_thing, name), theirs.member(their_thing, name));
        let distance = (our_number.number() - their_number.number()).abs();
        if our_number != their_number && distance < tolerance(their_number.number().abs()) {
            ours.set_member(our_thing, name, their_number);
        }
    }
}

fn cases(cases: u32) -> ProptestConfig {
    ProptestConfig { cases, failure_persistence: None, ..ProptestConfig::default() }
}

/// Runs a test that changes what is outside of it, with so many random values.
fn check<S: Strategy>(count: u32, values: &S, test: impl FnMut(S::Value) -> Result<(), TestCaseError>) {
    let test = RefCell::new(test);
    let result = TestRunner::new(cases(count)).run(values, |value| (test.borrow_mut())(value));
    result.unwrap_or_else(|failure| panic!("{failure}"));
}

proptest! {
    #![proptest_config(cases(60))]

    #[test]
    #[ignore = "needs the game's executable and files"]
    fn things_change_as_in_the_game(
        colors in any_colors(),
        changes in prop::collection::vec((any::<prop::sample::Index>(), any_change()), 1..40),
    ) {
        with_scaleform(|| {
            let mut ours = open(HUD);
            let mut theirs = open(HUD);
            let (our_things, their_things) = (all_shown(&mut ours), all_shown(&mut theirs));
            prop_assert!(our_things.len() > 200);
            prop_assert_eq!(our_things.len(), their_things.len());
            set_colors(&colors);
            let mut colors = colors;
            for (index, change) in &changes {
                let (our_thing, their_thing) = (index.get(&our_things), index.get(&their_things));
                // Turned text has its margin elsewhere, two pixels from ours, when the game places it then.
                let is_text = ours.member(our_thing, "text") != Value::Undefined;
                if matches!(change, Change::Rotation(_)) && is_text {
                    continue;
                }
                // The game reads what is not there if the movie took the thing out in the meantime.
                let is_in_something = theirs.member(their_thing, "parent").object().is_some();
                if matches!(change, Change::Align(..)) && !is_in_something {
                    continue;
                }
                let has_same_height = ours.member(our_thing, "height") == theirs.member(their_thing, "height");
                change.by_us(&mut ours, our_thing, &mut colors);
                change.by_game(&mut theirs, their_thing);
                let is_aligned = matches!(change, Change::Align(..));
                take_rounding(&mut ours, our_thing, &mut theirs, their_thing, is_aligned);
                if matches!(change, Change::ScaleToHeight(_)) && !has_same_height {
                    // Text in it is a 20th of a pixel beside ours.
                    take_over(["scaleX", "scaleY"], &mut ours, our_thing, &mut theirs, their_thing, |scale| scale * 0.01);
                }
                let different = differences(&read(&mut ours, our_thing), &read(&mut theirs, their_thing));
                prop_assert!(different.is_empty(), "after {change:?}: {different:?}");
            }
            let different = differences(&read_all(&mut ours), &read_all(&mut theirs));
            prop_assert!(different.is_empty(), "in the end: {different:?}");
            Ok(())
        })?;
    }
}

/// Something that the game colors, and which of those before it has it as a part.
#[derive(Clone, Debug)]
struct Node {
    thing: prop::sample::Index,
    parent: Option<prop::sample::Index>,
    tint: Option<(Tint, f32)>,
    backdrop: Option<(Backdrop, f32)>,
    /// Whether the backdrop is switched off again.
    is_shaded: bool,
    has_gradient: bool,
    shadow_has_alpha: bool,
}

fn any_node() -> impl Strategy<Value = Node> {
    let known = prop::sample::select(vec![Backdrop::Hud, Backdrop::Chosen, Backdrop::PowerArmor]);
    let backdrop = prop_oneof![known, any_color().prop_map(Backdrop::Own)];
    (
        any::<prop::sample::Index>(),
        prop::option::weighted(0.8, any::<prop::sample::Index>()),
        prop::option::weighted(0.4, (any_tint(), 0.0..2.0_f32)),
        prop::option::weighted(0.4, (backdrop, 0.0..1.5_f32)),
        any::<[bool; 3]>(),
    )
        .prop_map(|(thing, parent, tint, backdrop, [is_shaded, has_gradient, shadow_has_alpha])| Node {
            thing,
            parent,
            tint,
            backdrop,
            is_shaded,
            has_gradient,
            shadow_has_alpha,
        })
}

impl Node {
    fn by_game(&self, movie: &mut Running, object: &Object) -> Target {
        type WithBool = unsafe extern "win64" fn(*mut c_void, bool);

        let mut target = Target::new(movie, object);
        let address = target.0.address();
        // SAFETY: the signatures of `BSGFxShaderFXTarget`.
        unsafe {
            match self.tint {
                Some((Tint::Own(color), brightness)) => {
                    original::<unsafe extern "win64" fn(*mut c_void, *const Color, f32)>(0x1_420f_1de0)(
                        address, &color, brightness,
                    );
                }
                Some((tint, brightness)) => {
                    original::<unsafe extern "win64" fn(*mut c_void, u32, f32)>(0x1_420f_1d90)(
                        address,
                        number_of(tint),
                        brightness,
                    );
                }
                None => {}
            }
            let number = match self.backdrop {
                Some((Backdrop::Own(color), share)) => {
                    original::<unsafe extern "win64" fn(*mut c_void, *const Color, f32)>(0x1_420f_1c90)(
                        address, &color, share,
                    );
                    None
                }
                Some((Backdrop::Hud, share)) => Some((1, share)),
                Some((Backdrop::Chosen, share)) => Some((2, share)),
                Some((Backdrop::PowerArmor, share)) => Some((3, share)),
                None => None,
            };
            if let Some((number, share)) = number {
                original::<unsafe extern "win64" fn(*mut c_void, u32, f32)>(0x1_420f_1c20)(address, number, share);
            }
            if self.backdrop.is_some() {
                original::<WithBool>(0x1_420f_1d10)(address, self.is_shaded);
            }
            if self.has_gradient {
                target.call(0x1_420f_1cf0);
            }
            original::<WithBool>(0x1_420f_1e70)(address, self.shadow_has_alpha);
        }
        target
    }

    fn by_us(&self, movie: &mut Running, object: &Object, colors: &GameColors) -> Colored {
        let clip = Clip::new(movie, object.clone());
        let mut colored = Colored::new(movie, clip, colors);
        if let Some((tint, brightness)) = self.tint {
            colored.paint(movie, tint, brightness, colors);
        }
        if let Some((backdrop, share)) = self.backdrop {
            colored.shade(backdrop, share, colors);
            colored.set_shaded(self.is_shaded);
        }
        colored.has_gradient = self.has_gradient;
        colored.shadow_has_alpha = self.shadow_has_alpha;
        colored
    }
}

/// Puts each node into the one that has it.
fn tree_of(nodes: &[Node], mut all: Vec<Option<Colored>>) -> Colored {
    for index in (1..all.len()).rev() {
        let part = all[index].take().unwrap();
        let parent = nodes[index].parent.map_or(0, |parent| parent.index(index));
        all[parent].as_mut().unwrap().parts.insert(0, part);
    }
    all[0].take().unwrap()
}

/// An area of ours in the form of the game. Of the colors that are not used, the game has what was there before.
fn info_of(area: &Area) -> Info {
    let order = |Rect { left, top, right, bottom }| [left, right, top, bottom];
    let [red, green, blue] = area.paint.map_or([0.0; 3], |paint| paint.color);
    let [back_red, back_green, back_blue] = area.shade.map_or([0.0; 3], |shade| shade.color);
    let flags = [area.shade.is_some(), area.paint.is_some(), area.has_gradient, area.shadow_has_alpha];
    let flags = flags.iter().enumerate().map(|(bit, is_set)| u32::from(*is_set) << bit).sum();
    Info {
        place: order(area.place),
        part: area.shade.map_or([0.0; 4], |shade| order(shade.part)),
        backdrop: [back_red, back_green, back_blue, 0.0],
        color: [red, green, blue, 0.0],
        brightness: area.paint.map_or(1.0, |paint| paint.brightness),
        flags,
        unused: [0; 2],
    }
}

/// Compares areas: places within a thousandth of a pixel, all else exactly.
fn compare_areas(ours: &[Area], theirs: &[Info], alpha_of: impl Fn(&Info) -> f32) -> Result<(), TestCaseError> {
    /// A thousandth of a pixel of 1280.
    const TOLERANCE: f32 = 1e-6;
    /// What scripts see of the transparency has been multiplied and divided by 100.
    const ALPHA_TOLERANCE: f32 = 2e-7;
    const HAS_SHADE: u32 = 1;

    prop_assert_eq!(ours.len(), theirs.len());
    for (area, theirs) in ours.iter().zip(theirs) {
        prop_assert!(
            (area.alpha - alpha_of(theirs)).abs() <= ALPHA_TOLERANCE,
            "{} and {}",
            area.alpha,
            alpha_of(theirs)
        );
        let (mut ours, mut theirs) = (info_of(area), *theirs);
        for (ours, theirs) in ours.place.iter().zip(theirs.place) {
            prop_assert!((ours - theirs).abs() <= TOLERANCE * theirs.abs().max(1.0), "{} and {}", ours, theirs);
        }
        ours.place = theirs.place;
        // The transparency was compared, and is in only one of them.
        theirs.backdrop[3] = 0.0;
        theirs.color[3] = 0.0;
        theirs.unused = [0; 2];
        if theirs.flags & HAS_SHADE == 0 {
            (theirs.part, theirs.backdrop) = (ours.part, ours.backdrop);
        }
        prop_assert_eq!(ours, theirs);
    }
    Ok(())
}

proptest! {
    #![proptest_config(cases(60))]

    #[test]
    #[ignore = "needs the game's executable and files"]
    fn the_same_areas_are_colored(
        colors in prop::array::uniform2(any_colors()),
        nodes in prop::collection::vec(any_node(), 1..12),
        changes in prop::collection::vec((any::<prop::sample::Index>(), percent(), percent(), prop::bool::weighted(0.8)), 0..6),
        fading in prop::collection::vec(0.1..=1.0_f32, 0..4),
        // With bars above and below, and as large as the movie or not.
        size in prop::sample::select(vec![[1280, 720], [1920, 1080], [1280, 1024], [2560, 1080]]),
        letterbox in prop::option::of(Just(0.5_f32)),
    ) {
        with_scaleform(|| {
            let mut ours = open(HUD);
            let mut theirs = open(HUD);
            let screen = Screen { size, drawn: [1.0; 2], letterbox };
            let view = screen.view(&SafeZone::default());
            for movie in [&mut ours, &mut theirs] {
                movie.set_view(&view);
                movie.set_fit(Fit::ShowAll);
            }
            set_colors(&colors[0]);
            // Without the root, as the game cannot say where that is: it leaves out what it had to calculate with.
            let our_things = all_shown(&mut ours).split_off(1);
            let their_things = all_shown(&mut theirs).split_off(1);
            for (index, x, alpha, is_visible) in &changes {
                for change in [Change::X(*x), Change::Alpha(*alpha), Change::Visible(*is_visible)] {
                    change.by_us(&mut ours, index.get(&our_things), &mut GameColors::default());
                    change.by_game(&mut theirs, index.get(&their_things));
                }
                take_rounding(&mut ours, index.get(&our_things), &mut theirs, index.get(&their_things), false);
            }
            // What things are in is transparent as well.
            for (node, alpha) in nodes.iter().zip(&fading) {
                for (movie, things) in [(&mut ours, &our_things), (&mut theirs, &their_things)] {
                    if let Value::Object(parent) = movie.member(node.thing.get(things), "parent") {
                        movie.set_member(&parent, "alpha", (*alpha).into());
                    }
                }
            }

            let our_nodes = nodes.iter().map(|node| Some(node.by_us(&mut ours, node.thing.get(&our_things), &colors[0])));
            let mut our_tree = tree_of(&nodes, our_nodes.collect());
            let mut their_nodes: Vec<_> =
                nodes.iter().map(|node| node.by_game(&mut theirs, node.thing.get(&their_things))).collect();
            let mut their_parts = vec![Vec::new(); nodes.len()];
            for index in 1..nodes.len() {
                let parent = nodes[index].parent.map_or(0, |parent| parent.index(index));
                let address = their_nodes[index].0.address();
                their_parts[parent].push(address);
            }
            for (node, parts) in their_nodes.iter_mut().zip(&mut their_parts) {
                node.set_parts(parts);
            }

            for new in &colors {
                set_colors(new);
                our_tree.recolor(&mut ours, new);
                let frame = Frame { visible: ours.visible_frame(), view };
                let [their_colors, their_backdrops] = their_nodes[0].areas();
                let our_colors = our_tree.colored_areas(&mut ours, &frame);
                compare_areas(&our_colors, &their_colors, |info| info.color[3])?;
                let our_backdrops = our_tree.shaded_areas(&mut ours, &frame);
                compare_areas(&our_backdrops, &their_backdrops, |info| info.backdrop[3])?;
            }
            Ok::<_, TestCaseError>(())
        })?;
    }
}

/// Numbers of all kinds, with those that do not fit into 32 bits.
fn any_number() -> impl Strategy<Value = Value> {
    let edges = vec![0.0, -0.5, -1.0, 1e10, -1e10, 2_147_483_647.5, -2_147_483_648.5, 4_294_967_295.0, 1e300, f64::NAN];
    prop_oneof![
        any::<i32>().prop_map(Value::Integer),
        any::<u32>().prop_map(Value::Unsigned),
        any::<f64>().prop_map(Value::Number),
        (-1000.0..1000.0_f64).prop_map(Value::Number),
        prop::sample::select(edges).prop_map(Value::Number),
    ]
}

#[test]
#[ignore = "needs the game's executable and files"]
fn values_of_objects_are_read_the_same() {
    with_scaleform(|| {
        let mut movie = open(HUD);
        let object = movie.create_object(None).object().unwrap().clone();
        let raw = movie.raw(&object.clone().into());
        let name = c"value".as_ptr();
        check(2_000, &any_number(), |number| {
            movie.set_member(&object, "value", number.clone());
            let ours = movie.member(&object, "value");
            // SAFETY: the signatures of `BSGFxObject::GetMemberFloat`, `GetMemberInt` and `GetMemberUInt`. Their object
            // begins with a value.
            unsafe {
                let float: unsafe extern "win64" fn(*const Raw, *const c_char) -> f32 = original(0x1_420f_1020);
                let integer: unsafe extern "win64" fn(*const Raw, *const c_char) -> i32 = original(0x1_420f_0f10);
                let unsigned: unsafe extern "win64" fn(*const Raw, *const c_char) -> u32 = original(0x1_420f_0f90);
                prop_assert_eq!(ours.number().to_bits(), float(&raw, name).to_bits());
                prop_assert_eq!(ours.integer(), integer(&raw, name));
                prop_assert_eq!(ours.unsigned(), unsigned(&raw, name));
            }
            Ok(())
        });
        for (value, is_true) in [(true.into(), true), (false.into(), false), (1.into(), true), (0.into(), false)] {
            movie.set_member(&object, "value", value);
            // SAFETY: the signature of `BSGFxObject::GetMemberBool`.
            let theirs = unsafe {
                original::<unsafe extern "win64" fn(*const Raw, *const c_char) -> bool>(0x1_420f_0ea0)(&raw, name)
            };
            assert_eq!((movie.member(&object, "value").is_true(), theirs), (is_true, is_true));
        }
        for text in ["", "Text", "Ünïcode Ж"] {
            movie.set_member(&object, "value", text.into());
            // SAFETY: the signature of `BSGFxObject::GetMemberString`. The object keeps the text.
            let theirs = unsafe {
                let text = original::<unsafe extern "win64" fn(*const Raw, *const c_char) -> *const c_char>(
                    0x1_420f_0e30,
                )(&raw, name);
                CStr::from_ptr(text).to_str().unwrap().to_owned()
            };
            assert_eq!((&*movie.member(&object, "value").text(), &*theirs), (text, text));
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn values_of_objects_are_set_the_same() {
    type Set<T> = unsafe extern "win64" fn(*const Raw, *const c_char, T);

    with_scaleform(|| {
        let mut movie = open(HUD);
        let object = movie.create_object(None).object().unwrap().clone();
        let raw = movie.raw(&object.clone().into());
        // SAFETY: the signatures of `SetMemberBool`, `SetMemberInt`, `SetMemberUInt`, `SetMemberFloat` and
        // `SetMemberString` of `BSGFxObject`.
        unsafe {
            original::<Set<bool>>(0x1_420f_1130)(&raw, c"bool".as_ptr(), true);
            original::<Set<i32>>(0x1_420f_11a0)(&raw, c"integer".as_ptr(), -7);
            original::<Set<u32>>(0x1_420f_1210)(&raw, c"unsigned".as_ptr(), u32::MAX);
            original::<Set<f32>>(0x1_420f_1280)(&raw, c"number".as_ptr(), 0.1);
            original::<Set<*const c_char>>(0x1_420f_10c0)(&raw, c"text".as_ptr(), c"Name".as_ptr());
        }
        let ours = [
            ("bool", true.into()),
            ("integer", (-7).into()),
            ("unsigned", u32::MAX.into()),
            ("number", 0.1_f32.into()),
        ];
        for (name, value) in ours.into_iter().chain([("text", "Name".into())]) {
            let theirs = movie.member(&object, name);
            movie.set_member(&object, name, value);
            assert_eq!(movie.member(&object, name), theirs, "{name}");
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn text_from_bytes_is_shown_the_same() {
    type Make = unsafe extern "win64" fn(*const Raw, *mut Raw, *const c_char) -> *mut Raw;

    /// The game takes more for UTF-8 than there is: halves of letters beyond 16 bits, letters that do not exist, and some
    /// with five or six bytes. Nothing could show them.
    fn is_strange(bytes: &[u8]) -> bool {
        bytes.iter().any(|byte| *byte >= 0xf4) || bytes.contains(&0xed)
    }

    with_scaleform(|| {
        let mut movie = open(HUD);
        let object = movie.variable("root1");
        let raw = movie.raw(&object);
        let piece = prop_oneof![
            any::<char>().prop_map(|letter| letter.to_string().into_bytes()),
            prop::sample::select(vec!["a", "é", "Ж", "€", "😀", "\u{fffd}"]).prop_map(|text| text.as_bytes().to_vec()),
            (1..=255_u8).prop_map(|byte| vec![byte]),
        ];
        let text = prop::collection::vec(piece, 0..5).prop_map(|pieces| pieces.concat());
        check(3_000, &text, |mut bytes| {
            bytes.retain(|byte| *byte != 0);
            prop_assume!(!is_strange(&bytes));
            let text = CString::new(bytes.clone()).unwrap();
            let mut made = Raw::NOTHING;
            // SAFETY: the signature of `BSGFxObject::CreateManagedString`.
            unsafe { original::<Make>(0x1_420f_08d0)(&raw, &mut made, text.as_ptr()) };
            prop_assert_eq!(&*f4_ui::movie::decode(&bytes), &*movie.own(made).text());
            Ok(())
        });
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn paths_lead_to_the_same_things() {
    type Find = unsafe extern "win64" fn(*mut Raw, *const Raw, *const c_char) -> *mut Raw;

    with_scaleform(|| {
        let mut movie = open(HUD);
        let root = movie.variable("root1").object().unwrap().clone();
        let raw = movie.raw(&root.clone().into());
        for path in [
            "RightMeters_mc",
            "RightMeters_mc.ActionPointMeter_mc",
            "RightMeters_mc.ActionPointMeter_mc.x",
            "RightMeters_mc..ActionPointMeter_mc.",
            "RightMeters_mc.Missing",
            "RightMeters_mc.ActionPointMeter_mc.Missing",
            "SafeRect_mc.Missing",
            "stage.Missing",
            "Missing",
            "",
        ] {
            let text = CString::new(path).unwrap();
            let mut found = Raw::NOTHING;
            // SAFETY: the signature of `BSGFxObject::AcquireFlashObjectByMemberName`.
            unsafe { original::<Find>(0x1_420f_13b0)(&mut found, &raw, text.as_ptr()) };
            let theirs = movie.own(found);
            assert_eq!(objects::find(&mut movie, &root, path), theirs, "{path}");
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn lists_are_filled_and_emptied_the_same() {
    with_scaleform(|| {
        let mut movie = open(HUD);
        for class in ["Array", "Vector.<Object>", "Vector.<int>"] {
            let lists = [(); 2].map(|()| movie.create_object(Some(class)).object().unwrap().clone());
            let raw = movie.raw(&lists[1].clone().into());
            let item = movie.raw(&7.into());
            for _ in 0..3 {
                objects::push(&mut movie, &lists[0], 7.into());
                // SAFETY: the signature of `BSGFxObject::PushBack`.
                unsafe { original::<unsafe extern "win64" fn(*const Raw, *const Raw)>(0x1_420f_0d00)(&raw, &item) };
            }
            let [ours, theirs] = lists.each_ref().map(|list| objects::items(&mut movie, list));
            assert_eq!(ours, theirs, "{class}");
            let mut last = Raw::NOTHING;
            // SAFETY: the signatures of `BSGFxObject::GetArraySize` and `GetElement`.
            unsafe {
                let count = original::<unsafe extern "win64" fn(*const Raw) -> u32>(0x1_420f_0bd0)(&raw);
                assert_eq!((ours.len(), count), (3, 3), "{class}");
                original::<unsafe extern "win64" fn(*const Raw, *mut Raw, u32) -> *mut Raw>(0x1_420f_1300)(
                    &raw, &mut last, 2,
                );
            }
            assert_eq!(movie.own(last), ours[2], "{class}");

            objects::clear(&mut movie, &lists[0]);
            // SAFETY: the signature of `BSGFxObject::ClearElements`.
            unsafe { original::<unsafe extern "win64" fn(*const Raw)>(0x1_420f_0c80)(&raw) };
            for list in &lists {
                assert!(objects::items(&mut movie, list).is_empty(), "{class}");
            }
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn new_things_are_put_in_and_taken_out_the_same() {
    with_scaleform(|| {
        for class in ["QuestMarker", "DoorMarker"] {
            let (mut ours, mut theirs) = (open(HUD), open(HUD));
            let parent = Clip::at(&mut ours, "root1.RightMeters_mc").unwrap();
            let child = parent.attach(&mut ours, class, "New_mc", &mut Nobody).expect("the movie has the class");

            let object = theirs.variable("root1.RightMeters_mc").object().unwrap().clone();
            let mut their_parent = Target::new(&mut theirs, &object);
            let (mut init, mut their_child) = (Block::<0x140>::zeroed(), Block::<0x60>::zeroed());
            let name = CString::new(class).unwrap();
            // SAFETY: the signatures of `DisplayObjectInit`, which has the name of the thing here, and of the constructor of
            // `BSGFxDisplayObject` that takes it.
            unsafe {
                original::<unsafe extern "win64" fn(*mut c_void, *const c_char)>(0x1_4210_d040)(
                    init.address(),
                    name.as_ptr(),
                );
                original::<unsafe extern "win64" fn(*mut usize, *const c_char)>(0x1_41b4_2740)(
                    init.address().byte_add(0xe8).cast(),
                    c"New_mc".as_ptr(),
                );
                original::<unsafe extern "win64" fn(*mut c_void, *mut c_void, *mut c_void)>(0x1_4210_d340)(
                    their_child.address(),
                    their_parent.0.address(),
                    init.address(),
                );
            }
            let (our_things, their_things) = (all_shown(&mut ours), all_shown(&mut theirs));
            assert_eq!(our_things.len(), their_things.len());
            assert_eq!(differences(&read_all(&mut ours), &read_all(&mut theirs)), [], "{class}");
            let shown = Clip::at(&mut ours, "root1.RightMeters_mc.New_mc");
            assert_eq!(shown.as_ref().map(Clip::object), Some(child.object()), "{class}");

            parent.detach(&mut ours, &child, &mut Nobody);
            // SAFETY: the signature of the destructor of `BSGFxDisplayObject`, which takes it out.
            unsafe { original::<unsafe extern "win64" fn(*mut c_void)>(0x1_4210_d590)(their_child.address()) };
            assert!(all_shown(&mut ours).len() < our_things.len());
            assert_eq!(all_shown(&mut ours).len(), all_shown(&mut theirs).len());
        }
    });
}

/// What the game asked for when it looked for a movie, and which of it is there.
static WANTED: Mutex<(Vec<String>, Option<String>)> = Mutex::new((Vec::new(), None));

/// Stands for `BSScaleformFileOpener::ExistsIn`.
///
/// # Safety
///
/// Only for the game, which gives a path that ends with a zero byte.
unsafe extern "win64" fn exists(path: *const c_char) -> bool {
    // SAFETY: the game vouches for the path.
    let path = unsafe { CStr::from_ptr(path) }.to_str().unwrap().to_owned();
    let mut wanted = WANTED.lock().unwrap();
    let is_there = wanted.1.as_ref() == Some(&path);
    wanted.0.push(path);
    is_there
}

extern "win64" fn nothing() {}

/// `BSScaleformFileOpener::ExistsIn`
const EXISTS: usize = 0x1_4211_4c40;
/// `IMenu::RefreshPlatform`, which asks the devices for input. There are none here.
const REFRESH_PLATFORM: usize = 0x1_4210_ef40;

/// A screen that the game has for as long as this exists.
struct GameScreen {
    size: [u32; 2],
    has_bars: bool,
    edges: [f32; 2],
}

impl GameScreen {
    /// Width and height of the back buffer.
    const SIZE: *mut [u32; 2] = 0x1_4654_1f68 as *mut _;
    /// Whether there are black bars.
    const HAS_BARS: *mut bool = 0x1_4654_1f91 as *mut _;
    /// The upper and the lower edge between them.
    const EDGES: *mut [f32; 2] = 0x1_438c_5100 as *mut _;

    /// The game must be loaded, and no other thread run it.
    fn new(screen: &Screen) -> Self {
        // SAFETY: these are variables of the game, which nobody else uses now.
        unsafe {
            Self {
                size: Self::SIZE.replace(screen.size),
                has_bars: Self::HAS_BARS.replace(screen.letterbox.is_some()),
                edges: Self::EDGES.replace([screen.letterbox.unwrap_or(1.0), 0.0]),
            }
        }
    }
}

impl Drop for GameScreen {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        unsafe {
            Self::SIZE.write(self.size);
            Self::HAS_BARS.write(self.has_bars);
            Self::EDGES.write(self.edges);
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn movies_are_on_the_same_part_of_the_screen() {
    let screen = (
        prop_oneof![
            prop::array::uniform2(200..5000_u32),
            prop::sample::select(vec![[1024, 768], [1280, 800], [1680, 1050], [1920, 1080], [640, 481]]),
        ],
        prop_oneof![Just([1.0; 2]), prop::array::uniform2(0.25..=1.0_f32)],
        prop::option::of(0.25..=1.0_f32),
    );
    let screen = screen.prop_map(|(size, drawn, letterbox)| Screen { size, drawn, letterbox });
    for seed in 0..4 {
        let mut game = game();
        let zone: SafeZone = game.settings(seed);
        game.with_scaleform(Files::open(&[INTERFACE]), |_| {
            let (mut ours, theirs) = (Running::open(HUD), Running::open(HUD));
            check(300, &screen, |screen| {
                let _screen = GameScreen::new(&screen);
                ours.set_view(&screen.view(&zone));
                // SAFETY: the signature of `InitMovieViewport`, which does not use its first argument.
                unsafe {
                    original::<unsafe extern "win64" fn(usize, *mut c_void, f32, f32)>(0x1_4211_1210)(
                        0,
                        theirs.address(),
                        screen.drawn[0],
                        screen.drawn[1],
                    );
                }
                prop_assert_eq!(ours.stage(), theirs.stage());
                Ok(())
            });
        });
        let _: SafeZone = game.settings(0);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn movies_are_opened_the_same() {
    type Load = unsafe extern "win64" fn(
        *mut c_void,
        *mut c_void,
        *mut *mut c_void,
        *const c_char,
        *const c_char,
        u32,
        f32,
    ) -> bool;

    let mut game = game();
    let _: SafeZone = game.settings(0);
    // SAFETY: the signatures of both functions.
    let _replaced = unsafe {
        Replaced::new(&mut game, [(EXISTS, exists as *const c_void), (REFRESH_PLATFORM, nothing as *const c_void)])
    };
    game.with_scaleform(Files::open(&[INTERFACE]), |_| {
        let screen = Screen { size: [1920, 1080], drawn: [1.0; 2], letterbox: None };
        let _screen = GameScreen::new(&screen);
        for (name, fit, number, alpha) in [
            ("HUDMenu", Fit::Stretch, 2, 0.0),
            ("LoadingMenu", Fit::ShowAll, 1, 0.5),
            ("Console", Fit::AsMade, 0, 1.0),
            ("Book", Fit::Fill, 3, 0.25),
        ] {
            let path = movie::screen::files(name)[0].clone();
            *WANTED.lock().unwrap() = (Vec::new(), Some(path.clone()));
            let mut menu = Block::<0x80>::zeroed();
            let text = CString::new(name).unwrap();
            // SAFETY: the signatures of `IMenu::IMenu` and `LoadMovie`. The start has set the address of the manager.
            let mut theirs = unsafe {
                original::<unsafe extern "win64" fn(*mut c_void)>(0x1_4210_ecf0)(menu.address());
                // The menu and we have the same pointer to the movie.
                let place = menu.address().byte_add(0x40).cast::<*mut c_void>();
                let manager = *(0x1_458d_e410 as *const *mut c_void);
                let is_loaded = original::<Load>(0x1_4211_0ad0)(
                    manager,
                    menu.address(),
                    place,
                    text.as_ptr(),
                    ptr::null(),
                    number,
                    alpha,
                );
                assert!(is_loaded, "{name}");
                Running::of_game(*place)
            };

            let mut ours = Running::open(&path);
            movie::screen::begin(&mut ours, fit, alpha, &mut Nobody);
            ours.set_view(&screen.view(&SafeZone::default()));
            assert_eq!(ours.stage(), theirs.stage(), "{name}");
            assert_eq!(differences(&read_all(&mut ours), &read_all(&mut theirs)), [], "{name}");
        }

        // Nothing is there.
        *WANTED.lock().unwrap() = (Vec::new(), None);
        let mut path = Block::<0x120>::zeroed();
        // SAFETY: the signature of `GetMovieFilename`, which does not use its first argument, with room for a path of 260
        // letters and its address.
        let is_found = unsafe {
            original::<unsafe extern "win64" fn(usize, *const c_char, *mut c_void) -> bool>(0x1_4211_10a0)(
                0,
                c"Name".as_ptr(),
                path.address(),
            )
        };
        assert!(!is_found);
        let mut theirs = WANTED.lock().unwrap().0.clone();
        // The one with a slash at the beginning is the same file as the next.
        theirs.retain(|path| !path.starts_with('/'));
        assert_eq!(movie::screen::files("Name")[..], theirs);
    });
}
