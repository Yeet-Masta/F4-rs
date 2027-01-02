use std::sync::Arc;

use f4_core::name::Name;
use f4_world::{Message, MessageKind, Payload};

use super::{About, Change, Host, Question, keyboard_closed, kind, opening, reset_answered};
use crate::{
    Movie,
    menus::level_up::testing::{Basics, Stage, Tree, basics},
    movie::Value,
};

#[derive(Default)]
struct Engine {
    basics: Basics,
    name: String,
    values: [f32; 7],
    asked: Vec<Question>,
    changes: Vec<Change>,
}

basics!(Engine);

impl Host for Engine {
    fn name(&self) -> Arc<str> {
        self.name.as_str().into()
    }

    fn allows_name(&self, name: &str) -> bool {
        !name.contains('<')
    }

    fn points(&self) -> u32 {
        21
    }

    fn attributes(&self) -> [About; 7] {
        std::array::from_fn(|place| About { name: format!("Attribute {place}").into(), description: Arc::default() })
    }

    fn values(&self) -> [f32; 7] {
        self.values
    }

    fn ask(&mut self, question: Question) {
        self.asked.push(question);
    }

    fn play(&mut self, _: &str) {}

    fn change(&mut self, change: Change) {
        match &change {
            Change::Raise { attribute, by } => self.values[*attribute] += *by as f32,
            Change::Rename(name) => self.name = name.to_string(),
            _ => {}
        }
        self.changes.push(change);
    }
}

fn open(name: &str) -> Stage<Engine> {
    let mut movie = Tree::default();
    movie.put("root1.Menu_mc.pointsRemaining", 0.into());
    let list = movie.create_array(&[]);
    movie.put("root1.Menu_mc.list", list.clone());
    let engine = Engine { name: name.to_owned(), values: [1.5; 7], ..Engine::default() };
    let mut stage = Stage::new(&kind(), movie, engine);
    stage.receive(&opening());
    assert_eq!(stage.call("initMenu", &[list]), Value::Unsigned(21));
    stage
}

fn entry(stage: &mut Stage<Engine>, place: u32, member: &str) -> Value {
    stage.movie.variable(&format!("root1.Menu_mc.list.{place}.{member}"))
}

#[test]
fn the_name_comes_before_the_attributes() {
    let mut stage = open("Nora");
    assert_eq!(entry(&mut stage, 0, "text"), "Nora".into());
    assert_eq!(entry(&mut stage, 1, "text"), "Attribute 0".into());
    stage.call("modValue", &[7.into(), 1.into()]);
    assert_eq!(entry(&mut stage, 7, "value"), Value::Unsigned(2));
    // Neither the name nor anything behind the last attribute has a value to change.
    stage.call("modValue", &[0.into(), 1.into()]);
    stage.call("modValue", &[8.into(), 1.into()]);
    assert_eq!(stage.engine.changes, [Change::Raise { attribute: 6, by: 1 }]);
}

#[test]
fn nobody_leaves_without_a_name() {
    for (name, question) in [("", Question::NoName), ("<b>", Question::BadName)] {
        let mut stage = open(name);
        stage.press("XButton");
        assert_eq!(stage.engine.asked, [question]);
        assert!(stage.engine.changes.is_empty());
    }
    let mut stage = open("Nate");
    stage.movie.put("root1.Menu_mc.pointsRemaining", 3.into());
    stage.call("tryCloseMenu", &[]);
    assert_eq!(stage.engine.asked, [Question::PointsLeft]);

    stage.movie.put("root1.Menu_mc.pointsRemaining", 0.into());
    stage.call("tryCloseMenu", &[]);
    assert_eq!(stage.engine.changes, [Change::Accept("Nate".into()), Change::LookAtSpeaker]);
    let last = stage.engine.basics.messages.last().unwrap();
    assert_eq!((last.menu, last.kind), (Name::new("SPECIALMenu"), MessageKind::Hide));
}

#[test]
fn a_name_can_come_from_the_keyboard_of_the_system() {
    let mut stage = open("Nora");
    assert_eq!(stage.call("startEditText", &[]), Value::Bool(true));
    stage.receive(&keyboard_closed(Some("Codsworth")));
    stage.update(0.1);
    assert_eq!(stage.movie.last("onVirtualKeyboardResult"), Some(&["Codsworth".into(), true.into()][..]));
    assert_eq!(stage.engine.changes.last(), Some(&Change::TakeLetters(false)));
    stage.receive(&keyboard_closed(None));
    assert_eq!(stage.movie.last("CancelVirtualKeyboardNameEdit"), Some(&["Codsworth".into()][..]));
}

#[test]
fn points_come_back_only_after_a_question() {
    let mut stage = open("Nora");
    stage.press("YButton");
    assert!(stage.engine.asked.is_empty(), "there is nothing to take back");
    stage.movie.put("root1.Menu_mc.isDirty", true.into());
    stage.press("YButton");
    assert_eq!(stage.engine.asked, [Question::Reset]);
    stage.receive(&reset_answered(1));
    assert!(stage.movie.last("ResetPoints").is_none() && stage.movie.last("CancelReset").is_some());
    stage.receive(&reset_answered(0));
    assert!(stage.movie.last("ResetPoints").is_some());
}

#[test]
fn keys_wait_while_the_name_is_written() {
    let mut stage = open("Nora");
    stage.movie.put("root1.Menu_mc.editingName", true.into());
    stage.press("Accept");
    assert!(stage.movie.last("IncrementPoints").is_none());
    stage.movie.put("root1.Menu_mc.editingName", false.into());
    stage.press("Accept");
    assert!(stage.movie.last("IncrementPoints").is_some());
    let message = Message { menu: Name::new("SPECIALMenu"), kind: MessageKind::Hide, payload: Payload::None };
    stage.receive(&message);
    assert_eq!(stage.engine.changes, [Change::StopPerk]);
}
