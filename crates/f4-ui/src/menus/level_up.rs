//! The chart of all perks, where the player takes the next one.
//!
//! [`LevelUpMenu`] is the game's half of `LevelUpMenu`, and [`Invitation`] opens it. Which perks there are and what they
//! need comes from whoever implements [`Host`].

mod host;
mod invitation;

use f4_core::name::Name;
use f4_forms::FormId;
use f4_platform::input::controls::Context;
use f4_world::{Message, MessageKind, Payload};

pub use self::{
    host::{Change, Choice, Host, Level, PICTURES, Picture, Stick, Zooming},
    invitation::{Invitation, PROMPT, Situation, is_prompted, perks_changed},
};
use super::lock::Bar;
use crate::{
    hud::{message::set_mode, modes::Mode},
    menu::{Action, Depth, Display, Features, Menu, MenuKind, Reach, Reaction},
    movie::{Object, Value},
    names::{GameMenu, Named, Word},
    objects::{
        Clip,
        color::{Colored, Tint},
    },
};

/// The path to what the menu is in the movie.
const ROOT: &str = "root1.Menu_mc";

/// What keys mean while the menu is open.
const KEYS: [Context; 4] = [Context::Menu, Context::Sticks, Context::LevelUp, Context::LevelUpPerks];

/// The functions that the movie calls.
const FUNCTIONS: [&str; 10] = [
    "RegisterPerkGridComponents",
    "PlaySound",
    "PlayZoomSound",
    "PlayPerkSound",
    "StopPerkSound",
    "GetPerkInfoByRank",
    "GetXPInfo",
    "SelectPerk",
    "onGridAddedToStage",
    "CloseMenu",
];

/// Something that the player did since the last frame.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Move {
    /// Goes through the chart.
    Go([f32; 2]),
    /// Makes the chart larger, or smaller below 0.
    Zoom(f32),
}

/// The game's half of `LevelUpMenu`. A message with [`Payload::Bool`] says whether it is opened from the Pip-Boy.
#[derive(Debug, Default)]
pub struct LevelUpMenu {
    /// The menu in the movie.
    root: Option<Object>,
    /// The chart in the movie, once the movie has one.
    grid: Option<Object>,
    bar: Bar,
    /// What has the color of the HUD.
    colored: Vec<Colored>,
    has_asked_for_pictures: bool,
    /// Whether the movie has its pictures. Nothing that the player does counts before.
    is_ready: bool,
    is_from_pipboy: bool,
    has_taken_perk: bool,
    /// The key for zooming that is down.
    zoom_key: Option<Name>,
    moves: Vec<Move>,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    let features = Features::PAUSES
        | Features::BLOCKS_PAUSE_MENU
        | Features::CURSOR_WITHOUT_GAMEPAD
        | Features::DRAWS_CURSOR
        | Features::HAS_BUTTONS;
    let open = |_: &mut E| Box::new(LevelUpMenu::default()) as Box<dyn Menu<E>>;
    // It is above the Pip-Boy, from which it can be opened.
    MenuKind::new(GameMenu::LevelUp.text(), ROOT, Depth::Terminal, features, FUNCTIONS, open)
}

fn hide(menu: GameMenu) -> Message {
    Message { menu: menu.name(), kind: MessageKind::Hide, payload: Payload::None }
}

fn hud_mode(is_on: bool) -> Message {
    let payload = Payload::Hud(set_mode(Mode::Special, is_on));
    Message { menu: GameMenu::Hud.name(), kind: MessageKind::Update, payload }
}

/// Opening and closing.
impl LevelUpMenu {
    fn open<E: Host>(&mut self, message: &Message, reach: &mut Reach<'_, E>) {
        if self.colored.is_empty() {
            self.find_parts(reach);
        }
        for context in KEYS {
            reach.engine.add_keys(context);
        }
        reach.engine.messages().push(hud_mode(true));
        if let Payload::Bool(is_from_pipboy) = message.payload {
            self.is_from_pipboy = is_from_pipboy;
        }
        if self.is_from_pipboy {
            reach.behavior.features.insert(Features::STAYS);
        } else {
            reach.engine.change(Change::KeepPicture);
        }
        reach.engine.play("UIPerkMenuEnter");
    }

    fn find_parts<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        /// What is colored besides the bar.
        const PARTS: [&str; 3] = ["PerkInfo_mc", "GridView_mc.SelectionRect_mc", "XPMeterHolder_mc"];

        self.find_root(reach);
        let Some(root) = self.root.clone() else { return };
        self.bar = Bar::open(GameMenu::LevelUp.text(), &root, self, reach);
        let colors = reach.engine.colors();
        let menu = Clip::new(reach.movie, root.clone());
        for path in PARTS {
            if let Some(part) = menu.part(reach.movie, path) {
                let mut part = Colored::new(reach.movie, part, &colors);
                part.paint(reach.movie, Tint::Hud, 1.0, &colors);
                self.colored.push(part);
            }
        }
    }

    /// The movie can already have its chart before the menu is shown.
    fn find_root<E>(&mut self, reach: &mut Reach<'_, E>) {
        if self.root.is_none() {
            self.root = reach.movie.variable(ROOT).object().cloned();
        }
    }

    fn close<E: Host>(&mut self, message: &Message, reach: &mut Reach<'_, E>) {
        let engine = &mut *reach.engine;
        engine.messages().push(hide(GameMenu::Vignette));
        engine.change(Change::StopPerk);
        for context in KEYS {
            engine.remove_keys(context);
        }
        engine.messages().push(hud_mode(false));
        engine.change(Change::RaisePipboy);
        // Only if all menus close, it is silent here and nothing is kept for the next time.
        let is_over = match &message.payload {
            Payload::None => false,
            Payload::Bool(is_over) => *is_over,
            payload => !matches!(payload, Payload::Text(text) if **text == *Word::ClosingAllMenus.text()),
        };
        if is_over {
            reach.behavior.features.remove(Features::STAYS);
        } else {
            engine.play("UIPerkMenuExit");
        }
        if std::mem::take(&mut self.has_taken_perk) && engine.saves_by_itself() {
            engine.change(Change::Save { is_after_pipboy: self.is_from_pipboy });
        }
        if !reach.behavior.features.contains(Features::STAYS) {
            self.bar.close(reach);
        }
    }
}

/// What the movie shows and wants.
impl LevelUpMenu {
    /// Calls a function of the menu in the movie.
    fn tell<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(root) = self.root.clone() {
            reach.invoke(self, &root, function, arguments);
        }
    }

    /// Calls a function of the chart in the movie.
    fn tell_grid<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(grid) = self.grid.clone() {
            reach.invoke(self, &grid, function, arguments);
        }
    }

    fn show_points<E: Host>(&self, reach: &mut Reach<'_, E>) {
        if let Some(root) = &self.root {
            let points = u32::from(reach.engine.perk_points());
            reach.movie.set_member(root, "perkCount", points.into());
        }
    }

    /// Fills the chart.
    fn show_chart<E: Host>(&self, reach: &mut Reach<'_, E>) {
        let Some(grid) = &self.grid else { return };
        let Value::Object(rows) = reach.movie.member(grid, "gridEntries") else { return };
        for choice in reach.engine.chart() {
            let Value::Object(item) = reach.movie.create_object(None) else { return };
            for (name, value) in choice.members() {
                reach.movie.set_member(&item, name, value);
            }
            let place = choice.row.to_string();
            let row = match reach.movie.member(&rows, &place) {
                Value::Object(row) => row,
                _ => {
                    let Value::Object(row) = reach.movie.create_array(&[]) else { return };
                    reach.movie.set_member(&rows, &place, row.clone().into());
                    row
                }
            };
            reach.movie.set_member(&row, &choice.column.to_string(), item.into());
        }
        self.show_points(reach);
        if let Some(root) = &self.root {
            let is_10_high = has_ratio_16_to_10(reach.engine.screen());
            reach.movie.set_member(root, "ratio16x10", is_10_high.into());
        }
    }

    fn take<E: Host>(&mut self, perk: FormId, ranks: u32, reach: &mut Reach<'_, E>) {
        reach.engine.change(Change::Take { perk, ranks });
        self.show_points(reach);
        let sound = if ranks == 0 { "UIPerkMenuChoosePerkFirstRank" } else { "UIPerkMenuChoosePerk" };
        reach.engine.play(sound);
        self.has_taken_perk = true;
    }

    /// Takes a key for zooming. The one that went down first counts until it is up.
    fn press_zoom(&mut self, action: &Action) {
        let is_first = self.zoom_key.is_none_or(|key| key == action.name);
        if action.value == 0.0 {
            if action.held >= 0.0 && is_first {
                self.moves.push(Move::Zoom(0.0));
                self.zoom_key = None;
            }
        } else if action.held >= 0.0 && is_first {
            self.moves.push(Move::Zoom(if *action.name == *ZOOM_OUT { -1.0 } else { 1.0 }));
            if action.held == 0.0 {
                self.zoom_key = Some(action.name);
            }
        }
    }

    fn carry_out<E: Host>(&mut self, movement: Move, seconds: f32, reach: &mut Reach<'_, E>) {
        match movement {
            Move::Go(stick) => self.tell_grid(reach, "onLeftStickInput", &stick.map(Value::from)),
            Move::Zoom(by) => {
                let Zooming { speed, wheel } = reach.engine.zooming();
                let scale = if reach.engine.uses_gamepad() { 1.0 } else { wheel };
                self.tell_grid(reach, "ZoomGrid", &[(scale * by * speed * seconds).into()]);
            }
        }
    }
}

const ZOOM_IN: &str = "ZoomIn";
const ZOOM_OUT: &str = "ZoomOut";

/// Whether a screen is 16 wide for 10 in height. The movie moves some things then.
fn has_ratio_16_to_10([width, height]: [u32; 2]) -> bool {
    const TOLERANCE: f32 = 0.0001;
    (1.6 - width as f32 / height as f32).abs() <= TOLERANCE
}

impl Choice {
    /// How the movie wants it.
    fn members(&self) -> impl Iterator<Item = (&'static str, Value)> {
        /// The highest that training brings an attribute to.
        const MOST: i32 = 10;

        let [rank, ranks] = [self.rank, self.ranks].map(|number| Value::Integer(number.cast_signed()));
        let (shown_rank, shown_ranks, is_owned) = match self.row {
            0 => (self.attribute.cast_signed().into(), MOST.into(), true),
            _ => (rank.clone(), ranks.clone(), self.rank != 0),
        };
        let description = (!self.description.is_empty()).then(|| ("description", self.description.clone().into()));
        let others = [
            ("clipName", self.perk.0.into()),
            ("level", self.level.into()),
            ("hasRequirements", self.has_requirements.into()),
            ("available", self.is_available.into()),
            ("text", self.name.clone().into()),
            ("rank", rank),
            ("maxRank", ranks),
            ("displayRank", shown_rank),
            ("displayMaxRank", shown_ranks),
            ("owned", is_owned.into()),
        ];
        others.into_iter().chain(description)
    }
}

impl<E: Host> Menu<E> for LevelUpMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            ("RegisterPerkGridComponents", [grid, ..]) => {
                self.find_root(reach);
                self.grid = grid.object().cloned();
                self.show_chart(reach);
            }
            ("PlaySound", [Value::Text(sound)]) => reach.engine.play(sound),
            ("PlayZoomSound", _) => reach.engine.play("UIPipBoyMapZoom"),
            ("PlayPerkSound", [perk]) => reach.engine.change(Change::PlayPerk(FormId(perk.unsigned()))),
            ("StopPerkSound", _) => reach.engine.change(Change::StopPerk),
            ("GetPerkInfoByRank", [perk, ranks]) => {
                let description = reach.engine.describe(FormId(perk.unsigned()), ranks.unsigned());
                return description.filter(|text| !text.is_empty()).map_or(Value::Undefined, Value::from);
            }
            ("GetXPInfo", [Value::Object(info)]) => {
                let level = reach.engine.level();
                reach.movie.set_member(info, "level", level.number.into());
                reach.movie.set_member(info, "currXP", level.experience.into());
                reach.movie.set_member(info, "maxXP", level.needed.into());
            }
            ("SelectPerk", [perk, ranks]) => self.take(FormId(perk.unsigned()), ranks.unsigned(), reach),
            ("onGridAddedToStage", _) => reach.cursor.center(),
            ("CloseMenu", _) => {
                reach.engine.messages().push(hide(GameMenu::LevelUp));
                reach.engine.play("UIMenuCancel");
            }
            _ => self.bar.call(function, arguments, reach),
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, &message.payload) {
            (MessageKind::Update, Payload::Text(text)) if **text == *Word::RefreshMenu.text() => {
                self.tell(reach, "InvalidateGrid", &[]);
            }
            (MessageKind::Show, _) => self.open(message, reach),
            (MessageKind::Hide, _) => self.close(message, reach),
            (MessageKind::Custom, Payload::Unsigned(button)) => {
                Bar::click(*button, self, |menu| &mut menu.bar, reach);
                return Reaction::Handled;
            }
            _ => {}
        }
        Reaction::PassOn
    }

    fn wants(&self, action: &Action) -> bool {
        let is_zoom = [ZOOM_IN, ZOOM_OUT].iter().any(|key| *action.name == **key);
        self.is_ready && !action.is_forbidden && (is_zoom || action.is_new() || action.is_released())
    }

    fn act(&mut self, action: &Action, _: &mut Reach<'_, E>) -> bool {
        let is_zoom = [ZOOM_IN, ZOOM_OUT].iter().any(|key| *action.name == **key);
        if is_zoom {
            self.press_zoom(action);
        }
        is_zoom
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        let mut moves = std::mem::take(&mut self.moves);
        moves.extend(reach.engine.take_sticks().into_iter().map(|stick| match stick {
            Stick::Left(by) => Move::Go(by),
            Stick::Right([_, up]) => Move::Zoom(up),
        }));
        if self.is_ready {
            for movement in moves {
                self.carry_out(movement, seconds, reach);
            }
        } else if self.grid.is_some() {
            if !std::mem::replace(&mut self.has_asked_for_pictures, true) {
                reach.engine.change(Change::LoadPictures);
            }
            if reach.engine.has_pictures() {
                self.tell_grid(reach, "onTexturesRegistered", &[]);
                self.is_ready = true;
            }
        }
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        self.bar.set_on_top(display.is_shown && display.has_buttons, reach);
    }
}

#[cfg(test)]
pub(super) mod testing;
#[cfg(test)]
mod tests;
