//! Trade: the same things in the lists, the same prices and caps, and the same deals.

use std::{
    collections::BTreeMap,
    ffi::c_char,
    sync::{Arc, OnceLock, atomic::Ordering::Relaxed},
};

use f4_core::{formulas::trade::Deal, name::Name, random::Random};
use f4_forms::{FormId, Forms};
use f4_oracle::game::{Game, game};
use f4_ui::{
    Calls, Menu, Movie, Object, Value,
    cursor::Cursor,
    items::{
        KnownForms, Thing,
        card::{Numbers, Ratings},
        list::Entry,
    },
    menu::{Action, Reach},
    menus::{
        barter::{self, BarterMenu, COLORED, Deed, Host, Investment, Question, View},
        container::{
            Purse, Side,
            colors::{Look, SHARED},
        },
    },
    objects::{color::GameColors, items},
};
use f4_world::{Message, MessageKind, Payload};

use super::{
    Address, THEIRS, call,
    flash::{Raw, Running},
    functions::functions_of,
    locked,
    movies::{FRAME, Seen, compare, connect, open_pairs, shown},
    player::{Both, Player, is_wanted, owner_allows},
    read, rounds,
    shop::{CHEST, Goods, MENU, MERCHANT, PLAYER, QUESTION, Shop, UPDATED, names, weights, will_trade, with_shop},
    write, zeros,
};

const FILE: &str = r"Interface\BarterMenu.swf";
const ROOT: &str = "root1.FilterHolder_mc.Menu_mc";

/// The functions of the movie, with their numbers.
static FUNCTIONS: OnceLock<Vec<(String, usize)>> = OnceLock::new();

fn functions() -> &'static [(String, usize)] {
    FUNCTIONS.get_or_init(|| functions_of(&mut game(), 0x1_40b0_a880))
}

/// The game's menu as the one that answers its movie.
struct Theirs<'g> {
    game: &'g Game,
    menu: Address,
    movie: *mut Running,
}

impl Calls for Theirs<'_> {
    fn call(&mut self, _: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        let number = functions().iter().find(|(name, _)| name == function).unwrap().1;
        // SAFETY: this is the movie that calls, which waits for the answer.
        let movie = unsafe { &mut *self.movie };
        let arguments: Vec<Raw> = arguments.iter().map(|argument| movie.raw(argument)).collect();
        let mut result = Raw::NOTHING;
        let about = zeros(0x38);
        write(about, 0, &raw mut result);
        write(about, 0x28 - 0x8, arguments.as_ptr());
        write(about, 0x28, arguments.len() as u32);
        write(about, 0x30, number);
        call!(self.game, 0x1_40b0_a3a0, fn(Address, Address), self.menu, about);
        movie.own(result)
    }
}

/// The rest of the game for the port.
struct Engine<'a> {
    forms: &'a Forms,
    known: KnownForms,
    goods: &'a Goods,
    /// Which offer there is now. The first one comes when the menu opens.
    offer: Option<usize>,
    log: Vec<String>,
    messages: Vec<Message>,
    question: Option<Question>,
    /// How many caps the player has invested.
    invested: u32,
    changes: [Option<Vec<FormId>>; 2],
}

impl Engine<'_> {
    fn log(&mut self, text: impl Into<String>) {
        self.log.push(text.into());
    }

    fn offer(&self) -> &Both {
        &self.goods.offers[self.offer.expect("the menu asks for an offer first")]
    }

    fn caps(both: &Both) -> u32 {
        both.ours.count(FormId(0xf))
    }
}

impl Host for Engine<'_> {
    fn look<R>(&self, action: impl FnOnce(&View<'_>) -> R) -> R {
        let (forms, goods) = (self.forms, self.goods);
        let both = [&goods.own, self.offer()];
        let own = goods.things(both[0], Deal::Sell, forms);
        let offered = goods.things(both[1], Deal::Buy, forms);
        let particulars = |side: Side, thing: &Thing<'_>| {
            let mut held = both[side as usize].ours.held().iter();
            let held = held.find(|held| held.object() == thing.object.id()).unwrap();
            held.stacks()[usize::from(thing.stack)].particulars.clone()
        };
        // The same stack can be in both, so that its address says whose it is.
        let price = |thing: &Thing<'_>, deal: Deal| {
            let is_own = own.iter().any(|own| std::ptr::eq(own.item, thing.item));
            goods.price(both[usize::from(!is_own)], thing, deal, forms)
        };
        // A mistake of the game, which we do not make: it asks with the price of another stack, as it only counts those
        // that belong to somebody.
        let is_stolen = |thing: &Thing<'_>, _: i32| {
            let Some(owner) = both[0].owner(thing) else { return false };
            let of_kind: Vec<_> = own.iter().filter(|other| other.object.id() == thing.object.id()).collect();
            let before = of_kind[..usize::from(thing.stack)].iter().filter(|other| both[0].owner(other).is_some());
            !owner_allows(Some(owner), of_kind[before.count()].price)
        };
        action(&View {
            own: &own,
            offered: &offered,
            price: &price,
            judge: &Player { forms, own: &both[0].ours },
            forms,
            known: &self.known,
            is_in_jail: goods.is_in_jail,
            looks_same: &|side, one, other| particulars(side, one).looks_like(&particulars(side, other), forms),
            will_trade: &will_trade,
            is_stolen: &is_stolen,
            is_tagged: &is_wanted,
            one_cap: "Bottle Cap",
            at_most: "Max %s",
            ratings: &Ratings::default(),
            numbers: &Numbers::default(),
        })
    }

    fn merchant(&self) -> Arc<str> {
        let [short, name] = names().map(|name| name.to_str().unwrap());
        if short.is_empty() { name } else { short }.into()
    }

    fn renew_offer(&mut self) {
        self.offer = Some(self.offer.map_or(0, |offer| offer + 1));
        self.log("new offer");
    }

    fn end_offer(&mut self) {}

    fn perform(&mut self, deed: Deed) {
        let till = self.goods.till();
        match deed {
            Deed::Buy { object, stacks } => {
                self.log(format!("traded {object}"));
                for (stack, count) in stacks {
                    let (lender, place) = self.goods.lender(&self.offer().ours, object, stack);
                    self.log(match place {
                        Some(place) => format!("{object} x{count} [{place}] from {lender} to {PLAYER}"),
                        None => format!("pick up {lender} x{count}, which belongs to {}", FormId(0)),
                    });
                }
            }
            Deed::Sell { object, stacks } => {
                self.log(format!("traded {object}"));
                let count: u32 = stacks.iter().map(|(_, count)| count).sum();
                let mut stacks: Vec<_> = stacks.into_iter().map(|(stack, _)| stack).collect();
                stacks.sort_unstable();
                self.log(format!("{object} x{count} {stacks:?} from {PLAYER} to {till}"));
            }
            Deed::Pay(caps) => self.log(format!("{caps} caps from {PLAYER} to {till}")),
            Deed::Receive { stack, caps } => {
                let (lender, _) = self.goods.lender(&self.offer().ours, FormId(0xf), stack);
                self.log(format!("{caps} caps from {lender} to {PLAYER}"));
            }
            Deed::Invest(caps) => {
                self.invested += caps;
                self.log("tell You've invested in this store.");
                self.log(format!("{caps} caps from {PLAYER} to {till}"));
                self.log("invested");
            }
        }
    }

    fn ask(&mut self, question: Question) {
        self.log(format!("ask {} $OK $Cancel", question.text("Invest %u caps?")));
        self.question = Some(question);
    }

    fn send(&mut self, message: Message) {
        match message.kind {
            // The game does this where it makes the menu and throws it away.
            _ if *message.menu == *"VignetteMenu" => {}
            MessageKind::Hide => self.log("message 3"),
            _ => self.messages.push(message),
        }
    }

    fn play(&mut self, sound: &str) {
        self.log(format!("play {sound}"));
    }

    fn play_for(&mut self, object: FormId, is_taken: bool) {
        self.log(format!("sound of {object} {is_taken}"));
    }

    fn colors(&self) -> GameColors {
        // So that the movie stays as it is: the game's menu is not made by its constructor here.
        GameColors { hud: [1.0; 3], ..GameColors::default() }
    }

    fn set_shown(&mut self, _: bool) {}

    fn take_changes(&mut self, side: Side) -> Option<Vec<FormId>> {
        self.changes[side as usize].take()
    }

    fn purse(&self, side: Side) -> Purse {
        let [weight, most] = weights();
        match side {
            Side::Player => Purse { weight, most, caps: Self::caps(&self.goods.own) },
            Side::Container => Purse { caps: Self::caps(self.offer()), ..Purse::default() },
        }
    }

    fn investment(&self) -> Investment {
        Investment { most: self.goods.most_invested as f32, done: self.invested }
    }

    fn show_model(&mut self, _: Side, entry: &Entry) {
        self.log(format!("model {}", entry.stacks[0]));
    }

    fn inspect(&mut self, owner: Side, entry: &Entry) {
        let whose = if owner == Side::Player { "own" } else { "offered" };
        self.log(format!("inspect {whose} {}", entry.stacks[0]));
    }
}

/// Our menu, with its movie.
struct Ours<'a> {
    menu: BarterMenu,
    engine: Engine<'a>,
    behavior: f4_ui::menu::Behavior,
    cursor: Cursor,
}

impl Ours<'_> {
    /// Does something with the menu, which can use the movie.
    fn with<R>(
        &mut self,
        movie: &mut dyn Movie,
        action: impl FnOnce(&mut BarterMenu, &mut Reach<'_, Engine<'_>>) -> R,
    ) -> R {
        self.with_open(movie, &[Name::new("BarterMenu")], action)
    }

    /// Does the same while these menus are open.
    fn with_open<R>(
        &mut self,
        movie: &mut dyn Movie,
        open: &[Name],
        action: impl FnOnce(&mut BarterMenu, &mut Reach<'_, Engine<'_>>) -> R,
    ) -> R {
        let Self { menu, engine, behavior, cursor } = self;
        let mut reach = Reach { movie, engine, behavior, cursor, open, functions: &[], added: &[] };
        action(menu, &mut reach)
    }
}

impl Calls for Ours<'_> {
    fn call(&mut self, movie: &mut dyn Movie, function: &str, arguments: &[Value]) -> Value {
        self.with(movie, |menu, reach| menu.call(function, arguments, reach))
    }
}

/// Both halves of the test.
struct Pair<'a, 'g> {
    shop: &'a Shop<'g>,
    ours: Ours<'a>,
    our_movie: Running,
    /// The game's menu.
    menu: Address,
    their_movie: Running,
    /// The menus in both movies.
    roots: [Object; 2],
    /// How many caps the merchant does not have for the deal that the player has agreed to.
    missing_caps: u32,
}

impl<'a, 'g> Pair<'a, 'g> {
    fn new(shop: &'a Shop<'g>, goods: &'a Goods, [mut our_movie, mut their_movie]: [Running; 2]) -> Self {
        /// The table of functions of `BarterMenu`.
        const TABLE: usize = 0x1_42d1_a798;
        const FLAGS: u32 = 0x801_a509;
        /// Where a menu has the one in its movie, and the movie.
        const ROOT_VALUE: usize = 0x20;
        const MOVIE: usize = 0x40;
        /// What an empty table of scattered entries has at its end.
        const END: usize = 0x1_4377_c8b8;
        const ITEMS: usize = 0x448;
        /// The lists of the player and the merchant, and what would change hands.
        const LISTS: [usize; 4] = [0x1a0, 0x220, 0x478, 0x4f8];

        let forms = &shop.loaded.forms;
        let roots = [&mut our_movie, &mut their_movie]
            .map(|movie| movie.variable(ROOT).object().expect("the movie has the menu").clone());
        let menu = zeros(0x580);
        write(menu, 0, TABLE);
        write(menu, 0x58, FLAGS);
        write(menu, 0x42d, true);
        write(menu, ITEMS, END);
        for list in LISTS {
            call!(shop.game, 0x1_40a9_c060, fn(Address) -> Address, menu + list);
        }
        write(menu, LISTS[0] + 0x58, PLAYER);
        write(menu, ROOT_VALUE, their_movie.raw(&roots[1].clone().into()));
        write(menu, MOVIE, their_movie.address());
        MENU.store(menu, Relaxed);
        let engine = Engine {
            forms,
            known: KnownForms::find(forms),
            goods,
            offer: None,
            log: Vec::new(),
            messages: Vec::new(),
            question: None,
            invested: goods.invested,
            changes: [None, None],
        };
        let kind = barter::kind::<Engine<'static>>();
        let ours = Ours { menu: BarterMenu::default(), engine, behavior: kind.behavior, cursor: Cursor::default() };
        let mut pair = Self { shop, ours, our_movie, menu, their_movie, roots, missing_caps: 0 };
        let names: Vec<String> = functions().iter().map(|(name, _)| name.clone()).collect();
        connect(&mut pair.our_movie, &pair.roots[0], &names, &mut pair.ours);
        let mut theirs = Theirs { game: shop.game, menu, movie: &raw mut pair.their_movie };
        connect(&mut pair.their_movie, &pair.roots[1], &names, &mut theirs);
        pair
    }

    /// Lets the game do something with its menu, which answers its movie meanwhile.
    fn there<R>(&mut self, action: impl FnOnce(&Game, Address) -> R) -> R {
        let (game, menu) = (self.shop.game, self.menu);
        let mut theirs = Theirs { game, menu, movie: &raw mut self.their_movie };
        self.their_movie.answering(&mut theirs, |_| action(game, menu))
    }

    /// Gives the game's menu a message, one of `UIMT_…`.
    fn tell_theirs(&mut self, kind: u32, data: Address) {
        extern "win64" fn data_of(message: Address) -> Address {
            read(message, 0x20)
        }
        static TABLE: [extern "win64" fn(Address) -> Address; 3] = [data_of; 3];
        let message = zeros(0x28);
        write(message, 0, TABLE.as_ptr());
        write(message, 0x10, kind);
        write(message, 0x20, data);
        self.there(|game, menu| call!(game, 0x1_40af_a980, fn(Address, Address) -> u32, menu, message));
    }

    fn tell_ours(&mut self, kind: MessageKind, payload: Payload) {
        let message = Message { menu: Name::new("BarterMenu"), kind, payload };
        self.ours.with(&mut self.our_movie, |menu, reach| menu.receive(&message, reach));
    }

    /// Says that things changed, as the game does it: first some kinds, one after the other, and then that this was all.
    fn tell_changes(&mut self, side: Side, changed: Vec<FormId>) {
        const UPDATE: u32 = 7;
        let number = if side == Side::Player { PLAYER } else { read(self.menu, 0x428) };
        for object in changed.iter().map(Some).chain([None]) {
            let data = zeros(0x28);
            write(data, 0x18, number);
            write(data, 0x20, object.map_or(0, |object| self.shop.loaded.address(*object)));
            self.tell_theirs(UPDATE, data);
        }
        self.ours.engine.changes[side as usize] = Some(changed);
        self.tell_ours(MessageKind::InventoryUpdate, Payload::None);
    }

    /// Hands out what the menus sent to themselves.
    fn hand_out(&mut self) {
        let numbers = std::mem::take(&mut *locked(&UPDATED));
        assert_eq!(numbers.is_empty(), self.ours.engine.messages.is_empty());
        for number in numbers {
            let data = zeros(0x28);
            write(data, 0x18, number);
            self.tell_theirs(7, data);
        }
        for message in std::mem::take(&mut self.ours.engine.messages) {
            self.tell_ours(message.kind, message.payload);
        }
    }

    /// Answers the questions of both.
    fn answer(&mut self, is_yes: bool) {
        let callback = QUESTION.swap(0, Relaxed);
        assert_eq!(callback != 0, self.ours.engine.question.is_some());
        let Some(question) = self.ours.engine.question.take() else { return };
        if is_yes && question == Question::AgreeToLess {
            let caps = Engine::caps(self.ours.engine.offer());
            self.missing_caps = self.ours.menu.basket().owed().unsigned_abs() - caps;
        }
        let button = u8::from(!is_yes);
        self.there(|_, _| {
            let table: Address = read(callback, 0);
            // SAFETY: the function of a callback that gets the number of the button.
            unsafe {
                let answer: unsafe extern "win64" fn(Address, u8) = std::mem::transmute(read::<Address>(table, 8));
                answer(callback, button);
            }
        });
        self.tell_ours(MessageKind::Custom, Payload::Bool(is_yes));
    }

    /// Lets both movies call a function of the game.
    fn call(&mut self, function: &str, arguments: &[Value]) {
        let ours = Calls::call(&mut self.ours, &mut self.our_movie, function, arguments);
        let movie: *mut Running = &raw mut self.their_movie;
        let (game, menu) = (self.shop.game, self.menu);
        let mut theirs = Theirs { game, menu, movie };
        let mut result = Value::Undefined;
        self.their_movie.answering(&mut Theirs { game, menu, movie }, |running| {
            result = theirs.call(running, function, arguments);
        });
        assert_eq!(ours, result, "{function} {arguments:?}");
    }

    fn press(&mut self, button: &str) {
        let name = zeros(8);
        call!(self.shop.game, 0x1_41b4_1d40, fn(Address, *const c_char) -> Address, name, super::shop::c_text(button));
        let is_taken = self.there(|game, menu| call!(game, 0x1_40af_ae80, fn(Address, Address) -> bool, menu, name));
        let action = Action { name: Name::new(button), value: 0.0, held: 0.2, is_forbidden: false };
        let ours = self.ours.with(&mut self.our_movie, |menu, reach| menu.act(&action, reach));
        assert_eq!(ours, is_taken, "{button}");
    }

    /// Lets the player look at a single thing until they have seen enough, if they have begun to. Says whether they had.
    fn end_inspecting(&mut self) -> bool {
        if self.our_movie.member(&self.roots[0], "visible").is_true() {
            return false;
        }
        for open in [&["BarterMenu", "ExamineMenu"][..], &["BarterMenu"]] {
            let open: Vec<_> = open.iter().map(|name| Name::new(name)).collect();
            self.ours.with_open(&mut self.our_movie, &open, |menu, reach| menu.update(0.1, reach));
        }
        self.there(|game, menu| call!(game, 0x1_40af_be90, fn(Address, bool), menu, false));
        true
    }

    /// Lets time go on in both movies.
    fn advance(&mut self, frames: u32) {
        for _ in 0..frames {
            self.our_movie.advance(FRAME, &mut self.ours);
            let movie = &raw mut self.their_movie;
            let mut theirs = Theirs { game: self.shop.game, menu: self.menu, movie };
            self.their_movie.advance(FRAME, &mut theirs);
        }
    }

    /// Whether nothing differs: what happened, what is in the lists, and all that one sees.
    fn compare(&mut self, about: &str) {
        let till = self.ours.engine.goods.till();
        let theirs = std::mem::take(&mut *locked(&THEIRS));
        let theirs = without_mistakes(theirs, std::mem::take(&mut self.missing_caps), till);
        let ours = std::mem::take(&mut self.ours.engine.log);
        assert_eq!(sorted(ours), sorted(theirs), "{about}");
        let [our_lists, their_lists] = [(&mut self.our_movie, &self.roots[0]), (&mut self.their_movie, &self.roots[1])]
            .map(|(movie, root)| ["playerListArray", "containerListArray"].map(|name| entries(movie, root, name)));
        // Handles only have to say what is the same.
        let handles = |lists: &[Vec<(u32, Seen)>; 2]| {
            let all: Vec<u32> = lists.iter().flatten().map(|(handle, _)| *handle).collect();
            all.iter().map(|handle| all.iter().position(|other| other == handle)).collect::<Vec<_>>()
        };
        for (ours, theirs) in our_lists.iter().zip(&their_lists) {
            for (place, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
                assert_eq!(ours.1, theirs.1, "{about}: {place}");
            }
            assert_eq!(ours.len(), theirs.len(), "{about}");
        }
        assert_eq!(handles(&our_lists), handles(&their_lists), "{about}");
        let ours = shown(&mut self.our_movie, &self.roots[0]);
        let theirs = shown(&mut self.their_movie, &self.roots[1]);
        compare(&ours, &theirs, about);

        // What is dark behind brackets and caps goes with the menu, while a single thing is shown.
        let menu = &self.ours.menu;
        let parts = || SHARED.iter().chain(&COLORED).zip(menu.colored());
        assert_eq!(parts().count(), SHARED.len() + COLORED.len(), "the movie lacks some");
        let shaded = parts().filter(|(part, _)| part.look == Look::Shaded);
        let ours: Vec<_> = shaded.map(|(_, colored)| colored.backdrop().is_some()).collect();
        assert_eq!(ours, [super::shop::IS_SHADED.load(Relaxed); 3], "{about}");
        assert!(parts().all(|(part, colored)| colored.tint().is_some() == (part.look == Look::Hud)));
    }
}

/// The game goes over what changes hands in the order of a table of scattered entries. It also makes the lists anew more
/// often, after which the movie wants the same model again.
fn sorted(mut log: Vec<String>) -> Vec<String> {
    log.dedup_by(|next, last| next == last && next.starts_with("model"));
    let is_deed = |line: &String| line.starts_with("traded") || line.contains(" from ") || line.starts_with("pick up");
    let places: Vec<_> = log.iter().enumerate().filter(|(_, line)| is_deed(line)).map(|(place, _)| place).collect();
    if let (Some(first), Some(last)) = (places.first(), places.last()) {
        log[*first..=*last].sort_unstable();
    }
    log
}

/// What the game wants to do in vain or by mistake, and we do not: it also takes what the player buys out of the chest if
/// it was somewhere else, and wants the caps that are missing from a merchant who has just given all.
fn without_mistakes(log: Vec<String>, missing_caps: u32, till: u32) -> Vec<String> {
    let of_till = [CHEST, MERCHANT].map(|number| format!("from {number} to 0"));
    let in_vain = format!("{missing_caps} caps from {till} to {PLAYER}");
    let is_mistake = |line: &String| *line == in_vain || of_till.iter().any(|end| line.ends_with(end));
    log.into_iter().filter(|line| !is_mistake(line)).collect()
}

/// The entries of a list in a movie: the number by which the movie finds each, and the rest.
fn entries(movie: &mut Running, root: &Object, name: &str) -> Vec<(u32, Seen)> {
    const NAMES: [&str; 11] = [
        "text",
        "count",
        "barterCount",
        "equipState",
        "filterFlag",
        "favorite",
        "isLegendary",
        "taggedForSearch",
        "isBetterThanEquippedItem",
        "enabled",
        "inContainer",
    ];
    let list = movie.member(root, name).object().unwrap_or_else(|| panic!("no {name}")).clone();
    let entries = items(movie, &list);
    let read = |entry: Value| {
        let entry = entry.object().unwrap();
        let mut seen: Vec<_> = NAMES.map(|name| (name, Seen::Simple(movie.member(entry, name)))).into();
        for list in ["stackArray", "ItemCardInfoList"] {
            let Value::Object(values) = movie.member(entry, list) else { continue };
            for value in items(movie, &values) {
                seen.push((
                    list,
                    match &value {
                        Value::Object(row) => super::movies::members(movie, row, &["text", "value", "difference"]),
                        other => Seen::Simple(other.clone()),
                    },
                ));
            }
        }
        (movie.member(entry, "handle").unsigned(), Seen::Object(seen))
    };
    entries.into_iter().map(read).collect()
}

fn kind_of(question: Question) -> &'static str {
    match question {
        Question::Leave => "leave",
        Question::TakeBack => "take back",
        Question::Agree => "agree",
        Question::AgreeToLess => "agree to less",
        Question::Invest(_) => "invest",
    }
}

fn one_visit(shop: &Shop<'_>, round: u32, movies: [Running; 2], seen: &mut BTreeMap<String, u32>) {
    const STEPS: u32 = 25;
    let random = &mut Random::new(round);
    let goods = shop.goods(round, random, STEPS + 1);
    locked(&THEIRS).clear();
    let mut pair = Pair::new(shop, &goods, movies);

    let data = zeros(0x28);
    write(data, 0x18, MERCHANT);
    pair.tell_theirs(1, data);
    pair.tell_ours(MessageKind::Show, Payload::None);
    pair.advance(40);
    pair.compare(&format!("{round}: open"));
    for step in 0..STEPS {
        // With an empty basket, the player can invest without losing anything.
        let name = if step == 0 && round % 2 == 0 {
            pair.call("confirmInvest", &[]);
            "invest first".to_owned()
        } else {
            one_step(&mut pair, random)
        };
        *seen.entry(name.clone()).or_default() += 1;
        pair.compare(&format!("{round} {step}: {name}"));
        if let Some(question) = pair.ours.engine.question {
            // The game forgets what the player wanted to buy, but not that they pay for it.
            let loses_things = matches!(question, Question::Invest(_))
                && pair.ours.menu.basket().chosen().iter().any(|chosen| chosen.owner == Side::Container);
            let is_yes = random.below(4) > 0 && !loses_things;
            pair.answer(is_yes);
            *seen.entry(format!("{} {is_yes}", kind_of(question))).or_default() += 1;
            pair.compare(&format!("{round} {step}: {question:?} {is_yes}"));
        }
        if pair.end_inspecting() {
            *seen.entry("end of inspecting".to_owned()).or_default() += 1;
            pair.compare(&format!("{round} {step}: end of inspecting"));
        }
        pair.advance(1);
        pair.hand_out();
        pair.advance(2);
        pair.compare(&format!("{round} {step}: after {name}"));
    }
    pair.tell_theirs(3, 0);
    pair.tell_ours(MessageKind::Hide, Payload::None);
    MENU.store(0, Relaxed);
}

/// Does something with both, and says what.
fn one_step(pair: &mut Pair<'_, '_>, random: &mut Random) -> String {
    let side = random.below(2) as usize;
    let root = pair.roots[0].clone();
    let count = entries(&mut pair.our_movie, &root, ["playerListArray", "containerListArray"][side]).len();
    let place: Value = (random.below(count as u32 + 2) as i32 - 1).into();
    let is_inside: Value = (side == 1).into();
    let chosen = [place.clone(), is_inside.clone()];
    let tab: Value = random.below(8).into();
    let (name, arguments) = match random.below(27) {
        0..=10 => {
            // No movie asks for none.
            let amount = 1 + random.below(6);
            let amount = if random.below(2) == 0 { amount.into() } else { Value::Integer(amount as i32) };
            ("transferItem", vec![place, amount, is_inside])
        }
        11 | 12 => {
            pair.press("XButton");
            return "XButton".to_owned();
        }
        13 => {
            let buttons = ["Cancel", "YButton", "L3", "R3", "RShoulder", "Accept"];
            let button = buttons[random.below(buttons.len() as u32) as usize];
            pair.press(button);
            return button.to_owned();
        }
        14 => {
            let side = [Side::Player, Side::Container][side];
            // With things in the basket, the game mixes up the places of entries.
            let is_empty = pair.ours.menu.basket().is_empty();
            let both = if side == Side::Player { &pair.ours.engine.goods.own } else { pair.ours.engine.offer() };
            let held = both.ours.held().iter().map(|held| held.object());
            let changed = held.filter(|_| is_empty && random.below(4) == 0).collect();
            pair.tell_changes(side, changed);
            return "a change".to_owned();
        }
        15 => ("sortItems", vec![is_inside, tab, (random.below(2) == 0).into()]),
        16 => ("updateSortButtonLabel", vec![is_inside, tab]),
        17 | 18 => ("getItemValue", chosen.into()),
        19 => ("show3D", chosen.into()),
        20 | 24..=26 => ("confirmInvest", vec![]),
        21 => ("PlaySound", vec!["UIMenuOK".into()]),
        22 => (["getSelectedItemEquippable", "getSelectedItemEquipped"][side], chosen.into()),
        _ => {
            for (movie, root) in [(&mut pair.our_movie, &pair.roots[0]), (&mut pair.their_movie, &pair.roots[1])] {
                movie.set_member(root, "selectedIndex", place.clone());
            }
            return "selection".to_owned();
        }
    };
    if std::env::var_os("F4_SHOW").is_some() {
        println!("{name} {arguments:?} {:?}", pair.ours.menu.basket());
    }
    pair.call(name, &arguments);
    name.to_owned()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn trade_goes_the_same() {
    /// Scaleform has no room for many more movies at a time.
    const AT_ONCE: u32 = 4;

    let mut seen = BTreeMap::new();
    // Once a shop has the game, nobody can ask it.
    functions();
    let first = std::env::var("F4_FROM").map_or(0, |from| from.parse().unwrap());
    for start in (first..first + rounds(32)).step_by(AT_ONCE as usize) {
        let mut movies = open_pairs(FILE, AT_ONCE);
        with_shop(|shop| {
            for round in start..start + AT_ONCE {
                one_visit(shop, round, movies.pop().unwrap(), &mut seen);
            }
        });
    }
    println!("{seen:?}");
    // Other visits, which somebody asks for with `F4_FROM`, can lack a question.
    if first == 0 {
        let has_seen = |start: &str| seen.keys().any(|step| step.starts_with(start));
        for question in
            [Question::Leave, Question::TakeBack, Question::Agree, Question::AgreeToLess, Question::Invest(0)]
        {
            assert!(has_seen(&format!("{} true", kind_of(question))), "nobody agreed to {question:?}");
        }
        assert!(has_seen("end of inspecting"));
    }
}
