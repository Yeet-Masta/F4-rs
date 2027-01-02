//! Which event triggers what: the files of the owner, and made-up ones.

use std::{
    cell::Cell,
    collections::HashMap,
    ffi::{CStr, c_char},
};

use f4_core::{name::Name, random::Random};
use f4_gameplay::triggers::{Answers, Trigger};
use f4_oracle::{
    data::{archives, path_of},
    game::{Game, game},
};

use super::{
    call,
    handlers::handlers,
    memory::{Patch, at, name, stand_ins, write, zeros},
    stage::chance,
    streams::with_stream,
};

thread_local! {
    /// The addresses of pointers to the streams for both files, or 0 if there is no such file.
    static STREAMS: Cell<[usize; 2]> = const { Cell::new([0; 2]) };
    /// What the game has for everybody, which the second of its two readers asks a dictionary for.
    static FOR_EVERYBODY: Cell<usize> = const { Cell::new(0) };
}

stand_ins! { functions:
    0x1_41b7_d440 open(path: *const c_char, to: &mut usize, _: bool, _: usize) -> u32 {
        // SAFETY: the game passes a path.
        let path = unsafe { CStr::from_ptr(path) }.to_str().expect("a path").replace('/', "\\");
        let place = [Answers::EVERYBODY, Answers::PLAYER].iter().position(|own| own.eq_ignore_ascii_case(&path));
        let stream = STREAMS.get()[place.unwrap_or_else(|| panic!("{path}"))];
        if stream == 0 {
            return 1;
        }
        // SAFETY: the address of a pointer to a stream, which counts above its lowest 12 bits who knows it.
        unsafe {
            *to = at(stream);
            write(*to + 0xc, at::<u32>(*to + 0xc) + 0x1000);
        }
        0
    }
    0x1_40df_5bf0 find_answers(_: usize, wanted: usize, to: &mut usize) -> bool {
        let found = if name(wanted) == Name::new("ActorResponse") { FOR_EVERYBODY.get() } else { 0 };
        // A file that is not there changes nothing, as in the original.
        if found != 0 {
            // SAFETY: an object that counts who knows it.
            unsafe { write(found + 8, at::<u32>(found + 8) + 1) };
            *to = found;
        }
        found != 0
    }
}

/// A table of the game with names, and what belongs to them.
fn table(table: usize) -> Vec<(Name, usize)> {
    // SAFETY: a table of the game, with its size and its entries.
    unsafe {
        let (size, entries): (u32, usize) = (at(table + 0x4), at(table + 0x20));
        let entries = (0..size as usize).map(|place| entries + place * 0x18).filter(|_| entries != 0);
        entries.filter(|entry| at::<usize>(entry + 0x10) != 0).map(|entry| (name(entry), at(entry + 8))).collect()
    }
}

/// What the game has read from one file.
struct Read {
    triggers: HashMap<Name, Trigger>,
    backup: usize,
}

/// The names of handlers, by the tables of their classes.
type Classes = HashMap<usize, Trigger>;

fn read(answers: usize, classes: &Classes) -> Read {
    let triggers = table(answers + 0x18).into_iter().map(|(event, handler)| {
        // SAFETY: a handler begins with its table.
        (event, classes[&unsafe { at::<usize>(handler) }])
    });
    // SAFETY: what the game has made.
    Read { triggers: triggers.collect(), backup: unsafe { at(answers + 0x40) } }
}

/// The text of one file, or nothing if there is none.
type File<'a> = Option<&'a [u8]>;

/// Lets the game read both files, and compares what it finds for these events.
fn compare(game: &Game, classes: &Classes, files: [File<'_>; 2], events: &[Name]) -> usize {
    // The dictionaries of handlers and of answers, and a list of no answers.
    let (handlers, map) = (zeros(0x100), zeros(0x40));
    call!(game, 0x1_40f6_5fa0, fn(usize, u32) -> usize, handlers + 0x20, 0);
    call!(game, 0x1_40f6_5fa0, fn(usize, u32) -> usize, map + 0x8, 0);
    // SAFETY: a global of the game.
    unsafe { *game.global::<usize>(0x1_45ad_6210) = handlers };

    let [everybody, player] = files.map(Option::unwrap_or_default);
    let (everybodys, players) = with_stream(game, everybody, |everybody| {
        with_stream(game, player, |player| {
            let streams = [(files[0], everybody), (files[1], player)];
            STREAMS.set(streams.map(|(file, stream)| if file.is_some() { stream } else { 0 }));
            call!(game, 0x1_40f6_4710, fn(usize, usize), 0, map);
            let loaded: HashMap<Name, usize> = table(map + 0x8).into_iter().collect();
            let find = |name| loaded.get(&Name::new(name)).copied().unwrap_or(0);
            let (everybodys, players) = (find("ActorResponse"), find("PlayerCharacterResponse"));

            // The other reader, which asks the dictionary for the backup, has the same.
            FOR_EVERYBODY.set(everybodys);
            let mut again = 0usize;
            // SAFETY: the name that the game has for the file, as a global.
            let file = game.global::<usize>(0x1_458d_5118).addr();
            call!(game, 0x1_40f6_46f0, fn(usize, usize, &mut usize), 0, file, &mut again);
            assert_eq!(again == 0, players == 0);
            if again != 0 {
                let (again, before) = (read(again, classes), read(players, classes));
                assert_eq!(again.triggers, before.triggers);
                assert_eq!(again.backup, before.backup);
            }
            (everybodys, players)
        })
    });
    let about = || {
        let [everybody, player] = files.map(|file| file.map(String::from_utf8_lossy));
        format!("everybody: {everybody:#?}\nplayer: {player:#?}")
    };
    let none = || Read { triggers: HashMap::new(), backup: 0 };
    let theirs = [everybodys, players].map(|answers| if answers == 0 { none() } else { read(answers, classes) });
    assert!(theirs[1].backup == 0 || theirs[1].backup == everybodys);
    assert_eq!(theirs[0].backup, 0);

    let ours = Answers::read(files[0], files[1]);
    let mut found = 0;
    for event in events {
        let for_everybody = theirs[0].triggers.get(event).copied();
        let backup = for_everybody.filter(|_| theirs[1].backup != 0);
        let for_player = theirs[1].triggers.get(event).copied().or(backup);
        assert_eq!(ours.find(*event, false), for_everybody, "{event}\n{}", about());
        assert_eq!(ours.find(*event, true), for_player, "{event} of the player\n{}", about());
        found += usize::from(for_everybody.is_some()) + usize::from(for_player.is_some());
    }
    found
}

/// The handlers of the game, and functions that stand in for where files come from.
fn prepare(game: &mut Game) -> (Classes, Patch) {
    let handlers = handlers(game);
    let classes = Trigger::ALL.iter().map(|trigger| {
        // SAFETY: a handler begins with its table.
        (unsafe { at(handlers[&Name::new(trigger.name())]) }, *trigger)
    });
    let classes = classes.collect();
    for (place, text) in [(0x1_458d_5110, "ActorResponse"), (0x1_458d_5118, "PlayerCharacterResponse")] {
        // SAFETY: the names that the game makes when it starts, as globals.
        unsafe { *game.global::<usize>(place) = at(super::memory::pooled(game, text)) };
    }
    (classes, Patch::new(game, &functions()))
}

/// The owner's two files.
pub fn owners_files() -> [Vec<u8>; 2] {
    let archives = archives();
    [Answers::EVERYBODY, Answers::PLAYER].map(|wanted| {
        let mut entries = archives
            .iter()
            .filter(|(path, _)| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("Fallout4 - ")))
            .flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)));
        let (archive, entry) =
            entries.find(|(_, entry)| path_of(entry).eq_ignore_ascii_case(wanted)).expect("a file of the game");
        archive.read(entry).expect("its contents")
    })
}

/// The events that files name, in any order.
fn events_in(files: &[Vec<u8>]) -> Vec<Name> {
    let text = files.iter().map(|file| String::from_utf8_lossy(file)).collect::<Vec<_>>().join("\n");
    text.lines().filter_map(|line| line.split([' ', ':']).find(|word| !word.is_empty())).map(Name::new).collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_same_events_trigger_the_same() {
    let files = owners_files();
    let events = events_in(&files);
    let mut game = game();
    let (classes, _patch) = prepare(&mut game);
    let found = compare(&game, &classes, [Some(&files[0]), Some(&files[1])], &events);
    // 131 events for everybody, which the player has too, and some of their own.
    println!("{} events, {found} answers", events.len());
    assert!(found > 270, "{found}");
    compare(&game, &classes, [Some(&files[0]), None], &events);
    compare(&game, &classes, [None, Some(&files[1])], &events);
    compare(&game, &classes, [None, None], &events);
}

/// A made-up file.
fn random_file(random: &mut Random) -> Vec<u8> {
    const EVENTS: [&str; 6] = ["weaponFire", "WEAPONFIRE", "HitFrame", "sneakState", "a", "Exit"];
    const GAPS: [&str; 6] = [" : ", " : ", " : ", " :  ", "  :", "::x"];
    const ENDS: [&str; 5] = ["\r\n", "\r\n", "\n", " \t\r\n", "\r\n\r\n"];
    const STARTS: [&str; 6] = ["", "", "", " ", ": ", "\r"];
    let pick = |random: &mut Random, list: &[&'static str]| list[random.below(list.len() as u32) as usize];
    let mut file = String::new();
    for _ in 0..random.below(12) {
        let handler = if chance(random, 8) {
            "NoSuchHandler"
        } else {
            Trigger::ALL[random.below(Trigger::ALL.len() as u32) as usize].name()
        };
        let handler = if chance(random, 5) { handler.to_uppercase() } else { handler.to_owned() };
        file += pick(random, &STARTS);
        if chance(random, 6) {
            file += "BackupResponse : ";
            file += pick(random, &["ActorResponse", "ActorResponse", "PlayerCharacterResponse", "Nobody"]);
        } else {
            file += pick(random, &EVENTS);
            file += pick(random, &GAPS);
            file += &handler;
        }
        file += pick(random, &ENDS);
    }
    if chance(random, 3) {
        file.truncate(file.trim_end().len());
    }
    file.into_bytes()
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_files_are_read_the_same() {
    let mut game = game();
    let (classes, _patch) = prepare(&mut game);
    let mut random = Random::new(5);
    let events = ["weaponFire", "HitFrame", "sneakState", "a", "Exit", "BackupResponse", "none"].map(Name::new);
    let mut found = 0;
    for _ in 0..4_000 {
        let files = [random_file(&mut random), random_file(&mut random)];
        found += compare(&game, &classes, files.each_ref().map(|file| Some(&file[..])), &events);
    }
    assert!(found > 10_000, "{found}");
}
