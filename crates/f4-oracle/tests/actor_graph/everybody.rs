//! Everybody in the plugins of the game has a graph that runs.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    env, fs,
    sync::{Arc, Mutex},
    time::SystemTime,
};

use f4_animation::{
    graph::{Behavior, Project},
    library::{AnimationSet, GraphId, Races, Role},
    speeds::SpeedLimits,
};
use f4_core::random::Random;
use f4_formats::plugin::{self, Header, Tag};
use f4_forms::{
    FormId, FormType, Forms,
    activator::Furniture,
    class::Class,
    equipment::Weapon,
    inheritance::People,
    keyword::Keyword,
    load_order::{Found, LoadOrder},
    person::{Person, PersonStats},
    race::Race,
    vitals::VitalSettings,
};
use f4_gameplay::graphs::{
    Body,
    channels::{ChannelSettings, Frame},
    parts::{Kind, Library, Look, sets_of_races},
    start::Build,
};
use f4_oracle::{data, game::game, havok::Behaviors};

use super::channels;

const PLUGINS: [&str; 5] = ["Fallout4.esm", "DLCRobot.esm", "DLCworkshop01.esm", "DLCCoast.esm", "DLCNukaWorld.esm"];

/// The groups of a plugin that matter here.
fn with_people(data: &[u8]) -> Vec<u8> {
    const HEAD: usize = 24;
    let kinds = [Keyword::TAG, Race::TAG, Weapon::TAG, Furniture::TAG, Class::TAG, Tag(*b"LVLN"), Person::TAG];
    let number = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let mut kept = data[..HEAD + number(4)].to_vec();
    let mut at = kept.len();
    while at < data.len() {
        let group = &data[at..at + number(at + 4)];
        if kinds.iter().any(|tag| tag.0 == group[8..12]) {
            kept.extend(group);
        }
        at += group.len();
    }
    kept
}

/// The people, races, weapons and furniture of the game and its add-ons.
pub fn forms() -> Forms {
    let contents = PLUGINS.map(|name| (name, with_people(&fs::read(data::folder().join(name)).unwrap())));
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
    forms
}

/// Graphs that were read, for all who need them. Each comes only when somebody asks for it again.
struct Shelf<'a> {
    behaviors: Behaviors<'a>,
    read: &'a Mutex<HashMap<GraphId, Arc<Behavior>>>,
    asked: HashSet<GraphId>,
    missing: Vec<String>,
}

impl Library for Shelf<'_> {
    fn behavior(&mut self, set: &AnimationSet<FormId>) -> Option<Behavior> {
        if self.asked.insert(set.id()) {
            return None;
        }
        if let Some(known) = self.read.lock().unwrap().get(&set.id()) {
            return Some(Behavior::clone(known));
        }
        let folders: Vec<&str> = set.folders.iter().map(String::as_str).collect();
        let files = &mut |path: &str| Ok(self.behaviors.file(&format!(r"Meshes\{path}")));
        match Behavior::load(&set.behavior, &folders, files) {
            Ok(behavior) => {
                self.read.lock().unwrap().insert(set.id(), Arc::new(behavior.clone()));
                Some(behavior)
            }
            Err(error) => {
                self.missing.push(format!("{}: {error}", set.behavior));
                None
            }
        }
    }
}

/// Who is the same for their graph: race, sex and labels.
type Same = (FormId, bool, Vec<FormId>);

/// The people who are the same for their graph, together.
fn kinds_of_people(forms: &Forms, races: &Races<FormId, FormId>) -> BTreeMap<Same, Vec<FormId>> {
    let people = People::new(forms, 1, VitalSettings::default());
    let mut kinds: BTreeMap<Same, Vec<FormId>> = BTreeMap::new();
    let mut without_race = 0;
    for person in &forms.people {
        let person = people.get(person.id).unwrap_or(person);
        let Some(race) = person.data.race.and_then(|race| forms.get(race)) else {
            without_race += 1;
            continue;
        };
        let labels = person.data.keywords.0.iter().chain(&race.data.keywords.0).map(|label| label.id);
        let changes = |label: &FormId| races.sets_of(race.id).any(|set| set.labels.contains(label));
        let mut labels: Vec<_> = labels.filter(changes).collect();
        labels.sort_unstable();
        labels.dedup();
        let is_female = person.data.stats.flags & PersonStats::IS_FEMALE != 0;
        kinds.entry((race.id, is_female, labels)).or_default().push(person.id);
    }
    let all: usize = kinds.values().map(Vec::len).sum();
    println!("{all} people of {} kinds, {without_race} without a race", kinds.len());
    kinds
}

#[test]
#[ignore = "needs the game and its files"]
fn everybody_has_a_graph_that_runs() {
    const SECONDS: f32 = 1.0 / 30.0;
    let forms = forms();
    let races = sets_of_races(&forms);
    let kinds = kinds_of_people(&forms, &races);

    let mut game = game();
    let settings = ChannelSettings::default();
    let limits = SpeedLimits::default();
    let behaviors = game.behaviors();
    let read = Mutex::new(HashMap::new());
    let weapons: Vec<_> = forms.weapons.iter().collect();
    // Some kinds, always the same ones, or all with the variable.
    let step = if env::var_os("F4_ALL_PEOPLE").is_some() { 1 } else { (kinds.len() / 40).max(1) };
    let (mut ran, mut with_parts, mut with_clips, mut moved, mut without_project) = (0, 0, 0, 0, 0);
    let mut projects: HashMap<String, Project> = HashMap::new();
    for (index, ((race, is_female, labels), same)) in kinds.iter().enumerate().step_by(step) {
        let record = &forms.races.get(*race).unwrap().data;
        let models = [usize::from(*is_female), 0].map(|sex| record.behaviors[sex].path.as_deref().unwrap_or_default());
        let Some(path) = models.into_iter().find(|path| !path.is_empty()) else {
            without_project += 1;
            continue;
        };
        let about = format!("{race:?} {path}, {labels:x?}, {} people such as {:?}", same.len(), same[0]);
        let files = &mut |path: &str| Ok(behaviors.file(&format!(r"Meshes\{path}")));
        let project = projects
            .entry(path.to_owned())
            .or_insert_with(|| Project::load(path, files).unwrap_or_else(|error| panic!("{about}: {error}")));

        let random = &mut Random::new(index as u32);
        // Every fourth has no weapon but what their race has.
        let weapon = weapons[random.below(weapons.len() as u32) as usize];
        let fists = record.unarmed.and_then(|unarmed| forms.get(unarmed));
        let weapon = if index % 4 == 0 { fists.unwrap_or(weapon) } else { weapon };
        let weapon_labels: Vec<_> = weapon.data.equipment.keywords.0.iter().map(|label| label.id).collect();
        let look = Look { race: *race, labels, weapon_labels: &weapon_labels };
        let build = Build {
            is_player: false,
            is_female: *is_female,
            weight: [1.0 / 3.0; 3],
            is_crippled: false,
            is_sneaking: false,
            is_sighted: false,
            puts_feet_down: true,
        };
        let mut shelf = Shelf { behaviors, read: &read, asked: HashSet::new(), missing: Vec::new() };
        let mut moving = channels::somebody(random);
        (moving.scale, moving.keeps_moving, moving.time_factor) = (1.0, false, 1.0);
        let mut body = Body::new(&[&*project], &build, &moving, random);
        body.begin(&look, None, &races, &mut shelf);
        let events: Vec<_> = body.graph().unwrap().events().map(str::to_owned).collect();
        let entrances: Vec<_> = events.iter().filter(|event| event.starts_with("g_")).collect();
        let has_sets = races.find(*race, Role::Movement, false, |label| labels.contains(&label), |_| false).is_some();
        assert_eq!(body.parts().of(Role::Movement).count(), usize::from(has_sets), "{about}");
        assert!(!has_sets || !body.parts().is_complete(), "{about}");
        with_parts += usize::from(has_sets);

        let other = weapons[random.below(weapons.len() as u32) as usize];
        let labels_of_other: Vec<_> = other.data.equipment.keywords.0.iter().map(|label| label.id).collect();
        let (mut clips, mut distance, mut is_changing) = (0, 0.0, false);
        for frame in 0..90 {
            if frame % 10 == 3 {
                let from = if entrances.is_empty() { &events.iter().collect() } else { &entrances };
                if !from.is_empty() {
                    body.send(from[random.below(from.len() as u32) as usize]);
                }
            }
            if frame % 20 == 10 {
                channels::change(random, &mut moving);
            }
            // Another weapon, whose graph is there in the next frame.
            if let 50 | 51 = frame {
                let look = Look { weapon_labels: &labels_of_other, ..look };
                let (parts, mut bodies) = body.with_bodies(&races, &mut shelf);
                if frame == 50 {
                    is_changing = parts.change(Kind::Weapon, &look, &mut bodies);
                } else if is_changing {
                    parts.exchange(Kind::Weapon, &look, &mut bodies);
                    assert!(!parts.is_changing(Kind::Weapon), "{about}");
                }
            }
            let given =
                Frame { seconds: SECONDS, contour: None, last_changes: &[], limits: &limits, settings: &settings };
            let result = body.play(&moving, &given, &races, &mut shelf, |_| None).unwrap();
            let bones = &result.played.pose.bones;
            assert!(!bones.is_empty(), "{about}");
            let is_sound = bones.iter().all(|bone| bone.translation.is_finite() && bone.rotation.is_finite());
            assert!(is_sound, "{about}, frame {frame}");
            let way = result.played.motion.translation;
            assert!(way.is_finite(), "{about}, frame {frame}");
            distance += way.length();
            clips = clips.max(body.graph().unwrap().clips().len());
        }
        assert!(shelf.missing.is_empty() && body.parts().is_complete(), "{about}: {:?}", shelf.missing);
        ran += 1;
        with_clips += usize::from(clips > 0);
        moved += usize::from(distance > 1.0);
    }
    println!(
        "{ran} kinds ran, {with_parts} with parts, {with_clips} with clips, {moved} moved, {without_project} without a project"
    );
    assert!(ran >= 30 && with_parts * 2 > ran && with_clips * 10 > ran * 8 && moved > 5);
}
