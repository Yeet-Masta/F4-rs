//! The owner's races and weapons, and the files about their animations.

use std::{collections::BTreeMap, fs, sync::LazyLock, time::SystemTime};

use f4_animation::library::{AnimationSet, GraphId, LabelKind, Races, Role};
use f4_core::name::Name;
use f4_formats::plugin::{self, Header};
use f4_forms::{
    FormId, FormType, Forms, Link,
    equipment::Weapon,
    keyword::{Keyword, KeywordKind},
    load_order::{Found, LoadOrder},
    race::Race,
};
use f4_oracle::{data, havok::Behaviors};

/// The plugins of the game, so that others that somebody has do not matter.
const PLUGINS: [&str; 7] = [
    "Fallout4.esm",
    "DLCRobot.esm",
    "DLCworkshop01.esm",
    "DLCCoast.esm",
    "DLCworkshop02.esm",
    "DLCworkshop03.esm",
    "DLCNukaWorld.esm",
];

/// A label, by its number.
pub type Label = u32;

/// A step of reading the records of races.
#[derive(Clone, Debug)]
pub enum Step {
    /// The first race uses the sets of the second.
    Uses(FormId, FormId),
    /// A set for the first race, from the record of the second.
    Add(FormId, FormId, AnimationSet<Label>),
}

pub struct World {
    /// The plugins in load order, without their extensions.
    pub plugins: Vec<String>,
    pub forms: Forms,
    /// What the records of races say, in their order.
    pub steps: Vec<Step>,
    pub races: Races<FormId, Label>,
}

/// A plugin without the groups of other types.
fn without_others(data: &[u8]) -> Vec<u8> {
    const HEAD: usize = 24;
    let number = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let mut kept = data[..HEAD + number(4)].to_vec();
    let mut at = kept.len();
    while at < data.len() {
        let group = &data[at..at + number(at + 4)];
        if [Keyword::TAG, Race::TAG, Weapon::TAG].iter().any(|tag| tag.0 == group[8..12]) {
            kept.extend(group);
        }
        at += group.len();
    }
    kept
}

pub fn world() -> &'static World {
    static WORLD: LazyLock<World> = LazyLock::new(|| {
        let contents = PLUGINS.map(|name| (name, without_others(&fs::read(data::folder().join(name)).unwrap())));
        let found = contents.iter().map(|(name, data)| {
            let header: Header = plugin::read(data).unwrap().0;
            Found { name: (*name).into(), written: SystemTime::UNIX_EPOCH, header }
        });
        let chosen: String = PLUGINS.iter().map(|name| format!("*{name}\n")).collect();
        let order = LoadOrder::new(found.collect(), &[], &chosen).unwrap();
        let mut forms = Forms::default();
        for plugin in order.plugins() {
            let (_, data) = contents.iter().find(|(name, _)| *name == plugin.name).unwrap();
            forms.load(plugin, data, None).unwrap();
        }
        let steps = steps(&forms);
        let mut races = Races::default();
        for step in &steps {
            match step.clone() {
                Step::Uses(race, other) => races.uses(race, other),
                Step::Add(race, from, set) => _ = races.add(race, from, set, |label| forms.kind(label)),
            }
        }
        let plugins = order.plugins().iter().map(|plugin| plugin.name.trim_end_matches(".esm").to_owned()).collect();
        World { plugins, forms, steps, races }
    });
    &WORLD
}

/// What kind of label one is.
pub trait Kinds {
    fn kind(&self, label: Label) -> LabelKind;
}

impl Kinds for Forms {
    fn kind(&self, label: Label) -> LabelKind {
        match self.keywords.get(FormId(label)).map(|keyword| keyword.data.kind) {
            Some(KeywordKind::AnimArchetype) => LabelKind::Archetype,
            Some(KeywordKind::AnimGender) => LabelKind::Gender,
            _ => LabelKind::Other,
        }
    }
}

fn steps(forms: &Forms) -> Vec<Step> {
    let labels = |links: &[Option<Link<Keyword>>]| -> Vec<Label> {
        links.iter().flatten().filter(|link| forms.get(**link).is_some()).map(|link| link.id.0).collect()
    };
    let mut steps = Vec::new();
    for race in &forms.races {
        let animations = &race.data.animations;
        let other = animations.shared_with.map(|other| other.id);
        steps.extend(other.map(|other| Step::Uses(race.id, other)));
        let owner = other.filter(|_| animations.are_for_other).unwrap_or(race.id);
        for set in &animations.sets {
            let set = AnimationSet {
                behavior: Name::new(&set.behavior),
                role: Role::from_number(set.role).unwrap(),
                is_first_person: set.is_first_person,
                labels: labels(&set.keywords),
                target_labels: labels(&set.target_keywords),
                folders: set.folders.clone(),
            };
            steps.push(Step::Add(owner, race.id, set));
        }
    }
    steps
}

/// The files of a folder in `AnimTextData` that are named after a graph, by the number of the graph.
pub fn graph_files(behaviors: Behaviors, folder: &str) -> BTreeMap<GraphId, &'static str> {
    let start = format!(r"meshes\animtextdata\{folder}\").to_ascii_lowercase();
    let files = behaviors.files().into_iter().filter_map(|path| {
        let number = path.strip_prefix(&start)?.strip_suffix(".txt")?.parse().ok()?;
        Some((GraphId(number), path))
    });
    files.collect()
}

/// Some of the items: about `count`, always the same ones, or all if the variable `F4_ALL_CLIPS` is set.
pub fn some<T>(items: impl IntoIterator<Item = T>, count: usize) -> Vec<T> {
    let items: Vec<_> = items.into_iter().collect();
    let step = if std::env::var_os("F4_ALL_CLIPS").is_some() { 1 } else { (items.len() / count).max(1) };
    items.into_iter().step_by(step).collect()
}
