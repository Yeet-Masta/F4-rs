//! Holds the conversations of `f4_oracle::player` with any player behind [`Stage`], and tells what it shows.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use f4_oracle::{
    player::{Action, Answer, Answers, Call, Controls, Data, Input, Opening, Place, Shown, Start, Target},
    scaleform::{Menu, SCREEN, Scale},
};
use f4_ui::{
    Calls, Movie, Object, Value,
    movie::{
        self,
        screen::{self, Fit, SafeZone, Screen, Stage},
    },
    objects::{self, clear, push},
};

/// The made-up game behind a movie.
#[derive(Default)]
struct Game {
    calls: Vec<Call>,
    answers: BTreeMap<String, VecDeque<Answer>>,
    kept: HashMap<String, Object>,
    /// Names that variables of objects can have. Nobody can ask a movie for all.
    names: BTreeSet<String>,
}

/// Names of variables that scripts add to objects of the game.
const FROM_SCRIPTS: [&str; 1] = ["clipIndex"];

/// A movie, and the game that answers it.
pub struct Talk<M> {
    pub movie: M,
    game: Game,
}

impl Calls for Game {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        let data = arguments.iter().map(|argument| self.data(movie, argument, 0)).collect();
        self.calls.push(Call { name: function.to_owned(), arguments: data });
        let Some(in_turn) = self.answers.get_mut(function) else { return Value::Undefined };
        let next = if in_turn.len() > 1 { in_turn.pop_front() } else { in_turn.front().cloned() };
        let Answer { actions, result } = next.unwrap_or_default();
        for action in &actions {
            self.act(movie, arguments, action);
        }
        value(movie, &result)
    }
}

/// Makes a value for a movie.
pub fn value(movie: &mut dyn Movie, data: &Data) -> Value {
    match data {
        Data::Nothing => Value::Undefined,
        Data::Null => Value::Null,
        Data::Bool(truth) => (*truth).into(),
        Data::Number(number) => (*number).into(),
        Data::NotANumber => f64::NAN.into(),
        Data::Text(text) => (&**text).into(),
        Data::List(items) => {
            let items: Vec<_> = items.iter().map(|item| value(movie, item)).collect();
            movie.create_array(&items)
        }
        Data::Object(variables) => {
            let made = movie.create_object(None);
            set(movie, made.object().unwrap(), variables);
            made
        }
        Data::GameFunction(name) => movie.create_function(name),
        Data::New { class, arguments } => {
            let arguments: Vec<_> = arguments.iter().map(|argument| value(movie, argument)).collect();
            movie.construct(class, &arguments)
        }
        Data::Shown(_) | Data::Function | Data::TooDeep => panic!("{data:?} cannot be given to a movie"),
    }
}

fn set(movie: &mut dyn Movie, object: &Object, variables: &[(String, Data)]) {
    for (name, data) in variables {
        let value = value(movie, data);
        movie.set_member(object, name, value);
    }
}

impl Game {
    /// What something in a movie is, as the game's player tells it in tests.
    fn data(&self, movie: &mut dyn Movie, value: &Value, depth: u32) -> Data {
        const DEEPEST: u32 = 5;

        let object = match value {
            Value::Undefined => return Data::Nothing,
            Value::Null => return Data::Null,
            Value::Bool(truth) => return Data::Bool(*truth),
            Value::Integer(number) => return Data::Number((*number).into()),
            Value::Unsigned(number) => return Data::Number((*number).into()),
            Value::Number(number) => return (*number).into(),
            Value::Text(text) => return Data::Text((**text).to_owned()),
            Value::Object(object) => object,
        };
        if let Value::Text(_) = movie.member(object, "blendMode") {
            return Data::Shown(movie.member(object, "name").text().to_string());
        }
        // `length` of a function says how many arguments it wants.
        if let Value::Object(_) = movie.member(object, "apply") {
            return Data::Function;
        }
        if depth == DEEPEST {
            return Data::TooDeep;
        }
        if let Value::Object(_) = movie.member(object, "splice") {
            let items = movie.elements(object);
            return Data::List(items.iter().map(|item| self.data(movie, item, depth + 1)).collect());
        }
        let mut variables = Vec::new();
        for name in &self.names {
            let found = movie.member(object, name);
            if found != Value::Undefined {
                variables.push((name.clone(), self.data(movie, &found, depth + 1)));
            }
        }
        Data::Object(variables)
    }

    fn act(&mut self, movie: &mut dyn Movie, arguments: &[Value], action: &Action) {
        let find = |kept: &HashMap<String, Object>, movie: &mut dyn Movie, target: &Target| {
            let Target { start, path } = target;
            let start = match start {
                Start::Movie => movie.variable(path),
                Start::Argument(index) => arguments[*index].clone(),
                Start::Kept(name) => kept[name].clone().into(),
            };
            let found = match (&target.start, &start) {
                (Start::Argument(_) | Start::Kept(_), Value::Object(start)) if !path.is_empty() => {
                    objects::find(movie, start, path)
                }
                _ => start,
            };
            found.object().cloned().unwrap_or_else(|| panic!("nothing is at {target:?}"))
        };
        match action {
            Action::Keep { object, name } => {
                let object = find(&self.kept, movie, object);
                self.kept.insert(name.clone(), object);
            }
            Action::Set { object, variables } => {
                let object = find(&self.kept, movie, object);
                set(movie, &object, variables);
            }
            Action::Fill { list, items } => {
                let list = find(&self.kept, movie, list);
                clear(movie, &list);
                for item in items {
                    let item = value(movie, item);
                    push(movie, &list, item);
                }
            }
            Action::Call { object, function, arguments } => {
                let object = find(&self.kept, movie, object);
                let arguments: Vec<_> = arguments.iter().map(|argument| value(movie, argument)).collect();
                movie.invoke(&object, function, &arguments, self);
            }
        }
    }
}

impl<M: Stage> Talk<M> {
    /// Does with a movie what the game does before the menu is there. `calls` are those that
    /// another player has made by then, see [`Self::learn`].
    pub fn open(movie: M, menu: &Menu, functions: &[String], opening: &Opening, calls: &[Call]) -> Self {
        let names = FROM_SCRIPTS.map(str::to_owned).into();
        let mut talk = Self { movie, game: Game { names, ..Game::default() } };
        talk.learn(calls);
        opening.answers.iter().for_each(|answers| talk.answer(answers));
        let fit = match menu.scale {
            Scale::None => Fit::AsMade,
            Scale::ShowAll => Fit::ShowAll,
            Scale::ExactFit => Fit::Stretch,
            Scale::NoBorder => Fit::Fill,
        };
        let Self { movie, game } = &mut talk;
        screen::begin(movie, fit, 1.0, game);
        let view = Screen { size: SCREEN, drawn: [1.0; 2], letterbox: None }.view(&SafeZone::default());
        let Some(object) = menu.object.and_then(|path| movie.variable(path).object().cloned()) else {
            movie.set_view(&view);
            return talk;
        };
        if let Value::Object(code) = movie.member(&object, "BGSCodeObj") {
            for name in functions {
                let function = movie.create_function(name);
                movie.set_member(&code, name, function);
            }
            movie.invoke(&object, "onCodeObjCreate", &[], game);
        }
        let controls = match opening.controls {
            Controls::MouseAndKeyboard => 0.0,
            Controls::Gamepad => 1.0,
        };
        movie.invoke(&object, "SetPlatform", &[controls.into(), false.into()], game);
        movie.set_view(&view);
        movie.invoke(&object, "SetSafeRect", &[view.safe.left.into(), view.safe.top.into()], game);
        talk
    }

    /// Tells which variables objects can have that the movie gives to the game: those in calls of another player.
    pub fn learn(&mut self, calls: &[Call]) {
        calls.iter().flat_map(|call| &call.arguments).for_each(|argument| names_in(argument, &mut self.game.names));
    }

    /// The same for what the game gives to the movie, and may get back.
    fn learn_from(&mut self, action: &Action) {
        let names = &mut self.game.names;
        match action {
            Action::Keep { .. } => {}
            Action::Set { variables, .. } => {
                for (name, value) in variables {
                    names.insert(name.clone());
                    names_in(value, names);
                }
            }
            Action::Fill { items, .. } => items.iter().for_each(|item| names_in(item, names)),
            Action::Call { arguments, .. } => arguments.iter().for_each(|argument| names_in(argument, names)),
        }
    }

    /// What the game answers from now on.
    pub fn answer(&mut self, answers: &Answers) {
        for action in answers.in_turn.iter().flat_map(|answer| &answer.actions) {
            self.learn_from(action);
        }
        self.game.answers.insert(answers.function.clone(), answers.in_turn.iter().cloned().collect());
    }

    pub fn act(&mut self, action: &Action) {
        self.learn_from(action);
        self.game.act(&mut self.movie, &[], action);
    }

    pub fn advance(&mut self, seconds: f32) {
        self.movie.advance(seconds, &mut self.game);
    }

    pub fn handle(&mut self, input: Input) {
        let Self { movie, game } = self;
        let mut tell = |input| movie.input(input, game);
        let button = 0;
        match input {
            Input::MouseMove { x, y } => tell(movie::Input::MouseMoved([x, y])),
            Input::MouseDown { x, y } | Input::MouseUp { x, y } => {
                tell(movie::Input::MouseMoved([x, y]));
                tell(movie::Input::MouseButton { button, is_down: matches!(input, Input::MouseDown { .. }) });
            }
            Input::MouseWheel { x, y, lines } => {
                tell(movie::Input::MouseMoved([x, y]));
                tell(movie::Input::Wheel(lines.into()));
            }
            Input::KeyDown(code) => tell(movie::Input::Key { code, is_down: true }),
            Input::KeyUp(code) => tell(movie::Input::Key { code, is_down: false }),
            Input::Letter(letter) => tell(movie::Input::Letter(letter)),
            // Our menus have no word for it, as nothing in them listens.
            Input::Stick { .. } => {}
        }
    }

    /// Calls a function of the movie by its path.
    pub fn call(&mut self, path: &str, arguments: &[Data]) -> Data {
        let Self { movie, game } = self;
        let (object, function) = path.rsplit_once('.').unwrap();
        let Value::Object(object) = movie.variable(object) else { return Data::Nothing };
        let arguments: Vec<_> = arguments.iter().map(|argument| value(movie, argument)).collect();
        let result = movie.invoke(&object, function, &arguments, game);
        game.data(movie, &result, 0)
    }

    pub fn variable(&mut self, path: &str) -> Data {
        let found = self.movie.variable(path);
        self.game.data(&mut self.movie, &found, 0)
    }

    pub fn set_variable(&mut self, path: &str, data: &Data) {
        let (object, name) = path.rsplit_once('.').unwrap();
        let object = self.movie.variable(object).object().unwrap_or_else(|| panic!("no {object}")).clone();
        let value = value(&mut self.movie, data);
        self.movie.set_member(&object, name, value);
    }

    pub fn take_calls(&mut self) -> Vec<Call> {
        std::mem::take(&mut self.game.calls)
    }

    /// Everything that the movie shows.
    pub fn shown(&mut self) -> Shown {
        let stage = self.movie.variable("stage").object().expect("movies have a stage").clone();
        shown(&mut self.movie, &stage)
    }
}

/// Something that a movie shows, with all that is in it.
fn shown(movie: &mut dyn Movie, object: &Object) -> Shown {
    let mut number = |name: &str| match movie.member(object, name) {
        Value::Integer(number) => number.into(),
        Value::Unsigned(number) => number.into(),
        Value::Number(number) => number,
        _ => 0.0,
    };
    let [x, y, scale_x, scale_y, rotation, alpha] =
        ["x", "y", "scaleX", "scaleY", "rotation", "alpha"].map(&mut number);
    let children = number("numChildren") as u32;
    let class = movie.invoke(object, "toString", &[], &mut movie::Nobody).text();
    let class = class.trim_start_matches("[object ").trim_end_matches(']').to_owned();
    let children = (0..children).map(|index| {
        let child = movie.invoke(object, "getChildAt", &[index.into()], &mut movie::Nobody);
        shown(movie, child.object().expect("there are so many children"))
    });
    let children = children.collect();
    let is_stage = class == "Stage";
    Shown {
        name: movie.member(object, "name").text().to_string(),
        class,
        is_visible: is_stage || movie.member(object, "visible").is_true(),
        place: Place { x, y, scale_x, scale_y, rotation, alpha },
        text: match movie.member(object, "text") {
            Value::Text(text) => Some(text.to_string()),
            _ => None,
        },
        frame: match movie.member(object, "currentFrame") {
            Value::Undefined => None,
            frame => Some(frame.unsigned()),
        },
        children,
    }
}

/// All names of variables in something.
fn names_in(data: &Data, names: &mut BTreeSet<String>) {
    match data {
        Data::List(items) => items.iter().for_each(|item| names_in(item, names)),
        Data::Object(variables) => {
            for (name, value) in variables {
                names.insert(name.clone());
                names_in(value, names);
            }
        }
        _ => {}
    }
}
