//! The rest of the game for the port's menus: the room, and a log of what they want.

use std::sync::{Arc, atomic::Ordering::Relaxed};

use f4_core::formulas::items::Scrapping;
use f4_forms::{
    Any, Form, FormId, Forms, Link,
    actor_value::ActorValue,
    combat::DamageType,
    component::Component,
    draw::{Conditions, Taken},
    equipment::Ammo,
    instance::Assembly,
    instance::{MadeArmor, MadeWeapon},
    keyword::Keyword,
    magic::{AppliedEffect, Enchantment, MagicEffect},
    perk::Perk,
};
use f4_gameplay::{
    crafting::{BenchForms, Catalog, Needs, bench::Bench, parts::PlayerParts, recipes, tags::Tags, title_of},
    inventory::{
        Inventory, Particulars, Stack,
        moving::{Event as Moving, Exchange, Holder, HolderKind, Supply},
    },
    progress::{Bench as Place, Deed as Doing, Earnings},
    workbench::{Rules, Stocked, Workbench},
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
        workbench::{
            Choice, Host, Kind, Need, NeededPerk, Pace, Texts, View, WorkSound,
            confirm::{About, Amount, Question},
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
            is_heard: false,
            question: None,
            log: Vec::new(),
        }
    }

    pub fn log(&mut self, text: impl Into<String>) {
        self.log.push(text.into());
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
            not_enough: "You lack the components to build this item.",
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
        let points = worth.map_or(0.0, |worth| Earnings::default().points(Doing::Making(Place::Cooking, worth)));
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
