//! Saves as the player sees them, against the game's own functions.
//!
//! The game gets a made-up folder in memory: only functions of Windows are replaced, and those that would need a
//! running game. Names in these tests are made up. The owner's saves are only counted and compared.

#[path = "save_manager/leftovers.rs"]
mod leftovers;
#[path = "save_manager/order.rs"]
mod order;
#[path = "save_manager/world.rs"]
mod world;

use std::{
    cell::RefCell,
    collections::BTreeSet,
    env,
    ffi::{CString, c_void},
    fs, mem,
    path::{Path, PathBuf},
    process, ptr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use f4_formats::save::Save;
use f4_game::load::{
    Action, Notice, Obstacles, Question, Request, Requests,
    question::{Agreed, missing_plugins_text},
};
use f4_oracle::{game, shading::Memory};
use f4_save::files::{
    Character, CharacterId, Folder, Kind, Moment, NameWords, NewName, PlayTime, PlayTimeWords, SaveFile, Saves, Scene,
    Settings, Target, name,
};
use proptest::{
    collection::vec,
    prelude::*,
    sample::select,
    test_runner::{TestCaseError, TestRunner},
};

use self::world::{Loader, Stored, world};

/// The start of the tests' time, in units of 100 ns since 1601.
const BEGINNING: u64 = 134_000_000_000_000_000;

const SECOND: u64 = 10_000_000;

/// A folder of its own for a test, which goes away with it.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let path = env::temp_dir().join(format!("f4-oracle-{name}-{}", process::id()));
        fs::remove_dir_all(&path).ok();
        Self(path)
    }

    /// Makes the files that the game's folder has, and no others.
    fn fill(&self) {
        fs::remove_dir_all(&self.0).ok();
        fs::create_dir_all(&self.0).unwrap();
        for (file, stored) in &world().files {
            self.put(file, stored);
        }
    }

    fn put(&self, file: &str, stored: &Stored) {
        let path = self.0.join(file);
        fs::write(&path, stored.bytes()).unwrap();
        self.date(file, stored.time);
    }

    fn date(&self, file: &str, time: u64) {
        let file = fs::File::options().write(true).open(self.0.join(file)).unwrap();
        file.set_modified(system_time(time)).unwrap();
    }

    fn files(&self) -> BTreeSet<String> {
        let Ok(files) = fs::read_dir(&self.0) else { return BTreeSet::new() };
        files.map(|file| file.unwrap().file_name().into_string().unwrap()).collect()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn system_time(time: u64) -> SystemTime {
    /// 1970, in units of 100 ns since 1601.
    const UNIX: u64 = 116_444_736_000_000_000;
    UNIX_EPOCH + Duration::from_nanos((time - UNIX) * 100)
}

fn words() -> NameWords {
    NameWords { modded: b"Modded".into(), survival: b"Survival".into(), nobody: b"Player Name".into() }
}

/// An identity as the game has it: the number, and above it a bit for mods and one for survival.
fn number_of(character: Option<CharacterId>) -> u64 {
    let CharacterId { number, is_survival, is_modded } = character.unwrap_or_default();
    u64::from(number) | u64::from(is_modded) << 32 | u64::from(is_survival) << 33
}

/// Runs a check for many values. Unlike one for `proptest` itself, it may count what it has seen.
fn check<S: Strategy>(cases: u32, values: &S, check: impl FnMut(S::Value) -> Result<(), TestCaseError>) {
    let check = RefCell::new(check);
    TestRunner::new(ProptestConfig::with_cases(cases)).run(values, |value| check.borrow_mut()(value)).unwrap();
}

/// Names of files, of which many are almost right.
fn file_names() -> impl Strategy<Value = String> {
    let word = select(vec!["Save", "Autosave", "quicksave", "EXITSAVE", "Sav", "boss", ""]);
    let id = select(vec!["0012ABCD", "00000000", "FFFFFFFF", "1234567", "123456789", "12345G78"]);
    let marks = select(vec!["_", "S", "M", "SM", "MS", "SMF", ""]);
    let player = select(vec!["4E6F7261", "4e", "4", "", "4E_6F", "00"]);
    let end = select(vec!["2", "1", "3", "2.fos", "1.fos", ""]);
    let pattern = (word, "[0-9]{0,11}", id, marks, player, vec("[A-Za-z0-9]{0,6}", 2..6), end).prop_map(
        |(word, number, id, marks, player, middle, end)| {
            format!("{word}{number}_{id}{marks}{player}_{}_{end}", middle.join("_"))
        },
    );
    prop_oneof![4 => pattern, 1 => "[SMabe0-9A-F_.-]{1,30}"]
}

#[test]
#[ignore = "needs the game's executable"]
fn names_say_the_same() {
    let loader = Loader::new();
    let (mut with_number, mut characters, mut without) = (0, 0, 0);
    check(20_000, &file_names(), |file| {
        // The game takes a sign for a part of a number. None of its names has one.
        let first_part = file.split('_').next().unwrap_or_default();
        if first_part.contains('-') || file.contains("_-") {
            return Ok(());
        }

        let parsed = loader.parse(&file);
        prop_assert_eq!(number_of(name::character(&file)), parsed.character, "character of {}", &file);
        characters += u32::from(parsed.character != 0);
        without += u32::from(parsed.character == 0);
        if let Some(number) = parsed.number {
            // The game cuts larger ones to 32 bits. No save has such a number.
            if first_part.bytes().filter(u8::is_ascii_digit).count() > 9 {
                return Ok(());
            }
            prop_assert_eq!(name::number(&file), number, "number of {}", &file);
            with_number += 1;
        }
        let original = loader.kinds(&file);
        prop_assert_eq!(Kind::ALL.map(|kind| Kind::of(&file) == Some(kind)), original, "kind of {}", &file);
        Ok(())
    });
    assert!(with_number > 1_000 && characters > 5_000 && without > 1_000, "{with_number} {characters} {without}");
}

#[test]
#[ignore = "needs the game's executable"]
fn new_names_are_the_same() {
    let loader = Loader::new();
    let id = (any::<u32>(), any::<bool>(), any::<bool>()).prop_map(|(number, is_survival, is_modded)| CharacterId {
        number: number.max(1),
        is_survival,
        is_modded,
    });
    let player = vec(1u8..=255, 1..40);
    let place = prop_oneof![9 => vec(1u8..=255, 0..40), 1 => vec(32u8..127, 180..250)];
    // Until the year 2600, as far as the calendar of the C library is concerned.
    let time = 0u64..315_000_000_000_000_000;
    let values = (select(Kind::ALL.to_vec()), id, player, place, 0u64..20_000_000_000, time, any::<u16>(), 1u32..500);
    check(5_000, &values, |values| {
        let (kind, character, player, place, play_time, time, level, next) = values;
        {
            let mut world = world();
            world.player.clone_from(&player);
            world.place.clone_from(&place);
            (world.play_time, world.now, world.level) = (play_time, time, level);
            (world.is_survival, world.is_modded) = (character.is_survival, character.is_modded);
        }
        loader.set_character(character, next);
        let number = match kind {
            Kind::Manual | Kind::Autosave => next,
            Kind::Quicksave | Kind::Exitsave => 0,
        };
        let play_time = PlayTime(Duration::from_millis(play_time));
        let moment = Moment(time);
        let name = NewName { kind, number, character, player: &player, place: &place, play_time, moment, level };
        prop_assert_eq!(name.file_name(), loader.new_name(kind));
        Ok(())
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn play_time_reads_the_same() {
    let loader = Loader::new();
    let words = PlayTimeWords {
        short: ["d", "h", "m"].map(String::from),
        long: [" days", " hours", " minutes"].map(String::from),
    };
    for milliseconds in [0, 59_999, 60_000, 3_599_999, 3_600_000, 86_399_999, 86_400_000, 8_640_000_000, 9_999_999_999]
    {
        world().play_time = milliseconds;
        assert_eq!(PlayTime(Duration::from_millis(milliseconds)).text(&words), loader.play_time());
    }
}

/// Files of several characters, each changed at a time of its own.
fn folders() -> impl Strategy<Value = Vec<(String, Stored)>> {
    let character =
        select(vec!["000000AA_", "000000AAM", "000000AAM", "000000AASM", "000000BBS", "000000BBSM", "000000CC_"]);
    let name = (
        select(vec!["Save", "Autosave", "Autosave", "Autosave", "Quicksave", "Exitsave", "boss"]),
        // Higher than there are autosaves, as if the player had wanted more of them before.
        0u32..7,
        character,
        1u32..100,
    );
    let named = name.prop_map(|(word, number, character, time)| {
        format!("{word}{number}_{character}4E_World_000102_203001010000{:02}_5_2.fos", time % 60)
    });
    let file = prop_oneof![8 => named, 1 => "[a-z]{1,6}\\.(fos|FOS|txt|fos\\.bak)"];
    vec((file, 0u32..30), 0..25).prop_shuffle().prop_map(|files| {
        let mut times: Vec<u64> = (0..files.len() as u64).collect();
        // A fixed mix, as the order of times has to differ from that of names.
        times.sort_by_key(|time| time * 7_919 % 31);
        let stored = files.into_iter().zip(times).map(|((file, number), time)| {
            let player = match &file {
                file if file.contains("_000000AA") => "Nora",
                file if file.contains("_000000BB") => "Bartholomew",
                _ => "Player Name",
            };
            (file, Stored { time: BEGINNING + time * SECOND, number, player: player.into() })
        });
        stored.collect()
    })
}

#[test]
#[ignore = "needs the game's executable"]
fn folders_are_listed_the_same() {
    let mut loader = Loader::new();
    let place = Place::new("list");
    let folder = Folder::new(&place.0);
    let (mut people, mut quicksaves, mut replaced) = (BTreeSet::new(), 0, 0);
    check(600, &folders(), |files| {
        // On Linux, a file is only found by a name with the same letters. The game makes no others.
        let files = files.into_iter().filter(|(file, _)| !file.ends_with(".FOS"));
        world().files = files.collect();
        place.fill();
        loader.forget();

        let everything = loader.list(0);
        let ours: Vec<_> = folder.saves().unwrap().into_iter().map(|save| save.name).collect();
        prop_assert_eq!(&ours, &everything);

        let mut theirs = loader.characters();
        let mut ours: Vec<_> = folder.characters(&words()).unwrap().iter().map(shown).collect();
        theirs.sort();
        ours.sort();
        prop_assert_eq!(&ours, &theirs);
        people.extend(ours);

        for id in [(0xaa, false, false), (0xaa, false, true), (0xaa, true, true), (0xbb, true, false)] {
            let id = CharacterId { number: id.0, is_survival: id.1, is_modded: id.2 };
            let ours = folder.saves_of(id).unwrap();
            let ours: Vec<_> = ours.into_iter().map(|save| save.name).collect();
            prop_assert_eq!(ours, loader.list(number_of(Some(id))));

            loader.set_character(id, 0);
            let saves = Saves::new(folder.clone(), Settings::default(), id);
            let quicksave = saves.quicksave().unwrap().map(|save| save.name);
            quicksaves += u32::from(quicksave.is_some());
            prop_assert_eq!(quicksave, loader.quicksave());
        }

        // The next autosave replaces the one with its number, or the newest of them if several have it.
        let id = CharacterId { number: 0xaa, is_survival: false, is_modded: true };
        loader.set_character(id, 0);
        let mut saves = Saves::new(folder.clone(), Settings::default(), id);
        for round in 0..4 {
            let scene = Scene {
                player: b"Nora",
                place: b"World",
                level: 5,
                play_time: PlayTime::default(),
                is_survival: false,
                is_modded: true,
                moment: Moment(BEGINNING + (100 + round) * SECOND),
            };
            {
                let mut world = world();
                (world.player, world.place, world.is_modded) = (scene.player.into(), scene.place.into(), true);
                world.now = scene.moment.0;
            }
            loader.save(Kind::Autosave);
            let new = Stored { time: scene.moment.0, number: 0, player: b"Nora".into() };
            let bytes = |number| Stored { number, ..new.clone() }.bytes();
            let before = place.files().len();
            saves.save(Target::Next(Kind::Autosave), &scene, bytes).unwrap();
            let theirs: BTreeSet<_> = world().files.keys().cloned().collect();
            prop_assert_eq!(place.files(), theirs);
            replaced += u32::from(place.files().len() == before);
        }
        Ok(())
    });
    assert_eq!(people.len(), 5, "{people:?}");
    assert!(quicksaves > 100 && replaced > 10, "only {quicksaves} quicksaves and {replaced} replaced autosaves");
}

/// A character as both show it. The game keeps equal names once, whatever the case of their letters.
fn shown(character: &Character) -> (u64, String) {
    (number_of(Some(character.id)), String::from_utf8(character.name.clone()).unwrap())
}

/// Something that the player does.
#[derive(Clone, Copy, Debug)]
enum Deed {
    Save(Kind),
    Named(u8),
    /// The next three say which save, counted from the newest.
    Over(usize),
    Delete(usize),
    Load(usize),
    /// Mods come or go.
    Mods,
    /// The difficulty becomes survival or another one.
    Survival,
    /// A name is typed, which may be the same.
    Name(u8),
    /// The list is opened in a menu.
    List,
}

fn deeds() -> impl Strategy<Value = Vec<Deed>> {
    let deed = prop_oneof![
        8 => select(Kind::ALL.to_vec()).prop_map(Deed::Save),
        4 => Just(Deed::Save(Kind::Autosave)),
        1 => (0u8..2).prop_map(Deed::Named),
        2 => (0usize..8).prop_map(Deed::Over),
        2 => (0usize..8).prop_map(Deed::Delete),
        2 => (0usize..8).prop_map(Deed::Load),
        1 => Just(Deed::Mods),
        1 => Just(Deed::Survival),
        1 => (0u8..2).prop_map(Deed::Name),
        1 => Just(Deed::List),
    ];
    vec(deed, 1..40)
}

/// Both sides of a game that goes on.
struct Session<'a> {
    loader: &'a mut Loader,
    place: &'a Place,
    saves: Saves,
    /// How often another name began another character.
    new_characters: u32,
}

impl Session<'_> {
    fn save(&mut self, target: Target<'_>) {
        let (stored, scene) = {
            let world = world();
            (Stored { time: world.now, number: 0, player: world.player.clone() }, world.scene_parts())
        };
        let scene = Scene {
            player: &stored.player,
            place: &scene.0,
            level: scene.1,
            play_time: scene.2,
            is_survival: scene.3,
            is_modded: scene.4,
            moment: Moment(stored.time),
        };
        let bytes = |number| Stored { number, ..stored.clone() }.bytes();
        let name = self.saves.save(target, &scene, bytes).unwrap();
        self.place.date(&format!("{name}.fos"), stored.time);
    }

    fn chosen(&self, index: usize) -> Option<String> {
        self.saves.folder().saves().unwrap().into_iter().nth(index).map(|save: SaveFile| save.name)
    }

    /// Lets ours look at the folder again, as the game does whenever a menu lists saves. Otherwise ours still knows the
    /// numbers of saves whose names the player made up, which do not say whose they are.
    fn look_again(&mut self) {
        let character = self.saves.character();
        self.saves.play(CharacterId::default());
        self.saves.play(character);
    }

    fn act(&mut self, deed: Deed, next_id: u32) {
        match deed {
            Deed::Save(kind) => {
                self.loader.save(kind);
                self.save(Target::Next(kind));
            }
            Deed::Named(name) => {
                let name = ["mine", "boss"][usize::from(name)];
                self.loader.save_as(name);
                self.save(Target::Named(name));
            }
            Deed::Over(index) => {
                let Some(name) = self.chosen(index) else { return };
                // In the game, the menu only offers saves of who is played. It frees the others too early.
                let id = name::character(&name);
                let (.., is_survival, is_modded) = world().scene_parts();
                let current = CharacterId { is_survival, is_modded, ..self.saves.character() };
                // And it forgets the name of who has only this one, so that another name is no other character.
                let has_others = self.saves.folder().saves_of(current).unwrap().len() > 1;
                match id {
                    Some(id) if id == current && has_others => {
                        self.loader.save_over(&name, number_of(Some(id)));
                        self.look_again();
                    }
                    Some(_) => return,
                    None => self.loader.save_as(&name),
                }
                self.save(Target::Over(&name));
            }
            Deed::Delete(index) => {
                let Some(name) = self.chosen(index) else { return };
                self.loader.delete(&name);
                self.saves.delete(&name).unwrap();
            }
            Deed::Load(index) => {
                // Who plays in a save without an identity is somebody else in the game.
                let Some(name) = self.chosen(index) else { return };
                let Some(id) = name::character(&name) else { return };
                {
                    let mut world = world();
                    (world.is_survival, world.is_modded) = (id.is_survival, id.is_modded);
                    world.player = world.files[&format!("{name}.fos")].player.clone();
                }
                self.loader.load(&name);
                self.saves.loaded(&name, id.is_survival).unwrap();
            }
            Deed::Mods => world().is_modded ^= true,
            Deed::Survival => world().is_survival ^= true,
            Deed::Name(name) => {
                let name = ["Nora", "Nate"][usize::from(name)];
                let known = self.saves.folder().characters(&words()).unwrap();
                let current = known.iter().find(|known| known.id == self.saves.character());
                // The game also knows who was about to save under another identity, and has no save with it yet.
                let id = number_of(Some(self.saves.character()));
                if current.is_some() != self.loader.characters().iter().any(|known| known.0 == id) {
                    return;
                }
                if current.is_some_and(|current| !current.stays_with(name.as_bytes())) {
                    self.new_characters += 1;
                    self.saves.play(CharacterId::new(&known, || next_id));
                }
                world().random = next_id;
                self.loader.type_name(name);
                world().player = name.into();
            }
            Deed::List => {
                self.loader.list(0);
                self.look_again();
            }
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn a_whole_game_leaves_the_same_files() {
    let mut loader = Loader::new();
    let place = Place::new("session");
    let (mut replaced, mut exitsaves, mut new_characters) = (0, 0, 0);
    check(250, &deeds(), |deeds| {
        world().reset(BEGINNING);
        place.fill();
        loader.forget();
        let first = CharacterId { number: 0x77, ..CharacterId::default() };
        loader.set_character(first, 0);
        let saves = Saves::new(Folder::new(&place.0), Settings::default(), first);
        let mut session = Session { loader: &mut loader, place: &place, saves, new_characters: 0 };
        for (deed, step) in deeds.iter().zip(1..) {
            world().now += SECOND;
            world().play_time += 61_000;
            let before = place.files().len();
            session.act(*deed, 0x1000 + step);
            let theirs: BTreeSet<_> = world().files.keys().cloned().collect();
            prop_assert_eq!(&place.files(), &theirs, "after {:?} in {:?}", deed, &deeds);
            replaced += u32::from(matches!(deed, Deed::Save(Kind::Autosave)) && theirs.len() == before);

            // Nothing is ever loaded again that is gone, and that is where the two differ.
            let last = session.loader.last().filter(|last| theirs.contains(&format!("{last}.fos")));
            exitsaves += u32::from(matches!(deed, Deed::Load(_)) && theirs.len() < before);
            if last.is_some() {
                prop_assert_eq!(session.saves.last(), last.as_deref(), "after {:?} in {:?}", deed, &deeds);
            }
        }
        new_characters += session.new_characters;
        // The numbers in the files, which the next ones follow.
        for save in session.saves.folder().saves().unwrap() {
            let number = session.saves.folder().summary(&save).unwrap().number;
            prop_assert_eq!(number, world().files[&format!("{}.fos", save.name)].number, "in {:?}", &deeds);
        }
        Ok(())
    });
    let counts = [replaced, exitsaves, new_characters];
    assert!(replaced > 50 && exitsaves > 2 && new_characters > 10, "too few of something: {counts:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn the_game_loses_the_second_quicksave_of_a_second() {
    let mut loader = Loader::new();
    world().reset(BEGINNING);
    loader.forget();
    loader.set_character(CharacterId { number: 0x77, ..CharacterId::default() }, 0);
    loader.save(Kind::Quicksave);
    assert_eq!(world().files.len(), 1);
    loader.save(Kind::Quicksave);
    // Only the backup is left. Ours keeps the save, as the tests of `f4_save::files` show.
    assert!(world().files.keys().all(|file| file.ends_with(".bak")), "{:?}", world().files.keys());
}

#[test]
#[ignore = "needs the game's executable"]
fn the_game_forgets_to_look_for_a_number() {
    let mut loader = Loader::new();
    world().reset(BEGINNING);
    let id = CharacterId { number: 0x77, ..CharacterId::default() };
    let old = Stored { time: BEGINNING, number: 7, player: b"Nora".into() };
    world().files.insert("Save7_00000077_4E_World_000102_20300101000000_5_2.fos".into(), old);
    loader.forget();
    loader.set_character(id, 0);
    loader.save_as_first("mine");
    // Ours gives it 8, as the test `numbers_go_on_from_the_newest` of `f4_save::files` shows.
    assert_eq!(world().files["mine.fos"].number, 0);
    loader.save(Kind::Manual);
    assert_eq!(world().files.keys().filter(|file| file.starts_with("Save1_")).count(), 1);
}

/// What the game asks or says while it loads a save.
fn ask(loader: &mut Loader, save: &str, missing: &[&str], agreed: Agreed) -> Option<String> {
    world().missing = missing.iter().map(|plugin| (*plugin).to_owned()).collect();
    world().asked = None;
    loader.load_asking(save, !agreed.to_mods, agreed.to_missing_plugins);
    world().asked.take()
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_questions_come_before_loading() {
    let words = "This save relies on content that is no longer present. Some objects may no longer be available. \
                 Continue Loading?";
    let mut loader = Loader::new();
    let plugins: Vec<_> = (0..12).map(|number| format!("Mod{number}.esp")).collect();
    let mut questions = BTreeSet::new();
    for save in
        ["Save1_0000000A_4E_W_000102_20300101000000_5_2", "Save1_0000000AM4E_W_000102_20300101000000_5_2", "mine"]
    {
        for (has_mods, count) in [(false, 0), (true, 0), (false, 1), (true, 9), (false, 10), (true, 12)] {
            for agreed in [(false, false), (true, false), (false, true), (true, true)] {
                let agreed = Agreed { to_mods: agreed.0, to_missing_plugins: agreed.1 };
                let missing: Vec<_> = plugins[..count].iter().map(String::as_str).collect();
                world().reset(BEGINNING);
                world().is_modded = has_mods;
                world().files.insert(format!("{save}.fos"), Stored::default());
                loader.forget();
                let theirs = ask(&mut loader, save, &missing, agreed);

                let of_save = missing.iter().map(|plugin| plugin.as_bytes());
                let ours = Question::before_loading(save, has_mods, of_save, |_| false, agreed);
                questions.insert(ours.as_ref().map(mem::discriminant).map(|kind| format!("{kind:?}")));
                let ours = ours.map(|question| match question {
                    Question::WithMods => "$LoadVanillaSaveWithMods".to_owned(),
                    Question::WithoutPlugins(missing) => missing_plugins_text(words, &missing, |_| None),
                });
                assert_eq!(ours, theirs, "{save}, {has_mods}, {count}, {agreed:?}");
            }
        }
    }
    assert_eq!(questions.len(), 3);
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_forbid_saving() {
    let mut loader = Loader::new();
    loader.really_ask_for_obstacles();
    assert_eq!(loader.allows(Obstacles::empty(), 0), [true; 2]);
    // One bit at a time. `iter` would give what has a name of its own for several.
    for obstacle in (0..u32::BITS).filter_map(|bit| Obstacles::from_bits(1 << bit)) {
        for way in 0..Loader::ways(obstacle) {
            let ours = [obstacle.allow_saving(), obstacle.allow_loading()];
            assert_ne!(ours, [true; 2], "{obstacle:?}");
            assert_eq!(ours, loader.allows(obstacle, way), "saving and loading, {obstacle:?} {way}");
        }
    }
}

/// What a request is in the game.
const REQUESTS: [(Request, u32); 11] = [
    (Request::AUTOSAVE, 0x1),
    (Request::SAVE, 0x2),
    (Request::LOAD_LAST, 0x4),
    (Request::QUICKSAVE, 0x8),
    (Request::QUICKLOAD, 0x10),
    (Request::LOAD_CHOSEN, 0x40),
    (Request::LOAD_WITHOUT_PLUGINS, 0x100),
    (Request::NEW_PICTURE, 0x2000),
    (Request::LEAVE_TO_MENU, 0x4000),
    (Request::LOAD_WITH_MODS, 0x8000),
    (Request::LEAVE_TO_DESKTOP, 0x1_0000),
];

#[test]
#[ignore = "needs the game's executable"]
fn requests_are_done_in_the_same_frames() {
    let mut loader = Loader::new();
    loader.only_write_down_actions();
    let mut seen = BTreeSet::new();
    let frames = vec((prop::option::weighted(0.5, 0..REQUESTS.len()), any::<bool>()), 1..30);
    check(3_000, &frames, |frames| {
        loader.forget();
        let mut requests = Requests::default();
        for (request, can_save) in frames {
            world().can_save = can_save;
            world().actions.clear();
            let mut ours = Vec::new();
            if let Some(index) = request {
                let (request, number) = REQUESTS[index];
                let mut obstacles = if can_save { Obstacles::empty() } else { Obstacles::VATS };
                obstacles.set(Obstacles::ABOUT_TO_SAVE, requests.waits());
                ours.extend(requests.add(request, obstacles).map(Action::Tell));
                loader.request(number);
            }
            ours.extend(requests.update());
            loader.update();
            let theirs = world().actions.clone();
            prop_assert_eq!(&ours, &theirs);
            seen.extend(ours.iter().map(|action| format!("{action:?}")));
        }
        Ok(())
    });
    assert!(seen.contains(&format!("{:?}", Action::Tell(Notice::Quickloading))));
    assert_eq!(seen.len(), 15, "{seen:?}");
}

/// The saves in `private/saves`, or in the folder that `F4_SAVES` names. Tests only read them.
fn owners_folder() -> PathBuf {
    env::var_os("F4_SAVES")
        .map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../private/saves"), PathBuf::from)
}

#[test]
#[ignore = "needs saves of the game"]
fn the_owners_saves_are_listed() {
    let folder = Folder::new(owners_folder());
    let saves = folder.saves().unwrap();
    assert!(saves.len() >= 4, "only {} saves", saves.len());
    assert!(saves.is_sorted_by(|a, b| a.changed >= b.changed));
    for save in &saves {
        let summary = folder.summary(save).unwrap();
        summary.check_version().unwrap();
        let data = folder.read(&save.name).unwrap();
        let whole = Save::read(&data).unwrap();
        let header = whole.header;
        // Not with `assert_eq`, which would print names.
        assert!(summary.player == header.name && summary.play_time == header.play_time, "other texts");
        let place = if Kind::of(&save.name).is_some() { header.place } else { save.name.as_bytes() };
        assert!(summary.place == place && summary.race == header.race, "other texts");
        assert_eq!((summary.version, summary.number, summary.level), (header.version, header.number, header.level));
        assert_eq!((summary.sex, summary.moment), (header.sex, Moment(header.time)));
        let experience = [summary.experience, summary.needed_experience].map(f32::to_bits);
        assert_eq!(experience, [header.experience, header.needed_experience].map(f32::to_bits));
        assert_eq!(summary.picture_size, [whole.picture.width, whole.picture.height]);
        assert!(whole.picture.width > 0, "no picture");
        assert!(folder.picture(save, &summary).unwrap() == whole.picture.pixels, "another picture");
    }
}

/// Calls a function of the game with the manager and nothing else.
type WithManager = unsafe extern "win64" fn(*const Memory);

/// Text for the game, which ends with a zero byte.
fn text_for_game(text: impl Into<Vec<u8>>) -> CString {
    CString::new(text).unwrap()
}

/// Nothing, for arguments that the game does not look at.
const NOTHING: *const c_void = ptr::null();

/// Text that the game gives.
///
/// # Safety
///
/// As for [`game::text`].
unsafe fn text_of_game(text: *const u8) -> String {
    // SAFETY: the caller vouches for it.
    unsafe { game::text(text) }
}
