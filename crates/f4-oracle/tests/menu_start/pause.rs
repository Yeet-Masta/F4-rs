//! The menu that stops the game.

use f4_core::{name::Name, random::Random};
use f4_oracle::{game::game, scaleform::Files};
use f4_platform::settings::current::Value as Setting;
use f4_ui::{menus::pause, movie::Input};
use f4_world::{Message, MessageKind, Payload};

use super::{
    border::{self, NOW, PREFERENCES, Save, World, change_world, heard, set_setting, world},
    ours::{Engine, Ours},
    theirs::{self, PAUSE, Theirs},
    view,
};

pub const INTERFACE: &str = "Fallout4 - Interface.ba2";
const FRAME: f32 = 1.0 / 30.0;

/// What happens to both menus.
#[derive(Clone, Debug)]
pub enum Step {
    Frames(u32),
    /// A key for the movie, by the number that Flash has for it.
    Key(u32),
    /// Something that the player does, by its name.
    Act(&'static str),
    /// The player answers the last question.
    Answer(u32),
    /// The world changes, and the menu has to look at it again.
    Change(World),
    /// The game could not be loaded after all.
    NotLoaded(bool),
    /// The key for the menu.
    Toggle,
    /// Others tell the menu something.
    Tell(&'static str),
}

/// Saves with all that can be special about them.
pub fn any_saves(random: &mut Random) -> Vec<Save> {
    let count = [0, 1, 3, 12, 40][random.below(5) as usize];
    let save = |number: u32| {
        let character = 1 + random.below(3);
        Save {
            file: format!("Save{number}.fos"),
            character,
            kind: if random.below(3) == 0 { random.below(3) as u8 } else { 0 },
            is_modded: random.below(3) == 0,
            place: ["Sanctuary", "Red Rocket", "", "A place with quite a long name, and more", "Vault 111"]
                [random.below(5) as usize],
            play_time: ["0d.2h.15m.0 days.2 hours.15 minutes", "011405", "", "x"][random.below(4) as usize],
            name: ["Nora", "Nate", "Codsworth"][character as usize - 1],
            level: random.below(90),
            experience: [random.unit() * 100.0, 100.0],
            problem: if random.below(4) == 0 { random.below(3) as u8 } else { 0 },
        }
    };
    (0..count).map(save).collect()
}

pub fn any_world(random: &mut Random) -> World {
    let mut mostly = |percent: u32| random.below(100) < percent;
    let world = World {
        can_save: mostly(75),
        can_load: mostly(85),
        has_mods: mostly(40),
        has_data: mostly(85),
        has_left_survival: mostly(20),
        uses_gamepad: mostly(20),
        ..World::default()
    };
    World {
        saves: any_saves(random),
        played: random.below(4),
        difficulty: random.below(7),
        volume: random.unit(),
        ..world
    }
}

/// Gives the game other settings than usual.
pub fn vary_settings(random: &mut Random) {
    for name in PREFERENCES.into_iter().chain(["bStroud:Gameplay", "bSaveGameOnQuitToMainMenu:General"]) {
        if random.below(2) == 0 {
            continue;
        }
        let value = match border::setting(name) {
            Setting::Bool(_) => Setting::Bool(random.below(2) == 0),
            Setting::Integer(_) => Setting::Integer(random.below(256) as i32),
            Setting::Unsigned(_) => Setting::Unsigned(random.below(4)),
            Setting::Float(_) if name.starts_with("fAutosave") => {
                Setting::Float([5.0, 10.0, 15.0, 30.0, 45.0, 60.0, 7.0][random.below(7) as usize])
            }
            Setting::Float(value) => Setting::Float(value * random.between(0.2, 3.0)),
            other => panic!("{other:?}"),
        };
        set_setting(name, &value);
    }
}

fn any_step(random: &mut Random) -> Step {
    const ENTER: u32 = 13;
    const DOWN: u32 = 40;
    match random.below(100) {
        0..15 => Step::Frames(1 + random.below(12)),
        15..45 => Step::Key(DOWN),
        45..50 => Step::Key([37, 38, 39][random.below(3) as usize]),
        50..68 => Step::Key(ENTER),
        68..76 => Step::Act("Accept"),
        76..81 => Step::Act("Cancel"),
        81..86 => Step::Act(
            ["XButton", "YButton", "DeleteSave", "ResetToDefault", "Start", "Up", "Down"][random.below(7) as usize],
        ),
        86..91 => Step::Answer(random.below(2)),
        91..94 => {
            let now = world(World::clone);
            let World { can_save, can_load, .. } = any_world(random);
            Step::Change(World { can_save, can_load, difficulty: random.below(7), has_data: true, ..now })
        }
        94 => Step::NotLoaded(random.below(2) == 0),
        95 => Step::Toggle,
        96 => Step::Tell("ShowJournal"),
        97 => Step::Tell("SomethingElse"),
        _ => Step::Frames(45),
    }
}

/// Both menus, side by side.
pub struct Pair {
    pub ours: Ours,
    pub theirs: Theirs,
    /// All that was heard, for an error and for looking at what a test reaches.
    pub heard: Vec<String>,
    /// What the steps did to the world of the original, which ours does again.
    pub texts: Vec<String>,
}

/// What both have done, in an order that can be compared: what the movie called as it came, and the rest sorted.
fn in_order(heard: Vec<String>) -> (Vec<String>, Vec<String>) {
    let (calls, mut others): (Vec<_>, Vec<_>) = heard.into_iter().partition(|line| line.starts_with("call "));
    others.sort();
    (calls, others)
}

impl Pair {
    /// Lets both sides do something from the same moment on, and compares what they do.
    fn both_unseen(
        &mut self,
        what: &dyn std::fmt::Debug,
        theirs: impl FnOnce(&mut Theirs),
        ours: impl FnOnce(&mut Ours),
    ) {
        let (before, time) = (world(World::clone), NOW.get());
        heard();
        theirs(&mut self.theirs);
        self.theirs.let_go();
        let (their_world, their_time) = (world(World::clone), NOW.replace(time));
        let by_game = heard();

        change_world(|world| *world = before);
        ours(&mut self.ours);
        let by_us = heard();
        assert_eq!(in_order(by_us), in_order(by_game.clone()), "{what:?} after {:#?}", self.before());
        self.heard.push(format!("{what:?}"));
        self.heard.extend(by_game);
        assert_eq!(world(|world| format!("{world:?}")), format!("{their_world:?}"), "{what:?}");
        assert_eq!(NOW.get(), their_time);
        theirs::sync();
    }

    /// Lets both do something, and compares also what their movies show.
    pub fn both(&mut self, what: &dyn std::fmt::Debug, theirs: impl FnOnce(&mut Theirs), ours: impl FnOnce(&mut Ours)) {
        self.both_unseen(what, theirs, ours);
        self.compare(what);
    }

    /// Compares settings, and what the movies show.
    pub fn compare(&mut self, what: &dyn std::fmt::Debug) {
        for name in PREFERENCES {
            assert_eq!(self.ours.engine.settings.get(name), Some(&border::setting(name)), "{name} after {what:?}");
        }
        assert_eq!(
            self.ours.is_open(),
            self.theirs.is_open(),
            "whether it is open after {what:?}: {:#?}",
            self.before()
        );
        if !self.ours.is_open() {
            return;
        }
        let theirs = self.theirs.with_movie(view::read_all);
        let ours = self.ours.with_movie(view::read_all);
        let differences = view::differences(&ours, &theirs);
        assert!(differences.is_empty(), "{what:?}: {differences:#?} after {:#?}", self.before());
        for text in view::texts(&theirs) {
            if !self.texts.contains(&text) {
                self.texts.push(text);
            }
        }
    }

    /// What happened last, for an error.
    fn before(&self) -> &[String] {
        const SHOWN: usize = 60;
        &self.heard[self.heard.len().saturating_sub(SHOWN)..]
    }

    pub fn frames(&mut self, count: u32) {
        for _ in 0..count {
            let frame = || NOW.set(NOW.get() + 33);
            self.both_unseen(
                &"a frame",
                |theirs| {
                    frame();
                    theirs.process();
                    theirs.advance(FRAME);
                },
                |ours| {
                    frame();
                    ours.process();
                    ours.advance(FRAME);
                },
            );
            if !self.ours.is_open() {
                break;
            }
        }
        self.compare(&"some frames");
    }

    pub fn step(&mut self, step: &Step) {
        let custom = MessageKind::Custom;
        match step {
            Step::Frames(count) => self.frames(*count),
            Step::Key(code) => {
                for is_down in [true, false] {
                    let input = Input::Key { code: *code, is_down };
                    self.both(step, |theirs| theirs.input(input), |ours| ours.input(input));
                    self.frames(1);
                    if !self.ours.is_open() {
                        return;
                    }
                }
            }
            Step::Act(action) => {
                for (value, held) in [(1.0, 0.0), (0.0, 0.1)] {
                    self.both(
                        step,
                        |theirs| {
                            theirs.act(action, value, held);
                            theirs.process();
                        },
                        |ours| {
                            ours.act(action, value, held);
                            ours.process();
                        },
                    );
                    if !self.ours.is_open() {
                        return;
                    }
                }
            }
            Step::Answer(button) => self.both(step, |theirs| theirs.answer(*button), |ours| ours.answer(*button)),
            Step::Change(new) => {
                change_world(|world| *world = new.clone());
                theirs::sync();
                self.both(
                    &"another world",
                    |theirs| theirs.tell(0, "RefreshMenu", true),
                    |ours| ours.tell(MessageKind::Update, Payload::Text("RefreshMenu".into())),
                );
            }
            Step::NotLoaded(to_main_page) => {
                let payload =
                    Payload::Named(Name::new("PauseMenuBackOutFromLoadGame"), Box::new(Payload::Bool(*to_main_page)));
                self.both(
                    step,
                    |theirs| theirs.tell(0, "PauseMenuBackOutFromLoadGame", *to_main_page),
                    |ours| ours.tell(MessageKind::Update, payload),
                );
            }
            Step::Toggle => {
                self.both(step, Theirs::toggle, |ours| ours.tell(custom, Payload::Text("TogglePause".into())));
            }
            Step::Tell(what) => self.both(
                step,
                |theirs| theirs.tell(0, what, false),
                |ours| ours.tell(MessageKind::Update, Payload::Text((*what).into())),
            ),
        }
    }
}

/// Opens both menus, and lets them do something.
fn with_pair(world: World, seed: u32, action: impl FnOnce(&mut Pair)) {
    let mut game = game();
    let prepared = {
        change_world(|old| *old = world.clone());
        theirs::prepare(&mut game, PAUSE)
    };
    let originals: Vec<_> = border::all_settings().map(|(_, name)| (name, border::setting(name))).collect();
    if seed != 0 {
        vary_settings(&mut Random::new(seed));
    }
    prepared.refresh();
    game.with_scaleform(Files::open(&[INTERFACE]), |_| {
        let theirs = Theirs::open(&prepared, PAUSE, false);
        let by_game = heard();
        let features = theirs.behavior();
        assert_eq!(features.0, 11, "the number for the depth of this menu");
        let show = Message { menu: Name::new("PauseMenu"), kind: MessageKind::Show, payload: Payload::None };
        let ours = Ours::open(pause::kind::<Engine>(), show);
        assert_eq!(in_order(heard()), in_order(by_game), "opening it");
        let mut pair = Pair { ours, theirs, heard: Vec::new(), texts: Vec::new() };
        pair.compare(&"opening");
        action(&mut pair);
    });
    for (name, value) in originals {
        set_setting(name, &value);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_menu_opens_the_same() {
    let mut random = Random::new(7);
    for shows_mods in [false, true] {
        let world = World { shows_mods, ..any_world(&mut random) };
        with_pair(world, 0, |pair| {
            pair.frames(30);
            pair.step(&Step::Toggle);
            pair.frames(20);
            assert!(!pair.ours.is_open());
        });
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn players_do_the_same_in_both() {
    let games = std::env::var("F4_MENU_GAMES").ok().and_then(|games| games.parse().ok()).unwrap_or(12);
    let first = std::env::var("FIRST").map_or(1, |x| x.parse().unwrap());
    for seed in first..=games {
        eprintln!("seed {seed}");
        let mut random = Random::new(seed);
        let world = any_world(&mut random);
        with_pair(world, seed, |pair| {
            pair.frames(2);
            for _ in 0..60 {
                let step = any_step(&mut random);
                pair.step(&step);
                if !pair.ours.is_open() {
                    break;
                }
            }
            for l in &pair.heard {
                if l.starts_with("call") || l.starts_with("request") || l.starts_with("quest") {
                    eprintln!("COV {}", l.split('(').next().unwrap())
                }
            }
            for l in &pair.texts {
                eprintln!("TXT {l}")
            }
        });
    }
}
