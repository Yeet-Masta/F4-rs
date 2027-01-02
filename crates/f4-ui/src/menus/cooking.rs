//! Cooking, and making drugs and explosives.
//!
//! At the left are the kinds of recipes. When the player chose one, its recipes come in their place.

use std::sync::Arc;

use f4_forms::FormId;
use f4_platform::input::event::Signal;
use f4_world::Message;

use super::workbench::{
    self, Choice, Kind, View, WorkSound,
    confirm::{About, Question, title_of},
    station::{self, Bench, Grip, Station},
};
use crate::{
    items::{Thing, card::Comparison},
    menu::{Action, Display, Menu, MenuKind, Reach, Reaction},
    movie::Value,
    names::GameMenu,
    objects::{clear, color::Colored, push},
};

/// What the menu needs from the rest of the game.
pub trait Host: workbench::Host {
    /// The names of all kinds of recipes that can be made here, in their order.
    fn categories(&mut self) -> Vec<Arc<str>>;

    /// The recipes of a kind, by its place among the [categories](Self::categories). Each product has its name.
    fn recipes(&mut self, category: usize) -> Vec<Choice>;

    /// Makes what a recipe of the list is for that was given last: the player gets it, and learns from it. What it takes is gone, and what is
    /// left over is in the workbench.
    fn cook(&mut self, recipe: usize);

    /// Looks at something that could be made, as if the player had one.
    fn look_at<R>(&self, product: FormId, action: impl FnOnce(&Thing<'_>, &View<'_>) -> R) -> Option<R>;

    /// Shows the model of something that could be made, or none.
    fn show_model(&mut self, product: Option<FormId>);
}

/// The game's half of `CookingMenu`.
#[derive(Debug, Default)]
pub struct CookingMenu {
    bench: Bench,
    /// How many kinds of recipes there are.
    categories: usize,
    /// The place of the one that is chosen.
    category: usize,
    has_shown_categories: bool,
    recipes: Vec<Choice>,
    recipe: usize,
    /// What is shown now.
    product: Option<FormId>,
}

/// How the menu is registered.
pub fn kind<E: Host + 'static>() -> MenuKind<E> {
    station::kind::<E, CookingMenu>(GameMenu::Cooking)
}

impl CookingMenu {
    /// What the movie shows in colors of the game, for whoever draws it.
    pub fn colored(&self) -> impl Iterator<Item = &Colored> {
        self.bench.colored()
    }

    /// Takes a movement of a stick, and says what that does with the model.
    pub fn stick<E: Host>(&mut self, signal: &Signal, reach: &mut Reach<'_, E>) -> Option<Grip> {
        station::push_stick(self, signal, reach)
    }

    /// Learns from the movie which kind of recipes the player looks at.
    fn find_category<E>(&mut self, reach: &mut Reach<'_, E>) -> Option<usize> {
        if let Some(clips) = &self.bench.clips
            && let Value::Integer(place) = reach.movie.member(&clips.places, "selectedIndex")
        {
            self.category = usize::try_from(place).unwrap_or(0);
        }
        Some(self.category).filter(|category| *category < self.categories)
    }
}

impl<E: Host> Station<E> for CookingMenu {
    const MENU: GameMenu = GameMenu::Cooking;

    fn bench(&mut self) -> &mut Bench {
        &mut self.bench
    }

    fn begin(&mut self, reach: &mut Reach<'_, E>) {
        station::show_needs(self, reach);
        self.show_places(reach);
        station::tell(self, "CookingMode", &[], reach);
        station::tell(self, "SetModSlotsLabel", &["$CATEGORIES".into()], reach);
        station::tell(self, "SetModsLabel", &["$RECIPES".into()], reach);
        station::tell(self, "InventoryModeToSlotsMode", &[], reach);
    }

    fn show_places(&mut self, reach: &mut Reach<'_, E>) {
        // They stay the same as long as the menu is open.
        if self.has_shown_categories {
            return;
        }
        let Some(clips) = self.bench.clips.clone() else { return };
        self.has_shown_categories = true;
        let categories = reach.engine.categories();
        self.categories = categories.len();
        if let Value::Object(list) = reach.movie.member(&clips.places, "entryList") {
            clear(reach.movie, &list);
            for title in categories {
                let title = Value::from(title);
                let entry = [("text", title.clone()), ("slotName", title), ("enabled", true.into())];
                let entry = station::create(entry, reach);
                push(reach.movie, &list, entry);
            }
            reach.movie.set_member(&clips.places, "entryList", list.into());
            reach.movie.set_member(&clips.places, "selectedIndex", 0_i32.into());
            reach.invoke(self, &clips.places, "InvalidateData", &[]);
        }
    }

    fn show_choices(&mut self, reach: &mut Reach<'_, E>) {
        self.recipes.clear();
        let Some(category) = self.find_category(reach) else { return };
        self.recipes = reach.engine.recipes(category);
        // What the player has just looked at, or made, stays chosen.
        let is_shown = |recipe: &Choice| self.product == Some(recipe.product);
        self.recipe = self.recipes.iter().rposition(is_shown).unwrap_or(0);
        let Some(clips) = self.bench.clips.clone() else { return };
        if let Value::Object(list) = reach.movie.member(&clips.choices, "entryList") {
            clear(reach.movie, &list);
            for recipe in &self.recipes {
                let entry = recipe.create(reach);
                push(reach.movie, &list, entry);
            }
            reach.movie.set_member(&clips.choices, "entryList", list.into());
            reach.invoke(self, &clips.choices, "InvalidateData", &[]);
        }
        reach.movie.set_member(&clips.choices, "selectedIndex", (self.recipe as i32).into());
        self.bench.waits_for_model = true;
    }

    fn choice(&self) -> Option<&Choice> {
        self.recipes.get(self.recipe)
    }

    fn choose(&mut self, place: i32, reach: &mut Reach<'_, E>) {
        reach.engine.stop_glow();
        self.recipe = usize::try_from(place).ok().filter(|place| *place < self.recipes.len()).unwrap_or(0);
        if let Some(recipe) = self.recipes.get(self.recipe) {
            self.product = Some(recipe.product);
            self.show_subject(reach);
        }
    }

    fn revert(&mut self, reach: &mut Reach<'_, E>) {
        self.product = None;
        reach.engine.show_model(None);
        station::show_needs(self, reach);
        self.show_card(false, reach);
    }

    fn show_subject(&mut self, reach: &mut Reach<'_, E>) {
        if self.product.is_some() {
            reach.engine.show_model(self.product);
        }
        let title = self.product.map_or("", |product| title_of(product, reach.engine.forms())).to_owned();
        station::show_title(self, &title, "", false, reach);
        self.bench.waits_for_model = true;
    }

    fn show_card(&mut self, _: bool, reach: &mut Reach<'_, E>) {
        let card = self
            .product
            .and_then(|product| reach.engine.look_at(product, |thing, view| view.card(thing, Comparison::default())));
        station::show_card(self, card, reach);
    }

    fn question(&self, host: &mut E) -> Option<Question> {
        let recipe = self.recipes.get(self.recipe)?;
        let needs = recipe.needs.clone()?;
        Some(Question {
            text: format!("$$Make {}?", recipe.title).into(),
            accept: "$MAKE".into(),
            about: About::Cost { used: host.cost(&needs), needs },
        })
    }

    fn build(&mut self, reach: &mut Reach<'_, E>) {
        let Some(recipe) = self.recipes.get(self.recipe) else { return };
        let parts: Vec<_> = recipe.needs.iter().flatten().map(|(part, _)| *part).collect();
        reach.engine.cook(self.recipe);
        let is_kitchen = reach.engine.kind() == Kind::Cooking;
        let sound = if is_kitchen { WorkSound::Cooking } else { WorkSound::Chemistry };
        self.bench.work(parts, reach.engine, sound);
        self.show_choices(reach);
        station::show_needs(self, reach);
        reach.engine.teach("CookingSuccess");
    }
}

impl<E: Host> Menu<E> for CookingMenu {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, E>) -> Value {
        station::call(self, function, arguments, reach)
    }

    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, E>) -> Reaction {
        station::receive(self, message, reach)
    }

    fn wants(&self, action: &Action) -> bool {
        station::wants(&self.bench, action)
    }

    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, E>) {
        station::update(self, seconds, reach);
    }

    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, E>) {
        station::redisplay(&mut self.bench, display, reach);
    }
}
