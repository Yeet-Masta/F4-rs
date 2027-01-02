//! What one sees of a conversation: the answers in four directions.

use f4_core::name::Name;
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload};

use super::{Choice, Host};
use crate::{
    menu::{Action, Depth, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Input, Object, Value},
    names::{Named, Word},
    objects::{
        Clip,
        color::{Colored, Tint},
    },
};

/// The name of the menu, and of its movie.
const MENU: &str = "DialogueMenu";
/// The path to what the menu is in the movie.
const ROOT: &str = "root1.Menu_mc";
/// The menu with the picture of the mouse.
const CURSOR: &str = "CursorMenu";
/// What keys mean while the player can choose.
const KEYS: Context = Context::MultiActivate;
/// How bright an answer is that the player has given before.
const SAID_BRIGHTNESS: f32 = 0.4;

/// What others tell the menu, as a name in a message of the kind [`MessageKind::Custom`].
mod told {
    /// An answer is another one now, whose number comes with it.
    pub const ANSWER: &str = "DialogueSetButtonText";
    pub const SHOW_ANSWERS: &str = "DialogueShowButtons";
    pub const HIDE_ANSWERS: &str = "DialogueHideButtons";
    /// Whether the player looks at who talks comes with it.
    pub const LOOKS: &str = "DialogueLookingAtSpeaker";
    /// The camera for talking begins or ends.
    pub const CAMERA: &str = "DialogueInDialogueCamera";
}

fn tell(payload: Payload) -> Message {
    Message { menu: Name::new(MENU), kind: MessageKind::Custom, payload }
}

/// Says to the menu that [`Host::answer`] gives something else in a direction.
pub fn answer_changed(choice: Choice) -> Message {
    tell(Payload::Named(Name::new(told::ANSWER), Box::new(Payload::Unsigned(choice as u32))))
}

/// Shows the answers, or hides them.
pub fn show_answers(shows: bool) -> Message {
    tell(Payload::Text(if shows { told::SHOW_ANSWERS } else { told::HIDE_ANSWERS }.into()))
}

/// Says to the menu whether the player looks at who talks.
pub fn look_at_speaker(looks: bool) -> Message {
    tell(Payload::Named(Name::new(told::LOOKS), Box::new(Payload::Bool(looks))))
}

/// Says to the menu that [`Host::is_in_camera`] gives something else.
pub fn camera_changed() -> Message {
    tell(Payload::Text(told::CAMERA.into()))
}

/// The game's half of `DialogueMenu`.
#[derive(Debug, Default)]
pub struct DialogueMenu {
    /// The menu in the movie.
    root: Option<Object>,
    /// The answers in the order of [`Choice::ALL`], and then what shows that the player has persuaded somebody.
    colored: Vec<Colored>,
    /// What keys mean now.
    keys: Option<Context>,
    looks_at_speaker: bool,
    shows_answers: bool,
    is_celebrating: bool,
}

/// How the menu is registered.
pub fn kind<E: Host + 'static>() -> MenuKind<E> {
    const FUNCTIONS: [&str; 3] = ["registerObjects", "onButtonRelease", "OnSpeechChallengeAnimComplete"];
    let features = Features::ALLOWS_SAVING | Features::DRAWS_CURSOR;
    let mut kind =
        MenuKind::new(MENU, ROOT, Depth::Standard, features, FUNCTIONS, |_| Box::new(DialogueMenu::default()));
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind
}

impl DialogueMenu {
    /// What the movie shows in colors of the game, for whoever draws it.
    pub fn colored(&self) -> &[Colored] {
        &self.colored
    }

    /// Calls a function of the movie.
    fn tell<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(root) = self.root.clone() {
            reach.invoke(self, &root, function, arguments);
        }
    }

    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.root = reach.movie.variable(ROOT).object().cloned();
        self.look(true, reach);
        if reach.engine.looking().uses_cursor {
            reach.cursor.center();
        }
        reach.engine.soften_sounds(true);
    }

    fn close<E: Host>(&mut self, host: &mut E) {
        if let Some(keys) = self.keys.take() {
            host.set_keys(Some(keys), None);
        }
        host.set_shown(false);
        host.soften_sounds(false);
        host.turn_camera([0.0; 2]);
        if self.is_celebrating {
            self.is_celebrating = false;
            host.set_celebrating(false);
        }
    }

    /// Learns whether the player looks at who talks.
    fn look<E: Host>(&mut self, looks: bool, reach: &mut Reach<'_, E>) {
        if self.looks_at_speaker != looks {
            self.looks_at_speaker = looks;
            self.tell(reach, if looks { "EnableMenu" } else { "DisableMenu" }, &[]);
            reach.engine.set_shown(looks);
            self.choose_keys(reach);
        }
    }

    /// Changes what keys mean and whether one sees the mouse.
    fn choose_keys<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let host = &mut *reach.engine;
        let keys = (self.looks_at_speaker || host.is_in_camera()).then_some(KEYS);
        if keys != self.keys {
            host.set_keys(std::mem::replace(&mut self.keys, keys), keys);
        }
        let has_cursor = self.shows_answers && !host.uses_gamepad() && host.looking().uses_cursor;
        reach.behavior.features.set(Features::SHOWS_CURSOR, has_cursor);
    }

    fn set_shows_answers<E: Host>(&mut self, shows: bool, reach: &mut Reach<'_, E>) {
        self.tell(reach, if shows { "ShowButtonHelp" } else { "HideButtonHelp" }, &[]);
        self.shows_answers = shows;
        self.choose_keys(reach);
    }

    /// Shows an answer in the color for how hard it is to persuade somebody with it.
    fn show_answer<E: Host>(&mut self, choice: Choice, reach: &mut Reach<'_, E>) {
        let answer = reach.engine.answer(choice);
        let tints = reach.engine.tints();
        let tint = answer.challenge.map_or(Tint::Hud, |challenge| Tint::Own(tints.color(challenge)));
        if let Some(button) = self.colored.get_mut(choice as usize) {
            let brightness = if answer.is_said { SAID_BRIGHTNESS } else { 1.0 };
            button.paint(reach.movie, tint, brightness, &reach.engine.colors());
        }
        self.tell(reach, "SetButtonText", &[(choice as u32).into(), answer.text.into()]);
    }

    /// Takes the four buttons and what shows a success from the movie.
    fn take_objects<E: Host>(&mut self, objects: &[Value], reach: &mut Reach<'_, E>) {
        const NUMBER: usize = Choice::ALL.len() + 1;

        if objects.len() != NUMBER {
            return;
        }
        let colors = reach.engine.colors();
        let clips = objects.iter().filter_map(|object| object.object().cloned());
        self.colored = clips
            .map(|object| {
                let clip = Clip::new(reach.movie, object);
                let mut colored = Colored::new(reach.movie, clip, &colors);
                colored.paint(reach.movie, Tint::Hud, 1.0, &colors);
                colored
            })
            .collect();
    }

    /// What an action stands for while the player can choose.
    fn choice_of(action: &str) -> Option<Choice> {
        match action {
            "PrimaryAttack" | "MultiActivateA" => Some(Choice::Positive),
            "MultiActivateB" => Some(Choice::Negative),
            "MultiActivateX" => Some(Choice::Neutral),
            "MultiActivateY" => Some(Choice::Question),
            _ => None,
        }
    }
}

impl<E: Host> Menu<E> for DialogueMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            ("registerObjects", objects) => self.take_objects(objects, reach),
            ("onButtonRelease", [Value::Unsigned(number)]) => {
                if let Some(choice) = Choice::of_number(*number) {
                    reach.engine.choose(choice);
                }
            }
            ("OnSpeechChallengeAnimComplete", _) => {
                self.is_celebrating = false;
                reach.engine.set_celebrating(false);
            }
            _ => {}
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => self.open(reach),
            MessageKind::Hide | MessageKind::ForceHide => self.close(reach.engine),
            MessageKind::Custom => match &message.payload {
                Payload::Text(text) if **text == *told::SHOW_ANSWERS => self.set_shows_answers(true, reach),
                Payload::Text(text) if **text == *told::HIDE_ANSWERS => self.set_shows_answers(false, reach),
                Payload::Text(text) if **text == *told::CAMERA => self.choose_keys(reach),
                Payload::Named(name, value) => match **value {
                    Payload::Bool(looks) if **name == *told::LOOKS => self.look(looks, reach),
                    Payload::Unsigned(number) if **name == *told::ANSWER => {
                        if let Some(choice) = Choice::of_number(number) {
                            self.show_answer(choice, reach);
                        }
                    }
                    _ => {}
                },
                _ => {}
            },
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn point(&mut self, input: Input, reach: &mut Reach<'_, E>) -> Reaction {
        if let Input::MouseMoved(place) = input
            && !reach.engine.uses_gamepad()
        {
            let looking = reach.engine.looking();
            let turns = self.shows_answers && looking.uses_cursor && reach.is_open(Name::new(CURSOR));
            let speed = if turns { looking.speed(place, reach.engine.screen()) } else { [0.0; 2] };
            reach.engine.turn_camera(speed);
        }
        Reaction::Handled
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        if action.is_released()
            && self.looks_at_speaker
            && !reach.engine.can_choose()
            && let Some(choice) = Self::choice_of(&action.name)
        {
            reach.engine.interrupt(choice);
        }
        // Whoever comes next can use it too.
        false
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        if reach.engine.take_success() {
            self.tell(reach, "PlaySpeechChallengeAnim", &[]);
            reach.engine.play("UISpeechChallengePass");
            if !self.is_celebrating {
                self.is_celebrating = true;
                reach.engine.set_celebrating(true);
            }
        }
    }
}
