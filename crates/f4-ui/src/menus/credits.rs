//! Who made the game, `CreditsMenu`. The main menu opens it, and comes back when it closes.

use f4_core::settings::settings;
use f4_world::{Message, MessageKind, Payload};

use super::{
    lock::{Bar, BarHost},
    main::credits_are_over,
};
use crate::{
    menu::{Depth, Display, Features, Menu, MenuKind, Reach, Reaction},
    movie::{Input, Value, decode},
    names::{GameMenu, Named},
    objects::{
        Clip,
        color::{Backdrop, Colored, GameColors, Tint},
    },
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.Menu_mc";

settings! {
    /// How the names go by.
    pub struct Pace {
        /// How fast they go up. The movie knows what the number means.
        speed: f32 = Game("fCreditsScrollSpeed", 1.0),
    }
}

/// What the menu needs from the rest of the game.
pub trait Host: BarHost {
    /// Sends a message to a menu.
    fn send(&mut self, message: Message);

    /// The game setting.
    fn pace(&self) -> Pace;

    /// What is in the file that the setting `sCreditsFile:Interface` names, usually `Interface/Credits.txt`.
    fn text(&self) -> Vec<u8>;
}

/// The game's half of `CreditsMenu`.
#[derive(Debug, Default)]
pub struct CreditsMenu {
    bar: Bar,
    /// The names, and the area behind them.
    parts: Vec<Colored>,
    colors: GameColors,
}

/// How the menu is registered.
pub fn kind<E: Host + 'static>() -> MenuKind<E> {
    let features = Features::PAUSES | Features::NAVIGATES | Features::HAS_BUTTONS;
    let functions = ["requestCredits", "getScrollSpeed", "closeMenu"];
    MenuKind::new("CreditsMenu", ROOT, Depth::Message, features, functions, |_| Box::new(CreditsMenu::default()))
}

/// The lines of the file, as long as the original can read them at once. What is longer goes on in the next line.
///
/// The carriage return that ends each line of a file from Windows stays, as the movie makes lines higher by it. An empty line
/// without one ends the credits in the original. Here it is as high as others.
fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    const LONGEST: usize = 259;
    const EMPTY: &[u8] = b"\r";
    let text = text.strip_suffix(b"\n").unwrap_or(text);
    let lines = text.split(|byte| *byte == b'\n').filter(move |_| !text.is_empty());
    lines.flat_map(|line| line.chunks(LONGEST).chain(line.is_empty().then_some(EMPTY)))
}

impl CreditsMenu {
    /// What the game colors, and what it puts behind it, for the renderer.
    pub fn colored(&self) -> impl Iterator<Item = &Colored> {
        self.parts.iter().chain(self.bar.colored())
    }

    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        const NEARLY_BLACK: [f32; 3] = [0.1; 3];

        let Value::Object(root) = reach.movie.variable(ROOT) else { return };
        self.colors = reach.engine.colors();
        self.bar = Bar::open(GameMenu::Credits.text(), &root, self, reach);
        let root = Clip::new(reach.movie, root);
        let names = root.part(reach.movie, "CreditsContainer");
        self.parts.extend(names.map(|clip| {
            let mut names = Colored::new(reach.movie, clip, &self.colors);
            names.paint(reach.movie, Tint::Hud, 1.0, &self.colors);
            names
        }));
        let background = root.part(reach.movie, "Background_mc");
        self.parts.extend(background.map(|clip| {
            let mut background = Colored::new(reach.movie, clip, &self.colors);
            background.shade(Backdrop::Own(NEARLY_BLACK), 1.0, &self.colors);
            background
        }));
    }

    fn show_names<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Value::Object(root) = reach.movie.variable(ROOT) else { return };
        for line in lines(&reach.engine.text()) {
            reach.invoke(self, &root, "appendCredits", &[(&*decode(line)).into()]);
        }
    }
}

impl<E: Host> Menu<E> for CreditsMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match function {
            "requestCredits" => self.show_names(reach),
            "getScrollSpeed" => return reach.engine.pace().speed.into(),
            "closeMenu" => {
                let menu = GameMenu::Credits.name();
                reach.engine.send(Message { menu, kind: MessageKind::Hide, payload: Payload::None });
            }
            _ => self.bar.call(function, arguments, reach),
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => self.open(reach),
            MessageKind::Hide | MessageKind::ForceHide => {
                self.bar.close(reach);
                reach.engine.send(credits_are_over());
            }
            MessageKind::Custom => {
                let Payload::Unsigned(button) = message.payload else { return Reaction::PassOn };
                Bar::click(button, self, |menu| &mut menu.bar, reach);
            }
            MessageKind::Update
            | MessageKind::ShowAgain
            | MessageKind::InventoryUpdate
            | MessageKind::InputDeviceChanged => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn point(&mut self, input: Input, _: &mut Reach<'_, E>) -> Reaction {
        // The menu below also learns that a button of the mouse is up again, as it went down there.
        match input {
            Input::MouseButton { is_down: false, .. } => Reaction::PassOn,
            _ => Reaction::Handled,
        }
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        let colors = reach.engine.colors();
        if colors != self.colors {
            self.colors = colors;
            for part in &mut self.parts {
                part.recolor(reach.movie, &colors);
            }
            self.bar.recolor(reach);
        }
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }
}

#[cfg(test)]
mod tests {
    use super::lines;

    #[test]
    fn empty_lines_stay_and_long_ones_are_cut() {
        let long = [b'x'; 300];
        let text = [&b"[1]Name\r\n\r\nOther\n"[..], &long].concat();
        let lengths: Vec<_> = lines(&text).map(<[u8]>::len).collect();
        assert_eq!(lengths, [8, 1, 5, 259, 41]);
        assert_eq!(lines(b"").count(), 0);
        assert_eq!(lines(b"A\n\nB").collect::<Vec<_>>(), [&b"A"[..], b"\r", b"B"]);
    }
}
