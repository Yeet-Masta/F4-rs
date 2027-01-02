//! What one sees in a movie.

use f4_core::random::Random;
use f4_ui::{
    Movie, Object, Value,
    movie::Nobody,
    objects::{self, color::GameColors},
};

use super::player::Running;

/// Something that can be read about a thing in a movie, with its name.
pub type Reading = (&'static str, Value);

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

/// The name of a thing in a movie, which comes before all else about it.
const NAME: &str = "name";

/// Everything that a movie shows: places, sizes, texts, frames and colors.
pub fn read_all(movie: &mut Running) -> Vec<Reading> {
    const NAMES: [&str; 13] = [
        NAME,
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
        "htmlText",
        "numChildren",
    ];
    const COLORS: [&str; 4] = ["redMultiplier", "greenMultiplier", "blueMultiplier", "alphaMultiplier"];
    let mut readings = Vec::new();
    for object in all_shown(movie) {
        readings.extend(NAMES.iter().map(|name| (*name, movie.member(&object, name))));
        if let Value::Object(colors) = objects::find(movie, &object, "transform.colorTransform") {
            readings.extend(COLORS.iter().map(|name| (*name, movie.member(&colors, name))));
        }
    }
    readings
}

/// What is not the same, ours first.
///
/// Width and height can be two 20ths of a pixel apart, as Scaleform can put text beside its place by that much.
pub fn differences(ours: &[Reading], theirs: &[Reading]) -> Vec<String> {
    const TWO_TWIPS: f32 = 0.1001;

    if ours.len() != theirs.len() {
        let [ours, theirs] = [ours, theirs].map(|readings| Value::Integer(readings.len() as i32));
        return vec![format!("{ours:?} readings, and not {theirs:?}")];
    }
    let (mut thing, mut differences) = (&Value::Undefined, Vec::new());
    for ((name, ours), (_, theirs)) in ours.iter().zip(theirs) {
        let is_same = match *name {
            NAME => {
                thing = ours;
                true
            }
            "width" | "height" => (ours.number() - theirs.number()).abs() <= TWO_TWIPS,
            _ => ours == theirs,
        };
        if !is_same {
            differences.push(format!("{name} of {thing:?}: {ours:?}, and not {theirs:?}"));
        }
    }
    differences
}

/// Both movies must show the same.
#[track_caller]
pub fn assert_same(ours: &mut Running, theirs: &mut Running, when: &str) {
    let different = differences(&read_all(ours), &read_all(theirs));
    assert!(different.is_empty(), "after {when}: {different:?}");
}

/// How many entries a list in the movie has.
pub fn list_length(movie: &mut Running, path: &str) -> u32 {
    let list = movie.variable(path);
    list.object().map_or(0, |list| movie.member(list, "length").unsigned())
}

/// Colors that the player could have chosen.
pub fn choose_colors(random: &mut Random) -> GameColors {
    let mut color = || std::array::from_fn(|_| random.below(256) as f32 / 255.0);
    GameColors {
        hud: color(),
        chosen: color(),
        power_armor: color(),
        warning: color(),
        other_warning: color(),
        hud_background: color(),
        chosen_background: color(),
        power_armor_background: color(),
    }
}
