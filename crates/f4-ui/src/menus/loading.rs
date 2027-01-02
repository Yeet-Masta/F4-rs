//! What is shown while the game loads: a hint, the player's level, and a model that one can turn.
//!
//! [`Hints`] chooses among the loading screens of the plugins, [`Model`] is how the model is turned, and [`LoadingMenu`]
//! is the menu, `LoadingMenu`. Which mesh it is, loading it and drawing it belong to whoever implements [`Host`].

mod hints;
mod lights;
mod model;

use std::sync::Arc;

use f4_core::{random::Random, settings::settings};
use f4_forms::{FormId, Forms, condition::Conditions};
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind};
use glam::Vec2;

pub use self::{
    hints::Hints,
    lights::{Light, Lights},
    model::{Extent, Heard, Model, Settings as ModelSettings, Setup, limits},
};
use super::message_parts::{Basics, Painted, Parcels, message, set_mode};
use crate::{
    hud::modes::Mode,
    menu::{Action, Depth, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Input, Object, Value},
    names::{GameMenu, Named, Word},
    objects::color::Tint,
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.FilterHolder_mc.Menu_mc";
/// A flag of the record of a loading screen: the player cannot turn its model, but with the mouse.
const STANDS_STILL: u32 = 1 << 15;
/// What the movie calls when it wants the next hint.
const NEXT: &str = "requestLoadingText";

settings! {
    /// How hints are chosen.
    pub struct Settings {
        /// Whether those that are about the place or the player come first until there are none left, and not only the
        /// first time.
        special_first: bool = Ini("bUseAllNonDefaultLoadScreensFirst:Interface", false),
    }
}

/// What the menu needs from the rest of the game.
pub trait Host: Basics {
    /// The settings.
    fn settings(&self) -> Settings;

    /// The settings for moving the model.
    fn model_settings(&self) -> ModelSettings;

    /// What is loaded, for each message that says so.
    fn journeys(&mut self) -> &mut Parcels<Journey>;

    /// All forms.
    fn forms(&self) -> &Forms;

    /// Whether conditions are true for the player, if they were at this location already.
    fn holds(&self, conditions: &Conditions, location: Option<FormId>) -> bool;

    /// The dice.
    fn random(&mut self) -> &mut Random;

    /// The text of a loading screen in the player's language, with what its tags stand for.
    fn text_of(&self, screen: FormId) -> Arc<str>;

    /// The player's level. In front of a save, it is that of the save.
    fn level(&self) -> Option<Level>;

    /// Width and height of the screen, in pixels.
    fn screen(&self) -> [u32; 2];

    /// Shows or hides the room for the model, with its [`Lights`] and the colors of `sLoadScreenLUT:Display`.
    fn show_room(&mut self, is_shown: bool);

    /// Begins to load the model of a loading screen.
    fn load_model(&mut self, screen: FormId);

    /// How the model stands, once it is loaded. This answers once.
    fn loaded_model(&mut self) -> Option<Setup>;

    /// Draws the model like this from now on.
    fn place_model(&mut self, model: &Model);

    /// Draws the model as V.A.T.S. shows its targets, or not any more.
    fn set_hologram(&mut self, is_on: bool);

    /// Begins or ends the sounds of a model that moves. They go on until this is called again.
    fn set_heard(&mut self, heard: Heard);

    /// Whether the key for an action of walking around is down. No menu hears of these while the game loads.
    fn is_key_down(&self, action: &str) -> bool;

    /// Where the left and the right stick are, to the right and up.
    fn sticks(&self) -> [[f32; 2]; 2];

    /// Ends effects on the picture, such as blood.
    fn clear_screen_effects(&mut self);
}

/// Where the player goes while the game loads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Journey {
    /// The location, if there is one.
    pub location: Option<FormId>,
    /// Whether the original says that this goes inside. Then there are no hints.
    pub goes_inside: bool,
}

/// How far the player has come.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level {
    /// The level.
    pub level: i32,
    /// Experience since the last level.
    pub experience: f32,
    /// How much of that is needed for the next one.
    pub needed: f32,
}

impl Level {
    /// The part of the next level that is done, from 0 to 1.
    pub fn share(&self) -> f32 {
        (self.experience / self.needed).clamp(0.0, 1.0)
    }
}

/// Why the menu opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Occasion {
    /// The player goes somewhere, or loads a save.
    #[default]
    Journey,
    /// Something goes on that takes a moment, which a turning icon says.
    Moment,
}

/// What opens the menu, which shows only an icon until [`set_out`] says more.
pub fn opening() -> Message {
    message(GameMenu::Loading, MessageKind::Show)
}

/// Says where the player goes. Only the first time counts while the menu is open.
pub fn set_out(journey: Journey, host: &mut impl Host) {
    let message = host.journeys().wrap(GameMenu::Loading.name(), MessageKind::Update, journey);
    host.send(message);
}

/// What takes the hints away, and leaves the icon.
pub fn simplify() -> Message {
    message(GameMenu::Loading, MessageKind::Update)
}

/// A stick that may still be held from before the menu opened. It counts only after it was let go.
#[derive(Clone, Copy, Debug, Default)]
struct Held {
    is_ready: bool,
    was_held: bool,
    /// Where it was in the last frame.
    before: [f32; 2],
}

impl Held {
    /// Whether the player does something with the stick, which is also so when they let it go.
    fn moves(&mut self, position: [f32; 2]) -> bool {
        const MIDDLE: [f32; 2] = [0.0; 2];

        let before = std::mem::replace(&mut self.before, position);
        if position == MIDDLE && before == MIDDLE {
            return false;
        }
        if !self.is_ready {
            self.is_ready = position == MIDDLE;
            self.was_held |= position != MIDDLE;
            return false;
        }
        true
    }
}

/// The game's half of `LoadingMenu`.
#[derive(Debug, Default)]
pub struct LoadingMenu {
    /// The menu in the movie.
    root: Option<Object>,
    painted: Painted,
    occasion: Occasion,
    hints: Hints,
    /// Whether the first hint was shown.
    has_hint: bool,
    model: Option<Model>,
    can_turn: bool,
    is_hologram: bool,
    heard: Heard,
    /// The sticks, left and right.
    sticks: [Held; 2],
    frames: u32,
    /// How long the last frame was.
    seconds: f32,
    mouse: [f32; 2],
    is_mouse_down: bool,
    /// How far the mouse has moved with its button down.
    dragged: [f32; 2],
    /// Whether the key for V.A.T.S. was down.
    was_hologram_key_down: bool,
}

/// How the menu is registered.
pub fn kind<E: Host>(occasion: Occasion) -> MenuKind<E> {
    let features = Features::PAUSES | Features::BLOCKS_PAUSE_MENU | Features::HIDES_OTHERS | Features::ALLOWS_SAVING;
    let mut kind = MenuKind::new(GameMenu::Loading.text(), ROOT, Depth::Loading, features, [NEXT], move |_| {
        Box::new(LoadingMenu { occasion, ..LoadingMenu::default() })
    });
    kind.behavior.keys = Some(Context::VirtualController);
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind
}

impl LoadingMenu {
    /// What is colored, for the renderer.
    pub fn painted(&self) -> &Painted {
        &self.painted
    }

    /// The model, once it is there.
    pub fn model(&self) -> Option<&Model> {
        self.model.as_ref()
    }

    fn tell<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(root) = self.root.clone() {
            reach.invoke(self, &root, function, arguments);
        }
    }

    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.root = reach.movie.variable(ROOT).object().cloned();
        self.cover_edges(reach);
        if let Value::Object(holder) = reach.movie.variable("root1.FilterHolder_mc") {
            self.painted = Painted::new(&holder, "", Tint::Chosen, reach);
        }
        set_mode(reach.engine, Mode::Loading, true);
        match self.occasion {
            Occasion::Journey => reach.engine.show_room(true),
            Occasion::Moment => self.tell(reach, "SpinnerOnly", &[]),
        }
        reach.engine.clear_screen_effects();
    }

    /// On a screen of 16:10, the movie would not cover the picture at the top and the bottom.
    fn cover_edges<E: Host>(&self, reach: &mut Reach<'_, E>) {
        const SHAPE: f32 = 1.6;
        const TOLERANCE: f32 = 0.0001;
        const PLACE: [(&str, f64); 2] = [("height", 800.0), ("y", -40.0)];

        let [width, height] = reach.engine.screen().map(|pixels| pixels as f32);
        if (SHAPE - width / height).abs() > TOLERANCE {
            return;
        }
        let Some(root) = &self.root else { return };
        if let Value::Object(edges) = reach.movie.member(root, "BlackRect_mc") {
            for (name, value) in PLACE {
                reach.movie.set_member(&edges, name, value.into());
            }
        }
    }

    /// Learns where the player goes, if the message says so. Without that, there is only the icon.
    fn learn<E: Host>(&mut self, message: &Message, reach: &mut Reach<'_, E>) {
        match reach.engine.journeys().take(&message.payload) {
            Some(journey) => self.set_out(journey, reach),
            None if self.occasion == Occasion::Journey => self.tell(reach, "SetMinimalMode", &[]),
            None => {}
        }
    }

    fn set_out<E: Host>(&mut self, journey: Journey, reach: &mut Reach<'_, E>) {
        if std::mem::replace(&mut self.has_hint, true) {
            return;
        }
        if !journey.goes_inside {
            let engine = &mut *reach.engine;
            let mut random = engine.random().clone();
            let holds = |conditions: &Conditions| engine.holds(conditions, journey.location);
            self.hints = Hints::new(engine.forms(), |screen| holds(&screen.conditions), &mut random);
            *engine.random() = random;
        }
        self.show_next(reach);
    }

    /// Shows the next hint, and the player's level.
    fn show_next<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        /// The movie gets the number of the form without the plugin, and not all of it.
        const NUMBERS: u32 = 10_000;

        let special_first = reach.engine.settings().special_first;
        if let Some(screen) = self.hints.next(special_first, reach.engine.random()) {
            let text = reach.engine.text_of(screen).replace('\r', " ");
            // The movie also gets the editor ID, which the game does not have.
            let arguments = [((screen.0 % NUMBERS) as i32).into(), "".into(), (&*text).into()];
            self.tell(reach, "SetLoadingText", &arguments);
        }
        if let Some(level) = reach.engine.level() {
            self.tell(reach, "SetLevel", &[level.level.into(), level.share().into()]);
        }
    }

    /// Draws the model as a hologram, or as it is.
    fn toggle_hologram<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if self.model.is_none() {
            return;
        }
        self.is_hologram = !self.is_hologram;
        reach.engine.set_hologram(self.is_hologram);
        reach.engine.play(if self.is_hologram { "UILoadScreenShaderEnter" } else { "UILoadScreenShaderExit" });
    }

    /// What the sticks do to the model, in the time of the frame before.
    fn use_sticks<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let settings = reach.engine.model_settings();
        let seconds = self.seconds;
        let [left, right] = reach.engine.sticks();
        let [held_left, held_right] = &mut self.sticks;
        if held_left.moves(left)
            && let Some(model) = &mut self.model
        {
            let counts = |share: f32| if share.abs() < settings.stick_least { 0.0 } else { share };
            model.pan(Vec2::from(left.map(|share| seconds * counts(share) * settings.stick_to_pan)));
            model.touch();
        }
        if self.can_turn
            && held_right.moves(right)
            && right[0].abs() > settings.stick_least
            && let Some(model) = &mut self.model
        {
            model.turn(-(right[0] * seconds * settings.stick_to_turn));
            model.touch();
        }
    }

    /// What the mouse and keys do to the model.
    fn move_model<E: Host>(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        /// The keys for walking, and where they move the model.
        const KEYS: [(&str, Vec2); 4] =
            [("Forward", Vec2::Y), ("Back", Vec2::NEG_Y), ("StrafeLeft", Vec2::NEG_X), ("StrafeRight", Vec2::X)];
        /// The key for the hologram.
        const HOLOGRAM: &str = "VATS";

        let settings = reach.engine.model_settings();
        let [right, down] = std::mem::take(&mut self.dragged);
        if let Some(model) = self.model.as_mut()
            && [right, down] != [0.0; 2]
        {
            model.turn(-(right * seconds * ModelSettings::MOUSE_TO_TURN));
            model.touch();
            model.zoom(down * seconds * settings.mouse_to_zoom);
        }
        for (key, direction) in KEYS {
            if reach.engine.is_key_down(key)
                && let Some(model) = &mut self.model
            {
                model.pan(direction * settings.key_to_pan);
            }
        }
        let is_down = reach.engine.is_key_down(HOLOGRAM);
        if std::mem::replace(&mut self.was_hologram_key_down, is_down) && !is_down {
            self.toggle_hologram(reach);
        }
    }

    fn close<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        set_mode(reach.engine, Mode::Loading, false);
        reach.engine.set_heard(Heard::default());
        if self.is_hologram {
            reach.engine.set_hologram(false);
        }
        if self.occasion == Occasion::Journey {
            reach.engine.show_room(false);
        }
    }
}

impl<E: Host> Menu<E> for LoadingMenu {
    fn call(&mut self, function: &str, _: &[Value], reach: &mut Reach<'_, E>) -> Value {
        if function == NEXT {
            self.show_next(reach);
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => {
                self.open(reach);
                self.learn(message, reach);
            }
            MessageKind::Hide | MessageKind::ForceHide => self.close(reach),
            MessageKind::Update if message.menu == GameMenu::Loading.name() => self.learn(message, reach),
            MessageKind::Update => {}
            _ => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn point(&mut self, input: Input, _: &mut Reach<'_, E>) -> Reaction {
        match input {
            Input::MouseMoved(place) => {
                if self.is_mouse_down {
                    for ((dragged, now), before) in self.dragged.iter_mut().zip(place).zip(self.mouse) {
                        *dragged += now - before;
                    }
                }
                self.mouse = place;
            }
            Input::MouseButton { button: 0, is_down } => self.is_mouse_down = is_down,
            _ => {}
        }
        Reaction::Handled
    }

    fn wants(&self, action: &Action) -> bool {
        self.model.is_some() && !action.is_forbidden
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        let zoom = reach.engine.model_settings().trigger_to_zoom;
        match (&*action.name, &mut self.model) {
            ("XButton", _) if action.is_released() => self.toggle_hologram(reach),
            ("LTrigger", Some(model)) if action.value != 0.0 => model.zoom(-zoom),
            ("RTrigger", Some(model)) if action.value != 0.0 => model.zoom(zoom),
            _ => {}
        }
        // While there is something to turn, no other menu gets keys.
        true
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        self.painted.follow(reach);
        self.use_sticks(reach);
        self.seconds = seconds;
        if let Some(screen) = self.hints.with_model().filter(|_| self.has_hint) {
            self.hints.forget_model();
            let form = reach.engine.forms().loading_screens.get(screen);
            self.can_turn = form.is_some_and(|screen| screen.flags & STANDS_STILL == 0);
            reach.engine.load_model(screen);
        }
        if let Some(setup) = reach.engine.loaded_model() {
            self.model = Some(Model::new(setup, self.can_turn));
        }
        let settings = reach.engine.model_settings();
        if let Some(model) = &mut self.model {
            let heard = model.go_on(seconds, &settings);
            if heard != self.heard {
                self.heard = heard;
                reach.engine.set_heard(heard);
            }
        }
        if self.frames == 1 {
            self.sticks = self.sticks.map(|stick| Held { is_ready: !stick.was_held, ..stick });
        }
        self.move_model(seconds, reach);
        self.frames = self.frames.saturating_add(1);
        if let Some(model) = &self.model {
            reach.engine.place_model(model);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Held, Level};

    #[test]
    fn the_bar_for_the_level_ends_at_both_sides() {
        let share = |experience| Level { level: 1, experience, needed: 200.0 }.share();
        assert_eq!([-10.0, 50.0, 300.0].map(share), [0.0, 0.25, 1.0]);
    }

    #[test]
    fn a_stick_counts_after_it_was_let_go() {
        let mut stick = Held::default();
        let moves = [[0.5, 0.0], [0.0, 0.0], [0.0, 0.0], [0.0, 1.0], [0.0, 0.0], [0.0, 0.0]].map(|to| stick.moves(to));
        assert_eq!(moves, [false, false, false, true, true, false]);
        assert!(stick.was_held);
    }
}
