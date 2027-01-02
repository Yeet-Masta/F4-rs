//! What the files of graphs say, for answers that do not come from the game.

use std::fmt::Debug;

use f4_formats::hkx::{List, Object, Packfile, Value};
use f4_oracle::havok::Behaviors;

/// The contents of a file that must be there, by its path below `Meshes`.
pub fn contents(behaviors: Behaviors, path: &str) -> Vec<u8> {
    behaviors.file(&format!(r"Meshes\{path}")).unwrap_or_else(|| panic!("no {path} in the archives"))
}

/// The first object of a class.
pub fn first<'a>(file: &'a Packfile, class: &str) -> Option<Object<'a>> {
    file.objects().find(|object| object.class_name() == class)
}

/// The paths of all projects below `Meshes`, in order.
pub fn projects(behaviors: Behaviors) -> Vec<&'static str> {
    /// Folders for the other files of a project.
    const PARTS: [&str; 4] = ["animations", "behaviors", "characters", "characterassets"];

    let is_project = |path: &&str| {
        let data = contents(behaviors, path);
        first(&Packfile::read(&data).unwrap(), "hkbProjectData").is_some()
    };
    let paths = behaviors.files().into_iter().filter(|path| path.ends_with(".hkx"));
    let paths = paths.filter(|path| !path.split('\\').any(|folder| PARTS.contains(&folder)));
    paths.filter_map(|path| path.strip_prefix(r"meshes\")).filter(is_project).collect()
}

/// The path of the character of a project. Nothing may be there.
pub fn character_of(behaviors: Behaviors, project: &str) -> String {
    let data = contents(behaviors, project);
    let file = Packfile::read(&data).unwrap();
    let strings = first(&file, "hkbProjectStringData").unwrap();
    let Some(Value::Text(Some(path))) = list(strings, "characterFilenames").get(0) else {
        panic!("{project} has no character");
    };
    beside(project, &path)
}

/// The path of the graph of a project, which the game must have loaded.
pub fn graph_of(behaviors: Behaviors, project: &str) -> String {
    let data = contents(behaviors, &character_of(behaviors, project));
    let file = Packfile::read(&data).unwrap();
    beside(project, &text(first(&file, "hkbCharacterStringData").unwrap(), "behaviorFilename"))
}

/// A path that a project gives, which starts at its folder. Files name others as they were called before they were made
/// for the game, when some ended with `hkt`.
pub fn beside(project: &str, path: &str) -> String {
    let mut folders: Vec<_> = project.split('\\').collect();
    folders.pop();
    for folder in path.split('\\') {
        if folder == ".." {
            folders.pop();
        } else {
            folders.push(folder);
        }
    }
    let path = folders.join(r"\");
    let (stem, _) = path.rsplit_once('.').expect("files have an extension");
    format!("{stem}.hkx")
}

/// The name of an event or state machine, which is empty if there is none.
pub fn text(object: Object, member: &str) -> String {
    match object.get(member) {
        Some(Value::Text(text)) => text.unwrap_or_default().to_string(),
        other => panic!("{object:?} has no text {member}, but {other:?}"),
    }
}

pub fn integer<T: TryFrom<i64, Error: Debug>>(object: Object, member: &str) -> T {
    object.get(member).unwrap().as_integer().unwrap().try_into().unwrap()
}

pub fn real(object: Object, member: &str) -> f32 {
    object.get(member).unwrap().as_real().unwrap()
}

pub fn list<'a>(object: Object<'a>, member: &str) -> List<'a> {
    object.get(member).unwrap().as_list().unwrap()
}

pub fn link<'a>(object: Object<'a>, member: &str) -> Option<Object<'a>> {
    object.get(member).unwrap().as_object()
}

/// The objects or parts in a list.
pub fn objects<'a>(object: Object<'a>, member: &str) -> impl Iterator<Item = Object<'a>> {
    list(object, member).iter().filter_map(|item| item.as_object())
}

/// The state of a state machine with a number.
pub fn state<'a>(machine: Object<'a>, id: i32) -> Object<'a> {
    let state = objects(machine, "states").find(|state| integer::<i32>(*state, "stateId") == id);
    state.unwrap_or_else(|| panic!("{machine:?} has no state {id}"))
}

/// The name of an event by its number in a file. Negative numbers stand for no event.
pub fn event_name(file: &Packfile, id: i32) -> Option<String> {
    let names = list(first(file, "hkbBehaviorGraphStringData")?, "eventNames");
    match names.get(usize::try_from(id).ok()?)? {
        Value::Text(name) => name.map(|name| name.to_string()),
        other => panic!("{other:?} is no name"),
    }
}

/// The length of the animation in a file, in seconds.
pub fn duration(behaviors: Behaviors, path: &str) -> f32 {
    let data = contents(behaviors, path);
    let file = Packfile::read(&data).unwrap();
    real(link(first(&file, "hkaAnimationBinding").unwrap(), "animation").unwrap(), "duration")
}
