//! Long conversations with menus, in which the game and somebody at the controls do things at random. After each of them
//! both players have to show the same and to have called the game with the same.
//!
//! A test takes few steps, so that all of them end within a minute. `F4_STEPS` sets how many each conversation takes, and
//! `F4_SEEDS` how many there are for each menu.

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

use std::{collections::BTreeSet, env, str::FromStr, sync::Arc};

use f4_oracle::{
    player::{Action, Answers, Data, Input, Opening, Shown, Step, Target},
    scaleform::{Files, MENUS, SCREEN, Scaleform},
};
use ruffle_experiment::{
    both::{Both, with_scaleform},
    compare,
    mods::GAME,
};

use self::dice::Dice;
use super::{errors, surprises};

/// How many steps a conversation takes, if nobody asks for more.
const STEPS: u32 = 40;
/// How many conversations there are for each menu, if nobody asks for more.
const SEEDS: u64 = 2;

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
        match dice.below(10) {
            0..=2 if has_game => (dice.pick(&self.game))(dice),
            3 | 4 if !self.actions.is_empty() => vec![Move::Press(dice.pick(self.actions), dice.pick(&HELD))],
            5 | 6 if !self.keys.is_empty() => vec![Move::Key(dice.pick(self.keys), dice.pick(&HELD))],
            7 => vec![Move::Wheel(dice.pick(&[-1, 1, -3, 3]))],
            8 => {
                let [x, y] = SCREEN.map(|size| dice.below(size) as f32 + 0.5);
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
}

impl Running<'_> {
    /// Does something in both players. Gives what they answer, if they do not agree.
    fn make(&mut self, next: &Move) -> Result<(), String> {
        let path = |name: &str| format!("{}.{name}", self.object);
        match next {
            Move::Call(function, arguments) => {
                let [game, ruffle] = self.both.call(&path(function), arguments);
                self.both.run(1);
                if !same_answers(game.as_ref(), ruffle.as_ref()) {
                    return Err(format!("{function} gives {game:?} and {ruffle:?}"));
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

    /// Where the players differ now, and in what they have done since this was last asked.
    fn differences(&mut self) -> Vec<String> {
        let mut found = Vec::new();
        let [game, ruffle] = self.both.take_calls();
        self.called.extend(game.iter().map(|call| call.name.clone()));
        let [only_game, only_ruffle] = compare::calls(&game, &ruffle);
        if !only_game.is_empty() || !only_ruffle.is_empty() {
            found.push(format!("calls: {only_game:?} {only_ruffle:?}"));
        } else if !game.iter().zip(&ruffle).all(|(game, ruffle)| game.name == ruffle.name) {
            let names = [game, ruffle].map(|calls| calls.into_iter().map(|call| call.name).collect::<Vec<_>>());
            found.push(format!("the order of calls: {names:?}"));
        }
        let [game, ruffle] = self.both.take_files();
        if game != ruffle {
            found.push(format!("files: {game:?} {ruffle:?}"));
        }
        let all = self.both.take_messages();
        if env::var("F4_FROM").is_ok() && !all[0].is_empty() {
            eprintln!("MSG {all:.900?}");
        }
        let [game, ruffle] = errors_of(all);
        if game != ruffle {
            found.push(format!("errors: {game} {ruffle}"));
        }
        // Where keys go.
        let [game, ruffle] = self.both.variable("root1.stage.focus");
        if !same_answers(game.as_ref(), ruffle.as_ref()) {
            found.push(format!("the focus is on {game:?} {ruffle:?}"));
        }
        found.extend(surprises(&mut self.both));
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
    const INTO: f64 = 6.0;
    super::talking::all_texts(shown).iter().map(|seen| seen.place.map(|edge| (edge + INTO) as f32)).collect()
}

/// A number from the environment, or the usual one.
fn wanted<T: FromStr>(name: &str, usual: T) -> T {
    env::var(name).ok().and_then(|number| number.parse().ok()).unwrap_or(usual)
}

/// Holds one conversation. Gives the names of the functions that the movie called, or what went wrong.
fn hold(
    scaleform: &mut Scaleform,
    files: &Arc<Files>,
    conversation: &Conversation,
    seed: u64,
    steps: u32,
) -> Result<BTreeSet<String>, String> {
    let menu = MENUS.iter().find(|menu| menu.name == conversation.menu).expect("the menu is one of the game's");
    let mut dice = Dice::new(seed);
    let both = Both::open_menu_with(scaleform, files, menu, &conversation.opening)?;
    let mut running = Running { both, object: conversation.object, mouse: [[0.0; 2]; 2], called: BTreeSet::new() };
    for step in &conversation.begin {
        running.both.step(step);
    }
    running.both.run(1);
    let mut made = Vec::new();
    let tell = |found: &[String], made: &[Move]| {
        // Texts of whole pages are in some of them.
        let last = made[made.len().saturating_sub(wanted("F4_LAST", 4))..]
            .iter()
            .map(|one| format!("{one:.0?}").chars().take(200).collect());
        let last: Vec<String> = last.collect();
        let found = found.iter().take(wanted("F4_MOST", 12)).cloned().collect::<Vec<_>>().join("\n  ");
        format!("{} {seed}, after {} moves, the last {last:?}:\n  {found}", conversation.menu, made.len())
    };
    let found = running.differences();
    if !found.is_empty() {
        return Err(tell(&found, &made));
    }
    for _ in 0..steps {
        for next in conversation.next(&mut dice) {
            made.push(next);
            let result = running.make(&made[made.len() - 1]);
            if made.len() as u32 > wanted("F4_FROM", 1_000_000) {
                eprintln!("{} {:.300}", made.len(), format!("{:?}", made[made.len() - 1]));
                for name in env::var("F4_SHOW").unwrap_or_default().split(' ') {
                    eprintln!("    {name} {:.300}", format!("{:?}", running.both.variable(name)));
                }
            }
            let mut found = running.differences();
            found.extend(result.err());
            if !found.is_empty() {
                return Err(tell(&found, &made));
            }
        }
    }
    Ok(running.called)
}

/// Holds several conversations of each kind, and ends the test if the players differ in one. `never_called` are the
/// functions of the game that none of them reaches, so that a list of them cannot get longer without notice.
fn hold_all(conversations: &[Conversation], never_called: &[&str]) {
    let steps = wanted("F4_STEPS", STEPS);
    let seeds = wanted("F4_SEEDS", SEEDS);
    let files = Files::open(&GAME[..1]);
    let mut failures = Vec::new();
    let mut called = BTreeSet::new();
    let mut offered = BTreeSet::new();
    with_scaleform(&files, |scaleform| {
        for conversation in conversations {
            let menu = MENUS.iter().find(|menu| menu.name == conversation.menu).expect("as above");
            offered.extend(scaleform.functions(menu).iter().cloned());
            for seed in 0..seeds {
                match hold(scaleform, &files, conversation, seed, steps) {
                    Ok(names) => called.extend(names),
                    Err(failure) => failures.push(failure),
                }
            }
        }
    });
    assert!(failures.is_empty(), "{} conversations differ:\n{}", failures.len(), failures.join("\n"));
    let missing: Vec<_> = offered.difference(&called).filter(|name| !never_called.contains(&name.as_str())).collect();
    eprintln!("{}: never called {missing:?}", conversations[0].menu);
}

fn errors_of(messages: [Vec<f4_oracle::player::Message>; 2]) -> [usize; 2] {
    messages.map(|m| m.iter().filter(|m| format!("{m:?}").contains("Script")).count())
}
