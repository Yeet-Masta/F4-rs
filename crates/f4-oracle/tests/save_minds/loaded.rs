//! What the game changes while it loads paths, places and things that several others share.
//!
//! These can be anywhere in somebody, many levels deep. So this does not change the data, but the text with which Rust
//! shows it, in which each field and each level has a line of its own.

use std::collections::HashMap;

use crate::original::{FormKind, WORLDS};

/// How much further in the next level begins.
const STEP: usize = 4;

/// Puts both sides into the form in which the game has it once it is loaded,
/// if all forms are of one kind.
///
/// - Those fields are left out that only take another kind.
/// - A triangle without a mesh means nothing. A cell that does not exist is none at all, and so is a door that is there,
///   but is none, nobody for whom doors open, and a form with a name that is none.
/// - Things that several others share have new numbers, so they are counted here. One that is not there is none.
/// - What is called unused is read and forgotten, and who listens is an object that the game makes anew.
/// - What somebody fights in is a world.
/// - Magic in a fight has no effect, as forms have none here.
/// - Who looks for doors begins anew if they were at it, and so does who chooses an animation to walk with.
/// - For until what somebody walks, only 0 to 2 stand for something. A direction is not kept for the reason 3, and who
///   stays on meshes looks for them anew after 0. How fast somebody turns is from 0 to 1.
pub fn as_loaded(forms: FormKind) -> impl Fn(String) -> String {
    let others: &[&str] = match forms {
        FormKind::Person => &["idle: NamedForm(", "first_idle: NamedForm(", "failed_idle: NamedForm("],
        FormKind::Idle => &["target: ", "locks: "],
    };
    move |text| {
        let mut loaded = Loaded { others, lines: Vec::new(), left_out: None, numbers: HashMap::new() };
        text.lines().for_each(|line| loaded.take(line));
        loaded.lines.join("\n")
    }
}

struct Loaded {
    /// How fields begin that are left out.
    others: &'static [&'static str],
    lines: Vec<String>,
    /// How far in the level begins that is left out.
    left_out: Option<usize>,
    /// The places of shared things in the order in which they come up, by their kind and number.
    numbers: HashMap<(&'static str, String), usize>,
}

impl Loaded {
    fn take(&mut self, line: &str) {
        let text = line.trim_start();
        let room = line.len() - text.len();
        if let Some(start) = self.left_out {
            self.left_out = Some(start).filter(|&start| room != start);
            return;
        }
        let is_other = self.others.iter().any(|other| text.starts_with(other));
        if is_other || text.starts_with("unused") || text.starts_with("listener: ") {
            self.left_out = text.ends_with(['(', '[']).then_some(room);
            return;
        }
        let text = self.changed(text, room);
        if let Some(text) = text {
            self.lines.push(format!("{:room$}{text}", ""));
        }
        self.leave_out_nothing();
    }

    /// What the last line but `back` says, without the room in front.
    fn last(&self, back: usize) -> &str {
        self.lines.iter().rev().nth(back).map_or("", |line| line.trim_start())
    }

    /// Puts something else in place of the end of the last line but `back`, and takes away what follows.
    fn replace_end(&mut self, back: usize, end: &str, with: &str) {
        self.lines.truncate(self.lines.len() - back);
        if let Some(start) = self.lines.last().and_then(|line| line.strip_suffix(end)) {
            let line = format!("{start}{with}");
            self.lines.pop();
            self.lines.push(line);
        }
    }

    fn changed(&mut self, text: &str, room: usize) -> Option<String> {
        if let Some(until) = text.strip_prefix("until: ") {
            let is_known = matches!(until, "0," | "1," | "2,");
            return Some(if is_known { text.to_owned() } else { format!("until: {},", u32::MAX) });
        }
        match (self.last(0), text) {
            ("FreezeDirection {", "kind: 3,") => return Some("kind: 0,".to_owned()),
            ("Clearance {", "stage: 1,") => return Some("stage: 0,".to_owned()),
            ("Bounds {", "knowledge: 0,") => return Some("knowledge: -1,".to_owned()),
            _ => {}
        }
        if self.last(5) == "transition: [" {
            match text {
                "state: 1," => return Some("state: 0,".to_owned()),
                "state: 7," => return Some("state: 6,".to_owned()),
                _ => {}
            }
        }
        if let Some(space) = text.strip_prefix("space: ") {
            let number = u32::from_str_radix(space.trim_end_matches(','), 16).unwrap_or_default();
            return Some(format!("space: {:08x},", if WORLDS.contains(&number) { number } else { 0 }));
        }
        if text.starts_with("effect: ") && self.last(0).starts_with("cost: ") {
            return Some(format!("effect: {},", u32::MAX));
        }
        if (0..3).any(|back| self.last(back) == "turning: [")
            && let Ok(speed) = text.trim_end_matches(',').parse::<f32>()
        {
            return Some(format!("{:?},", speed.clamp(0.0, 1.0)));
        }
        if text.starts_with("triangle: ") && self.last(0) == "mesh: 00000000," {
            return Some(format!("triangle: {},", u16::MAX));
        }
        let is_first = self.last(0).ends_with("Here(");
        if is_first || self.last(0).ends_with("Before(") {
            let key = (self.kind(), text.to_owned());
            if !is_first && !self.numbers.contains_key(&key) {
                self.replace_end(0, "Before(", "Nothing,");
                self.left_out = Some(room - STEP);
                return None;
            }
            let next = self.numbers.len() + 1;
            return Some(format!("thing {},", self.numbers.entry(key).or_insert(next)));
        }
        Some(text.to_owned())
    }

    /// What kind of thing the number stands for that comes next. Each kind has numbers of its own.
    fn kind(&self) -> &'static str {
        if self.last(0).contains("path: ") {
            "path"
        } else if self.last(0).contains("request: ") || self.last(1).starts_with("Path") {
            "request"
        } else {
            "thing"
        }
    }

    /// Takes away levels that say that there is something, but nothing of it.
    fn leave_out_nothing(&mut self) {
        if self.last(0) == ")," && self.last(1) == "00000000," && self.last(2).ends_with("around: Room(") {
            self.replace_end(2, "Room(", "Unknown,");
        }
        let is_no_door = self.last(1) == ")," && self.last(2) == "None," && self.last(3) == "Door(";
        if is_no_door && self.last(4).ends_with("Some(") {
            self.replace_end(4, "Some(", "None,");
        }
        let is_no_form = self.last(0) == ")," && self.last(1) == "00000000," && self.last(2) == "Some(";
        if is_no_form && self.last(3).ends_with("NamedForm(") {
            self.replace_end(2, "Some(", "None,");
        }
        let is_for_nobody = self.last(0) == ")," && self.last(3) == "person: 00000000," && self.last(4) == "Opener {";
        if is_for_nobody {
            self.replace_end(5, "Some(", "None,");
        }
    }
}
