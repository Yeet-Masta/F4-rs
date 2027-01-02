//! Changing the parts of things: what the menus for power armor, weapons, armor and robots have in common.
//!
//! At the left are the things of the player, and at the right the places for parts of the chosen one. When the player
//! chose a place, the parts for it come in the place of the things. Looking at one tries it: the thing is shown as if
//! it had that part already.

use std::{cmp::Ordering, sync::Arc};

use f4_forms::{FormId, Forms, part::Part};

use super::{
    Amount, Choice, Host, View, WorkSound,
    confirm::{About, Question},
    station::{self, Asked, Bench, Station, create, set, tell},
};
use crate::{
    items::{
        Thing,
        card::Comparison,
        list::{Entry, List, Rules, is_listed},
        shown::Viewer,
    },
    menu::Reach,
    movie::Value,
    names::GameMenu,
    objects::{clear, push},
};

/// A stack of things that lies on the workbench.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selected {
    /// What it is.
    pub object: FormId,
    /// The place of its stack among those of the player.
    pub stack: u16,
}

/// A part with how good it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fitted {
    /// The part.
    pub part: FormId,
    /// Its rank, from 1. Loose parts that say nothing about it have 0.
    pub rank: u8,
}

/// Something on the workbench, perhaps as it would be with another part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trial {
    /// What lies there.
    pub item: Selected,
    /// The part that the player looks at.
    pub part: Option<Fitted>,
}

/// A place for parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The label by which parts name it.
    pub label: FormId,
    /// Its name.
    pub title: Arc<str>,
    /// The part that is there.
    pub part: Option<Fitted>,
}

/// A part that the player can put on.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    /// Which one it is, and how good.
    pub fitted: Fitted,
    /// Whether there is such a one as a loose part, which takes nothing.
    pub is_loose: bool,
    /// Its name without a suffix, and what making it takes. There is no recipe without needs: those parts can only be
    /// found.
    pub choice: Choice,
}

/// All parts for a place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offers {
    /// In the order of the list.
    pub parts: Vec<Offer>,
    /// Whether one of them only stands for having none there. It is not in the list.
    pub has_none: bool,
}

/// What a menu sees of the things of the player for a moment.
pub struct Things<'a> {
    /// All of them, with those that are only there as long as the menu is open. Stacks of the same form are beside each
    /// other.
    pub own: &'a [Thing<'a>],
    /// Whether two stacks of one kind look the same.
    pub looks_same: &'a dyn Fn(&Thing<'_>, &Thing<'_>) -> bool,
    /// Whether the workbench shows any place for parts that the form of a thing has.
    pub has_places: &'a dyn Fn(&Thing<'_>) -> bool,
    /// Whether the player looks for a thing, or for something that it is made of.
    pub is_tagged: &'a dyn Fn(FormId) -> bool,
    /// Whether the player is in jail.
    pub is_in_jail: bool,
    /// `sInventoryPlayerMoneySingularList`, the name of a single cap.
    pub one_cap: &'a str,
    /// What decides about cards.
    pub view: View<'a>,
}

/// Texts of the game's settings about things.
#[derive(Clone, Copy, Debug)]
pub struct PartTexts<'a> {
    /// `sScrapItem`, which asks whether the thing shall be taken apart.
    pub scrap: &'a str,
    /// `sCannotScrap`
    pub cannot_scrap: &'a str,
}

/// What menus that change parts need from the rest of the game.
pub trait PartsHost: Host {
    /// Does something with the things of the player.
    fn look<R>(&self, action: impl FnOnce(&Things<'_>) -> R) -> R;

    /// Looks at a thing as it is, and as it would be. Nothing if it is not there any more.
    fn compare<R>(&self, trial: Trial, action: impl FnOnce([&Thing<'_>; 2], &View<'_>) -> R) -> Option<R>;

    /// The places for parts that the workbench shows, in their order. A part can bring new ones.
    fn places(&self, trial: Trial) -> Vec<Place>;

    /// The parts for a place.
    fn offers(&mut self, item: Selected, place: FormId) -> Offers;

    /// What stands behind the name of a part for its rank: `sRankSuffix01` and so on.
    fn rank_suffix(&self, rank: u8) -> &str;

    /// Shows the model, or takes it away.
    fn show_trial(&mut self, trial: Option<Trial>);

    /// Puts a part on, and gives the place of the stack that the thing is in now.
    ///
    /// What it takes is gone, and the old part is a loose one of the player if there is such a thing. The player learns
    /// from it, unless they had a loose part. If they wear the thing, they wear it anew. Scripts hear of it.
    fn attach(&mut self, item: Selected, offer: &Offer) -> u16;

    /// What is left when a thing is taken apart. Nothing if it cannot be (`UnscrappableObject_DO`).
    fn gains(&self, item: Selected) -> Option<Vec<Amount>>;

    /// Takes one of a thing apart, and gives the player that.
    fn take_apart(&mut self, item: Selected);

    /// Texts from the settings.
    fn part_texts(&self) -> PartTexts<'_>;
}

/// What all menus that change parts know.
#[derive(Debug, Default)]
pub(in crate::menus) struct Tinkering {
    things: Vec<Entry>,
    /// What the player looks at, with the part that is tried.
    pub(in crate::menus) trial: Option<Trial>,
    places: Vec<Place>,
    /// The chosen one of them.
    place: usize,
    offers: Offers,
    offer: usize,
}

impl Tinkering {
    /// The stacks of the line that the movie has chosen.
    pub(in crate::menus) fn entry<E>(&self, bench: &Bench, reach: &mut Reach<'_, E>) -> Option<&Entry> {
        let clips = bench.clips.as_ref()?;
        let Value::Integer(place) = reach.movie.member(&clips.things, "selectedIndex") else { return None };
        self.things.get(usize::try_from(place).ok()?)
    }

    /// The line with a stack.
    pub(in crate::menus) fn place_of(&self, item: Selected) -> Option<usize> {
        self.things.iter().position(|entry| entry.object == item.object && entry.stacks.contains(&item.stack))
    }

    /// The part that the player has chosen.
    pub(in crate::menus) fn offer(&self) -> Option<&Offer> {
        self.offers.parts.get(self.offer)
    }
}

/// A menu that changes parts.
pub(in crate::menus) trait Tinker<E: PartsHost>: Station<E> {
    /// The pages of the list that are shown, as movies number them.
    const PAGES: u32;

    /// Whether the name of the chosen thing is in capitals.
    const IS_IN_CAPITALS: bool;

    /// What it has in common with the others.
    fn tinkering(&mut self) -> &mut Tinkering;

    /// Both halves of what it has in common.
    fn halves(&mut self) -> (&Bench, &mut Tinkering);

    /// Whether the workbench is for a thing.
    fn takes(thing: &Thing<'_>, view: &View<'_>) -> bool;

    /// Whether the list shows a thing as worn, if that is not about the player.
    fn is_marked(_things: &[&Thing<'_>]) -> Option<bool> {
        None
    }

    /// The player looks at another thing.
    fn select(&mut self, _reach: &mut Reach<'_, E>) {}
}

/// Which of two things comes first: by name, where capitals come before small letters, and then by form.
fn compare(one: &Thing<'_>, other: &Thing<'_>) -> Ordering {
    let form = |thing: &Thing<'_>| thing.object.id();
    one.name.as_bytes().cmp(other.name.as_bytes()).then_with(|| form(one).cmp(&form(other)))
}

/// Fills the list of things. The movie keeps its place in it.
pub(in crate::menus) fn show_things<E: PartsHost, S: Tinker<E>>(station: &mut S, reach: &mut Reach<'_, E>) {
    let Some(clips) = station.bench().clips.clone() else { return };
    let (things, rows) = reach.engine.look(|things| {
        let Things { own, looks_same, view, .. } = things;
        let &View { judge, forms, known, .. } = view;
        let mut list = List::default();
        list.fill(
            own,
            &Rules {
                is_shown: &|thing| is_listed(thing, things.is_in_jail, known, forms) && S::takes(thing, view),
                looks_same: &|one, other| looks_same(one, other),
                compare: &compare,
            },
        );
        let viewer = Viewer { judge, forms, known, own, one_cap: things.one_cap, is_tagged: things.is_tagged };
        let row = |entry: &Entry| {
            let shown = viewer.show(entry, own)?;
            let has_places = entry.first(own).is_some_and(|thing| (things.has_places)(thing));
            Some((shown, S::is_marked(&entry.things(own).collect::<Vec<_>>()), has_places))
        };
        let rows: Vec<_> = list.entries().iter().filter_map(row).collect();
        (list.entries().to_vec(), rows)
    });
    station.tinkering().things = things;
    if let Value::Object(list) = reach.movie.member(&clips.things, "entryList") {
        clear(reach.movie, &list);
        for (shown, is_marked, has_places) in rows {
            let entry = shown.create(reach.movie);
            if let Value::Object(entry) = &entry {
                if let Some(is_marked) = is_marked {
                    reach.movie.set_member(entry, "equipState", u32::from(is_marked).into());
                }
                reach.movie.set_member(entry, "enabled", true.into());
                if !has_places {
                    // No page has it then.
                    reach.movie.set_member(entry, "filterFlag", 0_i32.into());
                }
            }
            push(reach.movie, &list, entry);
        }
    }
    reach.invoke(station, &clips.things, "RefreshList", &[]);
}

/// Shows the things for the first time.
pub(in crate::menus) fn begin<E: PartsHost, S: Tinker<E>>(station: &mut S, reach: &mut Reach<'_, E>) {
    if let Some(clips) = station.bench().clips.clone()
        && let Value::Object(filterer) = reach.movie.member(&clips.things, "filterer")
    {
        reach.movie.set_member(&filterer, "itemFilter", S::PAGES.into());
    }
    show_things(station, reach);
    station::show_needs(station, reach);
    lay_down(station, reach);
    station.show_card(false, reach);
}

/// Lays what the player looks at on the workbench as it is, without the part that was tried.
pub(in crate::menus) fn lay_down<E: PartsHost, S: Tinker<E>>(station: &mut S, reach: &mut Reach<'_, E>) {
    let (bench, tinkering) = station.halves();
    let item = tinkering
        .entry(bench, reach)
        .and_then(|entry| Some(Selected { object: entry.object, stack: *entry.stacks.first()? }));
    tinkering.trial = item.map(|item| Trial { item, part: None });
    reach.engine.show_trial(tinkering.trial);
    station.bench().is_new_in_world = true;
}

/// A name with the suffix for a rank.
fn title_with_rank(title: &str, rank: u8, host: &impl PartsHost) -> Arc<str> {
    if rank > 1 { format!("{title} {}", host.rank_suffix(rank)).into() } else { title.into() }
}

/// The flag of the record of a part that only stands for others.
const IS_COLLECTION: u32 = 1 << 7;

fn title_of(part: FormId, forms: &Forms) -> Option<&str> {
    let part = forms.parts.get(part).filter(|part| part.flags & IS_COLLECTION == 0)?;
    part.data.title.as_deref().filter(|title| !title.is_empty())
}

/// Whether one sees how good a part is. What is made of nothing has only one rank. The last recipe for it decides.
fn shows_rank(part: FormId, forms: &Forms) -> bool {
    let recipes = forms.recipes.iter().filter(|recipe| !recipe.is_deleted());
    let mut of_this = recipes.filter(|recipe| recipe.data.product.is_some_and(|product| product.id == part));
    of_this.next_back().is_none_or(|recipe| !recipe.data.ingredients.is_empty())
}

/// Shows the places for parts of what lies on the workbench.
pub(in crate::menus) fn show_places<E: PartsHost, S: Tinker<E>>(station: &mut S, reach: &mut Reach<'_, E>) {
    fill_places(station, reach);
    let Some(clips) = station.bench().clips.clone() else { return };
    let mut chosen = station.tinkering().place as u32;
    if reach.movie.member(&clips.places, "selectedIndex") == Value::Integer(-1) {
        chosen = 0;
        reach.movie.set_member(&clips.places, "selectedIndex", chosen.into());
    }
    reach.invoke(station, &clips.places, "RequestUpdate", &[chosen.into()]);
}

/// Gives the movie the places, without telling it that they are new.
fn fill_places<E: PartsHost, S: Tinker<E>>(station: &mut S, reach: &mut Reach<'_, E>) {
    /// What the list shows of places: all, and those that the workbench has something for.
    const HERE: i32 = 1;

    let Some(clips) = station.bench().clips.clone() else { return };
    let Some(trial) = station.tinkering().trial else { return };
    let tinkering = station.tinkering();
    let before = tinkering.places.get(tinkering.place).map(|place| place.label);
    tinkering.places = reach.engine.places(trial);
    tinkering.place = tinkering.places.iter().position(|place| Some(place.label) == before).unwrap_or(0);
    let Value::Object(list) = reach.movie.member(&clips.places, "entryList") else { return };
    clear(reach.movie, &list);
    for Place { title, part, .. } in tinkering.places.clone() {
        let forms = reach.engine.forms();
        let named = part.and_then(|fitted| Some((fitted, title_of(fitted.part, forms)?.to_owned())));
        let entry = match named {
            Some((Fitted { part, rank }, name)) => {
                let shown = if shows_rank(part, forms) { rank } else { 1 };
                let members = [
                    ("slotName", title.into()),
                    ("enabled", true.into()),
                    ("text", title_with_rank(&name, shown, reach.engine).into()),
                    ("noScroll", true.into()),
                    ("rank", u32::from(rank).into()),
                    ("filterFlag", HERE.into()),
                ];
                create(members, reach)
            }
            None => {
                let members = [
                    ("slotName", Arc::clone(&title).into()),
                    ("enabled", true.into()),
                    ("filterFlag", HERE.into()),
                    ("text", title.into()),
                ];
                create(members, reach)
            }
        };
        push(reach.movie, &list, entry);
    }
    if let Value::Object(filterer) = reach.movie.member(&clips.places, "filterer") {
        reach.movie.set_member(&filterer, "itemFilter", HERE.into());
    }
    reach.movie.set_member(&clips.places, "entryList", list.into());
}

/// Shows the parts for the place that the player has chosen.
pub(in crate::menus) fn show_offers<E: PartsHost, S: Tinker<E>>(station: &mut S, reach: &mut Reach<'_, E>) {
    let Some(clips) = station.bench().clips.clone() else { return };
    fill_places(station, reach);
    let Some(trial) = station.tinkering().trial else { return };
    if let Value::Integer(place) = reach.movie.member(&clips.places, "selectedIndex") {
        station.tinkering().place = usize::try_from(place).unwrap_or(0);
    }
    let tinkering = station.tinkering();
    let place = tinkering.places.get(tinkering.place).cloned();
    // Without a place, there is nothing for it either.
    let label = place.as_ref().map(|place| place.label);
    tinkering.offers = label.map_or_else(Offers::default, |label| reach.engine.offers(trial.item, label));
    let there = place.and_then(|place| place.part);
    let is_there = |offer: &Offer| Some(offer.fitted) == there;
    let current = tinkering.offers.parts.iter().position(is_there);
    let offers = tinkering.offers.parts.clone();
    let Value::Object(list) = reach.movie.member(&clips.choices, "entryList") else { return };
    clear(reach.movie, &list);
    for (number, offer) in offers.iter().enumerate() {
        let entry = offer.create(reach);
        if Some(number) == current
            && let Value::Object(entry) = &entry
        {
            reach.movie.set_member(entry, "equipState", 1_i32.into());
        }
        push(reach.movie, &list, entry);
    }
    let mut chosen = current.unwrap_or(0) as i32;
    if offers.is_empty() {
        chosen = -1;
    } else if current.is_none()
        && let Some(fitted) = there
        && let Some(title) = title_of(fitted.part, reach.engine.forms()).map(Arc::from)
    {
        // What nobody can make or find is there too, so that one sees what would come off.
        let title = Value::Text(title);
        let entry = create([("text", title.clone())], reach);
        push(reach.movie, &list, entry);
        chosen = offers.len() as i32;
        let Value::Text(title) = title else { return };
        let choice = Choice { product: fitted.part, title, ..Choice::default() };
        station.tinkering().offers.parts.push(Offer { fitted, is_loose: false, choice });
    }
    reach.movie.set_member(&clips.choices, "entryList", list.into());
    station.tinkering().offer = usize::try_from(chosen).unwrap_or(usize::MAX);
    reach.invoke(station, &clips.choices, "RefreshList", &[]);
    reach.movie.set_member(&clips.choices, "selectedIndex", chosen.into());
    station.bench().waits_for_model = true;
    tell(station, "UpdateButtons", &[], reach);
}

impl Offer {
    /// Makes the entry for the list.
    fn create<E: PartsHost>(&self, reach: &mut Reach<'_, E>) -> Value {
        let &Self { fitted: Fitted { rank, .. }, is_loose, ref choice } = self;
        let choice = Choice {
            title: title_with_rank(&choice.title, rank, reach.engine),
            can_be_made: choice.can_be_made || is_loose || choice.needs.is_none(),
            ..choice.clone()
        };
        let entry = choice.create(reach);
        if let Value::Object(entry) = &entry {
            reach.movie.set_member(entry, "nullMod", false.into());
            reach.movie.set_member(entry, "rank", u32::from(rank).into());
            if is_loose {
                reach.movie.set_member(entry, "hasLooseMod", true.into());
                reach.movie.set_member(entry, "looseModRank", u32::from(rank).into());
            }
        }
        entry
    }
}

/// Tries a part of the list.
pub(in crate::menus) fn try_offer<E: PartsHost, S: Tinker<E>>(station: &mut S, place: i32, reach: &mut Reach<'_, E>) {
    reach.engine.stop_glow();
    reach.engine.keep_place();
    let tinkering = station.tinkering();
    tinkering.offer = usize::try_from(place).ok().filter(|place| *place < tinkering.offers.parts.len()).unwrap_or(0);
    if tinkering.offers.parts.is_empty() {
        return;
    }
    let part = tinkering.offer().map(|offer| offer.fitted);
    if let Some(trial) = &mut tinkering.trial {
        trial.part = part;
    }
    let trial = tinkering.trial;
    reach.engine.show_trial(trial);
    station.bench().is_new_in_world = true;
    station.show_subject(reach);
    station.bench().waits_for_model = true;
}

/// Shows the name of what lies on the workbench, and what makes it legendary.
pub(in crate::menus) fn show_name<E: PartsHost, S: Tinker<E>>(station: &mut S, reach: &mut Reach<'_, E>) {
    let trial = station.tinkering().trial;
    let shown = trial.and_then(|trial| {
        reach.engine.compare(trial, |[_, tried], view| {
            let legend = tried.legendary_part(view.forms).and_then(description_of).unwrap_or_default();
            (tried.name.to_string(), legend.to_owned())
        })
    });
    // As long as there is nothing, the movie keeps what it shows.
    let Some((title, legend)) = shown else { return };
    station::show_title(station, &title, &legend, S::IS_IN_CAPITALS, reach);
}

fn description_of(part: &f4_forms::Form<Part>) -> Option<&str> {
    part.data.description.as_deref()
}

/// Shows the card of what lies on the workbench. It can compare the thing with how it is now.
pub(in crate::menus) fn show_card<E: PartsHost, S: Tinker<E>>(
    station: &mut S,
    compares: bool,
    reach: &mut Reach<'_, E>,
) {
    let trial = station.tinkering().trial;
    let card = trial.and_then(|trial| {
        reach.engine.compare(trial, |[now, tried], view| {
            let other = if compares { now } else { tried };
            let comparison = Comparison {
                worn: std::slice::from_ref(other),
                includes_worth_of_armor: true,
                is_at_power_armor: S::MENU == GameMenu::PowerArmorMod,
            };
            view.card(tried, comparison)
        })
    });
    // As long as there is nothing, the movie keeps what it shows.
    if card.is_some() {
        station::show_card(station, card, reach);
    } else {
        tell(station, "RefreshItemCard", &[], reach);
    }
}

/// The question before the chosen part is made.
pub(in crate::menus) fn question(offer: &Offer, host: &mut impl Host) -> Option<Question> {
    let needs = offer.choice.needs.clone()?;
    Some(Question {
        text: format!("$$Make {}?", offer.choice.title).into(),
        accept: "$MAKE".into(),
        about: About::Cost { used: host.cost(&needs), needs },
    })
}

/// Puts the chosen part on.
pub(in crate::menus) fn build<E: PartsHost, S: Tinker<E>>(station: &mut S, reach: &mut Reach<'_, E>) {
    let tinkering = station.tinkering();
    let Some((trial, offer)) = tinkering.trial.zip(tinkering.offer().cloned()) else { return };
    let stack = reach.engine.attach(trial.item, &offer);
    if !offer.is_loose {
        let parts = offer.choice.needs.iter().flatten().map(|(part, _)| *part);
        station.bench().work(parts.collect::<Vec<_>>(), reach.engine, WorkSound::Smithing);
    }
    let item = Selected { stack, ..trial.item };
    station.tinkering().trial = Some(Trial { item, part: None });
    show_things(station, reach);
    // With another name, it is at another place.
    if let Some(clips) = station.bench().clips.clone()
        && let Some(place) = station.tinkering().place_of(item)
    {
        reach.movie.set_member(&clips.things, "selectedIndex", (place as i32).into());
    }
    reach.engine.teach("ModdingSuccess");
    station.show_choices(reach);
    station::show_needs(station, reach);
}

/// Asks whether the thing shall be taken apart.
pub(in crate::menus) fn ask_to_scrap<E: PartsHost, S: Tinker<E>>(station: &mut S, reach: &mut Reach<'_, E>) {
    let Some(trial) = station.tinkering().trial else {
        lay_down(station, reach);
        return;
    };
    let Some(gains) = reach.engine.gains(trial.item) else {
        let text = reach.engine.part_texts().cannot_scrap.to_owned();
        reach.engine.tell(&text);
        return;
    };
    let source = reach.engine.compare(trial, |[_, tried], _| tried.name.to_string()).unwrap_or_default();
    let question = Question {
        text: reach.engine.part_texts().scrap.into(),
        accept: "$SCRAP".into(),
        about: About::Gain { source: source.into(), gains },
    };
    station::ask(station.bench(), Asked::Scrap, question, reach.engine);
}

/// Takes the thing apart, as the player has agreed to.
pub(in crate::menus) fn scrap<E: PartsHost, S: Tinker<E>>(station: &mut S, reach: &mut Reach<'_, E>) {
    let Some(trial) = station.tinkering().trial else { return };
    reach.engine.take_apart(trial.item);
    show_things(station, reach);
    lay_down(station, reach);
    if station.tinkering().trial.is_none() {
        // Nothing is left to work on.
        station.bench().leave_soon();
    }
    station.show_subject(reach);
    station.select(reach);
    station.show_card(true, reach);
    reach.engine.play("UIWorkshopModeItemScrapGeneric");
}

/// Answers the functions of the movie that are about things and parts.
pub(in crate::menus) fn call<E: PartsHost, S: Tinker<E>>(
    station: &mut S,
    function: &str,
    reach: &mut Reach<'_, E>,
) -> Option<Value> {
    match function {
        "SwitchBaseItem" => {
            let (bench, tinkering) = station.halves();
            let object = tinkering.entry(bench, reach).map(|entry| entry.object);
            let is_playable = object.is_none_or(|object| is_playable(object, reach.engine.forms()));
            set(station.bench(), "showScrapButton", is_playable.into(), reach);
            lay_down(station, reach);
            station.show_subject(reach);
            station.select(reach);
        }
        "ScrapItem" => ask_to_scrap(station, reach),
        "HasNullMod" => return Some(station.tinkering().offers.has_none.into()),
        _ => return None,
    }
    Some(Value::Undefined)
}

/// Whether the player may have something, as its record says.
fn is_playable(object: FormId, forms: &Forms) -> bool {
    /// The flag of the record of what nobody can have.
    const IS_NOT_PLAYABLE: u32 = 1 << 2;
    forms.armor.get(object).is_none_or(|form| form.flags & IS_NOT_PLAYABLE == 0)
}
