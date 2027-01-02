//! The bar that says what the buttons do comes out the same in both players.

use f4_core::name::Name;
use f4_flash::Message;
use f4_ui::{
    Calls, Menu, Movie, Object, Value,
    buttons::{self, ButtonBar, Host, MenuBar, Request, SaveMessage},
    cursor::Cursor,
    menu::{Reach, Reaction},
    movie::{
        Nobody,
        screen::{Fit, SafeZone, Screen, begin},
    },
    objects::{
        Clip,
        color::{Colored, GameColors, Tint},
        push,
    },
};
use proptest::prelude::*;

use crate::{
    player::Running,
    things::{EXACT, Pair, Player, Tolerance, all_shown, any_colors, check, with_files},
};

const BAR: &str = "Interface/ButtonBarMenu.swf";
/// A menu whose buttons are shown in the other movie.
const MENU: &str = "Interface/ContainerMenu.swf";
const OF_MENU: &str = "root1.FilterHolder_mc.Menu_mc";

/// A button as the script of a menu makes it.
#[derive(Clone, Debug)]
struct Hint {
    text: &'static str,
    /// Key, button of a PlayStation and button of an Xbox.
    icons: [&'static str; 3],
    second_icons: Option<[&'static str; 3]>,
    justification: u32,
    /// Disabled, second one disabled, visible, flashing.
    flags: [bool; 4],
}

const FLAGS: [&str; 4] = ["ButtonDisabled", "SecondaryButtonDisabled", "ButtonVisible", "ButtonFlashing"];

fn any_hint() -> impl Strategy<Value = Hint> {
    let text = prop::sample::select(vec!["TAKE", "$STORE", "Ünïcode", "", "EXIT"]);
    // Letters that the font of icons does not have would be boxes in the game's player, and nothing in ours.
    let icons =
        || prop::sample::select(vec![["E", "PSN_A", "Xenon_A"], ["Tab", "PSN_B", "Xenon_B"], ["R", "", "Xenon_X"]]);
    let visible = any::<[bool; 3]>().prop_flat_map(|[disabled, second_disabled, flashing]| {
        prop::bool::weighted(0.8).prop_map(move |is_visible| [disabled, second_disabled, is_visible, flashing])
    });
    (text, icons(), prop::option::weighted(0.4, icons()), 0..3_u32, visible).prop_map(
        |(text, icons, second_icons, justification, flags)| Hint { text, icons, second_icons, justification, flags },
    )
}

/// What happens to the bars.
#[derive(Clone, Debug)]
enum Step {
    /// The movie of the menu says what its buttons do.
    Set(Vec<Hint>),
    /// The menu is on top now, or not any more.
    OnTop(bool),
    /// The movie of the menu changes a button.
    Text(usize, &'static str),
    Flag(usize, usize, bool),
    /// Somebody clicks one that is shown.
    Click(usize),
    /// What is said about saving.
    Say(Option<&'static str>),
    /// The workshop opens or closes.
    Workshop(bool),
    Recolor(GameColors),
}

fn any_step() -> impl Strategy<Value = Step> {
    let text = prop::sample::select(vec!["ALL", "", "$CANCEL"]);
    prop_oneof![
        3 => prop::collection::vec(any_hint(), 0..5).prop_map(Step::Set),
        3 => prop::bool::weighted(0.7).prop_map(Step::OnTop),
        2 => (0..5_usize, text).prop_map(|(index, text)| Step::Text(index, text)),
        3 => (0..5_usize, 0..4_usize, any::<bool>()).prop_map(|(index, flag, is)| Step::Flag(index, flag, is)),
        3 => (0..5_usize).prop_map(Step::Click),
        1 => prop::option::of(prop::sample::select(vec!["Saving...", "$LOADING"])).prop_map(Step::Say),
        1 => any::<bool>().prop_map(Step::Workshop),
        1 => any_colors().prop_map(Step::Recolor),
    ]
}

/// The movie of a menu, and what the test knows about it.
struct Source<M> {
    movie: M,
    hints: Vec<Object>,
    /// What each hint calls when it is different, before the game puts its own function there.
    announcers: Vec<Value>,
}

impl<M: Player> Source<M> {
    fn new(mut movie: M) -> Self {
        for _ in 0..5 {
            movie.advance(1.0 / 30.0, &mut Nobody);
        }
        Self { movie, hints: Vec::new(), announcers: Vec::new() }
    }

    /// Does what the script of a menu does.
    fn set(&mut self, hints: &[Hint], game: &mut dyn Calls) {
        const LIST: &str = "Vector.<Shared.AS3.BSButtonHintData>";

        let movie = &mut self.movie;
        let list = movie.create_object(Some(LIST)).object().unwrap().clone();
        self.hints.clear();
        self.announcers.clear();
        for (index, hint) in hints.iter().enumerate() {
            let chosen = movie.create_function(&format!("chosen {index}"));
            let [key, play_station, xbox] = hint.icons.map(Value::from);
            let arguments = [hint.text.into(), key, play_station, xbox, hint.justification.into(), chosen.clone()];
            let button = movie.construct("Shared.AS3.BSButtonHintData", &arguments).object().unwrap().clone();
            if let Some(icons) = hint.second_icons {
                let [key, play_station, xbox] = icons.map(Value::from);
                movie.invoke(&button, "SetSecondaryButtons", &[key, play_station, xbox], game);
            }
            for (name, is) in FLAGS.into_iter().zip(hint.flags) {
                movie.set_member(&button, name, is.into());
            }
            push(movie, &list, button.clone().into());
            self.announcers.push(movie.member(&button, "onAnnounceDataChange"));
            self.hints.push(button);
        }
        let bar = self.bar();
        self.movie.invoke(&bar, "SetButtonHintData", &[list.into()], game);
    }

    /// For each hint, whether the game listens to it.
    fn heard(&mut self) -> Vec<bool> {
        let Self { movie, hints, announcers } = self;
        let now = hints.iter().map(|hint| movie.member(hint, "onAnnounceDataChange"));
        now.zip(announcers).map(|(now, before)| now != *before).collect()
    }

    fn bar(&mut self) -> Object {
        self.movie.variable(&format!("{OF_MENU}.ButtonHintBar_mc")).object().unwrap().clone()
    }

    fn change(&mut self, index: usize, name: &str, value: Value, game: &mut dyn Calls) {
        if let Some(hint) = self.hints.get(index).cloned() {
            // What the movie calls while a value is set is for the game as well.
            self.movie.answer(game, |movie| movie.set_member(&hint, name, value));
        }
    }
}

/// Clicks one of the buttons that a bar shows.
fn click(movie: &mut dyn Movie, index: usize, game: &mut dyn Calls) {
    let mut buttons = all_shown(movie);
    buttons.retain(|thing| &*movie.invoke(thing, "toString", &[], &mut Nobody).text() == "[object BSButtonHint]");
    if let Some(button) = buttons.get(index) {
        let event = movie.construct("flash.events.MouseEvent", &["click".into(), true.into()]);
        movie.invoke(button, "dispatchEvent", &[event], game);
    }
}

/// The functions of the menu's movie that were called: those that buttons are for.
#[derive(Default)]
struct Chosen(Vec<String>);

impl Calls for Chosen {
    fn call(&mut self, _: &mut dyn Movie, function: &str, _: &[Value]) -> Value {
        self.0.push(function.to_owned());
        Value::Undefined
    }
}

/// Our two bars in one of the players, with a game that only passes on what they want.
struct Bars<M> {
    source: Source<M>,
    menu: MenuBar,
    bar: ButtonBar,
    movie: M,
    engine: Engine,
    chosen: Chosen,
}

#[derive(Default)]
struct Engine {
    requests: Vec<Request>,
    clicks: Vec<usize>,
    message: Option<Option<SaveMessage>>,
    is_workshop_open: bool,
    sounds: Vec<String>,
    colors: GameColors,
}

impl Host for Engine {
    fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    fn click(&mut self, menu: Name, index: usize) {
        assert_eq!(menu, Name::new("ContainerMenu"));
        self.clicks.push(index);
    }

    fn take_save_message(&mut self) -> Option<Option<SaveMessage>> {
        self.message.take()
    }

    fn is_workshop_open(&self) -> bool {
        self.is_workshop_open
    }

    fn play_sound(&mut self, sound: Name) {
        self.sounds.push(sound.to_string());
    }

    fn colors(&self) -> &GameColors {
        &self.colors
    }
}

/// What stands between the menu's movie and the game.
struct OfMenu<'a> {
    menu: &'a mut MenuBar,
    requests: &'a mut Vec<Request>,
    chosen: &'a mut Chosen,
}

impl Calls for OfMenu<'_> {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        match self.menu.call(movie, function, arguments) {
            Some(request) => self.requests.push(request),
            None if function.starts_with("chosen") => return self.chosen.call(movie, function, arguments),
            None => {}
        }
        Value::Undefined
    }
}

/// What stands between the movie of the bar and the game.
struct OfBar<'a>(&'a mut ButtonBar, &'a mut Engine);

/// Lets the bar work, without other menus.
fn with_reach<R>(movie: &mut dyn Movie, engine: &mut Engine, work: impl FnOnce(&mut Reach<'_, Engine>) -> R) -> R {
    let mut behavior = buttons::kind::<Engine>().behavior;
    let cursor = &mut Cursor::default();
    work(&mut Reach { movie, engine, behavior: &mut behavior, cursor, open: &[], functions: &[], added: &[] })
}

impl Calls for OfBar<'_> {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        with_reach(movie, self.1, |reach| self.0.call(function, arguments, reach))
    }
}

impl<M: Player> Bars<M> {
    /// `menu` is the movie of the menu, and `movie` that of the bar.
    fn new(menu: M, mut movie: M, colors: GameColors) -> Self {
        let mut source = Source::new(menu);
        let object = source.bar();
        let clip = Clip::new(&mut source.movie, object);
        let mut colored = Colored::new(&mut source.movie, clip, &colors);
        colored.paint(&mut source.movie, Tint::Chosen, 1.0, &colors);
        let menu = MenuBar::new(&mut source.movie, colored, Name::new("ContainerMenu"), &mut Nobody);

        let screen = Screen { size: [1280, 720], drawn: [1.0; 2], letterbox: None };
        begin(&mut movie, Fit::Stretch, 0.0, &mut Nobody);
        movie.set_view(&screen.view(&SafeZone::default()));
        let mut bar = ButtonBar::default();
        let mut engine = Engine { colors, ..Engine::default() };
        let opened = with_reach(&mut movie, &mut engine, |reach| bar.receive(&buttons::opening(), reach));
        assert_eq!(opened, Reaction::Handled);
        Self { source, menu, bar, movie, engine, chosen: Chosen::default() }
    }

    fn step(&mut self, step: &Step) {
        let Self { source, menu, bar, movie, engine, chosen } = self;
        match step {
            Step::Set(hints) => source.set(hints, &mut OfMenu { menu, requests: &mut engine.requests, chosen }),
            Step::OnTop(is_on_top) => engine.requests.extend(menu.set_on_top(&mut source.movie, *is_on_top)),
            Step::Text(index, text) => {
                let mut game = OfMenu { menu, requests: &mut engine.requests, chosen };
                source.change(*index, "ButtonText", (*text).into(), &mut game);
            }
            Step::Flag(index, flag, is) => {
                let mut game = OfMenu { menu, requests: &mut engine.requests, chosen };
                source.change(*index, FLAGS[*flag], (*is).into(), &mut game);
            }
            Step::Click(index) => {
                click(movie, *index, &mut OfBar(bar, engine));
                for index in engine.clicks.drain(..) {
                    menu.click(&mut source.movie, index, chosen);
                }
            }
            Step::Say(text) => {
                let message = text.map(|text| SaveMessage { text: text.into(), sound: Some(Name::new("Sound")) });
                engine.message = Some(message);
            }
            Step::Workshop(is_open) => engine.is_workshop_open = *is_open,
            Step::Recolor(colors) => {
                engine.colors = *colors;
                menu.colored.recolor(&mut source.movie, colors);
            }
        }
        with_reach(movie, engine, |reach| bar.update(0.0, reach));
        movie.advance(1.0 / 30.0, &mut OfBar(bar, engine));
    }
}

fn open<M: Player>(colors: GameColors, mut open: impl FnMut(&str) -> M) -> Bars<M> {
    Bars::new(open(MENU), open(BAR), colors)
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_bar_shows_the_same_buttons() {
    with_files(|files| {
        check(30, &(any_colors(), prop::collection::vec(any_step(), 1..25)), |(colors, steps)| {
            let mut theirs = open(colors, Running::open);
            let mut ours = open(colors, |path| files.open_movie(path));
            for step in &steps {
                theirs.step(step);
                ours.step(step);
                prop_assert_eq!(&theirs.chosen.0, &ours.chosen.0, "after {:?}", step);
                prop_assert_eq!(&theirs.engine.sounds, &ours.engine.sounds);
                prop_assert_eq!(theirs.bar.is_used(), ours.bar.is_used());
                prop_assert_eq!(theirs.source.heard(), ours.source.heard());
                // The menu has some errors of its own here, as it has no game with it.
                let mut messages = [ours.source.movie.take_messages(), ours.movie.take_messages()].concat();
                messages.retain(|message| matches!(message, Message::Error(text) if text.contains("nobody")));
                prop_assert_eq!(messages, [], "after {:?}", step);
            }
            for (theirs, ours) in [(theirs.movie, ours.movie), (theirs.source.movie, ours.source.movie)] {
                // Each button stands beside the one before it, and each has up to three texts.
                let different = Pair { theirs, ours }.differences(&Tolerance { steps: 10.0, ..EXACT });
                prop_assert!(different.is_empty(), "in the end: {different:?}");
            }
            Ok(())
        });
    });
}
