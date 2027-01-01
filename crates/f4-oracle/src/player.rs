//! What one can ask a player of Flash movies, and what it answers, as plain data.
//!
//! The menus of the game are such movies. [`crate::scaleform`] asks the game's own player. Another player that is asked
//! the same can be compared with it, as nothing here depends on how a player works.
//!
//! A [`Script`] is the whole of such a conversation: which menu is opened, what the game answers to its calls, what the
//! game and somebody at the controls do next, and when to look. A player that runs it gives one [`Seen`] for each look.

/// A value of a movie's script.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Data {
    /// `undefined`, which is also what a function without a result gives.
    #[default]
    Nothing,
    /// `null`
    Null,
    /// A truth value.
    Bool(bool),
    /// A number. Scripts have several kinds of them, which are not told apart here.
    Number(f64),
    /// The result of arithmetic that has none. It is not a [`Self::Number`], so that it equals itself.
    NotANumber,
    /// Text.
    Text(String),
    /// An `Array`.
    List(Vec<Data>),
    /// Any other object, with its variables in the order of their names.
    Object(Vec<(String, Data)>),
    /// Something on the screen, by its name.
    Shown(String),
    /// A function, as it is read from a movie.
    Function,
    /// A function of the game to give to a movie, which then can call it by this name. Reading it back gives
    /// [`Self::Object`], as functions of scripts are objects too.
    GameFunction(String),
    /// A new object of a class of the movie, to give to it. Reading it back gives [`Self::Object`].
    New {
        /// The name of the class, with its package if it has one.
        class: String,
        /// What the class needs to make one.
        arguments: Vec<Data>,
    },
    /// An object so deep within others that it was not looked at. Objects can contain each other.
    TooDeep,
}

/// Something that a movie shows, with all that is in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// The name that scripts find it by. Players make up names for what has none.
    pub name: String,
    /// The name of its class, without the package.
    pub class: String,
    /// Whether it is switched on. It is still not seen if what it is in is switched off.
    pub is_visible: bool,
    /// Where it is, within what it is in.
    pub place: Place,
    /// The text of a text field.
    pub text: Option<String>,
    /// The frame at which its own timeline is, from 1, if it has one.
    pub frame: Option<u32>,
    /// What is in it, from back to front.
    pub children: Vec<Shown>,
}

/// Where something is, and how it is changed there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// To the right, in pixels of the movie.
    pub x: f64,
    /// Downwards, in pixels of the movie.
    pub y: f64,
    /// Width, as a multiple of its own.
    pub scale_x: f64,
    /// Height, as a multiple of its own.
    pub scale_y: f64,
    /// Turned to the right, in degrees.
    pub rotation: f64,
    /// From 0, which cannot be seen, to 1.
    pub alpha: f64,
}

/// A call from a movie to the game.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    /// The name by which the movie calls the function.
    pub name: String,
    /// What it gives to the function.
    pub arguments: Vec<Data>,
}

/// Something that is written down while a movie runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// What a script writes with `trace`.
    Trace(String),
    /// An error that ended a script, as no part of it was ready for it.
    Error(String),
    /// What the player itself has to say about the movie.
    Player(String),
}

/// What somebody does with mouse, keyboard and the sticks of a gamepad. Places are in pixels of the screen.
///
/// The buttons of a gamepad are not here, as the game tells a movie only what they stand for: a key of the keyboard
/// for some, such as the arrows and Enter, and the name of an action for all. See [`Action::user_event`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    /// The mouse is now here.
    MouseMove {
        /// From the left.
        x: f32,
        /// From the top.
        y: f32,
    },
    /// The left button goes down.
    MouseDown {
        /// From the left.
        x: f32,
        /// From the top.
        y: f32,
    },
    /// The left button goes up.
    MouseUp {
        /// From the left.
        x: f32,
        /// From the top.
        y: f32,
    },
    /// The wheel turns.
    MouseWheel {
        /// From the left.
        x: f32,
        /// From the top.
        y: f32,
        /// How many lines to scroll, up if positive.
        lines: i8,
    },
    /// A key goes down, by its number in Flash, which is the one in Windows.
    KeyDown(u32),
    /// A key goes up.
    KeyUp(u32),
    /// A letter is typed. Real keyboards send this together with the key.
    Letter(char),
    /// A stick of the gamepad is moved.
    Stick {
        /// Which one.
        stick: Stick,
        /// From -1 on the left to 1 on the right.
        x: f32,
        /// From -1 at the bottom to 1 at the top.
        y: f32,
    },
}

/// A stick of a gamepad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stick {
    /// The left one.
    Left,
    /// The right one.
    Right,
}

/// What somebody plays with. Menus show other buttons for each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Controls {
    /// Mouse and keyboard.
    #[default]
    MouseAndKeyboard,
    /// A gamepad.
    Gamepad,
}

/// An object of the movie that the game works with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// Where the way to it begins.
    pub start: Start,
    /// The names on the way from there, with dots between them, or nothing. Items of a list go by their number from 0.
    pub path: String,
}

/// Where the way to an object begins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// The movie itself. Paths from here begin with a name such as `root1`.
    Movie,
    /// What the movie hands over with the call that is being answered, counted from 0.
    Argument(usize),
    /// What the movie handed over with an earlier call, by the name that [`Action::Keep`] gave it.
    Kept(String),
}

/// What the game does with objects of a movie.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Keeps an object to work with it later.
    Keep {
        /// The object.
        object: Target,
        /// The name for [`Start::Kept`]. An object that had it before is let go.
        name: String,
    },
    /// Sets variables of an object.
    Set {
        /// The object.
        object: Target,
        /// Names and values, in the order in which they are set.
        variables: Vec<(String, Data)>,
    },
    /// Takes all items out of a list and puts others in. The list stays the same object, so that whoever has it sees
    /// the new items.
    Fill {
        /// The list.
        list: Target,
        /// Its new items.
        items: Vec<Data>,
    },
    /// Calls a function of an object.
    Call {
        /// The object.
        object: Target,
        /// The name of the function.
        function: String,
        /// What it is given.
        arguments: Vec<Data>,
    },
}

/// What the game does when a movie calls one of its functions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    /// What is done before the function returns, one after the other.
    pub actions: Vec<Action>,
    /// What the function gives back.
    pub result: Data,
}

/// What the game answers to the calls of one function.
#[derive(Clone, Debug, PartialEq)]
pub struct Answers {
    /// The name by which the movie calls the function.
    pub function: String,
    /// One for each call. The last one stays for all calls after it.
    pub in_turn: Vec<Answer>,
}

/// What is settled before a menu is opened, as movies call the game while they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opening {
    /// What somebody plays with.
    pub controls: Controls,
    /// The object that the script extender F4SE puts at the root of each movie, if it is there.
    pub extender: Option<Data>,
    /// What the game answers.
    pub answers: Vec<Answers>,
    /// Pictures of the game that the movie can load as `img://` and their name.
    pub pictures: Vec<Picture>,
}

/// A picture that the game has and lends to a movie, such as a map. Players here draw nothing, so that it is blank.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// The name that the movie asks for.
    pub name: String,
    /// Width and height in pixels.
    pub size: [u32; 2],
}

/// A conversation with a menu, on a screen of 1280 x 720 pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    /// The name of the menu.
    pub menu: &'static str,
    /// How it is opened.
    pub opening: Opening,
    /// What happens then, one after the other.
    pub steps: Vec<Step>,
}

/// A part of a [`Script`].
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The game does something on its own.
    Game(Action),
    /// From now on the game answers a function so.
    Answer(Answers),
    /// Somebody does something. The movie looks at it with its next frame.
    Input(Input),
    /// So many frames of the game pass.
    Frames(u32),
    /// The player is asked what there is to see.
    Look,
}

/// What a player has to say at a [`Step::Look`].
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    /// What the movie shows now.
    pub shown: Option<Shown>,
    /// Which functions of the game it called since the last look.
    pub calls: Vec<Call>,
    /// What was written down since the last look.
    pub messages: Vec<Message>,
}

impl Target {
    /// An object of the movie, by a path such as `root1.Menu_mc`.
    pub fn movie(path: &str) -> Self {
        Self { start: Start::Movie, path: path.to_owned() }
    }

    /// What the movie hands over with the call that is being answered, counted from 0.
    pub fn argument(index: usize) -> Self {
        Self { start: Start::Argument(index), path: String::new() }
    }

    /// What was kept under this name.
    pub fn kept(name: &str) -> Self {
        Self { start: Start::Kept(name.to_owned()), path: String::new() }
    }

    /// What is at a path of names from here.
    #[must_use]
    pub fn at(mut self, path: &str) -> Self {
        if !self.path.is_empty() {
            self.path.push('.');
        }
        self.path.push_str(path);
        self
    }
}

impl Action {
    /// Sets variables of an object.
    pub fn set<const N: usize>(object: Target, variables: [(&str, Data); N]) -> Self {
        Self::Set { object, variables: named(variables) }
    }

    /// Calls a function of an object.
    pub fn call(object: Target, function: &str, arguments: Vec<Data>) -> Self {
        Self::Call { object, function: function.to_owned(), arguments }
    }

    /// Tells a menu that somebody presses or lets go of what stands for an action, such as `Accept` or `RShoulder`. The
    /// game does this for the keyboard and for the buttons of a gamepad.
    pub fn user_event(menu: Target, name: &str, is_pressed: bool) -> Self {
        Self::call(menu, "ProcessUserEvent", vec![name.into(), Data::Bool(is_pressed)])
    }
}

impl Answers {
    /// Always the same answer.
    pub fn always(function: &str, answer: impl Into<Answer>) -> Self {
        Self::in_turn(function, [answer.into()])
    }

    /// One answer after the other. The last one stays.
    pub fn in_turn(function: &str, answers: impl IntoIterator<Item = Answer>) -> Self {
        Self { function: function.to_owned(), in_turn: answers.into_iter().collect() }
    }
}

impl From<Data> for Answer {
    fn from(result: Data) -> Self {
        Self { actions: Vec::new(), result }
    }
}

impl From<Vec<Action>> for Answer {
    fn from(actions: Vec<Action>) -> Self {
        Self { actions, result: Data::Nothing }
    }
}

fn named<const N: usize>(variables: [(&str, Data); N]) -> Vec<(String, Data)> {
    variables.map(|(name, value)| (name.to_owned(), value)).into()
}

impl Shown {
    /// What is at a path of names from here, such as `Menu_mc.List_mc`.
    pub fn find(&self, path: &str) -> Option<&Self> {
        path.split('.').try_fold(self, |shown, name| shown.children.iter().find(|child| child.name == name))
    }

    /// How many things there are, with itself.
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(Self::count).sum::<usize>()
    }
}

impl From<f64> for Data {
    fn from(number: f64) -> Self {
        if number.is_nan() { Self::NotANumber } else { Self::Number(number) }
    }
}

impl From<bool> for Data {
    fn from(truth: bool) -> Self {
        Self::Bool(truth)
    }
}

impl<const N: usize> From<[(&str, Data); N]> for Data {
    fn from(variables: [(&str, Data); N]) -> Self {
        Self::Object(named(variables))
    }
}

impl From<&str> for Data {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(name: &str, children: Vec<Shown>) -> Shown {
        let place = Place { x: 0.0, y: 0.0, scale_x: 1.0, scale_y: 1.0, rotation: 0.0, alpha: 1.0 };
        let (name, class) = (name.to_owned(), "MovieClip".to_owned());
        Shown { name, class, is_visible: true, place, text: None, frame: None, children }
    }

    #[test]
    fn things_are_found_by_the_names_on_the_way() {
        let list = shown("List_mc", vec![shown("Entry0", vec![]), shown("Entry1", vec![])]);
        let root = shown("root1", vec![shown("Entry1", vec![]), shown("Menu_mc", vec![list])]);
        assert_eq!(root.find("Menu_mc.List_mc").map(Shown::count), Some(3));
        assert_eq!(root.find("Menu_mc.Entry1"), None);
        assert_eq!(root.count(), 6);
    }

    #[test]
    fn what_is_no_number_equals_itself() {
        assert_eq!(Data::from(f64::NAN), Data::from(f64::NAN));
        assert_ne!(Data::from(f64::NAN), Data::from(0.0));
    }
}
