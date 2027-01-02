//! V.A.T.S.: choosing whom and what to attack while time nearly stands still.
//!
//! [`VatsMenu`] is the menu `VATSMenu`. It looks for targets, shows their parts with the chance to hit them, and lets the
//! player plan attacks. Then it stays open while these are shown, and the player can make one of them a critical hit.
//! [`press`] and [`follow_search`] are for the key that opens it.
//!
//! Who is a target, what an attack costs and how likely it hits is not decided here: [`Host`] says so. It also has the
//! camera, and everything about the world.

mod host;
mod key;
mod parts;
mod plan;
mod sight;
mod state;
mod stick;
mod targets;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use f4_core::settings::settings;
use f4_platform::input::{
    controls::Context,
    layers::{Actions, Features as InputFeatures, LayerId, Sender},
};
use f4_world::{
    Message, MessageKind, Payload,
    message::{MeterKind, Order as HudOrder},
};

pub use self::{
    host::{
        Aim, Celebration, Critical, Dropped, Host, Insight, Look, Notice, Order, Part, Place, Planned, Playback,
        Player, Portrait, Reason, Refused, Resistance, Search, Shown, Target, Use,
    },
    key::{Standing, follow_search, opening, press},
    sight::Pixels,
    stick::{Push, Stick},
};
use self::{
    parts::{LIST, ShownPart},
    state::{Change, State},
    stick::Pushed,
};
use crate::{
    buttons::MenuBar,
    hud::{message::set_mode, modes::Mode},
    menu::{Action, Depth, Display, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Input, Object, Value},
    names::{GameMenu, Named},
    objects::{
        Clip,
        color::{Backdrop, Colored, Tint},
    },
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.MenuInstance";

settings! {
    /// How the menu behaves.
    pub struct Settings {
        /// For how many seconds the key is held until the player looks around first.
        hold: f32 = Game("fVANSButtonHeldThreshold", 0.25),
        /// How long it waits before anything happens, in seconds.
        wait: f32 = Ini("fVATSWaitIntroDelay:VATS", 0.1),
        /// How long the player has to lower the weapon from their eye.
        lowering: f32 = Ini("fVATSWaitWeaponSightedRelease:VATS", 0.5),
        /// How long time takes to get slow.
        entering: f32 = Ini("fVATSEnterSec:VATS", 0.0),
        /// How long it takes to get fast again.
        leaving: f32 = Ini("fVATSExitSec:VATS", 0.0),
        /// How fast time goes at the beginning. Less than 0 is for no change, as for the next two.
        time_entering: f32 = Game("fVATSTimeMultEnter", 1.0),
        /// How fast time goes while the player chooses.
        time_choosing: f32 = Game("fVATSTimeMultTargetSelect", 0.08),
        /// How fast time goes afterwards.
        time_after: f32 = Game("fVATSTimeMultExit", 1.0),
        /// How long the camera takes to turn to a part, or to a target at the beginning, in seconds.
        turning: f32 = Ini("fVATSTargetSelectSec:VATS", 0.5),
        /// After so many seconds, the camera turns to a part that is at the edge of the screen.
        patience: f32 = Ini("fVATSOffscreenPartFocusDelay:VATS", 1.5),
        /// How much of the usual angle one sees while one looks around.
        closer: f32 = Ini("fVATSFreeLookFOVPercent:VATS", 0.6),
        /// How often small changes of a chance are shown, in seconds.
        chance_pause: f32 = Ini("fVATSPartChanceUpdateSec:VATS", 2.0),
        /// How often the menu finds out how much one sees of a part, in seconds.
        measure_pause: f32 = Ini("fVATSOcclusionQueryIssueSec:VATS", 0.5),
        /// How often it looks for targets, in seconds.
        search_pause: f32 = Ini("fVATSTargetUpdateSec:VATS", 1.0),
        /// Whether the player can walk meanwhile.
        can_walk: bool = Ini("bVATSMovementEvents:VATS", false),
        /// How far from the middle a stick begins to count.
        dead_zone: f32 = Ini("fDirectionalDeadzone:Controls", 0.5),
        /// The player looks around after holding the stick for targets so long, in seconds.
        stick_patience: f32 = Ini("fVATSInputFreeLookDelay:VATS", 0.5),
        /// How far from the direction of the stick a part can be, in degrees.
        stick_angle: f32 = Ini("fVATSThumbstickSelectionAngle:VATS", 80.0),
        /// How much it counts for the stick how far a part is.
        stick_distance: f32 = Ini("fVATSPartSelectDistanceWeight:VATS", 0.3),
        /// How near the mouse has to be to a part, as a cosine.
        mouse_precision: f32 = Ini("fVATSMouseLimbPickMinimumPrecision:Interface", 0.9985),
        /// How wide the edge of the screen is, in pixels, at which the mouse chooses parts that are beyond it.
        mouse_edge: u32 = Ini("uVATSMouseLimbPickEdgeSwitch:Interface", 20),
        /// Which part of the area behind the name of a part is darkened.
        backdrop_share: f32 = Ini("fVATSBackgroundRectScale:Interface", 1.0),
        /// What a stimpak costs, in action points.
        stimpak_cost: f32 = Game("fVATSAPCostStimpak", 20.0),
        /// What throwing something costs.
        throw_cost: f32 = Game("fVATSAPCostWeaponThrown", 30.0),
    }
}

/// How the menu is registered. Its [work in every frame](MenuKind::each_frame) follows the search that the key has begun.
pub fn kind<E: Host + 'static>() -> MenuKind<E> {
    const FUNCTIONS: [&str; 8] = [
        "SelectPart",
        "QueueAction",
        "StartPlayback",
        "CycleTarget",
        "ExecuteCritical",
        "CancelPlayback",
        "onCancel",
        "CycleBodyPart",
    ];
    let name = GameMenu::Vats;
    let features = Features::CURSOR_WITHOUT_GAMEPAD | Features::DRAWS_CURSOR | Features::HAS_BUTTONS;
    let is_open = Arc::new(AtomicBool::new(false));
    let shared = Arc::clone(&is_open);
    let open =
        move |_: &mut E| Box::new(VatsMenu { is_open: Arc::clone(&shared), ..VatsMenu::default() }) as Box<dyn Menu<E>>;
    let mut kind = MenuKind::new(name.text(), ROOT, Depth::Standard, features, FUNCTIONS, open);
    kind.behavior.keys = Some(Context::Vats);
    kind.behavior.surface = Surface::Model(name.name());
    kind.each_frame = Some(Box::new(move |host| follow_search(host, is_open.load(Ordering::Relaxed))));
    kind
}

/// The game's half of `VATSMenu`.
#[derive(Debug, Default)]
pub struct VatsMenu {
    /// Whether it is open, for the work in every frame.
    is_open: Arc<AtomicBool>,
    /// The menu in the movie.
    root: Option<Object>,
    bar: Option<MenuBar>,
    resistances: Option<Colored>,
    resistance_brackets: Option<Colored>,
    /// The pictures of critical hits and of the perk Four Leaf Clover.
    celebrations: Vec<Colored>,
    layer: Option<LayerId>,
    state: State,
    change: Change,
    targets: Vec<Target>,
    /// Which target is chosen, by its place from left to right.
    target: Option<usize>,
    is_restricted: bool,
    parts: Vec<ShownPart>,
    /// Which part is chosen.
    part: Option<usize>,
    timers: Timers,
    part_stick: Pushed,
    target_stick: Pushed,
    strikes: bool,
    peeks: bool,
    /// Whether the camera does not follow the player.
    holds_camera: bool,
    /// Whether the player wants to look around.
    wants_to_look: bool,
    /// Whether the key for closing is held since the menu opened.
    is_cancelling: bool,
    /// Whether the camera looks at the chosen part, and not at all of the target.
    is_at_part: bool,
    action_points: f32,
    /// The number of the attack that is shown.
    shown: Option<u32>,
    /// The charge of all critical hits, and how many were put aside, as they were in the last frame.
    critical: (f32, u32),
    is_celebrating: bool,
    /// Whether the menu that stops the game is open above it.
    is_covered: bool,
}

/// What happens now and then, by how many seconds ago it did.
#[derive(Clone, Copy, Debug, Default)]
struct Timers {
    chances: f32,
    measure: f32,
    search: f32,
    /// Since the target was chosen.
    target: f32,
}

/// The function of both pictures for critical hits that they call at their end.
const CELEBRATED: &str = "OnCritAnimationComplete";

impl VatsMenu {
    /// Calls a function of the movie.
    fn tell<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(root) = self.root.clone() {
            reach.invoke(self, &root, function, arguments);
        }
    }

    fn open<E: Host>(&mut self, looks_around: bool, reach: &mut Reach<'_, E>) {
        self.is_open.store(true, Ordering::Relaxed);
        self.root = reach.movie.variable(ROOT).object().cloned();
        self.set_up_movie(reach);
        reach.engine.messages().push(set_mode(Mode::Vats, true).into());
        self.limit_player(reach.engine);

        let host = &mut *reach.engine;
        host.order(Order::EndCommand);
        host.clear_plan();
        host.order(Order::Light(true));
        self.strikes = host.player().strikes;
        self.timers = Timers {
            chances: host.settings().chance_pause,
            measure: host.settings().measure_pause,
            ..Timers::default()
        };
        self.wants_to_look = looks_around;
        self.go_to(State::Waiting, reach);
    }

    /// Gives the movie its colors, and what it needs to choose a part by stick.
    fn set_up_movie<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(root) = self.root.clone() else { return };
        let colors = reach.engine.colors();
        let menu = Clip::new(reach.movie, root.clone());
        let mut part = |name| {
            let clip = menu.part(reach.movie, name)?;
            Some(Colored::new(reach.movie, clip, &colors))
        };
        self.resistances = part("ResistancesInstance");
        self.resistance_brackets = part("ResistanceBracketsInstance");
        self.celebrations = ["ApplyCriticalInstance", "FourLeafInstance"].into_iter().filter_map(&mut part).collect();
        let bar = part("ButtonHintInstance");

        if let Some(resistances) = &mut self.resistances {
            resistances.shade(Backdrop::Hud, 1.0, &colors);
        }
        for picture in &mut self.celebrations {
            let function = reach.movie.create_function(CELEBRATED);
            reach.movie.set_member(picture.clip.object(), CELEBRATED, function);
            picture.paint(reach.movie, Tint::Hud, 1.0, &colors);
        }
        let weight = reach.engine.settings().stick_distance;
        reach.movie.set_member(&root, "PartSelectDistanceWeight", weight.into());
        if let Some(mut bar) = bar {
            bar.paint(reach.movie, Tint::Hud, 1.0, &colors);
            let name = GameMenu::Vats.name();
            self.bar = Some(reach.with_movie(self, |movie, answers| MenuBar::new(movie, bar, name, answers)));
        }
    }

    /// Forbids all but what the menu needs.
    fn limit_player(&mut self, host: &mut impl Host) {
        let mut allowed = Actions::LOOKING | Actions::MENU | Actions::VATS;
        allowed.set(Actions::MOVEMENT, host.settings().can_walk);
        let layers = host.layers();
        self.layer = layers.allocate("VATS Menu Input Layer");
        if let Some(layer) = self.layer {
            layers.set_actions(layer, !allowed, false, Sender::Menu);
            layers.set_features(layer, InputFeatures::FAVORITES, false, Sender::Menu);
        }
    }

    /// Takes back what the menu did to the rest of the game.
    fn close<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if !self.is_open.swap(false, Ordering::Relaxed) {
            return;
        }
        let host = &mut *reach.engine;
        host.messages().push(set_mode(Mode::Vats, false).into());
        host.remove_keys(Context::VatsPlayback);
        host.order(Order::Highlight(None));
        host.order(Order::Light(false));
        host.order(Order::AllowStimpaks(true));
        if std::mem::take(&mut self.is_celebrating) {
            host.order(Order::Celebrating(false));
        }
        if let Some(layer) = self.layer.take() {
            host.layers().release(layer);
        }
        if let Some(bar) = self.bar.take() {
            let request = bar.release(reach.movie);
            host.ask_bar(request);
        }
    }

    /// Does what belongs to the end of a state, and to the beginning of another one.
    fn go_to<E: Host>(&mut self, state: State, reach: &mut Reach<'_, E>) {
        if self.state == state {
            return;
        }
        match self.state {
            State::Entering => reach.engine.order(Order::Calm),
            State::Choosing | State::Looking => {
                if self.state == State::Looking {
                    reach.engine.order(Order::ShowWay(false));
                }
                self.wants_to_look = false;
                if !state.is_choosing() {
                    self.show_parts(false, reach);
                    reach.engine.order(Order::SlowTime(None));
                    reach.engine.order(Order::EndPicture(self.change.length()));
                }
            }
            _ => {}
        }
        self.state = state;
        self.change = Change::new(state, reach.engine.settings(), reach.engine.time_factor());
        self.is_at_part = false;
        match state {
            State::Waiting => {}
            State::Lowering => {
                let player = reach.engine.player();
                self.peeks = player.peeks;
                if player.is_sighted && !player.peeks {
                    reach.engine.order(Order::EndSighting);
                } else {
                    self.go_to(State::Entering, reach);
                }
            }
            State::Entering => self.enter(reach),
            State::Choosing => self.look_at_target(reach.engine.settings().turning, reach.engine),
            State::Looking => {
                let Settings { closer, turning, .. } = *reach.engine.settings();
                reach.engine.order(Order::Look(Look::Around { closer }, turning));
                if reach.engine.search_state() == Search::Empty {
                    reach.engine.search(false);
                }
            }
            State::Showing => self.begin_playback(reach),
            State::Leaving | State::Ending => {
                self.shown = None;
                self.show_plan(false, reach);
                reach.engine.order(Order::Highlight(None));
                if self.holds_camera {
                    reach.engine.order(Order::ShowPlayer);
                }
                reach.engine.play("UIVATSExitSD");
            }
            State::Over => {
                let host = &mut *reach.engine;
                // The menu can close before it has begun, when there is nothing to take back.
                if std::mem::take(&mut self.holds_camera) {
                    host.order(Order::ReleaseCamera);
                    keep_meters(false, host);
                    host.order(Order::RestoreRate(None));
                }
                host.order(Order::ShowTarget(None));
                host.order(Order::ShowHealth(None));
                host.messages().push(message(GameMenu::Vignette, MessageKind::Hide));
                host.messages().push(message(GameMenu::Vats, MessageKind::Hide));
                host.order(Order::SlowTime(None));
                host.order(Order::ShowWay(false));
            }
        }
    }

    /// Chooses the first target, and lets the camera leave the player.
    fn enter<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        reach.engine.order(Order::BeginPicture(self.change.length()));
        self.target = None;
        self.targets = reach.engine.take_targets(None);
        if let Some(first) = reach.engine.first_target() {
            self.choose_target(first, reach);
        }
        let host = &mut *reach.engine;
        host.order(Order::HoldCamera);
        self.holds_camera = true;
        keep_meters(true, host);
        host.order(Order::RestoreRate(Some(host.settings().time_choosing * 100.0)));
        host.messages().push(message(GameMenu::Vignette, MessageKind::Show));
        host.play("UIVATSEnter");
    }

    /// Goes on with what ends by itself, and with what belongs to the state.
    fn go_on<E: Host>(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        if let Some(next) = self.state.next() {
            if let Some(factor) = self.change.go_on(seconds) {
                reach.engine.order(Order::SlowTime(Some(factor)));
            }
            if self.change.is_over() {
                self.go_to(next, reach);
            }
        }
        let action_points = reach.engine.player().action_points;
        if action_points < self.action_points {
            self.mark_costs(reach.engine);
        }
        self.action_points = action_points;
        match self.state {
            State::Showing => self.follow_playback(reach),
            State::Choosing | State::Looking if !reach.engine.can_choose() => {
                reach.engine.messages().push(message(GameMenu::Vats, MessageKind::Hide));
            }
            State::Choosing if self.wants_to_look => self.go_to(State::Looking, reach),
            State::Choosing => {
                self.follow_targets(seconds, reach);
                self.go_on_choosing(seconds, reach);
            }
            State::Looking => {
                self.follow_targets(seconds, reach);
                self.go_on_looking(reach);
            }
            State::Waiting | State::Lowering | State::Entering | State::Leaving | State::Ending | State::Over => {}
        }
    }

    /// Switches between looking around and the target. With the mouse, the player looks around as long as the key is held.
    fn zoom<E: Host>(&mut self, action: &Action, reach: &mut Reach<'_, E>) {
        const CURSOR: Features =
            Features::SHOWS_CURSOR.union(Features::CURSOR_WITHOUT_GAMEPAD).union(Features::DRAWS_CURSOR);

        if action.is_new() && !self.targets.is_empty() {
            match self.state {
                State::Choosing => self.go_to(State::Looking, reach),
                State::Looking => self.go_to(State::Choosing, reach),
                _ => {}
            }
        }
        if reach.engine.uses_gamepad() || self.state != State::Looking {
            return;
        }
        if action.is_new() {
            reach.behavior.features.remove(CURSOR);
        } else if action.is_released() {
            reach.behavior.features.insert(CURSOR);
            reach.cursor.center();
            if !self.targets.is_empty() {
                self.go_to(State::Choosing, reach);
            }
        }
    }

    fn cancel<E: Host>(&mut self, action: &Action, reach: &mut Reach<'_, E>) {
        if std::mem::replace(&mut self.is_cancelling, action.is_new()) {
            match self.state {
                State::Showing => reach.engine.quit_playback(),
                State::Choosing | State::Looking => self.take_back(reach),
                _ => {}
            }
        }
    }

    /// Takes over what the player did with the sticks, and what they used up.
    fn follow_player<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Settings { dead_zone, stick_patience, throw_cost, stimpak_cost, .. } = *reach.engine.settings();
        for push in reach.engine.take_pushes() {
            match push.stick {
                Stick::Part => self.part_stick.take(&push, dead_zone),
                Stick::Target => {
                    self.target_stick.take(&push, dead_zone);
                    self.wants_to_look = self.target_stick.held() >= stick_patience;
                }
            }
        }
        for used in reach.engine.take_uses() {
            if matches!(self.state, State::Entering | State::Choosing | State::Looking) {
                let cost = match used {
                    Use::Thrown => throw_cost,
                    Use::Stimpak => stimpak_cost,
                };
                reach.engine.order(Order::Pay(cost));
            }
        }
    }

    /// Lets go of keys and picture while the menu that stops the game is above this one, and takes them again.
    fn set_covered<E: Host>(&mut self, is_covered: bool, reach: &mut Reach<'_, E>) {
        if std::mem::replace(&mut self.is_covered, is_covered) == is_covered {
            return;
        }
        reach.engine.messages().push(set_mode(Mode::Vats, !is_covered).into());
        reach.behavior.is_hidden = is_covered;
        let (function, keys) = if self.state == State::Showing {
            (["ShowButtonHelp", "HideButtonHelp"], Context::VatsPlayback)
        } else {
            (["ShowButtonHelp", "HideButtonHelp"], Context::Vats)
        };
        self.tell(reach, function[usize::from(is_covered)], &[]);
        self.show_parts(!is_covered && self.state != State::Showing, reach);
        if is_covered {
            reach.engine.remove_keys(keys);
        } else {
            reach.engine.add_keys(keys);
        }
    }

    /// What has colors or is darkened, for the renderer.
    pub fn colored(&self) -> impl Iterator<Item = &Colored> {
        let parts = self.parts.iter().filter_map(ShownPart::colored);
        let bar = self.bar.iter().map(|bar| &bar.colored);
        bar.chain(&self.resistances).chain(&self.resistance_brackets).chain(&self.celebrations).chain(parts)
    }

    /// Takes over new colors of the game.
    pub fn recolor<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let colors = reach.engine.colors();
        let bar = self.bar.iter_mut().map(|bar| &mut bar.colored);
        let clips = bar.chain(&mut self.resistances).chain(&mut self.resistance_brackets).chain(&mut self.celebrations);
        clips.for_each(|clip| clip.recolor(reach.movie, &colors));
        self.parts.iter_mut().for_each(|part| part.recolor(reach));
    }
}

/// Keeps the meters on the screen that matter here, or not any more.
fn keep_meters(is_kept: bool, host: &mut impl Host) {
    for meter in [MeterKind::Health, MeterKind::ActionPoints, MeterKind::EnemyHealth, MeterKind::Critical] {
        host.messages().push(HudOrder::KeepMeter { meter, is_kept }.into());
    }
}

fn message(menu: GameMenu, kind: MessageKind) -> Message {
    Message { menu: menu.name(), kind, payload: Payload::None }
}

impl<E: Host> Menu<E> for VatsMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match function {
            "SelectPart" => {
                if let [Value::Unsigned(part)] = arguments {
                    self.choose_part(*part as usize, reach);
                }
            }
            "QueueAction" => self.plan(reach),
            "StartPlayback" => self.accept(reach),
            "CycleTarget" => self.cycle_target(true, reach),
            "CycleBodyPart" => self.cycle_part(true, reach),
            "ExecuteCritical" => self.use_critical(reach),
            "CancelPlayback" if self.state == State::Showing => reach.engine.quit_playback(),
            "onCancel" => self.take_back(reach),
            CELEBRATED => self.set_celebrating(false, reach.engine),
            _ => {
                let request = self.bar.as_mut().and_then(|bar| bar.call(reach.movie, function, arguments));
                request.into_iter().for_each(|request| reach.engine.ask_bar(request));
            }
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => {
                let others = [GameMenu::Pause, GameMenu::Favorites, GameMenu::Pipboy];
                if others.iter().any(|menu| reach.is_open(menu.name())) || reach.engine.pipboy_is_busy() {
                    reach.engine.end_search();
                    return Reaction::Refused;
                }
                self.open(message.payload == Payload::Bool(true), reach);
            }
            // It closes by itself when everything is as it was.
            MessageKind::Hide if self.state != State::Over => {
                if !self.state.is_ending() {
                    let end = if self.state == State::Showing { State::Ending } else { State::Leaving };
                    self.go_to(end, reach);
                }
                return Reaction::Refused;
            }
            MessageKind::Hide => {
                reach.engine.end_search();
                reach.engine.order(Order::EndSighting);
                reach.engine.order(Order::LoadIfEmpty);
                self.close(reach);
            }
            MessageKind::ForceHide => {
                self.close(reach);
                return Reaction::PassOn;
            }
            MessageKind::Custom => {
                // The number of a button that was clicked in the bar above all menus.
                let Payload::Unsigned(button) = message.payload else { return Reaction::PassOn };
                if let Some(bar) = self.bar.take() {
                    reach.with_movie(self, |movie, answers| bar.click(movie, button as usize, answers));
                    self.bar = Some(bar);
                }
            }
            MessageKind::ShowAgain
            | MessageKind::Update
            | MessageKind::InventoryUpdate
            | MessageKind::InputDeviceChanged => return Reaction::PassOn,
        }
        Reaction::Handled
    }

    fn point(&mut self, input: Input, reach: &mut Reach<'_, E>) -> Reaction {
        const LEFT: u32 = 37;
        const UP: u32 = 38;
        const RIGHT: u32 = 39;
        const DOWN: u32 = 40;
        match input {
            Input::MouseMoved(place) => self.follow_mouse(place.map(|part| part as i32), reach),
            Input::Key { code, is_down: true } if self.state.is_choosing() => match code {
                LEFT | DOWN => self.cycle_part(false, reach),
                UP | RIGHT => self.cycle_part(true, reach),
                _ => {}
            },
            _ => {}
        }
        Reaction::Handled
    }

    fn wants(&self, action: &Action) -> bool {
        // The menu itself forbids to use things, but the key for that is also the one for "go".
        let is_allowed = !action.is_forbidden || *action.name == *"Activate";
        is_allowed && (action.is_new() || action.is_released())
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        let is_new = action.is_new();
        // Without a way of its own to the next state.
        if self.state.next().is_none() {
            match &*action.name {
                "Cancel" => self.cancel(action, reach),
                "Click" if action.is_released() && self.state.is_choosing() => self.click(reach),
                "NextTarget" | "PrevTarget" if is_new && self.target.is_some() => {
                    self.cycle_target(*action.name == *"NextTarget", reach);
                }
                "NextPart" | "PrevPart" if is_new => self.cycle_part(*action.name == *"NextPart", reach),
                "Pick" if is_new && self.state.is_choosing() => {
                    self.plan(reach);
                    self.go_to(State::Choosing, reach);
                }
                "Accept" | "Activate" if is_new => self.accept(reach),
                "ApplyCritical" if is_new => self.use_critical(reach),
                _ => {}
            }
        }
        if *action.name == *"ZoomIn" {
            self.zoom(action, reach);
        }
        // The game below does what its keys say as well, as far as the menu allows that.
        false
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        self.follow_player(reach);
        reach.engine.order(Order::Advance(seconds));
        self.go_on(seconds, reach);
        self.place_parts(reach);
        self.aim(reach.engine);
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        if self.is_open.load(Ordering::Relaxed) {
            self.set_covered(key::is_paused(reach), reach);
        }
        let is_on_top = display.is_shown && display.has_buttons;
        let request = self.bar.as_mut().and_then(|bar| bar.set_on_top(reach.movie, is_on_top));
        request.into_iter().for_each(|request| reach.engine.ask_bar(request));
    }
}
