use std::{
    env, fs,
    path::PathBuf,
    process,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, SystemTime},
};

use super::{
    CharacterId, Folder, Kind, Moment, NameWords, PlayTime, Problem, SaveFile, Saves, Scene, Settings, Target, name,
};

/// A folder of its own for a test, which goes away with it.
struct Place(PathBuf);

impl Place {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("f4-saves-{}-{number}", process::id()));
        Self(path)
    }

    fn folder(&self) -> Folder {
        Folder::new(&self.0)
    }

    /// Puts a file there that was changed so many seconds after the others began.
    fn put(&self, file: &str, data: &[u8], seconds: u64) {
        fs::create_dir_all(&self.0).unwrap();
        fs::write(self.0.join(file), data).unwrap();
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(2_000_000_000 + seconds);
        fs::File::options().write(true).open(self.0.join(file)).unwrap().set_modified(time).unwrap();
    }

    fn files(&self) -> Vec<String> {
        let mut files: Vec<_> =
            fs::read_dir(&self.0).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
        files.sort();
        files
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        // It may never have been made.
        fs::remove_dir_all(&self.0).ok();
    }
}

/// The beginning of a save, written down after the code that saves in the original.
fn save_of(player: &str, version: u32, number: u32) -> Vec<u8> {
    let text = |text: &str| [&(text.len() as u16).to_le_bytes()[..], text.as_bytes()].concat();
    let block = [
        &version.to_le_bytes()[..],
        &number.to_le_bytes(),
        &text(player),
        &[7, 0, 0, 0],
        &text("Sanctuary"),
        &text("0d.1h"),
        &text("HumanRace"),
        // A woman with 1.0 of 2.0 experience.
        &[1, 0, 0, 0, 0x80, 0x3f, 0, 0, 0, 0x40],
        &[9, 0, 0, 0, 0, 0, 0, 0],
        // Two pixels beside each other.
        &[2, 0, 0, 0, 1, 0, 0, 0],
    ]
    .concat();
    [b"FO4_SAVEGAME", &(block.len() as u32).to_le_bytes()[..], &block, b"RGBArgba", b"and the rest"].concat()
}

const NORA: CharacterId = CharacterId { number: 0xab, is_survival: false, is_modded: false };

fn scene(seconds: u64) -> Scene<'static> {
    Scene {
        player: b"Nora",
        place: b"Commonwealth",
        level: 7,
        play_time: PlayTime::default(),
        is_survival: false,
        is_modded: false,
        moment: Moment(seconds * 10_000_000),
    }
}

fn saves(place: &Place) -> Saves {
    Saves::new(place.folder(), Settings::default(), NORA)
}

/// Saves, and sets the time of the file so that it does not depend on how fast the test is.
fn save(saves: &mut Saves, place: &Place, target: Target<'_>, seconds: u64) -> String {
    let name = saves.save(target, &scene(seconds), |number| save_of("Nora", 15, number)).unwrap();
    let data = fs::read(place.0.join(format!("{name}.fos"))).unwrap();
    place.put(&format!("{name}.fos"), &data, seconds);
    name
}

fn names(list: &[SaveFile]) -> Vec<&str> {
    list.iter().map(|save| save.name.as_str()).collect()
}

#[test]
fn saves_are_listed_from_the_newest() {
    let place = Place::new();
    assert_eq!(place.folder().saves().unwrap(), []);
    for (file, seconds) in [("b.fos", 1), ("a.fos", 1), ("new.FOS", 3), ("old.fos", 0)] {
        place.put(file, b"x", seconds);
    }
    for file in ["c.fos.bak", "c.fos.tmp", ".fos", "fos", "c.txt"] {
        place.put(file, b"x", 9);
    }
    place.put("empty.fos", b"", 9);
    assert_eq!(names(&place.folder().saves().unwrap()), ["new", "a", "b", "old"]);
}

#[test]
fn a_summary_has_what_the_file_says() {
    let place = Place::new();
    place.put("Save4_000000AB_4E.fos", &save_of("Nora", 15, 4), 0);
    place.put("boss.fos", &save_of("Nora", 16, 5), 1);
    let folder = place.folder();
    let list = folder.saves().unwrap();

    let summary = folder.summary(&list[1]).unwrap();
    assert_eq!((summary.version, summary.number, summary.level, summary.sex), (15, 4, 7, 1));
    assert_eq!((summary.player.as_slice(), summary.place.as_slice()), (&b"Nora"[..], &b"Sanctuary"[..]));
    assert_eq!((summary.play_time.as_slice(), summary.race.as_slice()), (&b"0d.1h"[..], &b"HumanRace"[..]));
    assert_eq!((summary.experience, summary.needed_experience, summary.moment), (1.0, 2.0, Moment(9)));
    assert_eq!(folder.picture(&list[1], &summary).unwrap(), b"RGBArgba");
    summary.check_version().unwrap();

    let summary = folder.summary(&list[0]).unwrap();
    assert_eq!(summary.place, b"boss");
    assert!(matches!(summary.check_version(), Err(Problem::TooNew(16))));
}

#[test]
fn a_broken_save_says_so() {
    let place = Place::new();
    let good = save_of("Nora", 15, 1);
    place.put("0old.fos", &save_of("Nora", 10, 1), 0);
    place.put("1cut.fos", &good[..40], 0);
    place.put("2other.fos", b"FO3_SAVEGAME and more", 0);
    place.put("3short.fos", b"FO4", 0);
    place.put("4picture.fos", &good[..good.len() - 13], 0);
    let folder = place.folder();
    let list = folder.saves().unwrap();
    assert!(matches!(folder.summary(&list[0]), Err(Problem::TooOld(10))));
    assert!(matches!(folder.summary(&list[1]), Err(Problem::Broken(_))));
    assert!(matches!(folder.summary(&list[2]), Err(Problem::Broken(_))));
    assert!(matches!(folder.summary(&list[3]), Err(Problem::Io(_))));
    let summary = folder.summary(&list[4]).unwrap();
    folder.picture(&list[4], &summary).unwrap_err();
}

#[test]
fn everybody_with_saves_is_there_once() {
    let words = NameWords { modded: b"Modded".into(), survival: b"Survival".into(), nobody: b"Player Name".into() };
    let place = Place::new();
    for (file, player, seconds) in [
        ("Save1_000000AB_.fos", "Nora", 1),
        ("Save2_000000AB_.fos", "Nora", 5),
        ("Save1_000000ABM4E.fos", "Nora", 3),
        ("Save1_000000CD_.fos", "Nate", 4),
        ("Save1_000000EF_.fos", "Player Name", 6),
        ("boss.fos", "Cait", 7),
    ] {
        place.put(file, &save_of(player, 15, 1), seconds);
    }
    place.put("Save9_000000AA_.fos", b"broken", 9);
    let characters = place.folder().characters(&words).unwrap();
    let characters: Vec<_> =
        characters.iter().map(|character| (character.id.number, str::from_utf8(&character.name).unwrap())).collect();
    assert_eq!(characters, [(0xab, "Nora"), (0xcd, "Nate"), (0xab, "Nora [Modded]")]);
}

#[test]
fn only_a_few_autosaves_stay() {
    let place = Place::new();
    let mut saves = saves(&place);
    let written: Vec<_> = (0..5).map(|time| save(&mut saves, &place, Target::Next(Kind::Autosave), time)).collect();
    assert_eq!(written.iter().map(|name| name::number(name)).collect::<Vec<_>>(), [1, 2, 3, 1, 2]);
    let list = place.folder().saves().unwrap();
    assert_eq!(names(&list), [&*written[4], &written[3], &written[2]]);

    // After a new start, the files say the same.
    let mut saves = self::saves(&place);
    let name = save(&mut saves, &place, Target::Next(Kind::Autosave), 5);
    assert_eq!(name::number(&name), 3);
    assert_eq!(names(&place.folder().saves().unwrap()), [&*name, &written[4], &written[3]]);
}

#[test]
fn the_newest_of_two_equal_autosaves_is_replaced() {
    let place = Place::new();
    for (file, seconds) in
        [("Autosave1_000000AB_1.fos", 1), ("Autosave1_000000AB_2.fos", 2), ("Autosave3_000000AB_.fos", 3)]
    {
        place.put(file, &save_of("Nora", 15, 1), seconds);
    }
    let mut saves = saves(&place);
    let name = save(&mut saves, &place, Target::Next(Kind::Autosave), 4);
    let left = [&*name, "Autosave3_000000AB_", "Autosave1_000000AB_1"];
    assert_eq!(names(&place.folder().saves().unwrap()), left);
}

#[test]
fn a_new_quicksave_replaces_the_old_one() {
    let place = Place::new();
    let mut saves = saves(&place);
    save(&mut saves, &place, Target::Next(Kind::Manual), 0);
    save(&mut saves, &place, Target::Next(Kind::Quicksave), 1);
    let quicksave = save(&mut saves, &place, Target::Next(Kind::Quicksave), 2);
    let exitsave = save(&mut saves, &place, Target::Next(Kind::Exitsave), 3);
    assert_eq!(place.folder().saves().unwrap().len(), 3);
    assert_eq!(saves.quicksave().unwrap().unwrap().name, quicksave);
    assert_eq!(saves.last(), Some(&*exitsave));
}

#[test]
fn two_quicksaves_in_the_same_second_leave_one() {
    let place = Place::new();
    let mut saves = saves(&place);
    let name = save(&mut saves, &place, Target::Next(Kind::Quicksave), 1);
    assert_eq!(save(&mut saves, &place, Target::Next(Kind::Quicksave), 1), name);
    // The original writes the second and then deletes it as the old one.
    assert_eq!(names(&place.folder().saves().unwrap()), [&*name]);
}

#[test]
fn numbers_go_on_from_the_newest() {
    let place = Place::new();
    place.put("Save7_000000AB_.fos", &save_of("Nora", 15, 7), 1);
    place.put("boss_000000AB_.fos", &save_of("Nora", 15, 12), 2);
    place.put("Save90_000000CD_.fos", &save_of("Nate", 15, 90), 3);
    let mut saves = saves(&place);
    let name = save(&mut saves, &place, Target::Next(Kind::Manual), 4);
    assert_eq!(name::number(&name), 13);
    let list = place.folder().saves().unwrap();
    assert_eq!(place.folder().summary(&list[0]).unwrap().number, 13);
    save(&mut saves, &place, Target::Named("mine"), 5);
    assert_eq!(name::number(&save(&mut saves, &place, Target::Next(Kind::Manual), 6)), 15);
}

#[test]
fn the_player_saves_over_an_older_save() {
    let place = Place::new();
    let mut saves = saves(&place);
    let old = save(&mut saves, &place, Target::Next(Kind::Quicksave), 1);
    let new = save(&mut saves, &place, Target::Over(&old), 2);
    assert_eq!(Kind::of(&new), Some(Kind::Manual));
    assert_eq!(names(&place.folder().saves().unwrap()), [&*new]);

    save(&mut saves, &place, Target::Named("mine"), 3);
    save(&mut saves, &place, Target::Over("mine"), 4);
    assert_eq!(names(&place.folder().saves().unwrap()), ["mine", &new]);
    assert!(place.files().contains(&"mine.fos.bak".to_owned()));
}

#[test]
fn older_versions_move_on() {
    let place = Place::new();
    let folder = place.folder();
    for data in [b"1", b"2", b"3", b"4"] {
        folder.write("mine", data, 2).unwrap();
    }
    assert_eq!(place.files(), ["mine.fos", "mine.fos.bak", "mine.fos.bak.bak"]);
    let read = |file: &str| fs::read(place.0.join(file)).unwrap();
    assert_eq!([read("mine.fos"), read("mine.fos.bak"), read("mine.fos.bak.bak")], [b"4", b"3", b"2"]);
    folder.write("mine.fos", b"5", 0).unwrap();
    assert_eq!([read("mine.fos"), read("mine.fos.bak")], [b"5", b"3"]);
}

#[test]
fn mods_begin_numbers_of_their_own() {
    let place = Place::new();
    let mut saves = saves(&place);
    save(&mut saves, &place, Target::Next(Kind::Manual), 0);
    save(&mut saves, &place, Target::Next(Kind::Manual), 1);
    let modded = Scene { is_modded: true, ..scene(2) };
    let name = saves.save(Target::Next(Kind::Manual), &modded, |number| save_of("Nora", 15, number)).unwrap();
    assert_eq!(name::number(&name), 1);
    assert_eq!(name::character(&name), Some(CharacterId { is_modded: true, ..NORA }));
    assert_eq!(saves.character(), CharacterId { is_modded: true, ..NORA });
}

#[test]
fn survival_goes_on_from_an_exitsave_only_once() {
    let place = Place::new();
    let files = ["Save1_000000ABS4E.fos", "Save2_000000ABS4E.fos", "Exitsave0_000000ABS4E.fos"];
    for (seconds, file) in (0..).zip(files) {
        place.put(file, &save_of("Nora", 15, 1), seconds);
    }
    let mut saves = saves(&place);
    let exitsave = "Exitsave0_000000ABS4E";
    saves.loaded(exitsave, false).unwrap();
    assert_eq!((saves.last(), place.files().len()), (Some(exitsave), 3));
    assert!(saves.character().is_survival);
    saves.loaded(exitsave, true).unwrap();
    assert_eq!((saves.last(), place.files().len()), (Some("Save2_000000ABS4E"), 2));
}

#[test]
fn a_deleted_save_is_not_the_last_one() {
    let place = Place::new();
    let mut saves = saves(&place);
    let first = save(&mut saves, &place, Target::Next(Kind::Manual), 0);
    let second = save(&mut saves, &place, Target::Next(Kind::Manual), 1);
    saves.delete(&first).unwrap();
    assert_eq!(saves.last(), Some(&*second));
    saves.delete(&second).unwrap();
    assert_eq!(saves.last(), None);
    saves.delete(&second).unwrap_err();
}
