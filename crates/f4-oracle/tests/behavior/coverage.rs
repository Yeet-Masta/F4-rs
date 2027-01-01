//! Every project of the owner runs, and together they reach all kinds of parts that graphs have.

use std::collections::{BTreeMap, BTreeSet};

use f4_formats::hkx::Packfile;
use f4_oracle::{
    game::game,
    havok::{Behaviors, Character},
};

use super::{
    Added, STEP,
    files::{character_of, contents, projects},
    load,
    people::RIFLE,
};

/// Projects that the game refuses: the project itself, its character or its graph leads to a file that is in no archive.
const BROKEN: [&str; 22] = [
    r"actors\_testcharacter\_furniture_barber_barber_neutral.hkx",
    r"actors\_testcharacter\_furniture_barber_patron_neutral.hkx",
    r"actors\_testcharacter\_furniture_floorbed_neutral.hkx",
    r"actors\_testcharacter\_furniture_terminal_neutral.hkx",
    r"actors\_testcharacter\_furniturebehavior.hkx",
    r"actors\_testcharacter\_meleebehavior.hkx",
    r"actors\_testcharacter\_mt_confident.hkx",
    r"actors\_testcharacter\_mt_depressed.hkx",
    r"actors\_testcharacter\_mt_friendly.hkx",
    r"actors\_testcharacter\_mt_irritated.hkx",
    r"actors\_testcharacter\_mt_nervous.hkx",
    r"actors\_testcharacter\_mt_neutral.hkx",
    r"actors\_testcharacter\_neutralgripriflestraight.hkx",
    r"actors\_testcharacter\_pistol_neutral.hkx",
    r"actors\_testcharacter\_syncedanimbehavior.hkx",
    r"actors\_testcharacter\_weapon_rifle_confident.hkx",
    r"actors\_testcharacter\_weaponbehavior.hkx",
    r"actors\dlc03\gulper\gulperproject.hkx",
    r"dlc03\weapons\throwingweapons\throwingbottle01\throwingbottle01.hkx",
    r"interiors\building\animated\museumdooranim01\museumdooranim01.hkx",
    r"magic\idleonload.hkx",
    r"uniquebehaviors\createabotfx\createabotfx.hkx",
];

/// Graphs that characters get for a task, with parts that no project has by itself.
const ADDED: [(&str, Added); 5] = [
    (r"Actors\Character\RaiderProject.hkx", RIFLE),
    (
        r"Actors\Robot\RobotProject.hkx",
        (r"Actors\Robot\Behaviors\HandyBehavior.hkx", &[r"Actors\Robot\Animations\Claw", r"Actors\Robot\Animations"]),
    ),
    (
        r"Actors\Dogmeat\Dogmeat.hkx",
        (
            r"Actors\Dogmeat\Behaviors\DogmeatDefault.hkx",
            &[
                r"Actors\ViciousDog\Animations\Injured\MobilityDown",
                r"Actors\ViciousDog\Animations",
                r"Actors\Dogmeat\Animations\Default\Neutral",
                r"Actors\Dogmeat\Animations",
            ],
        ),
    ),
    (
        r"Actors\DLC03\Angler\AnglerProject.hkx",
        (
            r"Actors\DLC03\Angler\Behaviors\AnglerEverything.hkx",
            &[r"Actors\DLC03\Angler\Animations\Crippled\Right", r"Actors\DLC03\Angler\Animations"],
        ),
    ),
    (
        r"Actors\Vertibird\VertibirdProject.hkx",
        (
            r"Actors\Vertibird\Behaviors\FlightBehavior.hkx",
            &[r"Actors\Vertibird\Animations", r"Actors\Vertibird\Animations\PrydwenPerch"],
        ),
    ),
];

/// In how many graphs parts of each class were active.
#[derive(Debug, Default)]
struct Reached(BTreeMap<&'static str, usize>);

impl Reached {
    fn add(&mut self, classes: impl IntoIterator<Item = &'static str>) {
        for class in classes {
            *self.0.entry(class).or_default() += 1;
        }
    }

    /// Sends every event that a graph knows, and lets some time pass after each.
    fn run(&mut self, mut character: Character) {
        character.step(STEP);
        let mut classes = character.classes();
        // Those with `g_` lead into graphs that were added, which know more of the others.
        let (entrances, others): (Vec<_>, Vec<_>) =
            character.events().into_iter().partition(|event| event.starts_with("g_"));
        for event in entrances.into_iter().chain(others) {
            character.send(&event);
            character.step(STEP);
            classes.extend(character.classes());
        }
        self.add(classes);
    }
}

/// The classes of behavior of the objects in files.
fn classes_in(behaviors: Behaviors, paths: impl IntoIterator<Item = String>) -> BTreeSet<&'static str> {
    /// Havok's own begin with `hkb`, and most of Bethesda's with `BS`.
    fn is_of_behavior(class: &str) -> bool {
        const OTHERS: [&str; 2] = ["BGSGamebryoSequenceGenerator", "DynamicAnimationTaggingGenerator"];
        class.starts_with("hkb") || class.starts_with("BS") || OTHERS.contains(&class)
    }
    let classes = paths.into_iter().flat_map(|path| {
        let data = contents(behaviors, &path);
        let file = Packfile::read(&data).unwrap();
        file.objects().filter_map(|object| object.class()).map(|class| class.name).collect::<BTreeSet<_>>()
    });
    classes.filter(|class| is_of_behavior(class)).collect()
}

/// The numbers that this prints are in `notes/2-behavior-start.md`.
#[test]
#[ignore = "needs the game's executable and files"]
fn every_project_runs_and_every_class_is_reached() {
    let game = &mut *game();
    let behaviors = game.behaviors();
    let projects = projects(behaviors);
    let mut reached = Reached::default();
    let mut refused = vec![];
    for project in &projects {
        if let Some(character) = behaviors.character(project) {
            reached.run(character);
            // The game has read these to load the project.
            reached.add(classes_in(behaviors, [(*project).to_owned(), character_of(behaviors, project)]));
        } else {
            refused.push(*project);
        }
    }
    assert_eq!(projects.len(), 342);
    assert_eq!(refused, BROKEN);

    for (project, added) in ADDED {
        reached.run(load(behaviors, project, &[added]));
    }
    println!("{reached:#?}");
    let files = behaviors.files().into_iter().filter(|path| path.ends_with(".hkx") && !path.contains(r"\animations\"));
    let classes = classes_in(behaviors, files.map(|path| path.strip_prefix(r"meshes\").unwrap().to_owned()));
    assert_eq!(classes.len(), 82);
    // When the game loads a graph, it puts a listener on the state instead of this one, and its only child in its place.
    let left: Vec<_> = classes.into_iter().filter(|class| !reached.0.contains_key(class)).collect();
    assert_eq!(left, ["BSiStateTaggingGenerator"]);
}
