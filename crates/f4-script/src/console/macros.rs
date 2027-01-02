//! Short words that stand for longer lines.
//!
//! One makes them with `macro hello player.say hello`, and they are kept in `Fallout4Console.ini`:
//!
//! ```ini
//! [Macros]
//! hello=player.say hello
//! heal=player.restoreav health %1=(100)
//! !bye=qqq
//! ```
//!
//! `%1` to `%9` are what one types behind a macro, and what follows them in `=(...)` counts if nothing is typed. A macro
//! with `!` only works at the start of a command.

use f4_core::text::is_whitespace;

/// Lines longer than this are cut off.
const MOST_BYTES: usize = 1023;
/// What ends a word.
const ENDS: &[char] = &[' ', '.', ';', '[', ']', '(', ')'];
/// The most things that one can type behind a macro.
const MOST_ARGUMENTS: usize = 9;

/// A word and what it stands for.
#[derive(Clone, Debug, PartialEq)]
struct Macro {
    name: String,
    text: String,
    /// Whether it comes with the game or from a mod, and not from the player's own file.
    is_default: bool,
}

/// All macros, by their names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Macros(Vec<Macro>);

impl Macros {
    /// Takes those of a file. Later ones with the same name count. Gives back how many lines had one.
    ///
    /// Hotkeys, which the same file has in `[Hotkeys]`, are left alone.
    pub fn read(&mut self, file: &str, is_default: bool) -> usize {
        let lines = file.lines().take_while(|line| !starts_with(line, "[hotkeys]"));
        let macros = lines.filter_map(|line| line.split_once('='));
        macros.map(|(name, text)| self.set(name.trim_end(), text.trim_end(), is_default)).count()
    }

    /// The part of the player's file that has them.
    pub fn write(&self) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        let own = self.0.iter().filter(|it| !it.is_default);
        let lines: String = own.map(|it| format!("{}={}\r\n", it.name, it.text)).collect();
        format!("[Macros]\r\n{lines}\r\n")
    }

    /// Makes a macro, and gives back what it stood for before.
    fn set(&mut self, name: &str, text: &str, is_default: bool) -> Option<String> {
        let new = Macro { name: name.to_owned(), text: text.to_owned(), is_default };
        match self.place(name) {
            Ok(place) => Some(std::mem::replace(&mut self.0[place], new).text),
            Err(place) => {
                self.0.insert(place, new);
                None
            }
        }
    }

    /// Where a macro is, or where it would be.
    fn place(&self, name: &str) -> Result<usize, usize> {
        let name = name.to_ascii_lowercase();
        self.0.binary_search_by(|it| it.name.to_ascii_lowercase().cmp(&name))
    }

    /// Does what stands behind the word `macro`: shows all macros, makes one, or takes one away. Gives back what the
    /// console says about it.
    pub(super) fn change(&mut self, rest: &str) -> Vec<String> {
        let rest = rest.trim_start();
        let (name, text) = rest.split_once(' ').unwrap_or((rest, ""));
        if name.is_empty() {
            let star = |it: &Macro| if it.is_default { ("* ", " *") } else { ("", "") };
            let show = |it: &Macro| format!("{}{} = {}{}", star(it).0, it.name, it.text, star(it).1);
            return self.0.iter().map(show).collect();
        }
        if !text.is_empty() {
            return vec![match self.set(name, text, false) {
                Some(old) => format!("Macro '{name}' for '{text}' added to replace '{old}'"),
                None => format!("Macro '{name}' for '{text}' added"),
            }];
        }
        let place = self.place(name).ok();
        place
            .map(|place| {
                format!("Macro '{}' removed", {
                    self.0.remove(place);
                    name
                })
            })
            .into_iter()
            .collect()
    }

    /// Puts the texts in the place of the macros in a line, also of those within texts, and says whether there were any.
    /// Several spaces become one, also if there were none.
    pub(super) fn expand(&self, line: &str) -> (String, bool) {
        /// A macro can have itself in its text.
        const MOST_ROUNDS: usize = 10;

        let (mut expanded, mut count) = self.expand_once(line);
        let has_any = count > 0;
        for _ in 0..MOST_ROUNDS {
            if count == 0 {
                break;
            }
            (expanded, count) = self.expand_once(&expanded);
        }
        (expanded, has_any)
    }

    /// Does that once, and says how many macros there were.
    fn expand_once(&self, line: &str) -> (String, usize) {
        let mut expanded = String::new();
        let mut count = 0;
        let mut words = Words { line, position: 0 };
        // Where the two words before this one ended.
        let mut before = None;
        let mut about = 0;
        let mut command = 0;
        while let Some(word) = words.next(ENDS, None) {
            let end_of_last = before.and_then(|end: usize| line[..end].chars().next_back());
            let is_start = matches!(end_of_last, None | Some(';')) || starts_with(&line[command..], FOR_EACH);
            if let Some(found) = self.0.iter().find(|it| it.is_called(word, is_start)) {
                let about = before.filter(|_| end_of_last == Some('.')).map(|end| &line[about..end]);
                expanded += &found.fill(&mut words, about);
                count += 1;
            } else {
                expanded += word;
            }
            let end = line[..words.position].chars().next_back().filter(|end| ENDS.contains(end));
            expanded.extend(end);
            if let Some(before) = before {
                about = before;
                if end == Some(';') {
                    command = words.position;
                }
            }
            before = Some(words.position);
        }
        (cut(expanded), count)
    }
}

/// Takes a line apart into words.
struct Words<'a> {
    line: &'a str,
    position: usize,
}

impl<'a> Words<'a> {
    /// The next word without space before it, up to one of `ends` or to `limit`. What ends it is left out.
    fn next(&mut self, ends: &[char], limit: Option<usize>) -> Option<&'a str> {
        let start = self.position + space_before(&self.line[self.position..]);
        let end = self.line[start..].find(ends).map(|length| start + length);
        let end = limit.map(|limit| end.map_or(limit, |end| end.min(limit))).or(end);
        // A limit can already be behind us.
        let word = self.line.get(start..end.unwrap_or(self.line.len())).unwrap_or_default();
        self.position = end.map_or(self.line.len(), |end| end + 1);
        (end.is_some() || !word.is_empty()).then_some(word)
    }
}

fn space_before(text: &str) -> usize {
    text.len() - text.trim_start_matches(is_whitespace).len()
}

/// How a line begins that is for everything around the player.
pub(super) const FOR_EACH: &str = "ForEachRef[";

/// The parts of a line between the starts of such loops.
pub(super) fn split_loops(line: &str) -> Vec<&str> {
    let lower = line.to_ascii_lowercase();
    let start = FOR_EACH.to_ascii_lowercase();
    let ends = lower.match_indices(&start).map(|(end, _)| end).chain([line.len()]);
    let mut from = 0;
    let parts = ends.map(|end| &line[std::mem::replace(&mut from, end + start.len())..end]);
    parts.filter(|part| !part.is_empty()).collect()
}

/// Whether a text starts with another, in any case.
pub(super) fn starts_with(text: &str, start: &str) -> bool {
    text.get(..start.len()).is_some_and(|it| it.eq_ignore_ascii_case(start))
}

fn cut(mut text: String) -> String {
    text.truncate(text.floor_char_boundary(MOST_BYTES));
    text
}

impl Macro {
    /// How many things one types behind it.
    fn argument_count(&self) -> usize {
        let numbers = self.text.split('%').skip(1).filter_map(|part| part.chars().next()?.to_digit(10));
        (numbers.max().unwrap_or_default() as usize).min(MOST_ARGUMENTS)
    }

    /// Whether a word is this macro. Some only are at the start of a command.
    fn is_called(&self, word: &str, is_start: bool) -> bool {
        match self.name.strip_prefix('!') {
            Some(name) => is_start && name.eq_ignore_ascii_case(word),
            None => self.name.eq_ignore_ascii_case(word),
        }
    }

    /// Its text, with what stands behind it in the place of its numbers. If it has several commands, each is `about`
    /// what stood before the macro.
    fn fill(&self, words: &mut Words<'_>, about: Option<&str>) -> String {
        let text = match about {
            Some(about) => {
                let commands: Vec<_> = self.text.split(';').map(|text| &text[space_before(text)..]).collect();
                commands.join(&format!(";{about}"))
            }
            None => self.text.clone(),
        };
        let count = self.argument_count();
        if count == 0 {
            return text;
        }
        let from = words.position.saturating_sub(1);
        let end = words.line.get(from..).and_then(|rest| rest.find(';')).map(|length| from + length);
        let arguments: Vec<_> = (0..count).map(|_| words.next(&[' ', ';'], end).unwrap_or_default()).collect();
        let mut filled = String::new();
        let mut text = &*text;
        while let Some((before, number)) = text.split_once('%') {
            filled += before;
            let mut letters = number.chars();
            let number = letters.next().and_then(|digit| digit.to_digit(10)).unwrap_or_default() as usize;
            text = letters.as_str();
            let mut default = "";
            if let Some(rest) = text.strip_prefix("=(") {
                let rest = &rest[space_before(rest)..];
                (default, text) = rest.split_once(')').unwrap_or((rest, ""));
            }
            let typed = number.checked_sub(1).and_then(|index| arguments.get(index)).filter(|word| !word.is_empty());
            filled += typed.copied().unwrap_or(default);
        }
        filled += text;
        filled
    }
}
