//! What a movie shows, and the comparison of two of them.

use f4_ui::{Movie, Object, Value, movie::Nobody, objects};

use super::player::Running;

/// The root and all that is shown in it, in the same order for the same movie, each with its path.
fn all_shown(movie: &mut Running) -> Vec<(String, Object)> {
    let root = movie.variable("root1").object().expect("the movie has a root").clone();
    let mut found = vec![("root1".to_owned(), root)];
    let mut next = 0;
    while let Some((path, object)) = found.get(next).cloned() {
        for index in 0..movie.member(&object, "numChildren").unsigned() {
            let child = movie.invoke(&object, "getChildAt", &[index.into()], &mut Nobody);
            if let Value::Object(child) = child {
                let name = movie.member(&child, "name").text();
                let name = if name.starts_with("instance") { format!("[{index}]") } else { name.to_string() };
                found.push((format!("{path}.{name}"), child));
            }
        }
        next += 1;
    }
    found
}

/// Something that can be read about a thing in a movie: whose it is, its name and its value.
type Reading = (String, &'static str, Value);

/// The list of saves.
const SAVES: &str = "root1.Menu_mc.SaveLoadHolder_mc.Panel_mc.List_mc.entryList";

/// Values of objects that do not show.
const HIDDEN: [(&str, &[&str]); 2] = [
    ("root1.Menu_mc", &["currentState", "shouldIgnoreInput", "uiPlatform"]),
    (
        "root1.Menu_mc.MainPanel_mc.List_mc",
        &["selectedIndex", "disableInput", "disableSelection", "numListItems", "scrollPosition"],
    ),
];

/// Everything that a movie shows.
pub fn read_all(movie: &mut Running) -> Vec<Reading> {
    const NAMES: [&str; 11] =
        ["x", "y", "rotation", "scaleX", "scaleY", "alpha", "visible", "width", "height", "currentFrame", "text"];
    const COLORS: [&str; 4] = ["redMultiplier", "greenMultiplier", "blueMultiplier", "alphaMultiplier"];

    let mut readings = Vec::new();
    // What one does not see: where the player is, and what can be chosen.
    for (path, names) in HIDDEN {
        if let Value::Object(object) = movie.variable(path) {
            let values = names.iter().map(|name| (path.to_owned(), *name, movie.member(&object, name)));
            readings.extend(values.filter(|(.., value)| !matches!(value, Value::Object(_))));
        }
    }
    // All saves, of which one sees only the first at a time.
    if let Value::Object(lines) = movie.variable(SAVES) {
        for (index, line) in movie.elements(&lines).iter().enumerate() {
            if let Value::Object(line) = line {
                let values = ["text", "playTime", "name", "level", "corrupt", "obsolete"];
                readings.extend(values.map(|name| (format!("save {index}"), name, movie.member(line, name))));
            }
        }
    }
    // Who gets the keys.
    let root = movie.variable("root1").object().cloned();
    if let Some(focus) = root.map(|root| objects::find(movie, &root, "stage.focus")) {
        let name = focus.object().map_or(Value::Null, |focus| movie.member(focus, "name"));
        readings.push(("focus".to_owned(), "name", name));
    }
    for (path, object) in all_shown(movie) {
        readings.extend(NAMES.map(|name| (path.clone(), name, movie.member(&object, name))));
        if let Value::Object(colors) = objects::find(movie, &object, "transform.colorTransform") {
            readings.extend(COLORS.map(|name| (path.clone(), name, movie.member(&colors, name))));
        }
    }
    readings
}

/// What is not the same, ours first.
///
/// Places and sizes can be two 20ths of a pixel apart, as the game's own functions round where they put text.
pub fn differences(ours: &[Reading], theirs: &[Reading]) -> Vec<String> {
    const TWO_TWIPS: f64 = 0.1001;

    let paths = |readings: &[Reading]| {
        let mut paths: Vec<_> = readings.iter().map(|(path, ..)| path.clone()).collect();
        paths.dedup();
        paths
    };
    let (our_paths, their_paths) = (paths(ours), paths(theirs));
    if our_paths != their_paths {
        let missing = their_paths.iter().filter(|path| !our_paths.contains(path)).map(|path| format!("missing {path}"));
        let new = our_paths.iter().filter(|path| !their_paths.contains(path)).map(|path| format!("only ours {path}"));
        return missing.chain(new).take(20).collect();
    }
    let is_different = |((_, name, ours), (_, _, theirs)): &(&Reading, &Reading)| match (ours, theirs) {
        (Value::Number(ours), Value::Number(theirs)) if matches!(*name, "x" | "y" | "width" | "height") => {
            (ours - theirs).abs() > TWO_TWIPS
        }
        (Value::Number(ours), Value::Number(theirs)) => ours.to_bits() != theirs.to_bits(),
        _ => ours != theirs,
    };
    let pairs = ours.iter().zip(theirs).filter(is_different);
    pairs
        .map(|((path, name, ours), (_, _, theirs))| format!("{path}.{name}: {ours:?}, not {theirs:?}"))
        .take(20)
        .collect()
}

/// All texts that one can see, for looking at what a test reaches.
pub fn texts(readings: &[Reading]) -> Vec<String> {
    let texts = readings.iter().filter(|(_, name, _)| *name == "text");
    texts.map(|(.., text)| text.text().to_string()).filter(|text| !text.trim().is_empty()).collect()
}
