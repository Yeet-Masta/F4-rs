//! Types lines into a console with a few made-up commands. That every command works as in the game is compared in
//! `f4-oracle`.

use f4_formats::plugin::Tag;
use f4_forms::FormId;

use super::{
    Answer, Argument, Call, Command, CommandId, Commands, Console, Forms, Found, Group, Kind, Origin, Parameter, Wish,
    World, compile, table::Grammar,
};

const PLAYER: FormId = FormId(0x14);
const DOOR: FormId = FormId(0x0100_0801);
const CAPS: FormId = FormId(0xf);
const LUCK: FormId = FormId(0x900);

/// A command of the console with these parameters, by the numbers of their kinds. Those below zero are optional.
fn command(id: u16, name: &str, group: Group, needs_reference: bool, kinds: &[i32]) -> Command {
    let parameter = |kind: &i32| Parameter {
        name: "Something".to_owned(),
        kind: Kind::new(kind.unsigned_abs()),
        is_optional: *kind < 0,
    };
    Command {
        id: CommandId(id),
        name: name.to_owned(),
        short_name: String::new(),
        help: String::new(),
        needs_reference,
        parameters: kinds.iter().map(parameter).collect(),
        group,
        grammar: if kinds.is_empty() { Grammar::Nothing } else { Grammar::Parameters },
    }
}

fn commands() -> Commands {
    let console = vec![
        command(0x100, "Show", Group::Display, false, &[2]),
        command(0x101, "GetLocked", Group::Answers, true, &[]),
        command(0x102, "AddItem", Group::People, true, &[3, -1]),
        command(0x103, "GetSelectedRef", Group::State, false, &[]),
        command(0x104, "RunConsoleBatch", Group::State, false, &[0]),
        command(0x105, "PickRefByID", Group::State, false, &[-4]),
    ];
    Commands::new(Vec::new(), console, Vec::new())
}

/// A world with the player, a locked door, caps and a global.
struct Small {
    lines: Vec<String>,
    given: Vec<(Option<FormId>, Vec<Argument>)>,
    luck: f32,
}

impl Forms for Small {
    fn named(&self, name: &str) -> Option<Found> {
        name.eq_ignore_ascii_case("Luck").then_some(Found { id: LUCK, kind: Tag(*b"GLOB") })
    }

    fn numbered(&self, id: FormId) -> Option<Found> {
        let kinds = [(PLAYER, b"ACHR"), (DOOR, b"REFR"), (CAPS, b"MISC"), (LUCK, b"GLOB")];
        kinds.into_iter().find(|(it, _)| *it == id).map(|(id, kind)| Found { id, kind: Tag(*kind) })
    }

    fn player(&self) -> Option<FormId> {
        Some(PLAYER)
    }

    fn name_of(&self, form: FormId) -> String {
        if form == DOOR { "Door".to_owned() } else { String::new() }
    }

    fn is_interior(&self, _: FormId) -> bool {
        false
    }

    fn is_map_marker(&self, _: FormId) -> bool {
        false
    }

    fn has_container(&self, _: FormId) -> bool {
        false
    }

    fn message(&self, _: FormId) -> String {
        String::new()
    }

    fn statistic(&self, _: &str) -> Option<String> {
        None
    }

    fn object_type(&self, _: &str) -> Option<u8> {
        None
    }
}

impl World for Small {
    fn print(&mut self, line: &str) {
        self.lines.push(line.to_owned());
    }

    fn global(&self, _: FormId) -> f32 {
        self.luck
    }

    fn set_global(&mut self, _: FormId, value: f32) {
        self.luck = value;
    }

    fn answer(&mut self, call: &Call<'_>) -> Option<Answer> {
        let line = (call.about == Some(PLAYER)).then(|| "Nobody can lock the player.".to_owned());
        Some(Answer { value: if call.about == Some(DOOR) { 1.0 } else { 0.0 }, line })
    }

    fn change_people(&mut self, call: &Call<'_>) -> Option<f32> {
        self.given.push((call.about, call.arguments.to_vec()));
        Some(0.0)
    }

    fn change_world(&mut self, _: &Call<'_>) -> Option<f32> {
        None
    }

    fn change_scripts(&mut self, _: &Call<'_>) -> Option<f32> {
        None
    }

    fn change_state(&mut self, _: &Call<'_>) -> Option<f32> {
        None
    }

    fn change_display(&mut self, _: &Call<'_>) -> Option<f32> {
        None
    }

    fn references_around(&self) -> Vec<FormId> {
        vec![DOOR]
    }

    fn batch_file(&mut self, path: &str) -> Option<String> {
        (path == "BatchFiles\\gift.txt").then(|| "; a gift\r\nplayer.additem f 7\r\n".to_owned())
    }

    fn is_time_for(&mut self, _: &Call<'_>) -> bool {
        false
    }
}

/// Types these lines, and gives back what the world is then, and what the console wants at last.
fn typed(lines: &[&str]) -> (Small, Option<Wish>) {
    let mut world = Small { lines: Vec::new(), given: Vec::new(), luck: 0.0 };
    let mut console = Console::new(commands());
    let wishes = lines.iter().map(|line| console.enter(line, &mut world)).collect::<Vec<_>>();
    (world, wishes.last().copied().flatten())
}

fn caps(count: i32) -> Vec<Argument> {
    vec![Argument::Form(Found { id: CAPS, kind: Tag(*b"MISC") }), Argument::Whole(count)]
}

#[test]
fn a_line_names_who_what_and_how_much() {
    let (world, _) = typed(&["player.additem f 10"]);
    assert_eq!(world.given, [(Some(PLAYER), caps(10))]);
    assert_eq!(world.lines, ["player.additem f 10"]);
}

#[test]
fn a_line_becomes_what_older_games_stored() {
    let (world, _) = typed(&[]);
    let script = compile(&commands(), &world, "player.additem f 10", Origin::Console).script.unwrap();
    #[rustfmt::skip]
    let expected = [
        0x1c, 0, 1, 0,         // The next line is about the first reference.
        0x02, 1, 10, 0,        // The command, and that ten bytes follow.
        2, 0,                  // Two arguments:
        b'r', 2, 0,            // the second reference,
        b'n', 10, 0, 0, 0,     // and a whole number.
    ];
    assert_eq!(script.code, expected);
    let names: Vec<_> = script.references.iter().map(|reference| &*reference.name).collect();
    assert_eq!(names, ["player", "f"]);
}

#[test]
fn what_is_selected_is_what_commands_are_about() {
    let (world, _) = typed(&["prid", "pickrefbyid 1000801", "getlocked", "pickrefbyid; getlocked"]);
    let about_prid = "Script command \"prid\" not found.";
    assert_eq!(
        world.lines,
        ["prid", about_prid, "pickrefbyid 1000801", "getlocked", "GetLocked >> 1.00", "pickrefbyid; getlocked"]
    );
}

#[test]
fn an_answer_can_have_its_own_words() {
    let (world, _) = typed(&["player.getlocked", "set luck to player.getlocked + 1"]);
    let words = "Nobody can lock the player.";
    assert_eq!(world.lines[1..], [words, "set luck to player.getlocked + 1", words]);
    assert_eq!(world.luck, 1.0);
}

#[test]
fn whole_numbers_stay_whole_when_they_are_divided() {
    let (world, _) =
        typed(&["set luck to 7 / 2 * 1.5", "if luck == 4.5 && (3 - 5) < 0; show luck; else; show 1; endif"]);
    assert_eq!(world.luck, 4.5);
    assert_eq!(world.lines.last().unwrap(), "Value = 4.5000");
}

#[test]
fn nothing_runs_after_an_error() {
    let (world, _) = typed(&["player.additem f 1; bogus", "set luck to 1 / 0; player.additem f 1", "player.additem"]);
    assert!(world.given.is_empty());
    let message = "Missing parameter Something.\r\nCompiled script not saved!";
    assert_eq!(world.lines.last().unwrap(), message);
}

#[test]
fn macros_take_what_is_typed_behind_them() {
    let lines = ["macro caps additem f %1=(100)", "player.caps 5; player.caps", "macro"];
    let (world, wish) = typed(&lines);
    assert_eq!(world.given, [(Some(PLAYER), caps(5)), (Some(PLAYER), caps(100))]);
    assert_eq!(world.lines.last().unwrap(), "caps = additem f %1=(100)");
    assert_eq!(wish, None);
    assert_eq!(typed(&lines[..1]).1, Some(Wish::WriteMacros));
}

#[test]
fn macros_are_kept_in_a_file() {
    let mut macros = super::Macros::default();
    assert_eq!(macros.read("[Macros]\r\nb=show 2\r\nnothing\r\n[Hotkeys]\r\nF5=show 3\r\n", true), 1);
    assert_eq!(macros.read("[Macros]\r\na=show 1 \r\nA=show 4\r\n", false), 2);
    // Those of the game have a file of their own.
    assert_eq!(macros.write(), "[Macros]\r\nA=show 4\r\n\r\n");
}

#[test]
fn loops_take_what_fits_a_condition() {
    let (world, _) = typed(&["ForEachRef[getlocked]additem f 1", "ForEachRef[getlocked - 1]additem f 2"]);
    assert_eq!(world.given, [(Some(DOOR), caps(1))]);
    assert_eq!(world.lines[1], "Door (01000801): additem f 1");
}

#[test]
fn batch_files_run_line_by_line() {
    let (world, _) = typed(&["runconsolebatch gift", "runconsolebatch nothing"]);
    assert_eq!(world.given, [(Some(PLAYER), caps(7))]);
    assert_eq!(world.lines[1..3], ["> ; a gift", "> player.additem f 7"]);
    assert_eq!(world.lines.last().unwrap(), "Batch file could not be found/opened.");
}

#[test]
fn tables_come_from_the_program() {
    assert!(Commands::find(b"MZ and nothing else").is_err());
}
