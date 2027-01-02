//! Building a settlement.
//!
//! [`WorkshopMenu`] is the game's half of `WorkshopMenu`: it goes through the tree of what can be built, shows what each
//! thing takes and gives, says how the settlement is doing, and passes on what the keys do with a thing. What may be built
//! and where a thing can stand is not decided here: [`Host`] asks the rules for that.

mod buttons;
mod card;
mod host;
mod icons;
mod keys;
mod look;
mod origin;
mod questions;
mod ratings;
mod shelf;
mod tags;
#[cfg(test)]
mod tests;
mod title;

use f4_core::name::Name;
use f4_platform::input::{
    controls::Context,
    layers::{Actions, Change, LayerId, Sender},
};
use f4_world::{Message, MessageKind, Payload};

pub use self::{
    host::{
        Axis, Connection, Deed, Gives, Hand, Host, Job, Life, Moment, Notice, Place, Ratings, Row, Shape, Side,
        Situation, Texts, Thing, Traits, WorkshopSettings,
    },
    origin::Origin,
    questions::{Questions, ReturnOffer},
    shelf::Model,
};
use self::{keys::Hold, look::Look, shelf::Shelf};
use crate::{
    buttons::MenuBar,
    hud::{message::set_mode, modes::Mode},
    menu::{Action, Depth, Display, Features, Menu, MenuKind, Reach, Reaction, Surface},
    movie::{Object, Value},
    names::{GameMenu, Named, Word, named},
    objects::{
        Clip,
        color::{Colored, Tint},
    },
};

/// The path to what the menu is in the movie, and the file of the movie.
const ROOT: &str = "root1.WorkshopBase_mc";
const MOVIE: &str = "Workshop";

named! {
    /// What others tell the menu, as a text in a message of the kind [`MessageKind::Custom`].
    pub enum News {
        /// The thing in the player's hands may stand where it is now, or may not any more.
        Placement = "PlacementStatusChanged",
        /// The player looks at something else, or what they look at is different.
        Buttons = "Update Buttons",
        /// Something was scrapped.
        Scrapped = "ItemScrapped",
    }
}

/// The name in a message that says whether the player looks at another thing now.
const LOOKED: &str = "PickRefUpdate";

/// Tells the menu that something is different.
pub fn tell(news: News) -> Message {
    custom(Payload::Text(news.text().into()))
}

/// Tells the menu that the player looks at something else (`is_other`), or that what they look at is different.
pub fn looked(is_other: bool) -> Message {
    custom(Payload::Named(Name::new(LOOKED), Box::new(Payload::Bool(is_other))))
}

fn custom(payload: Payload) -> Message {
    Message { menu: GameMenu::Workshop.name(), kind: MessageKind::Custom, payload }
}

/// The message that closes the menu if the player cannot walk any more, and no menu is the reason.
pub fn for_change(change: &Change) -> Option<Message> {
    let Change::Actions { before, now, sender } = change else { return None };
    let was_stopped = before.contains(Actions::MOVEMENT) && !now.contains(Actions::MOVEMENT);
    (was_stopped && *sender != Sender::Menu).then(closing)
}

/// The message that opens the menu, once building has begun.
pub fn opening() -> Message {
    Message { menu: GameMenu::Workshop.name(), kind: MessageKind::Show, payload: Payload::None }
}

/// The message that closes the menu, once building is over. If the player can come back, `PromptMenu` shows a
/// [`ReturnOffer`] then.
pub fn closing() -> Message {
    hide(GameMenu::Workshop)
}

fn hide(menu: GameMenu) -> Message {
    Message { menu: menu.name(), kind: MessageKind::Hide, payload: Payload::None }
}

/// The game's half of `WorkshopMenu`.
#[derive(Debug, Default)]
pub struct WorkshopMenu {
    /// The menu in the movie.
    root: Option<Object>,
    look: Option<Look>,
    bar: Option<MenuBar>,
    shelf: Shelf,
    /// What the movie knows of the settlement.
    ratings: Option<Ratings>,
    /// How full the settlement was when this was last shown.
    size: f64,
    hold: Hold,
    /// Keeps the player from walking while they go through the tree with the keys for it.
    layer: Option<LayerId>,
    /// Whether the glass was there, and the menu can be seen.
    is_ready: bool,
    /// Whether keys mean what they do for wires.
    has_wire_keys: bool,
}

/// How the menu is registered.
pub fn kind<E: Host>() -> MenuKind<E> {
    const FUNCTIONS: [&str; 0] = [];
    let open = |_: &mut E| Box::new(WorkshopMenu::default()) as Box<dyn Menu<E>>;
    let mut kind = MenuKind::new(MOVIE, ROOT, Depth::Standard, Features::empty(), FUNCTIONS, open);
    kind.behavior.keys = Some(Context::Workshop);
    kind.behavior.surface = Surface::Model(Word::FlatScreenModel.name());
    kind.behavior.is_hidden = true;
    kind
}

/// Opening and closing.
impl WorkshopMenu {
    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(root) = reach.movie.variable(ROOT).object().cloned() else { return };
        self.root = Some(root.clone());
        self.look = Some(Look::new(&root, reach));
        if let Some(bar) = Clip::new(reach.movie, root).part(reach.movie, "ButtonBackground_mc") {
            let colors = reach.engine.colors();
            let mut bar = Colored::new(reach.movie, bar, &colors);
            bar.paint(reach.movie, Tint::Hud, 1.0, &colors);
            let menu = GameMenu::Workshop.name();
            self.bar = Some(reach.with_movie(self, |movie, answers| MenuBar::new(movie, bar, menu, answers)));
        }

        self.fill_shelf(reach);
        Self::hold_chosen(reach.engine);
        reach.engine.send(set_mode(Mode::Workshop, true).into());
        self.show_title(reach);
        self.show_buttons(reach);
        let language = reach.engine.language();
        self.set(reach, "language", language.into());
        self.show_card(false, reach);
        reach.engine.play("UIWorkshopModeEnter");
        reach.engine.send(hide(GameMenu::Prompt));
        reach.engine.perform(Deed::BlurMotion(false));
        if reach.engine.moment().is(Situation::IS_COMMANDING) {
            reach.engine.perform(Deed::EndCommand);
        }
        self.layer = reach.engine.layers().allocate("Workshop Menu Input Layer");
        self.set(reach, "CClubIndex", Origin::CREATION.into());
    }

    fn close<E: Host>(&mut self, message: &Message, reach: &mut Reach<'_, E>) {
        let is_over = matches!(&message.payload, Payload::Text(text) if **text == *Word::ClosingAllMenus.text());
        let host = &mut *reach.engine;
        host.perform(Deed::End { can_return: !is_over });
        if let Some(layer) = self.layer.take() {
            host.layers().release(layer);
        }
        host.perform(Deed::ShowStage(false));
        host.send(set_mode(Mode::Workshop, false).into());
        host.perform(Deed::Save);
        host.play("UIWorkshopModeExit");
        if host.moment().is(Situation::IS_COMMANDING) {
            host.perform(Deed::EndCommand);
        }
        host.perform(Deed::BlurMotion(true));
        host.perform(Deed::UseWireKeys(false));
        if let Some(bar) = self.bar.take() {
            let request = bar.release(reach.movie);
            reach.engine.ask_bar(request);
        }
        self.root = None;
    }
}

/// The movie, and the row of models.
impl WorkshopMenu {
    /// Calls a function of the movie.
    fn tell<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(root) = self.root.clone() {
            reach.invoke(self, &root, function, arguments);
        }
    }

    fn set<E>(&self, reach: &mut Reach<'_, E>, name: &str, value: Value) {
        if let Some(root) = &self.root {
            reach.movie.set_member(root, name, value);
        }
    }

    fn warn<E>(&mut self, part: &str, is_bad: bool, reach: &mut Reach<'_, E>) {
        if let Some(look) = &mut self.look {
            look.warn(part, is_bad, reach);
        }
    }

    /// What is colored, for the renderer.
    pub fn colored(&self) -> Option<&Colored> {
        self.look.as_ref().map(|look| &look.menu)
    }

    /// The models that are in front of the picture now, on the stage [`workshop`](crate::models::usual::workshop).
    pub fn models(&self, host: &impl Host) -> Vec<Model> {
        self.shelf.models(|form| host.model(form), host.view(), &host.settings())
    }

    /// Puts what is in the rows onto the shelf, and tells the movie about the chosen thing.
    fn fill_shelf<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.tell(reach, "SetItemCount", &[0_u32.into()]);
        let host = &mut *reach.engine;
        let (rows, row) = (host.rows(), host.row());
        let exhibits = icons::exhibits(&rows, host.forms(), host.wire_icon());
        let needed = self.shelf.fill(&rows, row, &exhibits, |exhibit| opacity(host, &rows, exhibit));
        needed.into_iter().for_each(|form| host.load_model(form));

        let is_last = rows.get(row + 1).is_none();
        match rows.get(row).and_then(Row::chosen_place).filter(|_| self.shelf.shows_chosen()) {
            Some(place) => {
                let stored = place.form.filter(|_| is_last).map_or(0, |form| reach.engine.stored(form));
                self.tell(reach, "SetItemCount", &[stored.into()]);
                self.tell(reach, "SetItemIsNew", &[place.origin.number().into()]);
            }
            None => self.tell(reach, "SetItemCount", &[0_u32.into()]),
        }
        let (chosen, count) = rows.get(row).map_or((0, 0), |row| (row.chosen, row.places.len()));
        let directions = [chosen > 0, chosen + 1 < count, !is_last, row > 0];
        self.tell(reach, "SetValidDirections", &directions.map(Value::from));
    }

    /// Lets models come that were loaded meanwhile.
    fn show_arrived<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let host = &*reach.engine;
        let (rows, row) = (host.rows(), host.row());
        let has_arrived = self.shelf.arrive(|form| host.model(form).is_some(), |exhibit| opacity(host, &rows, exhibit));
        let chosen = rows.get(row).and_then(Row::chosen_place).filter(|_| has_arrived);
        if let Some(place) = chosen {
            let stored = place.form.map_or(0, |form| host.stored(form));
            self.tell(reach, "SetItemCount", &[stored.into()]);
            self.tell(reach, "SetItemIsNew", &[place.origin.number().into()]);
        }
    }

    /// Something was built or scrapped, so that there may be more or less than before.
    fn refresh<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let host = &mut *reach.engine;
        let (rows, row) = (host.rows(), host.row());
        if rows.get(row + 1).is_none()
            && let Some(place) = rows.get(row).and_then(Row::chosen_place)
        {
            let is_allowed = place.recipe.is_none_or(|recipe| {
                place.form.is_some_and(|form| host.stored(form) > 0) || host.meets_conditions(recipe)
            });
            let moment = host.moment();
            let can_build = host.available(place) > 0 && is_allowed;
            if !can_build && moment.is(Situation::IS_BUILDING) && !moment.holds_wire() {
                host.perform(Deed::ToggleBuilding);
            }
        }
        self.fill_shelf(reach);
        self.show_card(false, reach);
    }

    /// Lets the player hold what is chosen, if it can be built.
    fn hold_chosen(host: &mut impl Host) {
        let moment = host.moment();
        if moment.is(Situation::IS_MOVING) && !moment.is(Situation::CAN_ONLY_SCRAP) {
            return;
        }
        let rows = host.rows();
        let Some(place) = rows.get(host.row()).and_then(Row::chosen_place) else { return };
        if place.form.is_none() || moment.is_full() {
            return;
        }
        let is_right = if host.available(place) > 0 {
            moment.held.is_some() && moment.is(Situation::IS_MOVING)
        } else {
            !moment.is(Situation::IS_BUILDING)
        };
        if !is_right {
            host.perform(Deed::ToggleBuilding);
        }
    }

    /// Notes that the player looks at something else.
    fn look_at<E: Host>(&mut self, is_other: bool, reach: &mut Reach<'_, E>) {
        let held = reach.engine.moment().held;
        let is_body = held
            .as_ref()
            .is_some_and(|held| matches!(held.life, Life::Down | Life::Dead) && !held.is(Traits::IS_TURRET));
        let takes_wires = held.is_some_and(|held| held.is_any(Traits::TAKES_WIRES | Traits::IS_WIRE));
        if is_other && takes_wires != self.has_wire_keys {
            self.has_wire_keys = takes_wires;
            reach.engine.perform(Deed::UseWireKeys(takes_wires));
        }
        if !is_body {
            self.refresh(reach);
            self.show_buttons(reach);
        }
    }
}

/// Whether the player does something in another menu now.
fn is_covered<E: Host>(reach: &Reach<'_, E>) -> bool {
    reach.engine.moment().is(Situation::IS_PAUSED) || reach.is_open(GameMenu::WorkshopCaravan.name())
}

/// How little transparent a thing is. What cannot be built is a little transparent.
fn opacity(host: &impl Host, rows: &[Row], exhibit: &icons::Exhibit) -> f32 {
    let place = rows.get(exhibit.row).and_then(|row| row.places.get(exhibit.place));
    let is_missing = place.is_some_and(|place| place.recipe.is_some() && host.available(place) == 0);
    if is_missing { host.settings().faded } else { 1.0 }
}

impl<E: Host> Menu<E> for WorkshopMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        // The movie of the game calls nothing but its bar.
        let request = self.bar.as_mut().and_then(|bar| bar.call(reach.movie, function, arguments));
        request.into_iter().for_each(|request| reach.engine.ask_bar(request));
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match (message.kind, &message.payload) {
            (MessageKind::Show, _) => self.open(reach),
            (MessageKind::Hide, _) => self.close(message, reach),
            (MessageKind::Custom, Payload::Text(text)) => match News::find(Name::new(text)) {
                Some(News::Placement) => self.show_buttons(reach),
                Some(News::Buttons | News::Scrapped) => {
                    self.refresh(reach);
                    self.show_buttons(reach);
                }
                None => {}
            },
            (MessageKind::Custom, Payload::Named(name, value)) if **name == *LOOKED => {
                self.look_at(**value == Payload::Bool(true), reach);
            }
            (MessageKind::Custom, Payload::Unsigned(button)) => {
                if let Some(bar) = self.bar.take() {
                    reach.with_movie(self, |movie, answers| bar.click(movie, *button as usize, answers));
                    self.bar = Some(bar);
                }
            }
            _ => {}
        }
        Reaction::PassOn
    }

    /// Everything, as also keys that are held or forbidden mean something here: the menu itself forbids walking, and then
    /// takes the keys for it.
    fn wants(&self, _: &Action) -> bool {
        true
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        let is_covered = is_covered(reach);
        if !is_covered {
            self.press(action, reach);
        }
        !is_covered
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        for hand in reach.engine.take_hands() {
            if !is_covered(reach) {
                self.feel(hand, reach);
            }
        }
        if !self.is_ready && reach.engine.has_glass() {
            self.is_ready = true;
            self.shelf.begin();
            reach.behavior.is_hidden = false;
        }
        if !self.shelf.slide(seconds) && self.shelf.is_waiting() {
            self.show_arrived(reach);
        }
        self.shelf.turn(seconds * reach.engine.settings().turn_speed);
        self.show_ratings(reach);
        if reach.engine.take_answer() == Some(true) {
            reach.engine.scrap();
        }
        if let Some(mut look) = self.look.take() {
            if let (Some(colors), Some(bar)) = (look.follow(reach), &mut self.bar) {
                bar.colored.recolor(reach.movie, &colors);
            }
            self.look = Some(look);
        }
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        // The stage is gone already once the menu has closed.
        if self.root.is_none() {
            return;
        }
        reach.engine.perform(Deed::ShowStage(display.is_shown));
        let is_on_top = display.is_shown && display.has_buttons;
        let request = self.bar.as_mut().and_then(|bar| bar.set_on_top(reach.movie, is_on_top));
        request.into_iter().for_each(|request| reach.engine.ask_bar(request));
    }
}
