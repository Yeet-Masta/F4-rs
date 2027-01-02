//! The view through a scope.
//!
//! [`ScopeMenu`] is the menu `ScopeMenu`, whose movie has the picture of the scope. The player raises the weapon while the
//! screen goes dark, sees through the scope when it is dark, and the other way around. So the menu opens first, hidden,
//! and a [`Request`] says when it begins.

use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

use f4_core::{name::Name, settings::settings};
use f4_forms::{Link, camera::Zoom, image::ImageModifier};
use f4_platform::input::{
    controls::Context,
    layers::{Actions, Features as InputFeatures, LayerId, Layers, Sender},
};
use f4_world::{Message, MessageKind, Payload};

use super::lock::BarHost;
use crate::{
    buttons::MenuBar,
    hud::{message::Order, modes::Mode},
    menu::{Action, Depth, Display, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::Value,
    names::{GameMenu, Named, named},
    objects::{
        Clip,
        color::{Colored, Tint},
    },
    stack::Surroundings,
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.ScopeMenuInstance";

settings! {
    /// How fast the screen goes dark and bright again, in seconds.
    pub struct Settings {
        /// Dark, without a weapon.
        darken: f32 = Game("fScopeEnteringFadeInSec", 0.25),
        /// Bright again, with the picture of the scope.
        show: f32 = Game("fScopeEnteringFadeOutSec", 0.75),
        /// Bright again, without it.
        leave: f32 = Game("fScopeExitingFadeOutSec", 0.25),
    }
}

named! {
    /// What others want from the menu.
    pub enum Request {
        /// The player begins to look through the scope. This goes with [`MessageKind::Show`], and then once more with
        /// [`MessageKind::Update`].
        Enter = "Enter",
        /// The player stops, with [`MessageKind::Update`].
        Leave = "Leave",
        /// V.A.T.S. shows a scope at once, with [`MessageKind::Show`].
        ShowAtOnce = "ShowAtOnce",
        /// V.A.T.S. is over, with [`MessageKind::Hide`].
        HideAtOnce = "HideAtOnce",
    }
}

impl Request {
    /// The message that brings it to the menu.
    pub fn message(self, kind: MessageKind) -> Message {
        Message { menu: GameMenu::Scope.name(), kind, payload: Payload::Named(self.name(), Box::default()) }
    }

    fn of(message: &Message) -> Option<Self> {
        match &message.payload {
            Payload::Named(name, _) => Self::find(*name),
            _ => None,
        }
    }
}

/// The screen goes dark, or bright again.
///
/// When that is done, or when another fade takes its place, the menu has to get [`faded`] with the number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    /// Whether it goes dark and stays so.
    pub darkens: bool,
    /// How long it takes.
    pub seconds: f32,
    /// Who asked for it.
    pub number: u32,
}

/// Says to the menu that a [`Fade`] is over.
pub fn faded(number: u32) -> Message {
    Message { menu: GameMenu::Scope.name(), kind: MessageKind::Custom, payload: Payload::Unsigned(number) }
}

/// Something that the menu does to the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// The screen goes dark or bright.
    Fade(Fade),
    /// The camera goes into the player's head.
    ToFirstPerson,
    /// The camera goes behind the player again.
    ToThirdPerson,
    /// The player's arms and weapon are drawn, or not.
    ShowPlayer(bool),
    /// The player looks through the scope now, or does not any more.
    LooksThrough(bool),
    /// Things far away are drawn with simpler meshes as always, or with the best ones, as one sees them from near.
    SimplifyFarThings(bool),
    /// The picture of the world changes as this says, from the beginning.
    BeginEffect(Link<ImageModifier>),
    /// It does not any more.
    EndEffect,
    /// The player draws or lets out their breath, unless they talk or a scene does not allow it.
    Breathe(Breath),
    /// The player stops to talk.
    StopTalking,
}

/// What one hears when the player holds the weapon still. It is a subtype of what people say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Breath {
    /// The player holds their breath.
    In,
    /// The player lets it go.
    Out,
}

/// The player's weapon, as far as this menu is concerned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weapon {
    /// What one sees through it.
    pub zoom: Option<Zoom>,
    /// How long it takes to raise it to the eye, in seconds, if it says so.
    pub raising: Option<f32>,
}

/// What the menu needs of the game.
pub trait Host: Surroundings + BarHost {
    /// The settings.
    fn scope(&self) -> &Settings;

    /// The player's weapon.
    fn weapon(&self) -> Option<Weapon>;

    /// Whether the camera is behind the player.
    fn is_third_person(&self) -> bool;

    /// Whether the player is dead.
    fn is_dead(&self) -> bool;

    /// Whether V.A.T.S. does anything at the moment.
    fn vats_is_busy(&self) -> bool;

    /// Whether the camera shows what was chosen in V.A.T.S.
    fn vats_has_camera(&self) -> bool;

    /// What the player may do.
    fn layers(&mut self) -> &mut Layers;

    /// Whether the player holds the weapon still.
    fn is_steady(&mut self) -> &mut bool;

    /// Takes the action points for holding the weapon still during this frame, and says how many are left.
    fn pay_for_steadiness(&mut self) -> f32;

    /// Does something.
    fn change(&mut self, change: Change);
}

/// Which sound one hears when somebody raises a weapon to the eye or lowers it: the name of a default object.
///
/// `has_keyword` says whether the weapon has the keyword that a default object names.
pub fn sight_sound(is_raised: bool, has_keyword: impl Fn(&str) -> bool) -> String {
    let kind = ["WeaponA", "WeaponB", "WeaponC", "WeaponD", "WeaponE", "WeaponF"]
        .into_iter()
        .find(|kind| has_keyword(&format!("IronSightsSound{kind}Keyword")))
        .unwrap_or("Default");
    format!("IronSightsSound{kind}{}", if is_raised { "In" } else { "Out" })
}

/// How far the player is on the way to the scope and back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// The screen goes dark.
    Raising,
    /// The screen gets bright with the picture of the scope.
    Showing,
    /// The player looks through the scope.
    Looking,
    /// The picture is gone, and the screen gets bright.
    Leaving,
    /// The menu is about to close.
    Left,
}

/// One time that the player raises the weapon and lowers it again.
#[derive(Clone, Copy, Debug)]
struct Visit {
    number: u32,
    stage: Stage,
    /// Whether a fade was given up for the next one. Its end, which still comes, says nothing then.
    gave_up_fade: bool,
}

/// The game's half of `ScopeMenu`.
#[derive(Debug, Default)]
pub struct ScopeMenu {
    bar: Option<MenuBar>,
    /// Keeps the player from what does not go with a scope.
    layer: Option<LayerId>,
    visit: Option<Visit>,
    /// How many visits there were, in all menus of this kind. So nobody takes the end of an old fade for that of a new
    /// one.
    visits: Arc<AtomicU32>,
    came_from_third_person: bool,
    has_effect: bool,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    const FUNCTIONS: [&str; 0] = [];
    let features = Features::SHOWN_UNDER_PAUSE | Features::HAS_BUTTONS;
    let name = GameMenu::Scope;
    let visits = Arc::new(AtomicU32::new(0));
    let open = move |_: &mut E| {
        Box::new(ScopeMenu { visits: Arc::clone(&visits), ..ScopeMenu::default() }) as Box<dyn Menu<E>>
    };
    let mut kind = MenuKind::new(name.text(), ROOT, Depth::Scope, features, FUNCTIONS, open);
    kind.behavior.keys = Some(Context::Scope);
    kind.behavior.surface = Surface::Model(name.name());
    kind.behavior.is_hidden = true;
    kind
}

impl ScopeMenu {
    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        /// What one cannot do meanwhile.
        const ACTIONS: Actions = Actions::POINT_OF_VIEW.union(Actions::PIPBOY);

        if let Some(bar) = Clip::at(reach.movie, &format!("{ROOT}.ButtonHintInstance")) {
            let colors = BarHost::colors(reach.engine);
            let mut bar = Colored::new(reach.movie, bar, &colors);
            bar.paint(reach.movie, Tint::Hud, 1.0, &colors);
            let name = GameMenu::Scope.name();
            self.bar = Some(reach.with_movie(self, |movie, answers| MenuBar::new(movie, bar, name, answers)));
        }
        let layers = reach.engine.layers();
        self.layer = layers.allocate("Scope Menu Input Layer");
        if let Some(layer) = self.layer {
            layers.set_actions(layer, ACTIONS, false, Sender::Menu);
            layers.set_features(layer, InputFeatures::FAVORITES, false, Sender::Menu);
        }
    }

    fn close<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        *reach.engine.is_steady() = false;
        self.end_effect(reach);
        if let Some(layer) = self.layer.take() {
            reach.engine.layers().release(layer);
        }
        if let Some(bar) = self.bar.take() {
            let request = bar.release(reach.movie);
            reach.engine.ask_bar(request);
        }
    }

    /// Tells the movie which picture it has to show.
    fn show<E: Host>(&mut self, request: Request, reach: &mut Reach<'_, E>) {
        self.came_from_third_person = reach.engine.is_third_person();
        let zoom = reach.engine.weapon().and_then(|weapon| weapon.zoom);
        let root = reach.movie.variable(ROOT).object().cloned();
        if let Some(root) = &root {
            reach.invoke(self, root, "SetOverlay", &[zoom.map_or(0, |zoom| zoom.overlay).into()]);
        }
        if request == Request::ShowAtOnce {
            reach.behavior.is_hidden = false;
            if !self.has_effect {
                self.begin_effect(zoom, reach);
            }
        }
        if let Some(root) = &root {
            // The Vita was the one gamepad for which the movie had other buttons.
            reach.invoke(self, root, "SetIsVita", &[false.into()]);
        }
    }

    fn begin_effect<E: Host>(&mut self, zoom: Option<Zoom>, reach: &mut Reach<'_, E>) {
        if let Some(image) = zoom.and_then(|zoom| zoom.image) {
            reach.engine.change(Change::BeginEffect(image));
            self.has_effect = true;
        }
    }

    fn end_effect<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if std::mem::take(&mut self.has_effect) {
            reach.engine.change(Change::EndEffect);
        }
    }

    /// The player raises the weapon.
    fn enter<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        /// The screen is dark so much before the weapon is at the eye, and takes at least as long.
        const BEFORE: f32 = 0.1;
        /// How long it takes to raise a weapon that does not say so.
        const USUAL: f32 = 0.25;

        let number = self.visits.fetch_add(1, Ordering::Relaxed) + 1;
        self.visit = Some(Visit { number, stage: Stage::Raising, gave_up_fade: false });
        let seconds = match reach.engine.weapon() {
            Some(weapon) => (weapon.raising.unwrap_or(USUAL) - BEFORE).max(BEFORE),
            None => reach.engine.scope().darken,
        };
        reach.engine.change(Change::Fade(Fade { darkens: true, seconds, number }));
        reach.engine.change(Change::SimplifyFarThings(false));
    }

    /// It is dark now, and the picture of the scope appears.
    fn look_through<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        reach.behavior.is_hidden = false;
        if self.came_from_third_person {
            reach.engine.change(Change::ToFirstPerson);
        }
        reach.engine.change(Change::ShowPlayer(false));
        let zoom = reach.engine.weapon().and_then(|weapon| weapon.zoom);
        if !self.has_effect {
            self.begin_effect(zoom, reach);
        }
        reach.engine.change(Change::LooksThrough(true));
    }

    /// The player lowers the weapon.
    fn leave<E: Host>(&mut self, mut visit: Visit, reach: &mut Reach<'_, E>) {
        let before = visit.stage;
        visit.stage = Stage::Leaving;
        visit.gave_up_fade |= !matches!(before, Stage::Looking | Stage::Leaving);
        self.visit = Some(visit);
        if before == Stage::Leaving {
            return;
        }
        // Who leaves twice has nothing to take away the second time.
        if before != Stage::Left {
            self.stop_looking(reach);
        }
        reach.engine.messages().push(Order::SetMode { mode: Mode::Scope, is_on: false }.message());
        let seconds = reach.engine.scope().leave;
        reach.engine.change(Change::Fade(Fade { darkens: false, seconds, number: visit.number }));
        reach.engine.change(Change::SimplifyFarThings(true));
    }

    fn stop_looking<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        reach.behavior.is_hidden = true;
        let engine = &mut *reach.engine;
        // V.A.T.S. moves the camera by itself, and so does death.
        if !engine.vats_has_camera() && !reach.open.contains(&GameMenu::Vats.name()) && !engine.is_dead() {
            engine.change(if self.came_from_third_person { Change::ToThirdPerson } else { Change::ShowPlayer(true) });
        }
        self.end_effect(reach);
        reach.engine.change(Change::LooksThrough(false));
    }

    /// A fade is over.
    fn go_on<E: Host>(&mut self, number: u32, reach: &mut Reach<'_, E>) {
        let Some(visit) = self.visit.as_mut().filter(|visit| visit.number == number) else { return };
        if std::mem::take(&mut visit.gave_up_fade) {
            return;
        }
        match visit.stage {
            Stage::Raising => {
                visit.stage = Stage::Showing;
                self.look_through(reach);
                let seconds = reach.engine.scope().show;
                reach.engine.change(Change::Fade(Fade { darkens: false, seconds, number }));
                reach.engine.messages().push(Order::SetMode { mode: Mode::Scope, is_on: true }.message());
            }
            Stage::Showing => visit.stage = Stage::Looking,
            Stage::Leaving => {
                visit.stage = Stage::Left;
                reach.engine.messages().push(hide());
            }
            Stage::Looking | Stage::Left => {}
        }
    }

    fn update_request<E: Host>(&mut self, request: Request, reach: &mut Reach<'_, E>) {
        match (request, self.visit) {
            (Request::Enter, _) if !reach.is_open(GameMenu::Vats.name()) => self.enter(reach),
            (Request::Leave, Some(visit)) => self.leave(visit, reach),
            (Request::Leave, None) if !reach.engine.vats_is_busy() => {
                reach.engine.messages().push(hide());
                self.end_effect(reach);
            }
            (Request::Enter | Request::Leave | Request::ShowAtOnce | Request::HideAtOnce, _) => {}
        }
    }
}

fn hide() -> Message {
    Message { menu: GameMenu::Scope.name(), kind: MessageKind::Hide, payload: Payload::None }
}

impl<E: Host> Menu<E> for ScopeMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        let request = self.bar.as_mut().and_then(|bar| bar.call(reach.movie, function, arguments));
        request.into_iter().for_each(|request| reach.engine.ask_bar(request));
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        let request = Request::of(message);
        match message.kind {
            MessageKind::Show => {
                self.open(reach);
                if let Some(request) = request {
                    self.show(request, reach);
                }
            }
            MessageKind::Update => {
                if let Some(request) = request {
                    self.update_request(request, reach);
                }
            }
            MessageKind::Hide => {
                let is_at_once = request == Some(Request::HideAtOnce);
                // It waits until the screen is bright again.
                if !is_at_once && self.visit.is_some_and(|visit| visit.stage != Stage::Left) {
                    return Reaction::Refused;
                }
                self.visit = None;
                self.close(reach);
                if is_at_once {
                    return Reaction::Handled;
                }
            }
            MessageKind::ForceHide => self.close(reach),
            MessageKind::Custom => match message.payload {
                Payload::Unsigned(number) => self.go_on(number, reach),
                _ => return Reaction::PassOn,
            },
            MessageKind::ShowAgain | MessageKind::InventoryUpdate | MessageKind::InputDeviceChanged => {}
        }
        Reaction::PassOn
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        let is_mine = action.name == Name::new("Steady");
        if is_mine {
            reach.engine.change(Change::StopTalking);
            let begins = action.is_new();
            let was_steady = std::mem::replace(reach.engine.is_steady(), begins);
            if begins {
                reach.engine.change(Change::Breathe(Breath::In));
            } else if was_steady {
                reach.engine.change(Change::Breathe(Breath::Out));
            }
        }
        is_mine
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        if *reach.engine.is_steady() && reach.engine.pay_for_steadiness() <= 0.0 {
            reach.engine.change(Change::Breathe(Breath::Out));
            *reach.engine.is_steady() = false;
        }
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        let is_on_top = display.is_shown && display.has_buttons;
        let request = self.bar.as_mut().and_then(|bar| bar.set_on_top(reach.movie, is_on_top));
        request.into_iter().for_each(|request| reach.engine.ask_bar(request));
    }
}
