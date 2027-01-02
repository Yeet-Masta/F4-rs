//! The rest of the game for our menus, which writes down what they do in the words of `stage`.

use std::sync::Arc;

use f4_core::{name::Name, random::Random};
use f4_forms::{FormId, Forms, condition::Conditions};
use f4_platform::input::controls::Context;
use f4_ui::{
    buttons::Request as BarRequest,
    menus::{
        fader::{self, Veil},
        generic::{self, vertibird},
        loading::{self, Heard, Journey, Level, Model, ModelSettings, Setup},
        lock::BarHost,
        message::{self, EarlySound, Questions},
        message_parts::{Basics, Parcels},
        prompt::{
            self, Prompt,
            choices::{self, Choices, Slot},
        },
        video::{self, Video},
        wait::{self, Rest, Seat},
    },
    names::GameMenu,
    objects::color::GameColors,
    stack::{Change, Surroundings},
};
use f4_world::{Message, MessageKind, Payload, ReferenceKey, message::Order};

use super::stage::{self, facts, number_of, say};

pub struct Engine {
    pub messages: Vec<Message>,
    pub questions: Questions<u32>,
    pub prompts: Parcels<Prompt<u32>>,
    pub rests: Parcels<Rest>,
    pub fades: Parcels<fader::Request<u32>>,
    pub videos: Parcels<Video>,
    pub journeys: Parcels<Journey>,
    pub choices: Choices<u32>,
    pub choosing: choices::Settings,
    pub seat: Option<ReferenceKey>,
    /// What is known about the furniture of the test, and whether one can wait there.
    pub furniture: (Option<Seat>, bool),
    pub is_offered: bool,
    pub is_saving_shown: bool,
    pub is_pipboy_opening: bool,
    pub is_pipboy_closing: bool,
    pub is_halted: bool,
    pub is_player_blocked: bool,
    pub console: Option<Arc<str>>,
    pub random: Random,
    pub forms: Option<&'static Forms>,
    /// Loading screens whose conditions are true.
    pub level: Option<Level>,
    pub holds: fn(&Conditions, Option<FormId>) -> bool,
    pub loading: loading::Settings,
    /// The size of the screen.
    pub size: [u32; 2],
    /// A model that is loaded since the last frame, and how ours is drawn.
    pub loaded: Option<Setup>,
    pub placed: Option<Model>,
    pub heard: Heard,
    pub keys_down: Vec<&'static str>,
    pub sticks: [[f32; 2]; 2],
    pub fader: fader::Settings,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            messages: Vec::new(),
            questions: Questions::default(),
            prompts: Parcels::default(),
            rests: Parcels::default(),
            fades: Parcels::default(),
            videos: Parcels::default(),
            journeys: Parcels::default(),
            choices: Choices::default(),
            choosing: choices::Settings::default(),
            seat: None,
            furniture: (None, false),
            is_offered: true,
            is_saving_shown: false,
            is_pipboy_opening: false,
            is_pipboy_closing: false,
            is_halted: false,
            is_player_blocked: false,
            console: None,
            random: Random::new(1),
            forms: None,
            level: None,
            holds: |_, _| true,
            loading: loading::Settings::default(),
            size: stage::SCREEN.size,
            loaded: None,
            placed: None,
            heard: Heard::default(),
            keys_down: Vec::new(),
            sticks: [[0.0; 2]; 2],
            fader: fader::Settings::default(),
        }
    }
}

impl BarHost for Engine {
    fn colors(&self) -> GameColors {
        stage::colors()
    }
    fn ask_bar(&mut self, _: BarRequest) {}
}

impl Basics for Engine {
    fn send(&mut self, message: Message) {
        match &message.payload {
            Payload::Hud(Order::SetMode { mode, is_on }) => say(format!("mode {mode} {is_on}")),
            Payload::Hud(Order::RefreshMeters) => say("meters"),
            _ => say(format!("{} {}", message.menu, number_of(message.kind))),
        }
        self.messages.push(message);
    }
    fn play(&mut self, sound: &str) {
        say(format!("sound {sound}"));
    }
}

impl Surroundings for Engine {
    fn messages(&mut self) -> &mut Vec<Message> {
        // What others send is only asked about.
        self.messages = facts(|facts| {
            let show =
                |menu: &String| Message { menu: Name::new(menu), kind: MessageKind::Show, payload: Payload::None };
            facts.opening.iter().map(show).collect()
        });
        &mut self.messages
    }
    fn add_keys(&mut self, context: Context) {
        say(format!("keys {} true", place_of(context)));
    }
    fn remove_keys(&mut self, context: Context) -> bool {
        say(format!("keys {} false", place_of(context)));
        true
    }
    fn has_button_for(&self, _: Name) -> bool {
        true
    }
    fn uses_gamepad(&self) -> bool {
        facts(|facts| facts.uses_gamepad)
    }
    fn tell(&mut self, _: Change) {}
}

fn place_of(context: Context) -> usize {
    Context::ALL.iter().position(|other| *other == context).expect("a context")
}

impl message::Host for Engine {
    type Asker = u32;
    fn questions(&mut self) -> &mut Questions<u32> {
        &mut self.questions
    }
    fn answer(&mut self, asker: u32, button: u8) {
        say(format!("answer {asker} {button}"));
    }
    fn play_early(&mut self, sound: EarlySound) {
        say(format!("early {sound:?}"));
    }
}

impl prompt::Host for Engine {
    type Offer = u32;
    fn settings(&self) -> prompt::Settings {
        prompt::Settings::default()
    }
    fn prompts(&mut self) -> &mut Parcels<Prompt<u32>> {
        &mut self.prompts
    }
    fn is_offered(&self, _: &u32) -> bool {
        self.is_offered
    }
    fn accept(&mut self, offer: &u32) {
        say(format!("accept {offer}"));
    }
    fn button_of(&self, action: &str) -> Arc<str> {
        format!("[{action}]").into()
    }
    fn is_saving_shown(&self) -> bool {
        self.is_saving_shown
    }
}

impl choices::Host for Engine {
    type Source = u32;
    fn settings(&self) -> choices::Settings {
        self.choosing
    }
    fn choices(&self) -> &Choices<u32> {
        &self.choices
    }
    fn choose(&mut self, source: u32, slot: Slot) {
        say(format!("choose {source} {}", slot as u32));
    }
    fn screen(&self) -> [u32; 2] {
        self.size
    }
    fn turn_camera(&mut self, [right, up]: [f32; 2]) {
        say(format!("camera {right} {up}"));
    }
}

impl wait::Host for Engine {
    fn settings(&self) -> wait::Settings {
        wait::Settings::default()
    }
    fn rests(&mut self) -> &mut Parcels<Rest> {
        &mut self.rests
    }
    fn can_rest(&mut self) -> bool {
        facts(|facts| facts.can_rest)
    }
    fn now_as_text(&self) -> Arc<str> {
        facts(|facts| facts.now.as_str().into())
    }
    fn begin_rest(&mut self, rest: &Rest, hours: i32) {
        let what = if rest.is_sleep { "sleep" } else { "wait" };
        say(format!("{what} {hours}"));
    }
    fn go_on_resting(&mut self) {
        say("step");
    }
    fn hours_left(&self) -> u32 {
        facts(|facts| facts.hours_left)
    }
    fn stop_rest(&mut self) {
        say("stop resting");
    }
    fn tell_hour(&mut self, is_sleep: bool) {
        say(format!("hour {is_sleep}"));
    }
    fn block_use(&mut self) {
        say("block use");
    }
    fn is_game_halted(&self) -> bool {
        self.is_halted
    }
    fn waiting_seat(&mut self) -> &mut Option<ReferenceKey> {
        &mut self.seat
    }
    fn seat(&self, _: ReferenceKey) -> Option<Seat> {
        self.furniture.0
    }
    fn can_wait_in(&mut self, _: ReferenceKey) -> bool {
        self.furniture.1
    }
    fn is_pipboy_opening(&self) -> bool {
        self.is_pipboy_opening
    }
    fn is_pipboy_closing(&self) -> bool {
        self.is_pipboy_closing
    }
}

impl vertibird::Host for Engine {
    fn land(&mut self) -> Option<bool> {
        facts(|facts| facts.lands)
    }
}

impl generic::Host for Engine {
    fn open_pipboy(&mut self, menu: GameMenu, animation: &str, stays_closed: bool) {
        use f4_ui::names::Named;
        say(format!("raise {} {animation} {stays_closed}", menu.text()));
    }
    fn close_pipboy(&mut self) {
        say("lower");
    }
    fn animate_player(&mut self, event: &str) {
        say(format!("animate {event}"));
    }
    fn run_command(&mut self, command: &str, target: Option<ReferenceKey>) {
        say(format!("run {command} {}", target.is_some()));
    }
    fn take_console_text(&mut self) -> Option<Arc<str>> {
        self.console.take()
    }
}

impl fader::Host for Engine {
    type Listener = u32;
    fn settings(&self) -> fader::Settings {
        self.fader
    }
    fn fades(&mut self) -> &mut Parcels<fader::Request<u32>> {
        &mut self.fades
    }
    fn fade_is_over(&mut self, listener: u32) {
        say(format!("done {listener}"));
    }
    fn block_player(&mut self, is_blocked: bool) {
        self.is_player_blocked = is_blocked;
    }
    fn show_veil(&mut self, veil: Option<(Veil, f32)>) {
        match veil {
            Some((veil, share)) => say(format!("veil {veil:?} {share}")),
            None => say("no veil"),
        }
    }
}

impl video::Host for Engine {
    fn settings(&self) -> video::Settings {
        video::Settings::default()
    }
    fn videos(&mut self) -> &mut Parcels<Video> {
        &mut self.videos
    }
    fn play_video(&mut self, file: &str, is_skippable: bool) {
        say(format!("video {file} {is_skippable}"));
        stage::change(|facts| facts.is_video_running = facts.has_videos);
    }
    fn stop_video(&mut self) {
        say("stop video");
        stage::change(|facts| facts.is_video_running = false);
    }
    fn is_video_running(&self) -> bool {
        facts(|facts| facts.is_video_running)
    }
    fn pause_sounds(&mut self, is_paused: bool) {
        say(format!("silence {is_paused}"));
    }
    fn pause_music(&mut self, is_paused: bool) {
        say(format!("no music {is_paused}"));
    }
}

impl loading::Host for Engine {
    fn settings(&self) -> loading::Settings {
        self.loading
    }
    fn model_settings(&self) -> ModelSettings {
        ModelSettings::default()
    }
    fn journeys(&mut self) -> &mut Parcels<Journey> {
        &mut self.journeys
    }
    fn forms(&self) -> &Forms {
        self.forms.expect("the test has plugins")
    }
    fn holds(&self, conditions: &Conditions, location: Option<FormId>) -> bool {
        (self.holds)(conditions, location)
    }
    fn random(&mut self) -> &mut Random {
        &mut self.random
    }
    fn text_of(&self, screen: FormId) -> Arc<str> {
        let screen = self.forms().loading_screens.get(screen).expect("a loading screen");
        screen.data.text.as_deref().unwrap_or_default().into()
    }
    fn level(&self) -> Option<Level> {
        self.level
    }
    fn screen(&self) -> [u32; 2] {
        self.size
    }
    fn show_room(&mut self, is_shown: bool) {
        say(format!("room {is_shown}"));
    }
    fn load_model(&mut self, screen: FormId) {
        say(format!("model of {screen}"));
    }
    fn loaded_model(&mut self) -> Option<Setup> {
        self.loaded.take()
    }
    fn place_model(&mut self, model: &Model) {
        self.placed = Some(model.clone());
    }
    fn set_hologram(&mut self, is_on: bool) {
        say(format!("hologram {is_on}"));
    }
    fn set_heard(&mut self, heard: Heard) {
        self.heard = heard;
    }
    fn is_key_down(&self, action: &str) -> bool {
        self.keys_down.contains(&action)
    }
    fn sticks(&self) -> [[f32; 2]; 2] {
        self.sticks
    }
    fn clear_screen_effects(&mut self) {
        say("clear effects");
    }
}
