//! The rest of the game for the port's menus: the room, and a log of what they want.

use std::sync::{Arc, LazyLock, atomic::Ordering::Relaxed};

use f4_core::formulas::items::Scrapping;
use f4_forms::{
    Any, Form, FormId, Forms, Link,
    actor_value::ActorValue,
    combat::DamageType,
    component::Component,
    draw::{Conditions, Taken},
    equipment::Ammo,
    instance::{Assembly, Buildable, MadeArmor, MadeWeapon},
    keyword::Keyword,
    magic::{AppliedEffect, Enchantment, MagicEffect},
    perk::Perk,
};
use f4_gameplay::{
    crafting::{
        BenchForms, Catalog, Needs,
        bench::Bench,
        parts::{Offer as GivenPart, PlayerParts, Subject as PartSubject},
        recipes,
        scrap::{can_be_scrapped, scrap},
        stock::Stock,
        tags::Tags,
        title_of,
    },
    inventory::{
        Inventory, Marks, Particulars, Stack, Then,
        moving::{Event as Moving, Exchange, Holder, HolderKind, Supply},
    },
    progress::{Bench as Workplace, Deed as Doing, Earnings},
    workbench::{Chosen, Rules, Stocked, Workbench, places::ShownForms},
};
use f4_ui::{
    buttons::Request,
    items::{
        Judge, KnownForms, Thing,
        card::{Numbers, Ratings},
    },
    menus::{
        cooking,
        lock::BarHost,
        power_armor::{self, RepairTexts},
        workbench::{
            Choice, Host, Kind, Need, NeededPerk, Pace, Texts, View, WorkSound,
            confirm::{About, Amount, Question},
            parts::{Fitted, Offer, Offers, PartTexts, PartsHost, Place, Selected, Things, Trial},
        },
    },
    objects::color::GameColors,
};
use f4_world::{Message, MessageKind};

use super::{
    border::some_colors,
    loaded::Loaded,
    player::{Both, Player, magic_cost},
    room::{
        BENCH, CHEST, HAS_MODEL, IS_SEATED, KITCHEN_SOUND, LABORATORY_SOUND, PLAYER, SMITHY_SOUND, Stocks,
        description_of, has_perk, judge,
    },
};

/// See the module.
pub struct Engine {
    pub loaded: &'static Loaded,
    pub catalog: Catalog<'static>,
    known: KnownForms,
    kind: Kind,
    labels: Vec<Link<Keyword>>,
    pub stocks: Stocks,
    /// What can be used, as the game last looked at it.
    bench: Bench,
    tags: Tags,
    menu: recipes::Menu<'static>,
    offers: Vec<recipes::Offer<'static>>,
    part_offers: Vec<GivenPart<'static>>,
    /// What is on the frame since somebody last looked at it.
    frame: Option<String>,
    /// The part that the player tries, with which the piece is shown.
    pub trying: Option<Fitted>,
    /// Whether the player is asked about a part that the piece is shown without.
    pub asks_for_other: bool,
    is_heard: bool,
    pub question: Option<Question>,
    pub log: Vec<String>,
}

/// The player of `item_cards`, but for what they look for, which these tests change.
struct Seeker<'a> {
    player: Player<'a>,
    tags: &'a Tags,
}

impl Judge for Seeker<'_> {
    fn damage(&self, weapon: &MadeWeapon<'_>, health: Option<f32>) -> f32 {
        self.player.damage(weapon, health)
    }

    fn rate(&self, weapon: &MadeWeapon<'_>) -> f32 {
        self.player.rate(weapon)
    }

    fn range(&self, weapon: &MadeWeapon<'_>) -> f32 {
        self.player.range(weapon)
    }

    fn accuracy(&self, weapon: &MadeWeapon<'_>) -> f32 {
        self.player.accuracy(weapon)
    }

    fn added_damage_factor(&self, weapon: &MadeWeapon<'_>) -> f32 {
        self.player.added_damage_factor(weapon)
    }

    fn damage_type_factor(&self, weapon: &MadeWeapon<'_>, kind: Link<DamageType>) -> f32 {
        self.player.damage_type_factor(weapon, kind)
    }

    fn enchantment_strength(&self, enchantment: Link<Enchantment>, magnitude: f32) -> f32 {
        self.player.enchantment_strength(enchantment, magnitude)
    }

    fn armor_factor(&self) -> f32 {
        self.player.armor_factor()
    }

    fn armor_bonus(&self, armor: &MadeArmor<'_>, health: f32) -> f32 {
        self.player.armor_bonus(armor, health)
    }

    fn armor_rating(&self, armor: &MadeArmor<'_>, rating: f32) -> f32 {
        self.player.armor_rating(armor, rating)
    }

    fn is_in_power_armor(&self) -> bool {
        self.player.is_in_power_armor()
    }

    fn shots(&self, ammo: Link<Ammo>) -> u32 {
        self.player.shots(ammo)
    }

    fn has_loaded_things(&self) -> bool {
        self.player.has_loaded_things()
    }

    fn is_affected(&self, effect: &AppliedEffect, base: &MagicEffect) -> bool {
        self.player.is_affected(effect, base)
    }

    fn changed_value(&self, effect: &AppliedEffect) -> Option<Link<ActorValue>> {
        self.player.changed_value(effect)
    }

    fn effect(&self, magic: FormId, effect: &AppliedEffect, base: &MagicEffect) -> [f32; 2] {
        self.player.effect(magic, effect, base)
    }

    fn description(&self, effect: &AppliedEffect, strength: [f32; 2]) -> String {
        self.player.description(effect, strength)
    }

    fn is_tagged(&self, component: Link<Component>) -> bool {
        self.tags.has(component.id)
    }
}

/// No recipe here takes or makes anything by chance.
struct NoChance;

impl Supply for NoChance {
    fn assemble(&mut self, _: FormId, _: Option<&Conditions>) -> Option<Assembly> {
        None
    }

    fn draw(&mut self, list: FormId, _: u16, _: u16) -> Vec<Taken<'_>> {
        panic!("a recipe takes something from {list}")
    }
}

fn links(needs: &[Amount]) -> Vec<(Link<Any>, u32)> {
    needs.iter().map(|(object, count)| (Link::new(*object), *count)).collect()
}

fn amounts(needs: &[(Link<Any>, u32)]) -> Vec<Amount> {
    needs.iter().map(|(object, count)| (object.id, *count)).collect()
}

impl Engine {
    pub fn new(loaded: &'static Loaded, kind: Kind, labels: &[FormId], stocks: Stocks, tags: Tags) -> Self {
        let catalog = Catalog::new(&loaded.forms, BenchForms::find(&loaded.forms));
        Self {
            loaded,
            known: KnownForms::find(&loaded.forms),
            kind,
            labels: labels.iter().copied().map(Link::new).collect(),
            stocks,
            bench: Bench::new([], &catalog),
            catalog,
            tags,
            menu: recipes::Menu::default(),
            offers: Vec::new(),
            part_offers: Vec::new(),
            frame: None,
            trying: None,
            asks_for_other: false,
            is_heard: false,
            question: None,
            log: Vec::new(),
        }
    }

    pub fn log(&mut self, text: impl Into<String>) {
        self.log.push(text.into());
    }

    /// Shows the frame with what is new on it, which the game does once in each frame.
    pub fn draw(&mut self) {
        if let Some(frame) = self.frame.take() {
            self.log("no glow");
            self.log(frame);
        }
    }

    /// A thing of the player, as it is and with a part.
    fn particulars(&self, item: Selected) -> Option<&Stack> {
        self.stocks.player.ours.get(item.object)?.stacks().get(usize::from(item.stack))
    }

    fn with_part(&self, trial: Trial) -> Option<Particulars> {
        let mut particulars = self.particulars(trial.item)?.particulars.clone();
        if let Some(fitted) = trial.part {
            let subject = PartSubject::new(trial.item.object, &particulars, &self.catalog)?;
            let offer = GivenPart {
                part: self.loaded.forms.parts.get(fitted.part)?,
                rank: fitted.rank,
                recipe: None,
                ingredients: vec![],
                perks: vec![],
                loose: None,
            };
            subject.attach(&offer, &mut particulars, &PlayerParts::default(), &self.catalog);
        }
        Some(particulars)
    }

    fn view<'a>(&'a self, seeker: &'a Seeker<'_>) -> View<'a> {
        static RATINGS: LazyLock<Ratings> = LazyLock::new(Ratings::default);
        static NUMBERS: LazyLock<Numbers> = LazyLock::new(Numbers::default);
        View {
            judge: seeker,
            forms: &self.loaded.forms,
            known: &self.known,
            ratings: &RATINGS,
            numbers: &NUMBERS,
            at_most: "Max %s",
        }
    }

    /// Writes down what a question is, as [`super::room`] does it for the game's.
    pub fn take_question(&mut self) -> Option<String> {
        let Question { text, accept, about } = self.question.take()?;
        let (kind, about) = match about {
            About::Nothing => (0, String::new()),
            About::Cost { needs, used } => (1, format!("{needs:?} {used:?}")),
            About::Gain { .. } => (2, "gain".to_owned()),
            About::Lack { .. } => (3, "lack".to_owned()),
        };
        Some(format!("{kind} {text} {accept} {about}"))
    }

    /// The perks that something takes, as the menu shows them.
    fn needed_perks(&self, perks: &[recipes::NeededPerk]) -> Vec<NeededPerk> {
        let forms = &self.loaded.forms;
        let needed = |needed: &recipes::NeededPerk| {
            let &recipes::NeededPerk { lowest, rank } = needed;
            let next = |perk: &&'static Form<Perk>| {
                let next = forms.perks.get(perk.data.next?.id)?;
                (next.id != lowest.id).then_some(next)
            };
            let chain = std::iter::successors(forms.perks.get(lowest.id), next);
            let held = (1..).zip(chain).filter(|(_, perk)| has_perk(perk.id)).map(|(rank, _)| rank).last();
            NeededPerk {
                perk: lowest.id,
                title: forms.get(lowest).and_then(|perk| perk.data.title.as_deref()).unwrap_or_default().into(),
                rank,
                is_missing: held.unwrap_or(0) < rank,
            }
        };
        perks.iter().map(needed).collect()
    }

    /// Does something at the workbench, and writes down what was moved.
    fn work<R>(
        &mut self,
        action: impl FnOnce(&mut Workbench<'_>, &mut Bench, &Rules<'_>, &mut Exchange<'_>) -> R,
    ) -> R {
        let holder = |id, kind| Holder { id: FormId(id), base: FormId(id), kind, owner: None, level: 1 };
        let Stocks { player, bench, chest } = &mut self.stocks;
        let stocked = |id, both| {
            let both: &mut Both = both;
            Stocked { holder: holder(id, HolderKind::Container), inventory: &mut both.ours }
        };
        let mut containers = vec![stocked(BENCH, bench)];
        containers.extend(chest.as_mut().map(|chest| stocked(CHEST, chest)));
        let mut workbench = Workbench {
            player: Stocked { holder: holder(PLAYER, HolderKind::Living), inventory: &mut player.ours },
            rest_goes_to: Some(containers.len() - 1),
            containers,
            uses_own_things: true,
        };
        let rules = Rules {
            catalog: &self.catalog,
            parts: PlayerParts::default(),
            scrapping: Scrapping::default(),
            magic_cost: &magic_cost,
        };
        let mut events = Vec::new();
        let exchange = &mut Exchange { forms: &self.loaded.forms, supply: &mut NoChance, events: &mut events };
        let result = action(&mut workbench, &mut self.bench, &rules, exchange);
        // What is taken from several stacks is one deed in the game.
        let mut taken: Option<(FormId, FormId, u32)> = None;
        for event in events {
            let Moving::Moved(moved) = event else { continue };
            let (object, count) = (moved.object, moved.count);
            match (moved.from, moved.to) {
                (Some(from), None) => match &mut taken {
                    Some((last, other, sum)) if (*last, *other) == (from, object) => *sum += count,
                    _ => {
                        self.end_taking(taken.replace((from, object, count)));
                    }
                },
                (None, Some(to)) => {
                    self.end_taking(taken.take());
                    self.log(format!("{object} x{count} to {}", to.0));
                }
                other => panic!("nobody gives anything to anybody here: {other:?}"),
            }
        }
        self.end_taking(taken);
        result
    }

    fn end_taking(&mut self, taken: Option<(FormId, FormId, u32)>) {
        if let Some((from, object, count)) = taken {
            self.log(format!("{object} x{count} from {}", from.0));
        }
    }
}

impl BarHost for Engine {
    fn colors(&self) -> GameColors {
        some_colors()
    }

    // The menu with the bar is not part of these tests.
    fn ask_bar(&mut self, _: Request) {}
}

impl Host for Engine {
    fn kind(&self) -> Kind {
        self.kind
    }

    fn renew_stock(&mut self) {
        let Stocks { player, bench, chest } = &self.stocks;
        let all = [Some(bench), chest.as_ref(), Some(player)];
        self.bench.refresh(all.into_iter().flatten().map(|both| &both.ours), &self.catalog);
    }

    fn forms(&self) -> &Forms {
        &self.loaded.forms
    }

    fn look_up(&mut self, needs: &[Amount]) -> Vec<Need> {
        let links = links(needs);
        self.bench.choose(&Needs::new(&links), &self.catalog);
        let need = |&(object, count): &(Link<Any>, u32)| Need {
            object: object.id,
            count,
            available: self.bench.stock().amount_of(object, &self.catalog),
            is_tagged: self.tags.has(object.id),
        };
        links.iter().map(need).collect()
    }

    fn cost(&mut self, needs: &[Amount]) -> Vec<Amount> {
        self.bench.choose(&Needs::new(&links(needs)), &self.catalog).things
    }

    fn can_tag(&self, needs: &[Amount]) -> bool {
        self.tags.action(&Needs::new(&links(needs)), self.bench.stock(), &self.catalog).is_some()
    }

    fn tag(&mut self, needs: &[Amount]) {
        self.tags.press(&Needs::new(&links(needs)), self.bench.stock(), &self.catalog);
    }

    fn texts(&self) -> Texts<'_> {
        Texts {
            language: "en",
            leave: "Exit Workbench?",
            nothing: "None",
            cannot_build: "You lack the requirements to create this item.",
        }
    }

    fn pace(&self) -> Pace {
        Pace::default()
    }

    fn send(&mut self, message: Message) {
        let number = match message.kind {
            MessageKind::Show => 1,
            MessageKind::Hide => 3,
            other => panic!("menus of workbenches do not send {other:?}"),
        };
        self.log(format!("message {number} to {}", message.menu));
    }

    fn ask(&mut self, question: Question) {
        let is_tried = |given: &&GivenPart<'_>| {
            self.trying.is_some_and(|tried| given.part.id == tried.part && given.rank == tried.rank)
        };
        let tried = self.part_offers.iter().find(is_tried).and_then(|given| given.part.data.title.as_deref());
        let is_about_it = tried.is_some_and(|title| question.text.starts_with(&format!("$$Make {title}")));
        self.asks_for_other = question.accept.as_ref() == "$MAKE" && !is_about_it;
        assert!(self.question.replace(question).is_none());
    }

    fn play(&mut self, sound: &str) {
        self.log(format!("play {sound}"));
    }

    fn tell(&mut self, text: &str) {
        self.log(format!("tell {text}"));
    }

    fn refuse(&mut self) {
        self.log("refuse");
    }

    fn teach(&mut self, event: &'static str) {
        self.log(format!("teach {event}"));
    }

    fn set_shown(&mut self, is_shown: bool) {
        self.log(format!("shown {is_shown}"));
    }

    fn play_used(&mut self, part: FormId, is_last: bool) {
        self.log(format!("used {part} {is_last}"));
    }

    fn start_work(&mut self, sound: WorkSound) {
        self.is_heard = true;
        let sound = match sound {
            WorkSound::Cooking => KITCHEN_SOUND,
            WorkSound::Chemistry => LABORATORY_SOUND,
            WorkSound::Smithing => SMITHY_SOUND,
        };
        self.log(format!("work {sound}"));
    }

    fn stop_work(&mut self) {
        if std::mem::take(&mut self.is_heard) {
            self.log("no work");
        }
    }

    fn open_stage(&mut self) {
        self.log("stage true");
    }

    fn close_stage(&mut self) {
        self.log("no glow");
        self.log("stage false");
    }

    fn has_model(&self) -> bool {
        HAS_MODEL.load(Relaxed)
    }

    fn keep_place(&mut self) {
        self.log("keep place");
    }

    fn hold_model(&mut self, is_held: bool) {
        self.log(format!("hold {is_held}"));
    }

    fn stop_glow(&mut self) {
        self.log("no glow");
    }

    fn is_seated(&self) -> bool {
        IS_SEATED.load(Relaxed)
    }

    fn stand_up(&mut self) {
        self.log("stand up");
    }
}

impl cooking::Host for Engine {
    fn categories(&mut self) -> Vec<Arc<str>> {
        self.menu = recipes::Menu::of(&self.labels, &judge, &self.loaded.forms);
        let title = |category: &&Form<Keyword>| category.data.title.clone().unwrap_or_default().into();
        self.menu.categories.iter().map(title).collect()
    }

    fn recipes(&mut self, category: usize) -> Vec<Choice> {
        let forms = &self.loaded.forms;
        let category = Link::new(self.menu.categories[category].id);
        self.offers = self.menu.offers(category, &mut NoChance, &self.catalog);
        let choice = |offer: &recipes::Offer<'_>| Choice {
            product: offer.product,
            title: title_of(offer.product, forms).into(),
            description: description_of(offer.product, forms).unwrap_or_default().into(),
            can_be_made: offer.can_be_made(&self.bench, &judge, &self.catalog),
            is_tagged: false,
            perks: self.needed_perks(&offer.perks),
            needs: Some(amounts(&offer.ingredients)),
        };
        self.offers.iter().map(choice).collect()
    }

    fn cook(&mut self, recipe: usize) {
        let offer = self.offers[recipe].clone();
        let built = self.work(|workbench, bench, rules, exchange| workbench.cook(&offer, bench, rules, exchange));
        let worth = built.expect("there is enough for it").worth;
        let points = worth.map_or(0.0, |worth| Earnings::default().points(Doing::Making(Workplace::Cooking, worth)));
        if points > 0.0 {
            self.log(format!("learn {points}"));
        }
        self.log(format!("made by {}", offer.recipe.id));
    }

    fn look_at<R>(&self, product: FormId, action: impl FnOnce(&Thing<'_>, &View<'_>) -> R) -> Option<R> {
        let forms = &self.loaded.forms;
        let mut one = Inventory::default();
        one.add(product, Stack::new(1, Particulars::default()), forms);
        let one = Both { ours: one, theirs: 0 };
        let things = one.things(forms);
        let view = View {
            judge: &Seeker { player: Player { forms, own: &self.stocks.player.ours }, tags: &self.tags },
            forms,
            known: &self.known,
            ratings: &Ratings::default(),
            numbers: &Numbers::default(),
            at_most: "Max %s",
        };
        things.first().map(|thing| action(thing, &view))
    }

    fn show_model(&mut self, product: Option<FormId>) {
        self.log(product.map_or("no model".to_owned(), |product| format!("model {product}")));
    }
}

/// The parts that something has, with their ranks.
fn parts_of(particulars: &Particulars) -> Vec<(FormId, u8)> {
    let parts = particulars.assembly.iter().flat_map(|assembly| &assembly.parts);
    parts.map(|attached| (attached.part.id, attached.rank)).collect()
}

/// A single thing for menus.
fn one_of(object: FormId, particulars: Particulars, forms: &Forms) -> Both {
    let mut one = Inventory::default();
    one.add(object, Stack::new(1, particulars), forms);
    Both { ours: one, theirs: 0 }
}

impl PartsHost for Engine {
    fn look<R>(&self, action: impl FnOnce(&Things<'_>) -> R) -> R {
        let forms = &self.loaded.forms;
        let player = &self.stocks.player;
        let own = player.things(forms);
        let of = |thing: &Thing<'_>| &player.ours.get(thing.object.id()).unwrap().stacks()[usize::from(thing.stack)];
        let bench = Stock::of([&self.stocks.bench.ours], &self.catalog);
        let has_places = |thing: &Thing<'_>| {
            let object = thing.object.id();
            let subject = PartSubject::new(object, &of(thing).particulars, &self.catalog);
            let own = Buildable::find(forms, object).map_or(&[][..], |object| object.attach_points);
            subject.is_some_and(|subject| {
                own.iter().flatten().any(|place| subject.shows(*place, &bench, &judge, &self.catalog))
            })
        };
        let seeker = Seeker { player: Player { forms, own: &player.ours }, tags: &self.tags };
        action(&Things {
            own: &own,
            looks_same: &|one, other| of(one).particulars.looks_like(&of(other).particulars, forms),
            has_places: &has_places,
            is_tagged: &|object| self.tags.marks(object, &self.catalog),
            is_in_jail: false,
            one_cap: "Bottle Cap",
            view: self.view(&seeker),
        })
    }

    fn compare<R>(&self, trial: Trial, action: impl FnOnce([&Thing<'_>; 2], &View<'_>) -> R) -> Option<R> {
        let forms = &self.loaded.forms;
        let object = trial.item.object;
        let now = one_of(object, self.particulars(trial.item)?.particulars.clone(), forms);
        let tried = one_of(object, self.with_part(trial)?, forms);
        let [now, tried] = [&now, &tried].map(|both| both.things(forms));
        let seeker = Seeker { player: Player { forms, own: &self.stocks.player.ours }, tags: &self.tags };
        Some(action([now.first()?, tried.first()?], &self.view(&seeker)))
    }

    fn places(&self, trial: Trial) -> Vec<Place> {
        let forms = &self.loaded.forms;
        let Some(particulars) = self.with_part(trial) else { return Vec::new() };
        let Some(tried) = PartSubject::new(trial.item.object, &particulars, &self.catalog) else { return Vec::new() };
        let shown = ShownForms::find(forms);
        let places = tried.places(self.bench.stock(), &judge, &shown, &self.catalog);
        let part_at = |place: Link<Keyword>| {
            let parts = particulars.assembly.iter().flat_map(|assembly| &assembly.parts);
            let mut there = parts.filter(|attached| {
                !attached.is_disabled
                    && forms.get(attached.part).is_some_and(|part| part.data.attach_point == Some(place))
            });
            there.next().map(|attached| Fitted { part: attached.part.id, rank: attached.rank })
        };
        let place = |place: Link<Keyword>| Place {
            label: place.id,
            title: forms.get(place).and_then(|place| place.data.title.as_deref()).unwrap_or_default().into(),
            part: part_at(place),
        };
        places.into_iter().map(place).collect()
    }

    fn offers(&mut self, item: Selected, place: FormId) -> Offers {
        let forms = &self.loaded.forms;
        let Some(stack) = self.particulars(item) else { return Offers::default() };
        let Some(subject) = PartSubject::new(item.object, &stack.particulars, &self.catalog) else {
            return Offers::default();
        };
        let rules = PlayerParts::default();
        let given = subject.offers(Link::new(place), self.bench.stock(), &rules, &judge, &mut NoChance, &self.catalog);
        let offer = |offer: &GivenPart<'_>| Offer {
            fitted: Fitted { part: offer.part.id, rank: offer.rank },
            is_loose: offer.loose.is_some(),
            choice: Choice {
                product: offer.part.id,
                title: offer.part.data.title.as_deref().unwrap_or_default().into(),
                description: description_of(offer.part.id, forms).unwrap_or_default().into(),
                can_be_made: offer.can_be_made(&self.bench, &judge, &self.catalog),
                is_tagged: false,
                perks: self.needed_perks(&offer.perks),
                needs: offer.recipe.map(|_| amounts(&offer.ingredients)),
            },
        };
        let offers = Offers { parts: given.parts.iter().map(offer).collect(), has_none: given.none.is_some() };
        self.part_offers = given.parts;
        offers
    }

    fn rank_suffix(&self, rank: u8) -> &str {
        const SUFFIXES: [&str; 11] = ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
        SUFFIXES.get(usize::from(rank)).copied().unwrap_or("XX")
    }

    fn show_trial(&mut self, trial: Option<Trial>) {
        self.trying = trial.and_then(|trial| trial.part);
        let tried = trial.and_then(|trial| Some((trial.item.object, parts_of(&self.with_part(trial)?))));
        self.frame = Some(tried.map_or("frame".to_owned(), |(object, parts)| format!("frame with {object} {parts:?}")));
    }

    fn attach(&mut self, item: Selected, offer: &Offer) -> u16 {
        self.trying = None;
        let forms = &self.loaded.forms;
        let is_this = |given: &&GivenPart<'_>| given.part.id == offer.fitted.part && given.rank == offer.fitted.rank;
        let given = self.part_offers.iter().find(is_this).expect("it was offered").clone();
        let is_on_frame = self.particulars(item).unwrap().marks.contains(Marks::IS_TEMPORARY);
        let trial = Trial { item, part: Some(offer.fitted) };
        let after = self.with_part(trial).unwrap();
        let chosen = Chosen { object: item.object, stack: usize::from(item.stack) };
        let built =
            self.work(|workbench, bench, rules, exchange| workbench.build(chosen, &given, bench, rules, exchange));
        self.log(format!("modded {} with {}", item.object, offer.fitted.part));
        if let Some(worth) = built.expect("it can be made").worth {
            let points = Earnings::default().points(Doing::Making(Workplace::Mods, worth));
            if points > 0.0 {
                self.log(format!("learn {points}"));
            }
            self.log(format!("made by {}", given.recipe.unwrap().id));
        }
        if is_on_frame {
            self.change_on_frame(item.object, |particulars| *particulars = after.clone());
        }
        let stacks = self.stocks.player.ours.get(item.object).unwrap().stacks();
        stacks.iter().position(|stack| stack.particulars.looks_like(&after, forms)).unwrap() as u16
    }

    fn gains(&self, item: Selected) -> Option<Vec<Amount>> {
        let particulars = &self.particulars(item)?.particulars;
        if !can_be_scrapped(item.object, particulars, &self.catalog) {
            return None;
        }
        let assembly = particulars.assembly.as_ref();
        Some(scrap(item.object, assembly, &Scrapping::default(), &|share| share, &self.catalog))
    }

    fn take_apart(&mut self, item: Selected) {
        let chosen = Chosen { object: item.object, stack: usize::from(item.stack) };
        self.work(|workbench, bench, rules, exchange| {
            workbench.take_apart(chosen, bench, &|share| share, rules, exchange)
        });
        self.log("scrapped");
    }

    fn part_texts(&self) -> PartTexts<'_> {
        PartTexts { scrap: "Scrap item?", cannot_scrap: "This item cannot be scrapped" }
    }
}

impl Engine {
    /// Changes the piece on the frame.
    fn change_on_frame(&mut self, object: FormId, change: impl Fn(&mut Particulars)) {
        let forms = &self.loaded.forms;
        let frame = &mut self.stocks.bench.ours;
        let Some(stack) = frame.get(object).map(|held| held.stacks()[0].clone()) else { return };
        frame.remove(object, 0, 1, Then::Join, forms);
        let mut stack = Stack { count: 1, ..stack };
        change(&mut stack.particulars);
        frame.add(object, stack, forms);
    }
}

impl power_armor::Host for Engine {
    fn borrow_pieces(&mut self, is_open: bool) {
        let forms = &self.loaded.forms;
        let Stocks { player, bench, .. } = &mut self.stocks;
        player.ours.remove_where(|stack| stack.marks.contains(Marks::IS_TEMPORARY), forms);
        if !is_open {
            self.log("frame");
            return;
        }
        for held in bench.ours.held().iter().filter(|held| forms.armor.get(held.object()).is_some()) {
            for stack in held.stacks() {
                let marks = stack.marks | Marks::IS_TEMPORARY;
                player.ours.add(held.object(), Stack { marks, ..stack.clone() }, forms);
            }
        }
    }

    fn repair(&self, piece: FormId) -> Option<Choice> {
        let forms = &self.loaded.forms;
        let recipe = self.catalog.recipe_for(piece)?;
        let needs: Vec<_> = recipe.data.ingredients.iter().map(|(need, count)| (*need, *count)).collect();
        Some(Choice {
            product: piece,
            title: title_of(piece, forms).into(),
            can_be_made: recipe.data.conditions.hold(judge) && self.bench.has(&Needs::new(&needs), &self.catalog),
            needs: Some(amounts(&needs)),
            ..Choice::default()
        })
    }

    fn make_whole(&mut self, piece: Selected) {
        let is_on_frame = self.particulars(piece).unwrap().marks.contains(Marks::IS_TEMPORARY);
        let chosen = Chosen { object: piece.object, stack: usize::from(piece.stack) };
        let built = self.work(|workbench, bench, rules, exchange| workbench.repair(chosen, bench, rules, exchange));
        built.expect("there is enough for it");
        if is_on_frame {
            self.change_on_frame(piece.object, |particulars| particulars.item.set_health(1.0));
        }
    }

    fn amount_in_frame(&self, object: FormId) -> u32 {
        Stock::of([&self.stocks.bench.ours], &self.catalog).amount_of(Link::new(object), &self.catalog)
    }

    fn mount(&mut self, piece: Selected) -> Option<u16> {
        let forms = &self.loaded.forms;
        let particulars = self.particulars(piece)?.particulars.clone();
        let Stocks { player, bench, .. } = &mut self.stocks;
        player.ours.remove(piece.object, usize::from(piece.stack), 1, Then::Join, forms);
        bench.ours.add(piece.object, Stack::new(1, particulars.clone()), forms);
        self.log(format!("{} x1 from {PLAYER}", piece.object));
        self.log(format!("{} {:?} to {BENCH}", piece.object, parts_of(&particulars)));
        self.log(format!("moved {}", piece.object));
        self.log(format!("sound of {} true", piece.object));
        power_armor::Host::borrow_pieces(self, true);
        let stacks = self.stocks.player.ours.get(piece.object)?.stacks();
        let is_this = |stack: &Stack| stack.marks.contains(Marks::IS_TEMPORARY) && stack.particulars == particulars;
        Some(stacks.iter().position(is_this)? as u16)
    }

    fn take_down(&mut self, piece: FormId) {
        let forms = &self.loaded.forms;
        let Stocks { player, bench, .. } = &mut self.stocks;
        let Some(stack) = bench.ours.get(piece).map(|held| held.stacks()[0].clone()) else { return };
        bench.ours.remove(piece, 0, 1, Then::Join, forms);
        player.ours.add(piece, Stack::new(1, stack.particulars.clone()), forms);
        self.log(format!("{piece} x1 from {BENCH}"));
        self.log(format!("{piece} {:?} to {PLAYER}", parts_of(&stack.particulars)));
        self.log(format!("moved {piece}"));
        self.log(format!("sound of {piece} false"));
        power_armor::Host::borrow_pieces(self, true);
    }

    fn repair_texts(&self) -> RepairTexts<'_> {
        RepairTexts {
            is_whole: "This item does not need to be repaired.",
            cannot_repair: "You lack the requirements to repair this item.",
            is_broken: "You must repair this item before equipping it.",
        }
    }
}
