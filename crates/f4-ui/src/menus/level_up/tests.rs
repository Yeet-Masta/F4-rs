use std::sync::Arc;

use f4_core::name::Name;
use f4_forms::FormId;
use f4_world::{Message, MessageKind, Payload};

use super::{
    Change, Choice, Host, Invitation, Level, LevelUpMenu, Situation, Stick, Zooming, is_prompted, kind,
    testing::{Basics, Stage, Tree, basics},
};
use crate::{menu::Features, movie::Value, names::GameMenu};

#[derive(Default)]
struct Engine {
    basics: Basics,
    points: u8,
    sticks: Vec<Stick>,
    changes: Vec<Change>,
    sounds: Vec<String>,
    has_pictures: bool,
}

basics!(Engine);

impl Host for Engine {
    fn chart(&self) -> Vec<Choice> {
        let perk = |row, column, rank| Choice {
            perk: FormId(row * 10 + column),
            row,
            column,
            rank,
            ranks: 5,
            attribute: 7,
            ..Choice::default()
        };
        vec![perk(0, 1, 2), perk(3, 1, 2), perk(3, 4, 0)]
    }

    fn describe(&self, _: FormId, ranks: u32) -> Option<Arc<str>> {
        (ranks < 2).then(|| "Better".into())
    }

    fn perk_points(&self) -> u8 {
        self.points
    }

    fn level(&self) -> Level {
        Level { number: 12, experience: 30.0, needed: 120.0 }
    }

    fn saves_by_itself(&self) -> bool {
        true
    }

    fn has_pictures(&self) -> bool {
        self.has_pictures
    }

    fn screen(&self) -> [u32; 2] {
        [1280, 800]
    }

    fn zooming(&self) -> Zooming {
        Zooming { speed: 2.0, wheel: 3.0 }
    }

    fn take_sticks(&mut self) -> Vec<Stick> {
        std::mem::take(&mut self.sticks)
    }

    fn play(&mut self, sound: &str) {
        self.sounds.push(sound.to_owned());
    }

    fn change(&mut self, change: Change) {
        if let Change::Take { .. } = change {
            self.points -= 1;
        }
        self.changes.push(change);
    }
}

fn message(kind: MessageKind, payload: Payload) -> Message {
    Message { menu: Name::new("LevelUpMenu"), kind, payload }
}

/// A menu that is open, whose movie has its chart.
fn open(payload: Payload) -> Stage<Engine> {
    let mut movie = Tree::default();
    movie.put("root1.Menu_mc.GridView_mc.gridEntries", Value::Undefined);
    let entries = crate::Movie::create_array(&mut movie, &[]);
    movie.put("root1.Menu_mc.GridView_mc.gridEntries", entries);
    let mut stage = Stage::new(&kind(), movie, Engine { points: 2, ..Engine::default() });
    stage.receive(&message(MessageKind::Show, payload));
    let grid = crate::Movie::variable(&mut stage.movie, "root1.Menu_mc.GridView_mc");
    stage.call("RegisterPerkGridComponents", &[grid]);
    stage
}

#[test]
fn the_first_row_shows_attributes() {
    let mut stage = open(Payload::Bool(false));
    let mut read = |path: &str| crate::Movie::variable(&mut stage.movie, &format!("root1.Menu_mc.{path}"));
    let entry = |place: &str, member: &str| format!("GridView_mc.gridEntries.{place}.{member}");
    assert_eq!(read(&entry("0.1", "displayRank")), Value::Integer(7));
    assert_eq!(read(&entry("3.1", "displayRank")), Value::Integer(2));
    assert_eq!(read(&entry("3.4", "clipName")), Value::Unsigned(34));
    assert_eq!(read("perkCount"), Value::Unsigned(2));
    assert_eq!(read("ratio16x10"), Value::Bool(true));
}

#[test]
fn nothing_moves_before_the_pictures_are_there() {
    let mut stage = open(Payload::Bool(false));
    stage.engine.sticks = vec![Stick::Left([1.0, 0.0])];
    stage.update(0.5);
    assert!(stage.engine.changes.contains(&Change::LoadPictures));
    assert_eq!(stage.movie.last("onLeftStickInput"), None);

    stage.engine.has_pictures = true;
    stage.update(0.5);
    assert!(stage.movie.last("onTexturesRegistered").is_some());
    stage.engine.sticks = vec![Stick::Right([0.0, 0.5])];
    stage.update(0.5);
    // Without a gamepad, half the way for half a second is 0.5 * 0.5 with the speeds 2 and 3.
    assert_eq!(stage.movie.last("ZoomGrid"), Some(&[Value::Number(1.5)][..]));
}

#[test]
fn a_perk_costs_a_point_and_is_worth_a_save() {
    let mut stage = open(Payload::Bool(true));
    assert!(stage.behavior.features.contains(Features::STAYS));
    stage.call("SelectPerk", &[34.into(), 0.into()]);
    assert_eq!(crate::Movie::variable(&mut stage.movie, "root1.Menu_mc.perkCount"), Value::Unsigned(1));
    stage.receive(&message(MessageKind::Hide, Payload::None));
    let Engine { changes, sounds, .. } = &stage.engine;
    assert!(changes.contains(&Change::Take { perk: FormId(34), ranks: 0 }));
    assert_eq!(changes.last(), Some(&Change::Save { is_after_pipboy: true }));
    assert_eq!(sounds.last().map(String::as_str), Some("UIPerkMenuExit"));
    assert!(stage.engine.basics.keys.is_empty());
}

#[test]
fn a_new_level_has_music_once() {
    let mut invitation = Invitation::default();
    let free = Situation::default();
    invitation.level_reached();
    assert_eq!(invitation.accept(false, Situation { uses_vats: true, ..free }), None);
    let (messages, has_music) = invitation.accept(true, Situation { uses_vats: true, ..free }).unwrap();
    assert!(has_music);
    assert_eq!(messages[1].payload, Payload::Bool(true));
    assert!(matches!(invitation.accept(false, free), Some((_, false))));
}

#[test]
fn nobody_is_asked_while_they_talk() {
    assert!(is_prompted(false, true, |_| false));
    assert!(!is_prompted(false, true, |menu| menu == GameMenu::Dialogue));
    assert!(!is_prompted(true, true, |_| false) && !is_prompted(false, false, |_| false));
    assert!(is_prompted(false, true, |menu| menu == GameMenu::Pipboy));
}

#[test]
fn menus_can_be_made_without_a_movie() {
    let mut stage = Stage::new(&kind(), Tree::default(), Engine::default());
    stage.receive(&message(MessageKind::Show, Payload::None));
    stage.update(1.0);
    stage.receive(&message(MessageKind::Hide, Payload::None));
    assert!(stage.movie.told.is_empty());
    let _: LevelUpMenu = LevelUpMenu::default();
}
