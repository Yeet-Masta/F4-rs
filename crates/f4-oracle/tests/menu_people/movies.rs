//! Two movies of the same file, one for the game's menu and one for ours, and all that is in them.

use f4_oracle::{game::game, scaleform::Files};
use f4_ui::{
    movie::{Calls, Movie, Nobody, Object, Value},
    objects::items,
};

use super::flash::Running;

/// Seconds from one frame to the next.
pub const FRAME: f32 = 1.0 / 30.0;

/// Opens so many pairs of movies of a file. They go on without its archive.
pub fn open_pairs(path: &str, count: u32) -> Vec<[Running; 2]> {
    game().with_scaleform(Files::open(&["Fallout4 - Interface.ba2"]), |_| {
        (0..count).map(|_| [(); 2].map(|()| Running::open(path))).collect()
    })
}

/// Gives a movie the functions of the game, and tells it what the game tells every menu.
pub fn connect(movie: &mut Running, root: &Object, functions: &[String], game: &mut dyn Calls) {
    let object = movie.member(root, "BGSCodeObj").object().expect("menus have a place for functions").clone();
    for name in functions {
        let function = movie.create_function(name);
        movie.set_member(&object, name, function);
    }
    movie.invoke(root, "onCodeObjCreate", &[], game);
    movie.invoke(root, "SetPlatform", &[0.0_f32.into(), false.into()], game);
}

/// A value with what one can see of it. Objects that are shown are compared by [`shown`].
#[derive(Clone, Debug, PartialEq)]
pub enum Seen {
    Simple(Value),
    List(Vec<Self>),
    Object(Vec<(&'static str, Self)>),
}

/// Reads these members of an object, where each can have members of its own.
pub fn members(movie: &mut Running, object: &Object, names: &'static [&'static str]) -> Seen {
    let read = |name: &'static str| (name, movie.member(object, name));
    let values: Vec<_> = names.iter().copied().map(read).collect();
    Seen::Object(values.into_iter().map(|(name, value)| (name, Seen::Simple(value))).collect())
}

/// Reads these members of everything in a list.
pub fn list(movie: &mut Running, owner: &Object, name: &str, names: &'static [&'static str]) -> Seen {
    let Value::Object(list) = movie.member(owner, name) else { return Seen::Simple(Value::Undefined) };
    let entries = items(movie, &list);
    let read = |entry: &Value| match entry {
        Value::Object(entry) => members(movie, entry, names),
        other => Seen::Simple(other.clone()),
    };
    Seen::List(entries.iter().map(read).collect())
}

/// Everything that a movie shows from an object on: where it is, how, and its text. Of what is hidden, only that is read:
/// it can still have the place for a text that it had before.
pub fn shown(movie: &mut Running, root: &Object) -> Vec<Seen> {
    const NAMES: &[&str] =
        &["x", "y", "rotation", "scaleX", "scaleY", "alpha", "visible", "currentFrame", "text", "numChildren"];
    const COLORS: &[&str] = &["redMultiplier", "greenMultiplier", "blueMultiplier", "alphaMultiplier"];
    let mut found = vec![root.clone()];
    let mut seen = Vec::new();
    let mut next = 0;
    while let Some(object) = found.get(next).cloned() {
        next += 1;
        if !movie.member(&object, "visible").is_true() {
            seen.push(Seen::Simple(Value::Null));
            continue;
        }
        seen.push(members(movie, &object, NAMES));
        if let Value::Object(colors) = f4_ui::objects::find(movie, &object, "transform.colorTransform") {
            seen.push(members(movie, &colors, COLORS));
        }
        for index in 0..movie.member(&object, "numChildren").unsigned() {
            let child = movie.invoke(&object, "getChildAt", &[index.into()], &mut Nobody);
            found.extend(child.object().cloned());
        }
    }
    seen
}

/// Whether two values are the same. Places that a movie calculates from the width of a text can be two 20ths of a pixel
/// apart, by how often it did that.
fn is_same(ours: &Seen, theirs: &Seen) -> bool {
    const TWO_TWIPS: f64 = 0.1001;
    match (ours, theirs) {
        (Seen::Object(ours), Seen::Object(theirs)) if ours.len() == theirs.len() => {
            ours.iter().zip(theirs).all(|((name, ours), (_, theirs))| match (*name, ours, theirs) {
                ("x" | "y", Seen::Simple(Value::Number(ours)), Seen::Simple(Value::Number(theirs))) => {
                    (ours - theirs).abs() < TWO_TWIPS
                }
                _ => ours == theirs,
            })
        }
        _ => ours == theirs,
    }
}

/// Compares two movies, and says what is the first that differs.
pub fn compare(ours: &[Seen], theirs: &[Seen], about: &str) {
    for (place, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
        assert!(is_same(ours, theirs), "{about}: {place}: {ours:?}\n{theirs:?}");
    }
    assert_eq!(ours.len(), theirs.len(), "{about}");
}
