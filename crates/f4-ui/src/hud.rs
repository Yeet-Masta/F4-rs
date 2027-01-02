//! What is shown while one plays.
//!
//! The HUD is a menu with a movie of some thirty parts, its [`Widget`]s. Each has its place in the movie, a [`Place`], and
//! a [`Panel`] that fades in and out. [`Hud`] tells them what the player does (the [modes]), hands them what the rest of
//! the game has to say (an [`Order`]), and lets them go on in every frame. What they show they learn from
//! [values] that others keep.
//!
//! [modes]: modes
//! [values]: values

pub mod ammo;
pub mod colors;
pub mod compass;
pub mod crosshair;
pub mod effects;
pub mod facts;
pub mod healing;
pub mod indicators;
pub mod markers;
pub mod message;
pub mod messages;
pub mod meter;
pub mod meters;
pub mod modes;
pub mod notifications;
pub mod panel;
pub mod power_armor;
pub mod quick_container;
pub mod radiation;
pub mod rollover;
pub mod subtitles;
pub mod values;
pub mod widgets;

use std::{fmt, mem, sync::Arc};

use f4_core::name::Name;
use f4_world::{Message, MessageKind, Payload};

use self::{
    compass::Compass,
    message::Order,
    modes::{Mode, Part, shows_cockpit},
    panel::{Fading, Moment, Panel},
    power_armor::Cockpit,
    values::{Fact, Knows, Watch},
};
use crate::{
    buttons,
    menu::{Depth, Features, Menu, MenuKind, Menus, Reach, Reaction, Surface},
    movie::{Calls, Movie, Value},
    names::{GameMenu, Named, Word, named},
    objects::{
        Clip,
        color::{Colored, GameColors},
    },
    stack::Surroundings,
};

/// What the HUD is in its movie.
pub(crate) const ROOT: &str = "root1";

/// The functions of `BGSCodeObj` that the movie can call.
const FUNCTIONS: [&str; 2] = [BUTTON, SOUND];
/// Which button an action is on. Its argument is the name of the action.
const BUTTON: &str = "GetButtonFromUserEvent";
/// Plays the sound that its argument names.
const SOUND: &str = "PlaySound";
/// As the original rounds it.
const DEGREES_IN_RADIAN: f32 = 57.295_776;

named! {
    /// Where the parts of the HUD are in its movie, from the root.
    ///
    /// A movie of a mod that takes the place of the game's has to have the same. A part that it does not have is not
    /// shown. The order is that in which parts get orders and go on.
    pub enum Place {
        /// The Vault Boy beside news of quests.
        QuestVaultBoy = "HUDNotificationsGroup_mc.QuestVaultBoy_mc",
        /// Objectives.
        ObjectiveUpdates = "HUDNotificationsGroup_mc.ObjectiveUpdates_mc",
        /// Quests.
        QuestUpdates = "HUDNotificationsGroup_mc.QuestUpdates_mc",
        /// Help.
        TutorialText = "HUDNotificationsGroup_mc.TutorialText_mc",
        /// Experience.
        ExperienceMeter = "HUDNotificationsGroup_mc.XPMeter_mc",
        /// Messages in the corner.
        Messages = "HUDNotificationsGroup_mc.Messages_mc",
        /// The health of an enemy.
        EnemyHealthMeter = "TopCenterGroup_mc.EnemyHealthMeter_mc",
        /// How hidden the player is.
        StealthMeter = "TopCenterGroup_mc.StealthMeter_mc",
        /// The Vault Boy that shows hurt limbs.
        VaultBoyCondition = "TopRightGroup_mc.VaultBoyCondition_mc",
        /// Where grenades and mines are.
        Explosives = "CenterGroup_mc.ExplosiveIndicatorBase_mc",
        /// Where hits come from.
        DirectionalHits = "CenterGroup_mc.DirectionalHitIndicatorBase_mc",
        /// The crosshair.
        Crosshair = "CenterGroup_mc.HUDCrosshair_mc",
        /// What one looks at.
        Rollover = "CenterGroup_mc.RolloverWidget_mc",
        /// That the player hit somebody.
        HitIndicator = "CenterGroup_mc.HitIndicator_mc",
        /// What is in the container that one looks at.
        QuickContainer = "CenterGroup_mc.QuickContainerWidget_mc",
        /// Radiation.
        RadiationMeter = "LeftMeters_mc.RadsMeter_mc",
        /// The name of the place.
        LocationText = "LeftMeters_mc.LocationText_mc.RegionText",
        /// Health.
        HealthMeter = "LeftMeters_mc.HPMeter_mc",
        /// The compass.
        Compass = "BottomCenterGroup_mc.CompassWidget_mc",
        /// Subtitles.
        Subtitles = "BottomCenterGroup_mc.SubtitleText_mc",
        /// The Vault Boy that shows a perk.
        PerkVaultBoy = "BottomCenterGroup_mc.PerkVaultBoy_mc",
        /// How near the next critical hit is.
        CriticalMeter = "BottomCenterGroup_mc.CritMeter_mc",
        /// Whether the light is on.
        Flashlight = "RightMeters_mc.FlashLightWidget_mc",
        /// Action points.
        ActionPointsMeter = "RightMeters_mc.ActionPointMeter_mc",
        /// Effects that work on the player.
        ActiveEffects = "RightMeters_mc.HUDActiveEffectsWidget_mc",
        /// Ammunition.
        Ammunition = "RightMeters_mc.AmmoCount_mc",
        /// Grenades and mines that are left.
        ExplosiveAmmunition = "RightMeters_mc.ExplosiveAmmoCount_mc",
        /// That the battery of power armor is empty.
        BatteryWarning = "RightMeters_mc.PowerArmorLowBatteryWarning_mc",
        /// That the player is tired.
        FatigueWarning = "RightMeters_mc.FatigueWarning_mc",
        /// Markers of quests that float in the world.
        FloatingQuestMarkers = "FloatingQuestMarkerBase",
    }
}

impl Place {
    /// The name by which the HUD knows a function that a part gives to the movie.
    pub fn function(self, name: &str) -> String {
        format!("{}:{name}", self.text())
    }
}

/// The settings of the HUD.
#[derive(Clone, Debug)]
pub struct Settings {
    /// How parts come and go.
    pub fading: Fading,
    /// When one reads the name of a place.
    pub naming: widgets::Naming,
    /// How long the Vault Boy stays.
    pub recovering: widgets::Recovering,
    /// Arrows for explosives and hits.
    pub pointing: widgets::Pointing,
    /// `sPANoPowerExitPrompt`: what one reads in power armor without a battery.
    pub no_power: Arc<str>,
}

/// What the HUD asks about the player when it opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Player {
    /// Whether they can walk. Later changes come as [orders](message::for_change).
    pub can_move: bool,
    /// Whether they are in power armor.
    pub wears_power_armor: bool,
    /// Whether they are inside of somebody's memories.
    pub is_inside_memory: bool,
    /// What a script said last with `Game.SetCharGenHUDMode`.
    pub beginning: u32,
}

/// What the HUD needs of the game, besides the values that its parts show.
///
/// Its colors are those of [`Palette::colors`](colors::Palette::colors).
pub trait Host: Surroundings + buttons::Host + power_armor::Host {
    /// What time it is, and whether the player is dead.
    fn moment(&self) -> Moment;

    /// The settings.
    fn settings(&self) -> &Settings;

    /// How the player is.
    fn player(&self) -> Player;

    /// What the player does, of which the last one counts. Only the HUD changes this.
    ///
    /// Whoever finds out what the player looks at has to look again at each news here.
    fn modes(&mut self) -> &mut Fact<Vec<Mode>>;

    /// Whether the player sees the cockpit of power armor: they wear it, and no mode hides it.
    fn sees_cockpit(&mut self) -> bool {
        self.wears_power_armor() && self.modes().get().is_some_and(|modes| shows_cockpit(modes))
    }

    /// A text with the picture of the button for an action, as the movie shows it: see
    /// [`Input::label`](f4_platform::input::Input::label).
    fn button_text(&self, action: Name) -> String;

    /// The companion whom the player tells what to do is left alone, as the HUD closes.
    fn stop_commanding(&mut self);

    /// The HUD has opened. What had put something into the one before does it again, such as sitting and flying.
    fn hud_opened(&mut self);
}

/// A part of the HUD.
pub trait Widget<E> {
    /// What it has in common with the others.
    fn panel(&mut self) -> &mut Panel;

    /// Takes over new colors of the game.
    fn recolor(&mut self, movie: &mut dyn Movie, colors: &GameColors) {
        let panel = self.panel();
        panel.colored.recolor(movie, colors);
        panel.paint(movie, colors);
    }

    /// The player does something else, of which the last mode counts.
    fn set_modes(&mut self, modes: &[Mode], scene: &mut Scene<'_, '_, E>) {
        self.panel().set_modes(scene.reach.movie, modes, &scene.now);
    }

    /// Shows what is new, and [fades](Panel::update).
    fn update(&mut self, scene: &mut Scene<'_, '_, E>) {
        self.panel().update(scene.reach.movie, &scene.now);
    }

    /// Takes an order, and says whether it was for this part alone.
    fn take(&mut self, _order: &Order, _scene: &mut Scene<'_, '_, E>) -> bool {
        false
    }

    /// Takes the call of a function that it gave to the movie by the name of [`Place::function`].
    fn call(&mut self, _function: &str, _arguments: &[Value], _scene: &mut Scene<'_, '_, E>) {}
}

/// Makes a part from what it is in the movie.
pub type Make<E> = fn(&mut Scene<'_, '_, E>, Clip) -> Box<dyn Widget<E>>;

/// What a part of the HUD can use while it works.
pub struct Scene<'a, 'r, E> {
    /// Its movie, the game, and so on.
    pub reach: &'a mut Reach<'r, E>,
    /// The menu that it belongs to, which answers the movie.
    menu: &'a mut dyn Menu<E>,
    /// What time it is.
    pub now: Moment,
    /// The colors of the game.
    pub colors: GameColors,
}

impl<'a, 'r, E: Host> Scene<'a, 'r, E> {
    /// For the parts of a menu.
    pub fn new(reach: &'a mut Reach<'r, E>, menu: &'a mut dyn Menu<E>) -> Self {
        let (now, colors) = (reach.engine.moment(), *buttons::Host::colors(reach.engine));
        Self { reach, menu, now, colors }
    }

    /// Runs something in the movie. What the movie calls meanwhile is answered.
    pub fn with_movie<R>(&mut self, work: impl FnOnce(&mut dyn Movie, &mut dyn Calls) -> R) -> R {
        self.reach.with_movie(self.menu, |movie, answers| work(movie, answers))
    }

    /// What was told about a value since this was last asked. See [`Watch::news`].
    pub fn news<T: Clone>(&self, watch: &mut Watch<T>) -> Option<Option<T>>
    where
        E: Knows<T>,
    {
        watch.news(self.reach.engine.fact()).map(Option::<&T>::cloned)
    }

    /// The settings.
    pub fn settings(&self) -> &Settings {
        Host::settings(&*self.reach.engine)
    }

    /// A part in the movie that is shown in the modes of `part`.
    pub fn panel(&mut self, clip: Clip, part: Part) -> Panel {
        let colored = Colored::new(self.reach.movie, clip, &self.colors);
        Panel::new(colored, part.shown(), &self.settings().fading)
    }

    /// Plays a sound, if there is one.
    pub fn play(&mut self, sound: Option<Name>) {
        if let Some(sound) = sound {
            buttons::Host::play_sound(self.reach.engine, sound);
        }
    }
}

/// How far the HUD has opened and closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    New,
    Open,
    Closed,
}

/// The game's half of the HUD.
pub struct Hud<E> {
    /// What to make, in the order of [`Place::ALL`].
    makers: Vec<(Place, Make<E>)>,
    /// The parts that the movie has. While they work, this is empty.
    widgets: Vec<(Place, Box<dyn Widget<E>>)>,
    /// Functions of parts that the movie called while the parts were working, with their arguments.
    late: Vec<(String, Vec<Value>)>,
    cockpit: Cockpit,
    modes: Vec<Mode>,
    colors: GameColors,
    state: State,
}

impl<E> fmt::Debug for Hud<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hud").field("state", &self.state).field("modes", &self.modes).finish_non_exhaustive()
    }
}

/// All parts of the HUD that are here, in no order.
///
/// Those for [`Place::Rollover`] and [`Place::QuickContainer`] are not made yet.
pub fn parts<E: facts::Host>() -> Vec<(Place, Make<E>)> {
    let mut parts: Vec<(Place, Make<E>)> = Vec::new();
    parts.extend(widgets::parts());
    parts.extend(meters::parts());
    parts.extend(radiation::parts());
    parts.extend(ammo::parts());
    parts.extend(effects::parts());
    parts.extend(notifications::parts());
    parts.extend(compass::parts());
    parts.extend(crosshair::parts());
    parts
}

/// Adds the HUD with all its parts, and the compass in the cockpit of power armor.
pub fn add_to<E: facts::Host + 'static>(menus: &mut Menus<E>) {
    menus.add(GameMenu::Hud.name(), kind(parts()));
    let compass: Make<E> = |scene, clip| Box::new(Compass::in_cockpit(scene, clip));
    menus.add(GameMenu::PowerArmorHud.name(), power_armor::kind(compass));
}

/// The menu `HUDMenu`, with these parts.
pub fn kind<E: Host + 'static>(widgets: impl IntoIterator<Item = (Place, Make<E>)>) -> MenuKind<E> {
    let widgets: Vec<_> = widgets.into_iter().collect();
    let features = Features::ALLOWS_SAVING | Features::LEAVES_CURSOR;
    let open = move |_: &mut E| Box::new(Hud::new(widgets.iter().copied())) as Box<dyn Menu<E>>;
    let mut kind = MenuKind::new(GameMenu::Hud.text(), ROOT, Depth::Hud, features, FUNCTIONS, open);
    kind.behavior.surface = Surface::Model(Word::HudScreenModel.name());
    kind
}

impl<E: Host> Hud<E> {
    /// A HUD with these parts, which are made when it opens.
    pub fn new(widgets: impl IntoIterator<Item = (Place, Make<E>)>) -> Self {
        let mut makers: Vec<_> = widgets.into_iter().collect();
        makers.sort_by_key(|(place, _)| Place::ALL.iter().position(|other| other == place));
        Self {
            makers,
            widgets: Vec::new(),
            late: Vec::new(),
            cockpit: Cockpit::default(),
            modes: Vec::new(),
            colors: GameColors::default(),
            state: State::New,
        }
    }

    fn open(&mut self, reach: &mut Reach<'_, E>) {
        let makers = mem::take(&mut self.makers);
        for (place, make) in &makers {
            if let Some(clip) = Clip::at(reach.movie, &format!("{ROOT}.{}", place.text())) {
                let widget = make(&mut Scene::new(reach, self), clip);
                self.widgets.push((*place, widget));
            }
        }
        self.makers = makers;

        self.recolor(reach);
        let player = reach.engine.player();
        self.modes.clear();
        self.modes.extend((!player.can_move).then_some(Mode::MovementDisabled));
        self.modes.extend(player.wears_power_armor.then_some(Mode::PowerArmor));
        self.modes.extend(reach.is_open(GameMenu::Loading.name()).then_some(Mode::Loading));
        self.modes.extend(player.is_inside_memory.then_some(Mode::InsideMemory));
        self.modes.extend(Some(Mode::of_beginning(player.beginning)).filter(|mode| *mode != Mode::Invalid));
        self.tell_modes(reach);
        reach.engine.hud_opened();
    }

    /// Lets the parts work, until one of them says that this is enough.
    fn each(
        &mut self,
        reach: &mut Reach<'_, E>,
        mut work: impl FnMut(Place, &mut dyn Widget<E>, &mut Scene<'_, '_, E>) -> bool,
    ) {
        let mut widgets = mem::take(&mut self.widgets);
        let mut scene = Scene::new(reach, self);
        for (place, widget) in &mut widgets {
            if work(*place, &mut **widget, &mut scene) {
                break;
            }
        }
        self.widgets = widgets;
        for (function, arguments) in mem::take(&mut self.late) {
            self.call_widget(&function, &arguments, reach);
        }
    }

    fn call_widget(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) {
        let Some((place, name)) = function.split_once(':') else { return };
        self.each(reach, |other, widget, scene| {
            let is_meant = other.text() == place;
            if is_meant {
                widget.call(name, arguments, scene);
            }
            is_meant
        });
    }

    fn recolor(&mut self, reach: &mut Reach<'_, E>) {
        self.colors = *buttons::Host::colors(reach.engine);
        self.each(reach, |_, widget, scene| {
            widget.recolor(scene.reach.movie, &scene.colors);
            false
        });
    }

    /// Takes a mode away, and puts it on top if the player does this now.
    fn set_mode(&mut self, mode: Mode, is_on: bool, reach: &mut Reach<'_, E>) {
        let before = self.modes.len();
        self.modes.retain(|other| *other != mode);
        if is_on {
            self.modes.push(mode);
        }
        if is_on || self.modes.len() != before {
            self.tell_modes(reach);
        }
    }

    fn tell_modes(&mut self, reach: &mut Reach<'_, E>) {
        let modes = self.modes.clone();
        self.each(reach, |_, widget, scene| {
            widget.set_modes(&modes, scene);
            false
        });
        reach.engine.modes().tell(modes);
    }

    fn take(&mut self, order: &Order, reach: &mut Reach<'_, E>) {
        if let Order::SetMode { mode, is_on } = *order {
            if let Some(mode) = Mode::find(mode) {
                self.set_mode(mode, is_on, reach);
            }
        } else {
            self.each(reach, |_, widget, scene| widget.take(order, scene));
        }
    }
}

impl<E: Host> Menu<E> for Hud<E> {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            (BUTTON, [action]) => return Value::Text(reach.engine.button_text(Name::new(&action.text())).into()),
            (SOUND, [Value::Text(sound)]) => buttons::Host::play_sound(reach.engine, Name::new(sound)),
            (BUTTON | SOUND, _) => {}
            _ if self.widgets.is_empty() => self.late.push((function.to_owned(), arguments.to_vec())),
            _ => self.call_widget(function, arguments, reach),
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, self.state) {
            (MessageKind::Show | MessageKind::ShowAgain, State::New) => {
                self.state = State::Open;
                self.open(reach);
                Reaction::Handled
            }
            (MessageKind::Show | MessageKind::ShowAgain, State::Open) => Reaction::Refused,
            (MessageKind::Show | MessageKind::ShowAgain, State::Closed) => {
                // This one goes, and a new one opens in its place.
                let again = Message { menu: GameMenu::Hud.name(), kind: MessageKind::Show, payload: Payload::None };
                reach.engine.messages().push(again);
                Reaction::Refused
            }
            (MessageKind::Hide, _) => {
                reach.engine.stop_commanding();
                self.state = State::Closed;
                Reaction::Handled
            }
            (MessageKind::Update, _) => {
                if let Payload::Hud(order) = &message.payload {
                    self.take(order, reach);
                }
                Reaction::PassOn
            }
            (
                MessageKind::ForceHide
                | MessageKind::InventoryUpdate
                | MessageKind::InputDeviceChanged
                | MessageKind::Custom,
                _,
            ) => Reaction::PassOn,
        }
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        if *buttons::Host::colors(reach.engine) != self.colors {
            self.recolor(reach);
        }
        let now = reach.engine.moment().milliseconds;
        self.cockpit.update(&self.modes, now, reach.engine);
        self.each(reach, |_, widget, scene| {
            widget.update(scene);
            false
        });
    }
}
