//! Long conversations with menus, in which the game and somebody at the controls do things at random. After each of them
//! both players have to show the same and to have called the game with the same.
//!
//! A test takes few steps, so that all of them end within a minute. `F4_STEPS` sets how many each conversation takes,
//! `F4_SEEDS` how many there are for each menu, and `F4_FIRST_SEED` from which on.

mod crafting;
mod dialogue;
mod dice;
mod level_up;
mod lock;
mod map;
mod start;
mod terminal;
mod trade;
mod workshop;

use std::{collections::BTreeSet, env, mem, str::FromStr, sync::Arc};

use f4_oracle::{
    player::{Action, Answers, Call, Data, Input, Opening, Shown, Step, Target},
    scaleform::{Files, MENUS, Menu, SCREEN, Scaleform},
};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    compare,
    mods::GAME,
};

use self::dice::Dice;
use super::{errors, surprises};

/// How many steps a conversation takes, if nobody asks for more.
const STEPS: u32 = 60;
/// How many conversations there are for each menu, if nobody asks for more.
const SEEDS: u64 = 2;

/// Most edges are at whole 20ths of a pixel, and there Ruffle and the game can take different sides. So the mouse is
/// always a little beside them.
const BESIDE: f32 = 0.25 / 20.0;

/// A menu, and what can happen to it.
struct Conversation {
    /// The name of the menu.
    menu: &'static str,
    /// The path of the object that the game talks to.
    object: &'static str,
    opening: Opening,
    /// What the game does first, to fill the menu.
    begin: Vec<Step>,
    /// What the game may do after that, each as likely as the others.
    game: Vec<fn(&mut Dice) -> Vec<Move>>,
    /// The names of actions that the menu listens to.
    actions: &'static [&'static str],
    /// The keys that it listens to, by their numbers in Flash.
    keys: &'static [u32],
}

/// Something that happens to a menu.
#[derive(Clone, Debug)]
enum Move {
    /// The game calls a function of the movie, by its path from the object of the menu.
    Call(String, Vec<Data>),
    /// The same for a function of something that can be gone.
    CallIfThere(String, Vec<Data>),
    /// The game sets a variable, by its path from the object of the menu.
    Set(String, Data),
    /// The game does something with what it has kept.
    Act(Action),
    /// The game answers something else from now on.
    Answer(Answers),
    /// Somebody presses what stands for an action, and lets go of it after so many frames.
    Press(&'static str, u32),
    /// Somebody presses a key, and lets go of it after so many frames.
    Key(u32, u32),
    /// Somebody points at the visible text of this number, counted around, and clicks if it is so.
    Point { text: usize, is_clicked: bool },
    /// Somebody points at any place.
    Mouse { x: f32, y: f32, is_clicked: bool },
    /// Somebody turns the wheel where the mouse is.
    Wheel(i8),
    /// So many frames pass.
    Wait(u32),
}

/// A call without arguments or with some.
fn call<const N: usize>(function: &str, arguments: [Data; N]) -> Move {
    Move::Call(function.to_owned(), arguments.into())
}

fn set(variable: &str, value: impl Into<Data>) -> Move {
    Move::Set(variable.to_owned(), value.into())
}

fn whole(number: u32) -> Data {
    f64::from(number).into()
}

/// A step of the beginning, in which the game calls a function of the menu.
fn first(object: &str, function: &str, arguments: Vec<Data>) -> Step {
    Step::Game(Action::call(Target::movie(object), function, arguments))
}

impl Conversation {
    /// What happens next.
    fn next(&self, dice: &mut Dice) -> Vec<Move> {
        /// The letters that somebody can type and the arrows come from `keys`. Most keys are let go at once.
        const HELD: [u32; 4] = [1, 1, 2, 20];

        let has_game = !self.game.is_empty();
        match dice.below(12) {
            0 | 1 if has_game => (dice.pick(&self.game))(dice),
            2..=4 if !self.actions.is_empty() => vec![Move::Press(dice.pick(self.actions), dice.pick(&HELD))],
            5..=8 if !self.keys.is_empty() => vec![Move::Key(dice.pick(self.keys), dice.pick(&HELD))],
            9 if dice.is_lucky() => vec![Move::Wheel(dice.pick(&[-1, 1, -3, 3]))],
            10 => {
                let [x, y] = SCREEN.map(|size| dice.below(size) as f32 + 0.5 + BESIDE);
                vec![Move::Mouse { x, y, is_clicked: dice.is_lucky() }]
            }
            9 => vec![Move::Wait(1 + dice.below(30))],
            _ => vec![Move::Point { text: dice.below(1000) as usize, is_clicked: dice.below(3) > 0 }],
        }
    }
}

/// A conversation that runs in both players.
struct Running<'a> {
    both: Both<'a>,
    object: &'static str,
    /// Where the mouse is, in each player.
    mouse: [[f32; 2]; 2],
    /// The names of the functions that the movie called.
    called: BTreeSet<String>,
    /// What the players did since they last were the same.
    news: [News; 2],
    /// How often one of them was the same a step later only.
    late: u32,
}

/// What a player did.
#[derive(Default)]
struct News {
    calls: Vec<Call>,
    /// The files that the movie asked for and that were there.
    files: Vec<String>,
    errors: usize,
}

impl Running<'_> {
    /// Does something in both players. Gives what they answer, if they do not agree.
    fn make(&mut self, next: &Move) -> Result<(), String> {
        let path = |name: &str| format!("{}.{name}", self.object);
        match next {
            Move::Call(function, arguments) | Move::CallIfThere(function, arguments) => {
                let [game, ruffle] = self.both.call(&path(function), arguments);
                self.both.run(1);
                if !same_answers(game.as_ref(), ruffle.as_ref()) {
                    return Err(format!("{function} gives {game:?} and {ruffle:?}"));
                }
                self.take_errors();
                let has_to_be_there = matches!(next, Move::Call(..));
                if has_to_be_there && game.is_none() && self.news[0].errors == 0 {
                    return Err(format!("{function} is not there"));
                }
            }
            Move::Set(variable, value) => {
                let [game, ruffle] = self.both.set(&path(variable), value);
                self.both.run(1);
                if game != ruffle {
                    return Err(format!("{variable} can be set: {game} and {ruffle}"));
                }
            }
            Move::Act(action) => {
                self.both.step(&Step::Game(action.clone()));
                self.both.run(1);
            }
            Move::Answer(answers) => self.both.step(&Step::Answer(answers.clone())),
            Move::Press(action, frames) => {
                for (is_pressed, frames) in [(true, *frames), (false, 1)] {
                    let arguments = [(*action).into(), Data::Bool(is_pressed)];
                    let [game, ruffle] = self.both.call(&path("ProcessUserEvent"), &arguments);
                    self.both.run(frames);
                    if !same_answers(game.as_ref(), ruffle.as_ref()) {
                        return Err(format!("{action} gives {game:?} and {ruffle:?}"));
                    }
                }
            }
            Move::Key(key, frames) => {
                for (input, frames) in [(Input::KeyDown(*key), *frames), (Input::KeyUp(*key), 1)] {
                    self.both.step(&Step::Input(input));
                    self.both.run(frames);
                }
            }
            Move::Point { text, is_clicked } => {
                let places = [self.both.game.shown().expect("a movie has a stage"), self.both.ruffle.shown()];
                let [game, ruffle] = places.map(|shown| visible_texts(&shown));
                if game.len() != ruffle.len() {
                    return Err(format!("there are {} and {} visible texts", game.len(), ruffle.len()));
                }
                if let Some(index) = text.checked_rem(game.len()) {
                    self.point([game[index], ruffle[index]], *is_clicked);
                }
            }
            Move::Mouse { x, y, is_clicked } => self.point([[*x, *y]; 2], *is_clicked),
            Move::Wheel(lines) => {
                let [game, ruffle] = self.mouse.map(|[x, y]| Input::MouseWheel { x, y, lines: *lines });
                self.both.game.handle(game);
                self.both.ruffle.handle(ruffle);
                self.both.run(1);
            }
            Move::Wait(frames) => self.both.run(*frames),
        }
        Ok(())
    }

    fn point(&mut self, places: [[f32; 2]; 2], is_clicked: bool) {
        type Kind = fn(f32, f32) -> Input;
        let kinds: [Kind; 3] =
            [|x, y| Input::MouseMove { x, y }, |x, y| Input::MouseDown { x, y }, |x, y| Input::MouseUp { x, y }];
        self.mouse = places;
        for kind in &kinds[..if is_clicked { 3 } else { 1 }] {
            let [game, ruffle] = places.map(|[x, y]| kind(x, y));
            self.both.game.handle(game);
            self.both.ruffle.handle(ruffle);
            self.both.run(1);
        }
    }

    /// Where the players differ now, and in what they have done since they last were the same. What one of them does a step
    /// later than the other is no difference, but is counted.
    fn differences(&mut self) -> Vec<String> {
        let found = self.differences_now();
        if found.is_empty() {
            return found;
        }
        self.both.run(1);
        if self.differences_now().is_empty() {
            self.late += 1;
            return Vec::new();
        }
        found
    }

    fn take_errors(&mut self) {
        for (news, errors) in self.news.iter_mut().zip(errors(&mut self.both)) {
            news.errors += errors;
        }
    }

    fn differences_now(&mut self) -> Vec<String> {
        let calls = self.both.take_calls();
        let files = self.both.take_found_files();
        for (news, (calls, files)) in self.news.iter_mut().zip(calls.into_iter().zip(files)) {
            news.calls.extend(calls);
            news.files.extend(files);
        }
        self.take_errors();

        let mut found = Vec::new();
        let [game, ruffle] = &self.news;
        let [only_game, only_ruffle] = compare::calls(&game.calls, &ruffle.calls);
        if !only_game.is_empty() || !only_ruffle.is_empty() {
            found.push(format!("calls: {only_game:?} {only_ruffle:?}"));
        } else if !game.calls.iter().map(|call| &call.name).eq(ruffle.calls.iter().map(|call| &call.name)) {
            let names = [game, ruffle].map(|news| news.calls.iter().map(|call| &call.name).collect::<Vec<_>>());
            found.push(format!("the order of calls: {names:?}"));
        }
        if game.files != ruffle.files {
            found.push(format!("files: {:?} {:?}", game.files, ruffle.files));
        }
        if game.errors != ruffle.errors {
            found.push(format!("errors: {} {}", game.errors, ruffle.errors));
        }
        // Where keys go.
        let [game, ruffle] = self.both.variable("root1.stage.focus");
        if !same_answers(game.as_ref(), ruffle.as_ref()) {
            found.push(format!("the focus is on {game:?} {ruffle:?}"));
        }
        found.extend(surprises(&mut self.both));
        if found.is_empty() {
            let [game, _] = mem::take(&mut self.news);
            self.called.extend(game.calls.into_iter().map(|call| call.name));
        }
        found
    }
}

/// Whether two results of a function are the same.
fn same_answers(game: Option<&Data>, ruffle: Option<&Data>) -> bool {
    match (game, ruffle) {
        (Some(game), Some(ruffle)) => compare::same(game, ruffle),
        (None, None) => true,
        _ => false,
    }
}

/// Where the texts that can be seen begin on the screen, with a few pixels into their letters.
fn visible_texts(shown: &Shown) -> Vec<[f32; 2]> {
    const INTO: f64 = 6.0 + BESIDE as f64;
    super::talking::all_texts(shown).iter().map(|seen| seen.place.map(|edge| (edge + INTO) as f32)).collect()
}

/// A number from the environment, or the usual one.
fn wanted<T: FromStr>(name: &str, usual: T) -> T {
    env::var(name).ok().and_then(|number| number.parse().ok()).unwrap_or(usual)
}

/// What came of a conversation.
struct Held {
    /// The names of the functions that the movie called.
    called: BTreeSet<String>,
    /// How many moves there were.
    moves: usize,
    /// After how many of them one player was a step behind.
    late: u32,
}

/// Holds one conversation, or tells what went wrong.
fn hold(
    scaleform: &mut Scaleform,
    files: &Arc<Files>,
    conversation: &Conversation,
    seed: u64,
    steps: u32,
) -> Result<Held, String> {
    /// How much is told.
    const LAST_MOVES: usize = 4;
    const LETTERS: usize = 200;
    const DIFFERENCES: usize = 12;

    let menu = menu(conversation);
    let mut dice = Dice::new(seed);
    let both = Both::open_menu_with(scaleform, files, menu, &conversation.opening)?;
    let mut running = Running {
        both,
        object: conversation.object,
        mouse: [[0.0; 2]; 2],
        called: BTreeSet::new(),
        news: Default::default(),
        late: 0,
    };
    for step in &conversation.begin {
        running.both.step(step);
    }
    // The wheel turns where the mouse is, and that has to be somewhere.
    running.point([SCREEN.map(|size| size as f32 / 2.0 + BESIDE); 2], false);
    let mut made = Vec::new();
    let tell = |found: &[String], made: &[Move]| {
        // Texts of whole pages are in some of them.
        let last = made[made.len().saturating_sub(LAST_MOVES)..]
            .iter()
            .map(|one| format!("{one:.0?}").chars().take(LETTERS).collect());
        let last: Vec<String> = last.collect();
        let found = found.iter().take(DIFFERENCES).cloned().collect::<Vec<_>>().join("\n  ");
        format!("{} {seed}, after {} moves, the last {last:?}:\n  {found}", conversation.menu, made.len())
    };
    let found = running.differences();
    if !found.is_empty() {
        return Err(tell(&found, &made));
    }
    for _ in 0..steps {
        for next in conversation.next(&mut dice) {
            let result = running.make(&next);
            made.push(next);
            let mut found = running.differences();
            found.extend(result.err());
            if !found.is_empty() {
                return Err(tell(&found, &made));
            }
        }
    }
    Ok(Held { called: running.called, moves: made.len(), late: running.late })
}

fn menu(conversation: &Conversation) -> &'static Menu {
    MENUS.iter().find(|menu| menu.name == conversation.menu).expect("the menu is one of the game's")
}

/// Holds several conversations of each kind, and ends the test if the players differ in one. `never_called` are the
/// functions of the game that no movie calls in as many steps as are usual, so that none is forgotten.
fn hold_all(conversations: &[Conversation], never_called: &[&str]) {
    /// How many of a hundred moves may leave one player a step behind.
    const MOST_LATE: usize = 2;

    let steps = wanted("F4_STEPS", STEPS);
    let seeds = wanted("F4_SEEDS", SEEDS);
    let first_seed = wanted("F4_FIRST_SEED", 0);
    let files = Files::open(&GAME[..1]);
    let mut failures = Vec::new();
    let mut called = BTreeSet::new();
    let mut offered = BTreeSet::new();
    let (mut moves, mut late) = (0, 0);
    with_scaleform(&files, |scaleform| {
        for conversation in conversations {
            offered.extend(scaleform.functions(menu(conversation)).iter().cloned());
            for seed in first_seed..first_seed + seeds {
                match hold(scaleform, &files, conversation, seed, steps) {
                    Ok(held) => {
                        called.extend(held.called);
                        moves += held.moves;
                        late += held.late as usize;
                    }
                    Err(failure) => failures.push(failure),
                }
            }
        }
    });
    assert!(failures.is_empty(), "{} conversations differ:\n{}", failures.len(), failures.join("\n"));

    let name = conversations[0].menu;
    println!("{name}: {moves} moves, and after {late} of them one player was a step behind");
    assert!(late * 100 <= moves * MOST_LATE, "{name}: {late} of {moves} moves");
    let missing: Vec<&str> = offered.difference(&called).map(String::as_str).collect();
    println!("{name}: never called {missing:?}");
    if (steps, seeds, first_seed) == (STEPS, SEEDS, 0) {
        assert_eq!(missing, never_called, "{name}");
    }
}
