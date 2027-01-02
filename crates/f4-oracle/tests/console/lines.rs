//! Makes up lines: most of them nearly right, and some of them broken.

use f4_script::console::{Command, Commands, Kind};

use crate::world::{FORMS, STATISTIC};

/// Makes up texts for the console. The same number gives the same texts.
pub struct Lines<'a> {
    commands: &'a Commands,
    state: u64,
}

/// What an expression or a parameter can have that is no command.
const VALUES: &[&str] = &[
    "0",
    "1",
    "7",
    "-3",
    "2147483647",
    "99999999999",
    "-99999999999",
    "0.5",
    "-.25",
    "3.",
    "1.2.3",
    "1..2",
    "007",
    "a",
    "b",
    "r",
    "q",
    "TestGLOB",
    "My_Global-1",
    "1Global",
    "set",
    "getav",
    "TestMISC",
    "MarkerRef",
    "\"Some Body\"",
    "nothing",
    "1e5",
    "0x10",
    "-",
    ".",
    "player.getlevel",
    "TestREFR.getlocked",
    "getlocked",
    "playerref.getav TestAVIF",
    "getcurrenttime",
    "r.getdistance testrefr",
    "getrandompercent",
    "TestQUST.a",
    "nobody.b",
    "getselectedref",
    "testrefr",
    "f",
    "\"a b\"",
    "\"two words\"",
];
const OPERATORS: &[&str] =
    &["+", "-", "*", "/", "%", "==", "!=", "<", ">", "<=", ">=", "&&", "||", "~", "=", "!", "&", "|"];
const REFERENCES: &[&str] = &[
    "player",
    "PlayerRef",
    "14",
    "TestREFR",
    "TestACHR",
    "testphzd",
    "ff000801",
    "MarkerRef",
    "\"Some Body\"",
    "r",
    "q",
    "nobody",
    "TestNPC_",
    "TestQUST",
    "a",
    "\"\"",
    "f",
    "-5",
    "player.player",
];
/// What a line is made of if it is not to make sense.
const LETTERS: &str = "\u{e9}\u{20ac} \t,.\"()%;#_-09azAZ&|=<>!~+*/[]{}\\'\r\n";

impl<'a> Lines<'a> {
    pub fn new(commands: &'a Commands, seed: u64) -> Self {
        Self { commands, state: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1 }
    }

    /// A number below `limit`.
    fn below(&mut self, limit: usize) -> usize {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        (self.state >> 20) as usize % limit
    }

    /// True once in so many times.
    fn once_in(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }

    fn one_of<'b>(&mut self, words: &[&'b str]) -> &'b str {
        words[self.below(words.len())]
    }

    /// One line with a command that has parameters, or a small script.
    pub fn text(&mut self) -> String {
        let mut text = if self.once_in(3) { self.script() } else { self.command_line() };
        while self.once_in(4) {
            self.break_something(&mut text);
        }
        text
    }

    /// A line with this command about somebody, whose arguments fit.
    pub fn fitting(&mut self, command: &Command) -> String {
        self.with_argument(command, usize::MAX, "")
    }

    /// The same with this word in the place of one argument.
    pub fn with_argument(&mut self, command: &Command, place: usize, word: &str) -> String {
        let mut line = format!("TestACHR.{}", command.name);
        for (index, parameter) in command.parameters.iter().enumerate() {
            line += " ";
            line += &if index == place { word.to_owned() } else { self.argument(parameter.kind, true) };
        }
        line
    }

    fn command(&mut self) -> &'a Command {
        let commands = self.commands;
        loop {
            let place = self.below(commands.iter().count());
            let command = commands.iter().nth(place).unwrap();
            if !command.name.is_empty() && !crate::is_left_out(command) {
                return command;
            }
        }
    }

    fn command_line(&mut self) -> String {
        let command = self.command();
        let has_short_name = !command.short_name.is_empty();
        let mut line = String::new();
        if if command.needs_reference { !self.once_in(6) } else { self.once_in(8) } {
            line += self.one_of(REFERENCES);
            line += ".";
        }
        let name = if has_short_name && self.once_in(2) { &command.short_name } else { &command.name };
        line += &if self.once_in(3) { name.to_ascii_lowercase() } else { name.clone() };
        for parameter in &command.parameters {
            if self.once_in(if parameter.is_optional { 3 } else { 20 }) {
                break;
            }
            let space = self.below(12);
            line += [",", "  ", "\t", " , "].get(space).copied().unwrap_or(" ");
            let fits = !self.once_in(6);
            line += &self.argument(parameter.kind, fits);
        }
        if self.once_in(12) {
            line += " ";
            line += self.one_of(VALUES);
        }
        line
    }

    fn argument(&mut self, kind: Kind, fits: bool) -> String {
        let form = |this: &mut Self| FORMS[this.below(FORMS.len())].name.clone();
        if !fits {
            return if self.once_in(2) { self.one_of(VALUES).to_owned() } else { quoted(form(self)) };
        }
        match kind {
            Kind::Text => self.one_of(&["word", "\"two words\"", "\"100%\"", "1.5"]).to_owned(),
            Kind::Whole | Kind::Number | Kind::Unreadable => self.one_of(&VALUES[..18]).to_owned(),
            // Some form with the right type, which is found by looking for one that the port takes.
            Kind::Form(kind) => {
                let fitting: Vec<_> = FORMS.iter().filter(|form| kind.takes(form.kind)).collect();
                let form = fitting[self.below(fitting.len())];
                if self.once_in(3) || form.name.is_empty() {
                    format!("{:x}", form.id)
                } else {
                    quoted(form.name.clone())
                }
            }
            Kind::Axis => self.one_of(&["x", "Y", "zebra"]).to_owned(),
            Kind::Word(words) => {
                let words = words.iter();
                self.one_of(&words.collect::<Vec<_>>()).to_owned()
            }
            Kind::Crime => self.one_of(&["0", "6", "7", "-1", "3"]).to_owned(),
            Kind::ObjectType => self.one_of(&["Armor", "\"constructible object\"", "Scene", "GodRays"]).to_owned(),
            Kind::Statistic => quoted(STATISTIC.to_ascii_lowercase()),
            Kind::MovementBefore | Kind::MovementAfter => {
                let speed = self.one_of(&["Standing", "walking", "Running", "Flying"]);
                let directions = ["", "_FacingForward", "_strafingleft", "_FacingLeft", "_StrafingBackward", "_"];
                format!("{speed}{}", self.one_of(&directions))
            }
            Kind::Alias | Kind::Unknown(_) => self.one_of(VALUES).to_owned(),
        }
    }

    fn expression(&mut self, depth: usize) -> String {
        let mut expression = String::new();
        loop {
            if self.once_in(6) {
                expression += "-";
            }
            if depth < 3 && self.once_in(4) {
                expression += "(";
                expression += &self.expression(depth + 1);
                expression += ")";
            } else {
                expression += self.one_of(VALUES);
            }
            if expression.len() > 60 || self.once_in(2) {
                return expression;
            }
            let space = if self.once_in(3) { "" } else { " " };
            let known = if self.once_in(15) { OPERATORS.len() } else { 13 };
            expression += space;
            expression += self.one_of(&OPERATORS[..known]);
            expression += space;
        }
    }

    fn script(&mut self) -> String {
        let mut lines = Vec::new();
        for (kind, name) in
            [("int", "a_b"), ("int", "a"), ("float", "b-a"), ("float", "b"), ("ref", "r"), ("short", "\"two words\"")]
        {
            if !self.once_in(4) {
                lines.push(format!("{kind} {name}"));
            }
        }
        if self.once_in(20) {
            lines.push(format!("{} {}", self.one_of(&["long", "ref", "scn"]), self.one_of(VALUES)));
        }
        let is_block = self.once_in(8);
        if is_block {
            let block = self.one_of(&["GameMode", "menumode 5", "onactivate", "onhit TestACHR", "bogus", ""]);
            lines.push(format!("begin {block}"));
        }
        self.statements(&mut lines, 0);
        if is_block && !self.once_in(6) {
            lines.push("end".to_owned());
            if self.once_in(2) {
                lines.push("show 2".to_owned());
            }
        }
        let end = self.one_of(&["\n", "\r\n", "\n\n", " ; words\n", "\n"]);
        lines.join(end)
    }

    fn statements(&mut self, lines: &mut Vec<String>, depth: usize) {
        for _ in 0..1 + self.below(3) {
            match self.below(8) {
                0 | 1 => {
                    let target = self.one_of(&["a", "b", "r", "TestGLOB", "\"two\"", "q", "TestMISC", "show"]);
                    lines.push(format!("set {target} to {}", self.expression(0)));
                }
                2 | 3 if depth < 3 => {
                    lines.push(format!("if {}", self.expression(0)));
                    self.statements(lines, depth + 1);
                    if self.once_in(3) {
                        lines.push(format!("elseif {}", self.expression(0)));
                        self.statements(lines, depth + 1);
                    }
                    if self.once_in(2) {
                        lines.push("else".to_owned());
                        self.statements(lines, depth + 1);
                    }
                    if !self.once_in(20) {
                        lines.push("endif".to_owned());
                    }
                }
                4 => lines.push(format!("show {}", self.one_of(&["a", "b", "TestGLOB", "q", "1.5"]))),
                5 => lines.push("r.getdistance testrefr".to_owned()),
                6 if self.once_in(4) => {
                    lines.push(self.one_of(&["return", "ref late", "", ";", "While_DEPRECATED"]).to_owned());
                }
                _ => lines.push(self.command_line()),
            }
        }
    }

    /// A batch file.
    pub fn batch(&mut self) -> String {
        let lines: Vec<_> = (0..1 + self.below(6))
            .map(|_| match self.below(6) {
                0 => String::new(),
                1 => self.one_of(&["x", "; words", "  ", "if 1", "endif", "show 1 ; words"]).to_owned(),
                // Longer than the game reads at once.
                2 => format!("show 1{}show 2", " ".repeat(240 + self.below(30))),
                _ => self.text().replace('\n', " "),
            })
            .collect();
        lines.join(self.one_of(&["\n", "\r\n", "\n\n"]))
    }

    /// Lines that make macros and use them.
    pub fn with_macros(&mut self) -> Vec<String> {
        const NAMES: &[&str] = &["m", "N", "!bang", "show", "two", "player", "gl"];
        const TEXTS: &[&str] = &[
            "show 5",
            "show %1",
            "show %2=(7)",
            "show 1;show %1=( 3)",
            "getlocked;getdistance %1",
            "m",
            "n %1 %2",
            "testrefr",
            "ForEachRef[getlocked]show 2",
            "1",
            "show 100%",
            "show %9%1",
            "%1=(show) %2=(4",
            "player.getav testavif",
        ];
        const USES: &[&str] = &[
            "m",
            "n 5",
            "N 5 6 7",
            "bang",
            "show 3;bang",
            "testachr.m 4",
            "testachr.two testrefr;show 1",
            "m;m 2;gl",
            "  m",
            "help m",
            "find m",
            "show   4",
            "\"m\" 3",
            "ForEachRef[m]show 9",
            "ForEachRef[]show 8",
            "show (m)",
            "gl 1;;2",
            "foreachref[getdistance testrefr]show 3#;show 4",
            "ForEachRef[getdistance testrefr > 2]getlocked",
            "m#5",
            "ForEachRef[bogus]show 1",
            "show 1 ForEachRef[getlocked]show 2",
            "player.show 1",
            "testachr.bang",
            "ForEachRef",
            "ForEachRef[getlocked",
            "help \"a   b\"",
            "GetGraphVariableInt  \"a  b\"",
            "testachr.sendanimevent \"a   b\"",
            "set TestGLOB to m;show TestGLOB",
            "ForEachRef[show 1",
            "",
            "sof",
            ";",
            "m.n",
        ];

        (0..3 + self.below(8))
            .map(|_| match self.below(7) {
                0..3 => format!("macro {} {}", self.one_of(NAMES), self.one_of(TEXTS)),
                3 => self
                    .one_of(&["macro", "MACRO m", "macro  n ", "macro none", "macros", "macro\tm show 1"])
                    .to_owned(),
                _ => {
                    let mut line = self.one_of(USES).to_owned();
                    if self.once_in(5) {
                        line += self.one_of(&[" ", ";", " 7", ".show 1", "#"]);
                    }
                    line
                }
            })
            .collect()
    }

    fn break_something(&mut self, text: &mut String) {
        let mut letters: Vec<_> = text.chars().collect();
        let place = self.below(letters.len() + 1);
        let other: Vec<_> = LETTERS.chars().collect();
        let letter = other[self.below(other.len())];
        match self.below(3) {
            0 => letters.insert(place, letter),
            1 if place < letters.len() => {
                letters.remove(place);
            }
            _ if place < letters.len() => letters[place] = letter,
            _ => {}
        }
        *text = letters.into_iter().collect();
    }
}

fn quoted(name: String) -> String {
    if name.contains([' ', '%']) { format!("\"{name}\"") } else { name }
}
