//! What one sees in a movie.

use f4_ui::{Movie, Object, Value, movie::Nobody, objects};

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

/// Everything that a movie shows: places, sizes, texts, frames and colors.
pub fn read_all(movie: &mut Running) -> Vec<Reading> {
    const NAMES: [&str; 12] = [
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
pub fn differences(ours: &[Reading], theirs: &[Reading]) -> Vec<(&'static str, Value, Value)> {
    const TWO_TWIPS: f32 = 0.1001;

    if ours.len() != theirs.len() {
        let [ours, theirs] = [ours, theirs].map(|readings| Value::Integer(readings.len() as i32));
        return vec![("number of readings", ours, theirs)];
    }
    let is_different = |((name, ours), (_, theirs)): &(&Reading, &Reading)| match *name {
        "width" | "height" => (ours.number() - theirs.number()).abs() > TWO_TWIPS,
        _ => ours != theirs,
    };
    let pairs = ours.iter().zip(theirs).filter(is_different);
    pairs.map(|((name, ours), (_, theirs))| (*name, ours.clone(), theirs.clone())).collect()
}
