//! What one can ask a player of Flash movies, and what it answers, as plain data.
//!
//! The menus of the game are such movies. [`crate::scaleform`] asks the game's own player. Another player that is asked
//! the same can be compared with it, as nothing here depends on how a player works.

/// A value of a movie's script.
#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    /// `undefined`, which is also what a function without a result gives.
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
    /// A function.
    Function,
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

/// What somebody does with mouse and keyboard. Places are in pixels of the screen.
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
