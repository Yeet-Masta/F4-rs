//! The menu itself: what its movie calls and hears, and what buttons do.

use std::collections::HashMap;

use f4_forms::FormId;
use f4_world::{Message, MessageKind, Payload};

use super::{Basket, Deed, Host, Question, Way};
use crate::{
    items::{
        card::Card,
        list::{Edit, Entry},
        shown::Shown,
    },
    menu::{Action, Menu, MenuKind, Reach, Reaction},
    menus::container::{
        self, EXAMINE, Inspecting, Purse, ROOT, Side, SortedList, VIGNETTE,
        colors::{Colors, Look, Part, SHARED},
        message, tab,
    },
    movie::{Object as MovieObject, Value},
    objects::{clear, color::Colored},
};

/// The name of the menu, and of its movie.
const MENU: &str = "BarterMenu";

/// The game's half of `BarterMenu`.
#[derive(Debug)]
pub struct BarterMenu {
    /// The menu in the movie.
    root: Option<MovieObject>,
    /// The lists of the player and the merchant, in this order.
    lists: [SortedList; 2],
    basket: Basket,
    /// What the player is asked at the moment.
    question: Option<Question>,
    /// The numbers by which the movie knows things: each form that somebody has.
    handles: HashMap<(Side, FormId), u32>,
    /// The highest of these numbers that was ever used.
    last_handle: u32,
    /// Whether the movie still shows how the menu opens.
    is_appearing: bool,
    inspecting: Inspecting,
    colors: Colors,
}

/// Behind the caps that the player would pay or get.
const BEHIND_CAPS: &str = "CapsTransferInfo_mc.Background_mc";

/// What only this menu shows in colors of the game, besides what [all menus with two lists](SHARED) have.
pub const COLORED: [Part; 2] = [
    Part { path: BEHIND_CAPS, look: Look::Shaded, parts: &[] },
    Part { path: "CapsTransferInfo_mc", look: Look::Hud, parts: &[] },
];

/// How the menu is registered.
pub fn kind<E: Host + 'static>() -> MenuKind<E> {
    container::kind_with_lists(MENU, |_| Box::new(BarterMenu::default()))
}

impl Default for BarterMenu {
    fn default() -> Self {
        Self {
            root: None,
            lists: Default::default(),
            basket: Basket::default(),
            question: None,
            handles: HashMap::new(),
            last_handle: 0,
            is_appearing: true,
            inspecting: Inspecting::No,
            colors: Colors::default(),
        }
    }
}

/// What a list shows of an entry.
struct Line {
    shown: Shown,
    card: Card,
    /// Who has it until the player agrees.
    owner: Side,
    /// By which number the movie finds it, together with [`Self::stacks`].
    handle: u32,
    stacks: Vec<u16>,
}

impl Line {
    /// Makes an entry for the movie's list.
    fn create<E>(&self, reach: &mut Reach<'_, E>) -> Value {
        let stacks: Vec<_> = self.stacks.iter().map(|stack| Value::from(u32::from(*stack))).collect();
        let stacks = reach.movie.create_array(&stacks);
        let created = self.shown.create(reach.movie);
        if let Value::Object(entry) = &created {
            self.card.show(reach.movie, entry);
            let members = [
                // Merchants can always carry more, and so can the player.
                ("enabled", true.into()),
                ("inContainer", (self.owner == Side::Container).into()),
                ("handle", self.handle.into()),
                ("stackArray", stacks),
            ];
            for (name, value) in members {
                reach.movie.set_member(entry, name, value);
            }
        }
        created
    }
}

fn other(side: Side) -> Side {
    match side {
        Side::Player => Side::Container,
        Side::Container => Side::Player,
    }
}

/// What the movie shows.
impl BarterMenu {
    /// What the player wants, and has not agreed to yet.
    pub fn basket(&self) -> &Basket {
        &self.basket
    }

    /// What the movie shows in colors of the game, for whoever draws it.
    pub fn colored(&self) -> &[Colored] {
        self.colors.colored()
    }

    /// Hides the menu while a single thing is shown, or shows it again.
    fn set_hidden<E: Host>(&mut self, is_hidden: bool, reach: &mut Reach<'_, E>) {
        self.set(reach, "visible", (!is_hidden).into());
        self.colors.set_shaded(!is_hidden, &[BEHIND_CAPS]);
    }

    /// Calls a function of the movie.
    fn tell<E: Host>(&mut self, reach: &mut Reach<'_, E>, function: &str, arguments: &[Value]) {
        if let Some(root) = self.root.clone() {
            reach.invoke(self, &root, function, arguments);
        }
    }

    fn set<E: Host>(&self, reach: &mut Reach<'_, E>, name: &str, value: Value) {
        if let Some(root) = &self.root {
            reach.movie.set_member(root, name, value);
        }
    }

    fn is_set<E: Host>(&self, reach: &mut Reach<'_, E>, name: &str) -> bool {
        self.root.as_ref().is_some_and(|root| reach.movie.member(root, name).is_true())
    }

    /// Whose entry is at a place of a list. What is in the basket comes first, and belongs to the other one.
    fn entry(&self, side: Side, place: i32) -> Option<(Side, Way, &Entry)> {
        let in_basket = self.basket.entries(other(side));
        let place = usize::try_from(place).ok()?;
        match place.checked_sub(in_basket.len()) {
            None => Some((other(side), Way::Out, &in_basket[place])),
            Some(place) => {
                let entry = self.lists[side as usize].list.entries().get(place)?;
                Some((side, Way::In, entry))
            }
        }
    }

    fn handle(&mut self, owner: Side, object: FormId) -> u32 {
        *self.handles.entry((owner, object)).or_insert_with(|| {
            self.last_handle += 1;
            self.last_handle
        })
    }

    /// Makes a list anew, or only the entries of some kinds.
    fn refresh<E: Host>(&mut self, side: Side, changed: &[FormId], reach: &mut Reach<'_, E>) {
        // The movie has what is in the basket in the same list, so that places are only right without it.
        let changed = if self.basket.entries(other(side)).is_empty() { changed } else { &[] };
        let SortedList { mut list, sorting, .. } = std::mem::take(&mut self.lists[side as usize]);
        let root = self.root.as_ref();
        let array = root.and_then(|root| reach.movie.member(root, side.array()).object().cloned());
        if let Some(array) = array.as_ref().filter(|_| changed.is_empty()) {
            clear(reach.movie, array);
        }
        let edits = reach.engine.look(|view| {
            let things = view.things(side);
            let edits = view.with_rules(side, sorting.by(), |rules| {
                if changed.is_empty() { list.fill(things, rules) } else { list.update(changed, things, rules) }
            });
            let with_line = |edit| match edit {
                Edit::Added(place, entry) => {
                    let line = view.line(&entry, side, side);
                    (place, Some((entry, line)))
                }
                Edit::Removed(place) => (place, None),
            };
            edits.into_iter().map(with_line).collect::<Vec<_>>()
        });
        self.lists[side as usize] = SortedList { list, sorting, is_old: false };

        if let Some(array) = array {
            for (place, added) in edits {
                match added {
                    None => {
                        reach.invoke(self, &array, "splice", &[(place as i32).into(), 1_u32.into()]);
                    }
                    Some((entry, line)) => self.insert(&array, place, (side, side), &entry, line, reach),
                }
            }
            self.show_basket_in(side, &array, reach);
        }
        self.show_counts(reach);
        self.tell(reach, "InvalidateLists", &[]);
        self.show_purse(side, reach);
    }

    /// Puts an entry with things of `owner` into the movie's list of `side`.
    fn insert<E: Host>(
        &mut self,
        array: &MovieObject,
        place: usize,
        (owner, side): (Side, Side),
        entry: &Entry,
        line: Option<(Shown, Card)>,
        reach: &mut Reach<'_, E>,
    ) {
        let handle = self.handle(owner, entry.object);
        let new = match line {
            Some((shown, card)) => Line { shown, card, owner, handle, stacks: entry.stacks.clone() }.create(reach),
            None => reach.movie.create_object(None),
        };
        if owner != side
            && let Value::Object(new) = &new
        {
            reach.movie.set_member(new, "count", 0_u32.into());
            // The movie shows the one less the other.
            let count = self.basket.count(owner, entry).cast_signed();
            reach.movie.set_member(new, "barterCount", count.wrapping_neg().into());
        }
        reach.invoke(self, array, "splice", &[(place as i32).into(), 0_u32.into(), new]);
    }

    /// Puts what the one would get in front of their list.
    fn show_basket_in<E: Host>(&mut self, side: Side, array: &MovieObject, reach: &mut Reach<'_, E>) {
        let owner = other(side);
        let entries = self.basket.entries(owner).to_vec();
        for (place, entry) in entries.iter().enumerate() {
            let line = reach.engine.look(|view| view.line(entry, owner, side));
            self.insert(array, place, (owner, side), entry, line, reach);
        }
    }

    /// Tells the movie how many of each entry are in the basket.
    fn show_counts<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let chosen: Vec<_> = self.basket.chosen().iter().map(|chosen| (chosen.owner, chosen.object)).collect();
        for (owner, object) in chosen {
            self.show_count(owner, object, reach);
        }
    }

    /// Does the same for the entries of one kind.
    fn show_count<E: Host>(&mut self, owner: Side, object: FormId, reach: &mut Reach<'_, E>) {
        let Some(root) = self.root.clone() else { return };
        let handle = self.handle(owner, object);
        let entries = self.lists[owner as usize].list.entries().iter().filter(|entry| entry.object == object);
        for entry in entries.cloned().collect::<Vec<_>>() {
            let shown = entry.stacks.iter().find_map(|stack| {
                let about = [(owner == Side::Player).into(), handle.into(), u32::from(*stack).into()];
                reach.invoke(self, &root, "GetItemObject", &about).object().cloned()
            });
            if let Some(shown) = shown {
                let count = self.basket.count(owner, &entry);
                reach.movie.set_member(&shown, "barterCount", count.cast_signed().into());
            }
        }
    }

    fn show_purse<E: Host>(&mut self, side: Side, reach: &mut Reach<'_, E>) {
        let owed = self.basket.owed();
        let [own, offered] = Side::BOTH.map(|side| reach.engine.purse(side));
        let (Purse { weight, most, caps }, is_inside, difference) = match side {
            Side::Player => (own, false, owed.wrapping_neg()),
            Side::Container => (Purse { caps: offered.caps, ..Purse::default() }, true, owed),
        };
        let [weight, most] = [weight, most].map(|number| number as i64 as u32);
        let about = [is_inside.into(), weight.into(), most.into(), caps.into(), difference.into()];
        self.tell(reach, "UpdateEncumbranceAndCaps", &about);
        let about = [owed.into(), own.caps.into(), offered.caps.into(), (!self.basket.is_empty()).into()];
        self.tell(reach, "UpdateTransferCaps", &about);
    }

    fn show_purses<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        for side in Side::BOTH {
            self.show_purse(side, reach);
        }
    }

    fn investment(host: &impl Host) -> u32 {
        host.investment().possible(host.purse(Side::Player).caps)
    }

    fn show_investment<E: Host>(&self, reach: &mut Reach<'_, E>) {
        let can_invest = Self::investment(reach.engine) != 0;
        self.set(reach, "canInvest", can_invest.into());
    }

    /// Tells the movie whether the player has junk, as the menu for containers does. Merchants do not store any.
    fn show_junk<E: Host>(&self, reach: &mut Reach<'_, E>) {
        let has_junk = reach.engine.look(|view| {
            view.own.iter().any(|thing| !thing.is_needed_by_quest && !thing.object.components().is_empty())
        });
        self.set(reach, "playerHasJunk", has_junk.into());
    }
}

/// Trading.
impl BarterMenu {
    fn open<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.root = reach.movie.variable(ROOT).object().cloned();
        if let Some(root) = &self.root {
            let game_colors = reach.engine.colors();
            self.colors = Colors::paint(SHARED.iter().chain(&COLORED), root, reach.movie, &game_colors);
        }
        reach.engine.set_shown(true);
        reach.engine.send(message(VIGNETTE, MessageKind::Show));

        // There is only one mode, which the menu for containers calls taking.
        let title = reach.engine.merchant();
        self.tell(reach, "SetContainerInfo", &[title.into(), 0_u32.into()]);
        self.renew_offer(reach.engine);
        for side in Side::BOTH {
            self.refresh(side, &[], reach);
        }
        self.tell(reach, "InvalidateLists", &[]);
        let plays_sound = false;
        self.tell(reach, "SwitchToContainerList", &[plays_sound.into()]);
        self.show_investment(reach);
    }

    fn close<E: Host>(&mut self, host: &mut E) {
        self.basket = Basket::default();
        host.end_offer();
        host.set_shown(false);
        host.send(message(VIGNETTE, MessageKind::Hide));
    }

    /// Makes the lists anew of whoever has other things now.
    fn refresh_changed<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        for side in Side::BOTH {
            let changes = reach.engine.take_changes(side);
            if changes.is_some() || self.lists[side as usize].is_old {
                self.refresh(side, &changes.unwrap_or_default(), reach);
                self.tell(reach, "InvalidateLists", &[]);
            }
        }
    }

    /// Puts things into the basket that the player chose in the movie, or takes them out if they are in it.
    fn choose<E: Host>(&mut self, place: i32, amount: u32, side: Side, reach: &mut Reach<'_, E>) {
        let is_deciding = matches!(self.question, Some(Question::Agree | Question::AgreeToLess));
        let Some((owner, way, entry)) = self.entry(side, place).filter(|_| !is_deciding) else { return };
        let (entry, by) = (entry.clone(), self.lists[owner as usize].sorting.by());
        let basket = &mut self.basket;
        let was_in_basket = basket.has(owner, entry.object);
        let is_changed = reach.engine.look(|view| {
            view.with_rules(owner, by, |rules| {
                let things = view.things(owner);
                basket.change(way, (owner, &entry), amount, things, rules.looks_same, rules.compare)
            })
        });
        if is_changed {
            self.refresh(other(owner), &[], reach);
        }
        self.show_counts(reach);
        if was_in_basket && !self.basket.has(owner, entry.object) {
            self.show_count(owner, entry.object, reach);
        }
        self.tell(reach, "InvalidateLists", &[]);
        self.show_purses(reach);
        self.show_investment(reach);
        reach.engine.play_for(entry.object, side == Side::Container);
    }

    /// Takes everything out of the basket.
    fn take_back<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.basket = Basket::default();
        for list in &mut self.lists {
            list.list.expire();
            list.is_old = true;
        }
        reach.engine.send(message(MENU, MessageKind::InventoryUpdate));
    }

    /// Lets everything in the basket change hands.
    fn agree<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let basket = std::mem::take(&mut self.basket);
        for deed in reach.engine.look(|view| basket.deeds(view.offered)) {
            reach.engine.perform(deed);
        }
        self.take_back(reach);
        self.show_new_offer(reach);
        self.show_investment(reach);
        reach.engine.play("ITMBarter");
    }

    fn invest<E: Host>(&mut self, caps: u32, reach: &mut Reach<'_, E>) {
        reach.engine.perform(Deed::Invest(caps));
        // What the player wanted to buy was in the old offer.
        if self.basket.give_up(Side::Container) {
            self.refresh(Side::Player, &[], reach);
        }
        self.show_new_offer(reach);
        self.show_purses(reach);
        self.show_investment(reach);
    }

    fn renew_offer<E: Host>(&mut self, host: &mut E) {
        // The movie can still show things of the old one.
        self.handles.retain(|(owner, _), _| *owner == Side::Player);
        host.renew_offer();
    }

    fn show_new_offer<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        self.renew_offer(reach.engine);
        self.refresh(Side::Container, &[], reach);
        self.tell(reach, "InvalidateLists", &[]);
    }

    fn ask<E: Host>(&mut self, question: Question, reach: &mut Reach<'_, E>) {
        self.question = Some(question);
        reach.engine.ask(question);
        self.set(reach, "messageBoxIsActive", true.into());
    }

    fn take_answer<E: Host>(&mut self, is_yes: bool, reach: &mut Reach<'_, E>) {
        let Some(question) = self.question.take() else { return };
        if is_yes {
            match question {
                Question::Leave => reach.engine.send(message(MENU, MessageKind::Hide)),
                Question::TakeBack => self.take_back(reach),
                Question::Agree | Question::AgreeToLess => self.agree(reach),
                Question::Invest(caps) => self.invest(caps, reach),
            }
        }
        self.set(reach, "messageBoxIsActive", false.into());
    }

    fn ask_to_invest<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        if self.is_set(reach, "canInvest") {
            let caps = Self::investment(reach.engine);
            if caps > 0 {
                self.ask(Question::Invest(caps), reach);
            }
        }
    }

    /// Does what a button stands for, and says whether it has a meaning here.
    fn press<E: Host>(&mut self, button: &str, reach: &mut Reach<'_, E>) -> bool {
        match button {
            // One question at a time.
            "Cancel" | "XButton" | "YButton" | "RShoulder" if self.question.is_some() => {}
            "Cancel" if self.basket.is_empty() => reach.engine.send(message(MENU, MessageKind::Hide)),
            "Cancel" => self.ask(Question::Leave, reach),
            "XButton" => {
                if self.is_set(reach, "isValidTrade") {
                    let has_enough = self.basket.can_be_paid(reach.engine.purse(Side::Container).caps);
                    self.ask(if has_enough { Question::Agree } else { Question::AgreeToLess }, reach);
                }
            }
            "YButton" if self.basket.is_empty() => {}
            "YButton" => self.ask(Question::TakeBack, reach),
            "RShoulder" => self.ask_to_invest(reach),
            "L3" => self.tell(reach, "requestSort", &[]),
            "R3" => self.tell(reach, "onInspect", &[]),
            _ => return false,
        }
        true
    }

    /// Shows the entry alone that is chosen in the movie.
    fn inspect<E: Host>(&mut self, reach: &mut Reach<'_, E>) {
        let Some(root) = self.root.clone() else { return };
        let side = Side::of_container(reach.movie.member(&root, "containerIsSelected").is_true());
        let place = reach.movie.member(&root, "selectedIndex").integer();
        let Some((owner, _, entry)) = self.entry(side, place) else { return };
        reach.engine.inspect(owner, entry);
        self.set_hidden(true, reach);
        self.inspecting = Inspecting::Soon;
    }
}

impl<E: Host> Menu<E> for BarterMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        // A place in a list, and whether that is the one of the merchant.
        let chosen = || match arguments {
            [place, is_inside, ..] => Some((place.integer(), Side::of_container(is_inside.is_true()))),
            _ => None,
        };
        match function {
            "PlaySound" => {
                if let [Value::Text(sound)] = arguments {
                    reach.engine.play(sound);
                }
            }
            "transferItem" => {
                if let [place, amount, is_inside, ..] = arguments {
                    self.set(reach, "playFocusSounds", false.into());
                    let side = Side::of_container(is_inside.is_true());
                    self.choose(place.integer(), amount.unsigned(), side, reach);
                    self.set(reach, "playFocusSounds", true.into());
                    self.show_junk(reach);
                }
            }
            "onIntroAnimComplete" => self.is_appearing = false,
            "show3D" => {
                if let Some((place, side)) = chosen()
                    && let Some((owner, _, entry)) = self.entry(side, place)
                {
                    reach.engine.show_model(owner, entry);
                }
            }
            "exitMenu" => {
                self.press("Cancel", reach);
            }
            "takeAllItems" | "sendXButton" => {
                self.press("XButton", reach);
            }
            "sendYButton" => {
                self.press("YButton", reach);
            }
            "getItemValue" => {
                let price = chosen().and_then(|(place, side)| {
                    let (owner, _, entry) = self.entry(side, place)?;
                    reach.engine.look(|view| Some(entry.first(view.things(owner))?.price))
                });
                return price.unwrap_or(0).cast_unsigned().into();
            }
            // Nobody can wear anything here.
            "getSelectedItemEquippable" | "getSelectedItemEquipped" => return false.into(),
            "confirmInvest" => self.ask_to_invest(reach),
            "updateSortButtonLabel" => {
                if let Some((side, tab)) = tab(arguments) {
                    let sorting = &mut self.lists[side as usize].sorting;
                    sorting.tab = tab;
                    let label = sorting.by().label();
                    self.set(reach, "sortButtonLabel", label.into());
                }
            }
            "sortItems" => {
                if let Some((side, tab)) = tab(arguments) {
                    let sorting = &mut self.lists[side as usize].sorting;
                    sorting.tab = tab;
                    if arguments.get(2).is_some_and(Value::is_true) {
                        sorting.go_on();
                    }
                    self.refresh(side, &[], reach);
                    self.tell(reach, "InvalidateLists", &[]);
                }
            }
            "inspectItem" => self.inspect(reach),
            // `updateItemPickpocketInfo` and `toggleSelectedItemEquipped` are for containers only.
            _ => {}
        }
        Value::Undefined
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        match message.kind {
            MessageKind::Show => self.open(reach),
            MessageKind::Hide | MessageKind::ForceHide => self.close(reach.engine),
            MessageKind::InventoryUpdate => self.refresh_changed(reach),
            MessageKind::Custom => {
                let Payload::Bool(is_yes) = message.payload else { return Reaction::PassOn };
                self.take_answer(is_yes, reach);
            }
            MessageKind::Update | MessageKind::ShowAgain | MessageKind::InputDeviceChanged => {
                return Reaction::PassOn;
            }
        }
        Reaction::Handled
    }

    fn wants(&self, action: &Action) -> bool {
        !self.is_appearing
            && self.inspecting == Inspecting::No
            && !action.is_forbidden
            && (action.is_new() || action.is_released())
    }

    fn act(&mut self, action: &Action, reach: &mut Reach<'_, E>) -> bool {
        action.is_released() && self.press(&action.name, reach)
    }

    fn update(&mut self, _: f32, reach: &mut Reach<'_, E>) {
        let is_open = reach.open.iter().any(|menu| **menu == *EXAMINE);
        match self.inspecting {
            Inspecting::Soon if is_open => self.inspecting = Inspecting::Now,
            Inspecting::Now if !is_open => {
                self.inspecting = Inspecting::No;
                self.set_hidden(false, reach);
                self.tell(reach, "onEndInspect", &[]);
            }
            Inspecting::No | Inspecting::Soon | Inspecting::Now => {}
        }
    }
}
