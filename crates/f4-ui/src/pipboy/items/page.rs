//! Shows the player's things in the movie, and does what the player wants with them.

use std::mem;

use f4_forms::{
    FormId, Link,
    component::Component,
    item::{Book, Content},
    list::FormList,
};

use super::{
    Stock, TABS, icon,
    line::{self, Line},
    names, order, view,
};
use crate::{
    items::{Object, Thing},
    menu::Reach,
    movie::{self, Nobody, Value},
    pipboy::{
        arm,
        data::Group,
        menu::{Event, Host, Part, Request},
        pages::Page,
    },
};

/// What the page wants of the game.
pub trait Hands: Host + Stock {
    /// Uses one thing of a stack, or wears it, or takes it off, as the player does. It says whether that worked.
    ///
    /// The HUD says neither that the player wears something now nor that there is less of it.
    fn toggle(&mut self, stack: Stack) -> bool;

    /// Lets the player learn what a book teaches, and says whether they did.
    fn learn(&mut self, book: FormId) -> bool;

    /// Which holotape is in the Pip-Boy, if there is one.
    fn holotape(&self) -> Option<FormId>;

    /// Whether the holotape in the Pip-Boy plays, or only pauses.
    fn is_holotape_on(&self) -> bool;

    /// Does something else with the player's things.
    fn perform(&mut self, deed: Deed);
}

/// A stack of the player's things.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    /// The form of its things.
    pub object: FormId,
    /// Its place among the stacks of that form.
    pub place: u16,
}

/// What becomes of the player's things.
#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// Lets the player press the button of the Pip-Boy: `ActionPipboySelect`.
    Press,
    /// Drops so many things out of these stacks. The HUD does not say that there are fewer.
    Drop {
        /// The form of the things.
        object: FormId,
        /// The places of the stacks.
        stacks: Vec<u16>,
        /// How many things.
        count: u32,
    },
    /// Says in the HUD that the player cannot drop something.
    Warn(Warning),
    /// Shows a thing from all sides.
    Inspect(Stack),
    /// Opens a book, which comes from where its model is now.
    Read(Stack),
    /// Removes a book that taught the player something.
    UseUp(FormId),
    /// Makes stacks a favorite with a key, or none any more.
    SetFavorite {
        /// The form of the things.
        object: FormId,
        /// The places of the stacks.
        stacks: Vec<u16>,
        /// The key, if they are one.
        key: Option<i8>,
    },
    /// Loads the model of the favorite with a key, so that the player can have it at hand at once.
    LoadFavorite(u32),
    /// Looks for a component, or does not any more.
    Tag(Link<Component>),
    /// Lets the holotape pause, or go on.
    PauseHolotape,
    /// Stops the holotape, which can be heard, and takes it out.
    EjectHolotape,
    /// Remembers that a holotape is in the Pip-Boy.
    InsertHolotape(FormId),
    /// Counts `Played Future Retro Holotape` in the statistics, for an achievement.
    CountHolotapeGame,
    /// Changes the model beside the list.
    Model(Model),
    /// Draws the player anew if they wear something else.
    RefreshPlayer,
}

/// Why the player cannot drop something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    /// `sDropQuestItemWarning`: a quest needs it.
    QuestNeedsIt,
    /// `sNoKeyDropWarning`: it is a key.
    Key,
}

/// The model of the chosen thing beside the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// It is shown again.
    Shown,
    /// It is hidden.
    Hidden,
    /// It is that of so many of these things now, turned as the one before.
    Of(Stack, u32),
    /// There is none any more.
    Gone,
}

/// Shows [`Group::Inventory`].
#[derive(Debug, Default)]
pub struct ItemPage {
    /// The object with all that the movie shows.
    info: Option<movie::Object>,
    /// The place of a line whose model has to be shown as soon as the list is right again, as something was dropped.
    place: Option<i32>,
}

impl ItemPage {
    /// Shows the model of a line. Armor has none here, as the movie draws where it is worn.
    fn show_model<E: Hands>(place: i32, reach: &mut Reach<'_, E>) {
        let chosen = Chosen::at(place, reach.engine);
        let model = chosen.filter(|chosen| chosen.has_model).and_then(|chosen| Some((chosen.first()?, chosen.count)));
        let model = model.map_or(Model::Hidden, |(stack, count)| Model::Of(stack, count));
        reach.engine.perform(Deed::Model(model));
    }

    /// Writes the card of a line, and which parts of the body it covers, into two lists of the movie.
    fn choose<E: Hands>(&self, place: i32, lists: [&Value; 2], page: &Value, reach: &mut Reach<'_, E>) {
        let tab = tab(reach.engine);
        if let Some(chosen) = reach.engine.pipboy().items.lines.get_mut(tab) {
            *chosen = place;
        }
        let is_in_power_armor = reach.engine.judge().is_in_power_armor();
        let tree = &reach.engine.pipboy().tree;
        let line = Line::at(tree, place);
        if let Some(list) = lists[0].object() {
            view::show_card(line, list, reach.movie);
        }
        if let Some(list) = lists[1].object() {
            view::show_figure(line, is_in_power_armor, list, reach.movie);
        }
        if let (Some(line), Some(info)) = (line, &self.info) {
            let gain = line.number(*names::HEALTH_GAIN);
            reach.movie.set_member(info, "SelectedItemHPGain", gain.into());
        }
        if let Some(page) = page.object() {
            reach.movie.invoke(page, "onListSelectionChangeCallback", &[], &mut Nobody);
        }
    }

    /// Sorts the list in the next way, and tells the page in the movie where the chosen line is now.
    fn sort_next<E: Hands>(&self, page: &Value, reach: &mut Reach<'_, E>) {
        let tab = tab(reach.engine);
        let pipboy = reach.engine.pipboy();
        let chosen = pipboy.items.lines.get(tab).and_then(|place| Line::at(&pipboy.tree, *place));
        let chosen = chosen.map(|line| line.entry);
        let sorting = order::next(line::sorting(&pipboy.tree), TABS.get(tab).copied().unwrap_or_default());
        if let Some(stored) = pipboy.items.sorting.get_mut(tab) {
            *stored = sorting;
        }
        self.sort(tab, reach);

        let mut lines = Line::all(&reach.engine.pipboy().tree);
        let place = chosen.and_then(|chosen| lines.position(|line| line.entry == chosen));
        let place = place.and_then(|place| i32::try_from(place).ok()).unwrap_or(-1);
        if let Some(page) = page.object() {
            reach.movie.invoke(page, "onSortComplete", &[place.into()], &mut Nobody);
        }
    }

    /// Sorts the list as the player wanted for a tab.
    fn sort<E: Hands>(&self, tab: usize, reach: &mut Reach<'_, E>) {
        let Some(&sorting) = reach.engine.pipboy().items.sorting.get(tab) else { return };
        let mut tree = mem::take(&mut reach.engine.pipboy().tree);
        order::sort(&mut tree, sorting, reach.engine);
        reach.engine.pipboy().tree = tree;
        if let Some(info) = &self.info {
            view::show_sorting(&reach.engine.pipboy().tree, info, reach.movie);
        }
    }

    fn show_tab<E: Hands>(&self, reach: &mut Reach<'_, E>) {
        let tab = tab(reach.engine);
        if let (Some(info), Some(pages)) = (&self.info, TABS.get(tab)) {
            view::show_tab(*pages, reach.engine.pipboy().items.lines, info, reach.movie);
        }
    }

    fn select<E: Hands>(place: i32, reach: &mut Reach<'_, E>) {
        let Some(stack) = Chosen::at(place, reach.engine).and_then(|chosen| chosen.first()) else { return };
        if use_thing(stack, reach.engine) {
            reach.engine.perform(Deed::Press);
            reach.engine.request(Request::Sound("UIPipBoyOKPress".into()));
        }
    }

    fn drop_some<E: Hands>(&mut self, place: i32, count: u32, reach: &mut Reach<'_, E>) {
        let Some(chosen) = Chosen::at(place, reach.engine) else { return };
        let Chosen { object, stacks, had, warning, is_ammo, .. } = chosen;
        let left = had.wrapping_sub(count);
        // The original shows the next model already when a single shot is left.
        let needs_model = left == 0 || is_ammo && left == 1;
        if let Some(warning) = warning {
            reach.engine.perform(Deed::Warn(warning));
            if needs_model {
                Self::show_model(place, reach);
            }
        } else if !stacks.is_empty() {
            reach.engine.perform(Deed::Drop { object, stacks, count });
            self.place = needs_model.then_some(place);
        }
    }

    fn set_key<E: Hands>(place: i32, key: u32, reach: &mut Reach<'_, E>) {
        let Some(chosen) = Chosen::at(place, reach.engine) else { return };
        let Chosen { object, stacks, key: old, .. } = chosen;
        // The same key again takes it away.
        let new = i8::try_from(key).ok().filter(|key| i32::from(*key) != old);
        reach.engine.perform(Deed::SetFavorite { object, stacks, key: new });
        reach.engine.perform(Deed::LoadFavorite(key));
        reach.engine.request(Request::Sound("UIPipBoyFavoriteMenuAssign".into()));
    }

    fn inspect<E: Hands>(place: i32, reach: &mut Reach<'_, E>) {
        let tab = tab(reach.engine);
        let last = reach.engine.pipboy().items.lines.get(tab).copied();
        let place = if place == -1 { last.unwrap_or(-1) } else { place };
        if let Some(stack) = Chosen::at(place, reach.engine).and_then(|chosen| chosen.first()) {
            reach.engine.perform(Deed::Inspect(stack));
        }
    }

    fn tag<E: Hands>(component: u32, reach: &mut Reach<'_, E>) {
        let component = Link::<Component>::new(FormId(component));
        if reach.engine.forms().get(component).is_some() {
            reach.engine.perform(Deed::Tag(component));
            reach.engine.request(Request::Sound("UIPipBoyFavoriteMenuAssign".into()));
        }
    }
}

/// A line of the list, with what the game knows of its things.
struct Chosen {
    object: FormId,
    /// The stacks that the player still has.
    stacks: Vec<u16>,
    /// How many things are in them.
    had: u32,
    /// How many the list says.
    count: u32,
    /// Its key for favorites, as the tree has it.
    key: i32,
    /// Why it cannot be dropped.
    warning: Option<Warning>,
    has_model: bool,
    is_ammo: bool,
}

impl Chosen {
    /// The stack that stands for all, if the player still has any.
    fn first(&self) -> Option<Stack> {
        Some(Stack { object: self.object, place: *self.stacks.first()? })
    }

    /// The line at a place in the whole list.
    fn at<E: Hands>(place: i32, engine: &mut E) -> Option<Self> {
        let line = Line::at(&engine.pipboy().tree, place)?;
        let (object, count) = (line.object(), line.unsigned(*names::COUNT));
        let key = line.any(*names::FAVORITE_KEY).map_or(0, |key| Value::from(key).integer());
        let stacks: Vec<_> = line.stacks().collect();

        let things = engine.things();
        let things = super::stacks_of(object, &things);
        let found = stacks.iter().filter_map(|stack| things.iter().find(|thing| thing.stack == *stack));
        let found: Vec<&Thing<'_>> = found.collect();
        let first = found.first();
        let form = Object::find(engine.forms(), object);
        let warning = if first.is_some_and(|thing| thing.is_needed_by_quest) {
            Some(Warning::QuestNeedsIt)
        } else {
            matches!(form, Some(Object::Key(_))).then_some(Warning::Key)
        };
        Some(Self {
            object,
            stacks: found.iter().map(|thing| thing.stack).collect(),
            had: found.iter().fold(0, |sum, thing| sum.wrapping_add(thing.count)),
            count,
            key,
            warning,
            has_model: first.is_some() && !matches!(form, Some(Object::Armor(_))),
            is_ammo: matches!(form, Some(Object::Ammo(_))),
        })
    }
}

/// The tab of the page that is shown, or was last.
fn tab<E: Hands>(engine: &mut E) -> usize {
    usize::try_from(engine.pipboy().pages.tab(Page::Inventory)).unwrap_or(usize::MAX)
}

/// Uses something, wears it or takes it off. Holotapes are played and books are read. It says whether anything happened.
fn use_thing<E: Hands>(stack: Stack, engine: &mut E) -> bool {
    if !engine.toggle(stack) {
        return false;
    }
    let object = stack.object;
    if let Some(tape) = engine.forms().holotapes.get(object) {
        let content = tape.data.content.clone();
        play(object, &content, engine);
        let games = icon::known::<FormList>("FutureRetroHolotapes_DO", engine.forms());
        let games = games.and_then(|games| engine.forms().get(games));
        if games.is_some_and(|games| games.data.forms.iter().flatten().any(|game| game.id == object)) {
            engine.perform(Deed::CountHolotapeGame);
        }
    } else if let Some(book) = engine.forms().books.get(object) {
        let teaches_spell = book.data.flags & Book::TEACHES_SPELL != 0;
        if !teaches_spell {
            engine.perform(Deed::Read(stack));
        } else if engine.learn(object) {
            engine.perform(Deed::UseUp(object));
        } else {
            return false;
        }
    }
    true
}

/// Puts a holotape in, or lets the one that is in pause or go on.
fn play<E: Hands>(tape: FormId, content: &Content, engine: &mut E) {
    let old = engine.holotape();
    let is_in = old == Some(tape);
    if is_in && engine.is_holotape_on() {
        engine.perform(Deed::PauseHolotape);
        return;
    }
    if old.is_some() && !is_in {
        engine.perform(Deed::EjectHolotape);
    }
    let program = if let Content::Program(program) = content { program } else { "" };
    let holotape = arm::Holotape { form: tape, program, has_terminal: matches!(content, Content::Terminal(Some(_))) };
    let mut arm = mem::take(&mut engine.pipboy().arm);
    arm.load(holotape, !is_in, engine);
    engine.pipboy().arm = arm;
    if !is_in {
        engine.perform(Deed::InsertHolotape(tape));
    }
}

impl<E: Hands> Part<E> for ItemPage {
    fn group(&self) -> Group {
        Group::Inventory
    }

    fn show(&mut self, info: &movie::Object, reach: &mut Reach<'_, E>) {
        let is_first = self.info.is_none();
        self.info = Some(info.clone());
        if is_first {
            self.show_tab(reach);
        }
        view::show(&reach.engine.pipboy().tree, info, reach.movie);
        if let Some(place) = self.place.take() {
            Self::show_model(place, reach);
        }
    }

    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        match (function, arguments) {
            ("SelectItem", [place]) => Self::select(place.integer(), reach),
            ("onInvItemSelection", [place, card, figure, page]) => {
                self.choose(place.integer(), [card, figure], page, reach);
            }
            ("updateItem3D", [place]) => Self::show_model(place.integer(), reach),
            ("SetQuickkey", [place, key]) => Self::set_key(place.integer(), key.unsigned(), reach),
            ("ItemDrop", [place, count]) => self.drop_some(place.integer(), count.unsigned(), reach),
            ("SortItemList", [page]) => self.sort_next(page, reach),
            ("ExamineItem", [place]) => Self::inspect(place.integer(), reach),
            ("onComponentViewToggle", [is_shown]) => {
                let model = if is_shown.is_true() { Model::Hidden } else { Model::Shown };
                reach.engine.perform(Deed::Model(model));
            }
            ("ToggleComponentFavorite", [component]) => Self::tag(component.unsigned(), reach),
            _ => {}
        }
        Value::Undefined
    }

    fn hear(&mut self, event: Event, reach: &mut Reach<'_, E>) {
        match event {
            Event::Left => reach.engine.perform(Deed::Model(Model::Hidden)),
            Event::Tab(_) => {
                self.sort(tab(reach.engine), reach);
                self.show_tab(reach);
            }
            Event::ItemsChanged => reach.engine.perform(Deed::RefreshPlayer),
            Event::Closed => reach.engine.perform(Deed::Model(Model::Gone)),
            Event::Opened | Event::Entered | Event::Stick(..) => {}
        }
    }
}
