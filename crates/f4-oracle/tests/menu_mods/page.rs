//! Players on the page with mods, in both menus at once.

use std::{collections::BTreeMap, env, fmt::Debug};

use f4_core::{name::Name, random::Random};
use f4_oracle::{game::game, scaleform::Files};
use f4_ui::{
    Menu, Movie, Object, Value,
    menu::MenuKind,
    menus::{
        main::{self, MainMenu},
        mods::About,
        pause::{self, PauseMenu},
    },
    movie::{Input, Nobody},
    objects,
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    areas::Shown,
    border::{Hand, NOW, World, change_world, heard},
    disk::{Folder, Mods, any_mods},
    ours::{Engine, Ours},
    player::Running,
    plugins,
    theirs::{self, MAIN, PAUSE, Theirs},
};

/// The lists on the page.
const LIST: &str = "LibraryPage_mc.List_mc";
const OPTIONS: &str = "AccountSettingsPage_mc.List_mc";

/// Where the movie with the page is in the menu, and the page itself. The menu keeps its loader to itself, but shows it.
pub fn find_page(movie: &mut Running) -> Option<(String, Object)> {
    const HOLDER: &str = "ModManager_mc";
    let holder = movie.variable(&format!("root1.Menu_mc.{HOLDER}")).object()?.clone();
    let loader = movie.invoke(&holder, "getChildAt", &[0.into()], &mut Nobody).object()?.clone();
    let page = movie.member(&loader, "content").object()?.clone();
    let [loader, name] = [&loader, &page].map(|object| movie.member(object, "name").text().to_string());
    Some((format!("{HOLDER}.{loader}.{name}"), page))
}

/// Chooses a line of a list on the page. The movies have other names for the same page.
fn choose(movie: &mut Running, list: &str, line: u32) -> Hand {
    let (page, _) = find_page(movie).expect("the page is open");
    Hand::Line { list: format!("{page}.{list}").leak(), line }
}

const ENTER: u32 = 13;
const UP: u32 = 38;
const DOWN: u32 = 40;

/// Both menus, with the same mods on the disk.
struct Pair {
    ours: Ours,
    theirs: Theirs,
    folders: [Folder; 2],
    /// Whether this is the main menu. In the one that stops the game, one can only look.
    is_main: bool,
    /// All that happened, for an error.
    steps: Vec<String>,
}

/// A line of the list: name, text, size, whether it is on, and whether it cannot be used.
type Line = (String, String, f64, bool, bool);

/// The lines of the list in the movie in their order, and which one is chosen.
fn lines(movie: &mut Running) -> (Vec<Line>, Value) {
    let (_, page) = find_page(movie).expect("the page is open");
    let list = objects::find(movie, &page, LIST).object().expect("the page has a list").clone();
    let entries = movie.member(&list, "entryList").object().expect("the list has lines").clone();
    let entries = movie.elements(&entries);
    let read = |entry: &Value| {
        let entry = entry.object().expect("a line is an object");
        let mut member = |name| movie.member(entry, name);
        let [name, text] = ["filename", "text"].map(|name| member(name).text().to_string());
        let size = match member("fileSizeDisplay") {
            Value::Number(size) => size,
            other => panic!("the size is {other:?}"),
        };
        let has_place = member("sortIndex") != Value::Undefined;
        let is_unusable = member("disabled").is_true();
        assert_eq!(has_place, !is_unusable, "{name}");
        (name, text, size, member("checked").is_true(), is_unusable)
    };
    let lines = entries.iter().map(read).collect();
    (lines, movie.member(&list, "selectedIndex"))
}

/// Whether something on the page is true.
fn is_true(movie: &mut Running, path: &str) -> bool {
    let Some((_, page)) = find_page(movie) else { return false };
    objects::find(movie, &page, path).is_true()
}

/// The files of a folder. `Plugins.txt` comes without the stars of plugins that cannot be used: if a mod goes by its
/// manifest, the original keeps them until the next change, although it does not load those plugins.
fn files(folder: &Folder, unusable: &[String]) -> BTreeMap<String, Vec<u8>> {
    let mut files = folder.contents();
    if let Some(text) = files.get_mut("player/Plugins.txt") {
        let lines = std::str::from_utf8(text).unwrap().lines();
        let without = lines.map(|line| match line.strip_prefix('*') {
            Some(name) if unusable.iter().any(|other| other == name) => name,
            _ => line,
        });
        *text = without.collect::<Vec<_>>().join("\n").into_bytes();
    }
    files
}

impl Pair {
    /// Lets both do something, and compares what they say about it.
    fn both(&mut self, what: impl Debug, theirs: impl FnOnce(&mut Theirs), ours: impl FnOnce(&mut Ours)) {
        self.steps.push(format!("{what:?}"));
        let (before, time) = (super::border::world(World::clone), NOW.get());
        heard();
        theirs(&mut self.theirs);
        let by_game = sorted(heard());
        let by_game_time = NOW.replace(time);
        change_world(|world| *world = before);
        ours(&mut self.ours);
        assert_eq!(NOW.get(), by_game_time);
        let by_us: Vec<_> =
            sorted(heard()).into_iter().map(|line| line.replace("$CANCEL\", \"$NEXT", "$No\", \"$Yes")).collect();
        theirs::sync();
        assert_eq!(by_us, by_game, "after {:#?}", self.steps);
        self.steps.extend(by_us);
    }

    fn frames(&mut self, count: u32) {
        const SECONDS: f32 = 0.033;
        for _ in 0..count {
            let frame = || NOW.set(NOW.get() + 33);
            self.both(
                "a frame",
                |theirs| {
                    frame();
                    theirs.process();
                    theirs.advance(SECONDS);
                },
                |ours| {
                    frame();
                    ours.process();
                    ours.advance(SECONDS);
                },
            );
        }
    }

    fn key(&mut self, code: u32) {
        for is_down in [true, false] {
            let input = Input::Key { code, is_down };
            self.both(input, |theirs| theirs.input(input), |ours| ours.input(input));
        }
        self.frames(1);
    }

    fn act(&mut self, action: &str) {
        for (value, held) in [(1.0, 0.0), (0.0, 0.1)] {
            self.both(
                action,
                |theirs| {
                    theirs.act(action, value, held);
                    theirs.process();
                },
                |ours| {
                    ours.act(action, value, held);
                    ours.process();
                },
            );
        }
        self.frames(1);
    }

    fn hand(&mut self, hand: &Hand) {
        self.both(hand, |theirs| theirs.hand(hand), |ours| ours.hand(hand));
    }

    fn choose(&mut self, list: &str, line: u32) {
        let [ours, theirs] = [
            self.ours.with_movie(|movie| choose(movie, list, line)),
            self.theirs.with_movie(|movie| choose(movie, list, line)),
        ];
        self.both(format!("line {line} of {list}"), |game| game.hand(&theirs), |game| game.hand(&ours));
    }

    fn answer(&mut self, button: u32) {
        // Ours names all files, on several pages if there are many. The original names none.
        while button == 1 && self.ours.engine.about_mods.as_ref().is_some_and(|asked| asked.about == About::MoreFiles) {
            self.step_apart(|pair| pair.ours.answer(button));
        }
        self.both(format!("answer {button}"), |theirs| theirs.answer(button), |ours| ours.answer(button));
        self.frames(2);
    }

    /// Opens the page. Ours goes on to the list by itself, and in the original the player does that.
    fn enter(&mut self) {
        const MODS: u32 = 6;
        self.frames(3);
        // The service would say that one can use mods. Ours says so by itself.
        self.theirs.with_movie(|movie| {
            let menu = movie.variable("root1.Menu_mc").object().expect("the menu is there").clone();
            movie.invoke(&menu, "UpdateBnetStatus", &[false.into(), true.into()], &mut Nobody);
        });
        self.hand(&Hand::Entry { list: "MainPanel_mc.List_mc", index: MODS });
        self.key(ENTER);
        for _ in 0..200 {
            self.step_apart(|pair| pair.frames_apart(1));
            if self.ours.with_movie(|movie| is_true(movie, "LibraryPage_mc.visible")) {
                break;
            }
        }
        self.step_apart(|pair| {
            let steps = if pair.is_main { &[(1.0, 0.0), (0.0, 0.1)][..] } else { &[] };
            for &(value, held) in steps {
                pair.theirs.act("YButton", value, held);
            }
            pair.frames_apart(3);
        });
        for movie in [
            self.ours.with_movie(|movie| is_true(movie, "LibraryPage_mc.visible")),
            self.theirs.with_movie(|movie| is_true(movie, "LibraryPage_mc.visible")),
        ] {
            assert!(movie, "the list is not shown after {:#?}", self.steps);
        }
        self.compare();
    }

    /// Lets something happen whose notes are not compared.
    fn step_apart(&mut self, action: impl FnOnce(&mut Self)) {
        heard();
        action(self);
        self.steps.extend(heard());
    }

    fn frames_apart(&mut self, count: u32) {
        for _ in 0..count {
            self.theirs.process();
            self.theirs.advance(0.033);
            self.ours.process();
            self.ours.advance(0.033);
        }
    }

    /// Leaves the page. In the original, what one can load comes first.
    fn leave(&mut self, has_changes: bool) {
        self.step_apart(|pair| {
            for _ in 0..if pair.is_main { 2 } else { 1 } {
                for (value, held) in [(1.0, 0.0), (0.0, 0.1)] {
                    pair.theirs.act("Cancel", value, held);
                }
                pair.theirs.process();
                pair.frames_apart(3);
            }
        });
        // The frames went on in ours, too, where nothing happened meanwhile.
        heard();
        for (value, held) in [(1.0, 0.0), (0.0, 0.1)] {
            self.ours.act("Cancel", value, held);
        }
        self.ours.process();
        for _ in 0..3 {
            self.ours.advance(0.033);
        }
        let by_us = heard();
        let question = "ask $ChangedMods_ConfirmReset [\"$OK\"]".to_owned();
        assert_eq!(by_us.contains(&question), has_changes, "{by_us:?} after {:#?}", self.steps);
        let by_game = self.steps.iter().filter(|step| **step == question).count();
        assert_eq!(by_game, usize::from(has_changes), "after {:#?}", self.steps);
        for state in [self.ours.with_movie(state), self.theirs.with_movie(state)] {
            assert_eq!(state, "MAIN_STATE");
        }
        if has_changes {
            self.both("start again", |theirs| theirs.answer(0), |ours| ours.answer(0));
            assert_eq!(self.steps.last().unwrap(), "start again");
        }
    }

    /// What ours says about a line of the list, and whether one can see it.
    fn text_about(&mut self, name: &str) -> (String, bool) {
        let place = self.ours.with_movie(lines).0.iter().position(|line| line.0 == name).expect("it is in the list");
        self.choose(LIST, place as u32);
        self.frames(3);
        self.ours.with_movie(|movie| {
            let (_, page) = find_page(movie).expect("the page is open");
            let text = objects::find(movie, &page, "LibraryPage_mc.Description_tf.text").text().replace('\r', "\n");
            (text, is_true(movie, "LibraryPage_mc.Description_tf.visible"))
        })
    }

    /// Compares the lists in the movies, and the files.
    fn compare(&mut self) {
        heard();
        plugins::fill_again();
        let (theirs, their_choice) = self.theirs.with_movie(lines);
        let (ours, our_choice) = self.ours.with_movie(lines);
        assert_eq!(ours, theirs, "after {:#?}", self.steps);
        assert_eq!(our_choice, their_choice, "after {:#?}", self.steps);
        let unusable: Vec<_> = ours.into_iter().filter(|line| line.4).map(|line| line.0).collect();
        let [ours, theirs] = [&self.folders[0], &self.folders[1]].map(|folder| files(folder, &unusable));
        let names = |files: &BTreeMap<String, Vec<u8>>| files.keys().cloned().collect::<Vec<_>>();
        assert_eq!(names(&ours), names(&theirs), "after {:#?}", self.steps);
        for (path, contents) in ours {
            let [ours, theirs] = [&contents, &theirs[&path]].map(|contents| String::from_utf8_lossy(contents));
            assert_eq!(ours, theirs, "{path} after {:#?}", self.steps);
        }
    }

    /// The player does something. Gives back whether that changed the plugins.
    fn play(&mut self, random: &mut Random) -> bool {
        let count = self.ours.with_movie(lines).0.len() as u32;
        let first_step = self.steps.len();
        self.choose(LIST, random.below(count.max(1)));
        self.frames(1);
        let before = self.folders[0].contents();
        let button = random.below(3).min(1);
        match random.below(12) {
            0..5 => self.key(ENTER),
            5..9 => {
                self.act("XButton");
                for _ in 0..random.below(5) {
                    self.key([UP, DOWN][random.below(2) as usize]);
                }
                // If the first line cannot be moved, this begins only now.
                for _ in 0..2 {
                    if self.ours.with_movie(|movie| is_true(movie, "LibraryPage_mc.reorderMode")) {
                        self.act("XButton");
                    }
                }
            }
            9 | 10 => {
                self.act("YButton");
                self.answer(button);
            }
            _ => {
                self.act("Select");
                self.choose(OPTIONS, random.below(2));
                self.key(ENTER);
                self.answer(button);
                self.act("Cancel");
            }
        }
        self.frames(1);
        self.compare();

        const CHANGES: [&str; 4] = [
            "call InstallMod_NonBnet(object)",
            "call UninstallMod_NonBnet(object)",
            "call onLibraryReorderComplete()",
            "call DisableAllMods()",
        ];
        let did = |what: &str| self.steps[first_step..].iter().any(|step| step == what);
        let deletes = ["call DeleteModFromLibrary(object)", "call DeleteAllMods()"].into_iter().any(did);
        let has_changes = CHANGES.into_iter().any(did) || deletes && button == 1;
        if !has_changes {
            assert_eq!(before, self.folders[0].contents(), "after {:#?}", self.steps);
        }
        has_changes
    }
}

fn state(movie: &mut Running) -> String {
    movie.variable("root1.Menu_mc.currentState").text().to_string()
}

/// What the movie called as it came, and the rest sorted.
fn sorted(heard: Vec<String>) -> Vec<String> {
    let (mut calls, mut others): (Vec<_>, Vec<_>) = heard.into_iter().partition(|line| line.starts_with("call "));
    others.sort();
    calls.append(&mut others);
    calls
}

/// Opens both main menus with these mods, goes to the page, and lets them do something.
fn with_both(mods: &Mods, action: impl FnOnce(&mut Pair)) {
    with_menus::<MainMenu>(MAIN, main::kind(), main::opening(false), mods, action);
}

/// The same for the menu that stops the game.
fn with_pause_menus(mods: &Mods, action: impl FnOnce(&mut Pair)) {
    let show = Message { menu: Name::new("PauseMenu"), kind: MessageKind::Show, payload: Payload::None };
    with_menus::<PauseMenu>(PAUSE, pause::kind(), show, mods, action);
}

fn with_menus<M: Menu<Engine> + Shown>(
    kind: theirs::Kind,
    ours: MenuKind<Engine>,
    show: Message,
    mods: &Mods,
    action: impl FnOnce(&mut Pair),
) {
    let mut game = game();
    let folders = [Folder::new(mods), Folder::new(mods)];
    let world = World { shows_mods: true, has_begun: true, mods: folders[0].0.clone(), ..World::default() };
    change_world(|old| *old = world);
    let real = plugins::remember(&game);
    let prepared = theirs::prepare(&mut game, kind);
    let _plugins = plugins::prepare(&mut game, &real, mods, &folders[1].0);
    prepared.refresh();
    game.with_scaleform(Files::open(&["Fallout4 - Interface.ba2"]), |_| {
        let theirs = Theirs::open(&prepared, kind, false);
        let ours = Ours::open::<M>(ours, show);
        heard();
        let mut pair = Pair { ours, theirs, folders, is_main: kind == MAIN, steps: Vec::new() };
        pair.enter();
        action(&mut pair);
        // The player of the original has only so much memory, which movies give back.
        pair.ours.tell(MessageKind::Hide, Payload::None);
        pair.theirs.hide();
        pair.theirs.let_go();
        assert!(!pair.ours.is_open() && !pair.theirs.is_open());
    });
}

/// `F4_MOD_GAMES=5..200` plays those games instead of a few.
fn games() -> std::ops::Range<u32> {
    let wanted = env::var("F4_MOD_GAMES").ok();
    let wanted = wanted.and_then(|range| {
        let (first, end) = range.split_once("..")?;
        Some(first.parse().ok()?..end.parse().ok()?)
    });
    wanted.unwrap_or(1..9)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn players_change_their_mods_the_same() {
    for seed in games() {
        let mut random = Random::new(seed);
        let mods = any_mods(&mut random);
        with_both(&mods, |pair| {
            pair.steps.push(format!("game {seed} with {mods:#?}"));
            let mut has_changes = false;
            for _ in 0..10 {
                has_changes |= pair.play(&mut random);
            }
            pair.leave(has_changes);
        });
    }
}

/// The original never writes a plugin that needs no other into `Plugins.txt`. But it goes on showing that it is turned on,
/// until the game starts again. Ours shows at once that this has no effect.
#[test]
#[ignore = "needs the game's executable and files"]
fn a_plugin_that_needs_nothing_stays_off() {
    let mods = Mods::new(&[("alone.esp", &[]), ("usual.esp", &["Fallout4.esm"])], "*usual.esp\nalone.esp\n");
    with_both(&mods, |pair| {
        let is_on =
            |(lines, _): (Vec<Line>, Value)| lines.iter().map(|line| (line.0.clone(), line.3)).collect::<Vec<_>>();
        let place = is_on(pair.ours.with_movie(lines)).iter().position(|(name, _)| name == "alone.esp").unwrap();
        pair.choose(LIST, place as u32);
        pair.key(ENTER);
        plugins::fill_again();
        let [ours, theirs] = [is_on(pair.ours.with_movie(lines)), is_on(pair.theirs.with_movie(lines))];
        assert!(ours.contains(&("alone.esp".into(), false)) && theirs.contains(&("alone.esp".into(), true)));
        for folder in &pair.folders {
            let text = String::from_utf8(folder.contents()["player/Plugins.txt"].clone()).unwrap();
            assert!(text.contains("*usual.esp") && !text.contains("alone.esp"), "{text}");
        }
        pair.leave(true);
    });
}

const SEVERAL: [(&str, &[&str]); 5] = [
    ("base.esp", &["Fallout4.esm"]),
    ("patch.esp", &["Fallout4.esm", "base.esp"]),
    ("lost.esp", &["Fallout4.esm", "gone.esm", "away.esp"]),
    ("zero.esl", &["Fallout4.esm"]),
    ("same.esp", &["Fallout4.esm"]),
];

/// Ours says what is wrong with a plugin where the original has the words of a mod's author.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_page_says_what_is_wrong() {
    let mods = Mods::new(&SEVERAL, "*patch.esp\n*base.esp\n*zero.esl\n*lost.esp\n");
    with_both(&mods, |pair| {
        let room = "Plugins: 3 of 254. Light plugins: 1 of 4096.";
        for (name, text) in [
            ("patch.esp", "Wrong order: it has to be below what it needs: base.esp.\n"),
            ("base.esp", "Needed by patch.esp.\n"),
            ("lost.esp", "lost.esp needs what is not there: gone.esm, away.esp.\n"),
            ("zero.esl", ""),
            ("same.esp", ""),
        ] {
            assert_eq!(pair.text_about(name), (format!("{text}{room}"), true), "{name}");
        }
        // Whoever turns off what others need is told at once.
        pair.text_about("base.esp");
        pair.key(ENTER);
        let expected = format!("Needed by patch.esp. So it is loaded although it is turned off.\n{room}");
        assert_eq!(pair.text_about("base.esp"), (expected, true));
        // The text stays while the plugin moves.
        pair.act("XButton");
        pair.key(UP);
        pair.frames(2);
        assert!(pair.ours.with_movie(|movie| is_true(movie, "LibraryPage_mc.Description_tf.visible")));
        pair.act("XButton");
        pair.leave(true);
    });
}

/// The file has a plugin in front of its master, so that the game loads them in another order. If a third one goes, those that
/// are left stay as the player saw them, and do not go back to the order in the file.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_order_stays_when_a_mod_is_deleted() {
    let plugins: [(&str, &[&str]); 4] = [
        ("first.esm", &["Fallout4.esm"]),
        ("middle.esm", &["Fallout4.esm", "first.esm"]),
        ("last.esm", &["Fallout4.esm", "middle.esm"]),
        ("other.esm", &["Fallout4.esm"]),
    ];
    let mods = Mods::new(&plugins, "*last.esm\n*other.esm\n*middle.esm\n*first.esm\n");
    with_both(&mods, |pair| {
        let names = |pair: &Pair| pair.ours.with_movie(lines).0.into_iter().map(|line| line.0).collect::<Vec<_>>();
        assert_eq!(names(pair), ["first.esm", "middle.esm", "last.esm", "other.esm"]);
        pair.choose(LIST, 1);
        pair.act("YButton");
        pair.answer(1);
        pair.compare();
        assert_eq!(names(pair), ["first.esm", "other.esm", "last.esm"]);
        pair.leave(true);
    });
}

/// In the menu that stops the game, one sees the same list and changes nothing.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_menu_that_stops_the_game_only_shows_the_list() {
    let mods = Mods::new(&SEVERAL, "*patch.esp\n*base.esp\n*lost.esp\n");
    with_pause_menus(&mods, |pair| {
        let before = pair.folders[0].contents();
        for line in 0..SEVERAL.len() as u32 {
            pair.choose(LIST, line);
            pair.key(ENTER);
            for action in ["XButton", "YButton", "Select"] {
                pair.act(action);
            }
            pair.compare();
        }
        assert!(pair.text_about("patch.esp").0.starts_with("Wrong order"));
        // A movie of a mod may still ask for it.
        let changes = ["DisableAllMods", "DeleteAllMods", "onLibraryReorderComplete"];
        for function in changes {
            pair.ours.hand(&Hand::Call(function, Vec::new()));
        }
        assert_eq!(before, pair.folders[0].contents());
        pair.leave(false);
    });
}

/// The game cannot start again while it still reads its plugins.
#[test]
#[ignore = "needs the game's executable and files"]
fn the_page_waits_for_the_plugins() {
    let mods = Mods::new(&SEVERAL, "");
    with_both(&mods, |pair| {
        change_world(|world| world.has_data = false);
        theirs::sync();
        pair.key(ENTER);
        pair.step_apart(|pair| {
            for _ in 0..2 {
                pair.theirs.act("Cancel", 1.0, 0.0);
                pair.theirs.act("Cancel", 0.0, 0.1);
                pair.theirs.process();
                pair.frames_apart(2);
            }
            pair.ours.act("Cancel", 1.0, 0.0);
            pair.ours.act("Cancel", 0.0, 0.1);
            pair.frames_apart(5);
        });
        assert_eq!([pair.ours.with_movie(state), pair.theirs.with_movie(state)], ["BETHESDANET_STATE"; 2]);
        change_world(|world| world.has_data = true);
        theirs::sync();
        pair.step_apart(|pair| pair.frames_apart(3));
        assert_eq!([pair.ours.with_movie(state), pair.theirs.with_movie(state)], ["MAIN_STATE"; 2]);
        let questions = pair.steps.iter().filter(|step| step.starts_with("ask $ChangedMods_ConfirmReset")).count();
        assert_eq!(questions, 2, "{:#?}", pair.steps);
    });
}
