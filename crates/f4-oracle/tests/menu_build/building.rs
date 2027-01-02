//! Our half of the menu for building, as [`Engine`] has it, on the same settlement as the game's.

use std::{cell::RefCell, ffi::c_char, sync::Arc};

use f4_core::settings::{Settings, Value as Setting};
use f4_forms::{Form, FormId, Forms, Link, condition::Conditions, part::Recipe};
use f4_gameplay::settlement::menu::{Menu as Tree, Node, Side as Step, available};
use f4_platform::input::layers::{Actions, Layers};
use f4_ui::{
    Menu, MenuKind, Value,
    buttons::Request as BarRequest,
    menu::{Action, Display, Reach, Reaction},
    menus::{
        caravan::{Asker, Purpose, Request},
        lock::BarHost,
        workshop::{
            self, Deed, Hand, Host, Model, Moment, Notice, Origin, Place, Ratings, Row, Shape, Side, Situation, Texts,
            Thing, WorkshopMenu, WorkshopSettings,
        },
    },
    models::view::View,
    objects::color::GameColors,
};
use f4_world::{Message, Reference, References};
use glam::Vec3;

use crate::{
    border::{SCREEN, get, say, text_at},
    loaded::{Loaded, judge},
    names::title,
    ours::{note, surroundings},
    settlement::{Piece, Scene, known, preview},
    stand_ins::{gained_by_scrapping, possible, ranks, say_request, shown_as, stored, toggle},
};

/// Where settings of the game have their texts.
pub mod text {
    pub const CANNOT_BE_TOLD: usize = 0x1_4373_2068;
    pub const CANNOT_MOVE: usize = 0x1_4373_2050;
    pub const CANNOT_LEAD_CARAVAN: usize = 0x1_4373_2080;
    pub const NOT_ENOUGH_COPPER: usize = 0x1_4373_23b0;
    pub const IS_FULL: usize = 0x1_4373_23c8;
    pub const CONFIRM_HOME: usize = 0x1_4373_2008;
    pub const CONFIRM_CARAVAN: usize = 0x1_4373_1ff0;
    pub const LANGUAGE: usize = 0x1_436d_4b40;

    /// Reads one.
    pub fn of(setting: usize) -> String {
        super::text_at(super::get::<*const super::c_char>(setting, 0))
    }
}

/// Our game.
pub struct Engine {
    pub messages: Vec<Message>,
    pub scene: Scene,
    pub layers: Layers,
    pub hands: Vec<Hand>,
    /// What is in front of the picture.
    pub models: Vec<Model>,
    tree: Tree,
    /// What the tree has now.
    rows: Vec<Row>,
    constants: Constants,
    has_question: bool,
}
surroundings!(Engine);

/// What stays as it is while the menu is open.
#[derive(Clone)]
pub struct Constants {
    pub pieces: Arc<Vec<Piece>>,
    pub stored: Arc<Vec<(FormId, u32)>>,
    pub loaded: &'static Loaded,
    pub wire_icon: FormId,
    pub wire_recipe: Option<Link<Recipe>>,
    pub middle: Vec3,
    pub view: View,
    pub colors: GameColors,
    /// Whether raiders live in the settlement.
    pub is_outpost: bool,
}

impl Engine {
    pub fn new(scene: Scene, tree: Tree, constants: Constants) -> Self {
        let rows = rows(&tree, constants.loaded);
        let (messages, hands, models) = Default::default();
        let layers = Layers::default();
        Self { messages, scene, layers, hands, models, tree, rows, constants, has_question: true }
    }

    fn chosen_recipe(&self) -> Option<&Form<Recipe>> {
        self.forms().get(self.tree.chosen(self.tree.row())?.recipe?)
    }

    /// Whether the thing that the menu is about can only be built with a perk.
    pub fn needs_perk(&self) -> bool {
        let held = self.moment().held.map(|held| held.recipe);
        let recipe = self.chosen_recipe().filter(|recipe| held.is_none_or(|held| held == Some(Link::new(recipe.id))));
        recipe.is_some_and(|recipe| needs_perk(&recipe.data))
    }

    fn holds(&self, conditions: &Conditions) -> bool {
        conditions.hold(judge)
    }

    /// The player chooses other colors.
    pub fn recolor(&mut self, colors: GameColors) {
        self.constants.colors = colors;
    }

    /// The player gets another question, which they answer once it is closed.
    pub fn ask(&mut self) {
        self.has_question = true;
    }
}

/// Whether a recipe takes a perk.
pub fn needs_perk(recipe: &Recipe) -> bool {
    const HAS_PERK: u16 = 448;
    recipe.conditions.0.iter().any(|condition| condition.function == HAS_PERK)
}

/// The rows that lead to the place that is chosen last.
fn rows(tree: &Tree, loaded: &Loaded) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut nodes = tree.nodes();
    while let Some(chosen) = tree.chosen(rows.len()) {
        let place = nodes.iter().position(|node| std::ptr::eq(node, chosen)).unwrap();
        rows.push(Row { places: nodes.iter().map(|node| place_of(node, loaded)).collect(), chosen: place });
        nodes = &chosen.children;
    }
    rows
}

fn place_of(node: &Node, loaded: &Loaded) -> Place {
    Place {
        label: node.label,
        recipe: node.recipe,
        form: node.form,
        has_row: !node.children.is_empty(),
        first_below: node.children.first().and_then(|child| child.form),
        origin: origin(node, loaded),
    }
}

fn origin(node: &Node, loaded: &Loaded) -> Origin {
    let of = |form: Option<FormId>| {
        form.map_or(Origin::Game, |form| {
            let (place, plugin) = loaded.plugin_of(form);
            Origin::of(place, plugin, false)
        })
    };
    let own = match (node.recipe, node.children.is_empty()) {
        (Some(recipe), true) => match of(Some(recipe.id)) {
            Origin::Game => of(node.form),
            new => new,
        },
        _ => of(node.label.map(|label| label.id)),
    };
    Origin::of_place(own, node.children.iter().map(|child| origin(child, loaded)))
}

impl BarHost for Engine {
    fn colors(&self) -> GameColors {
        self.constants.colors
    }
    fn ask_bar(&mut self, _: BarRequest) {}
}

impl Host for Engine {
    fn forms(&self) -> &Forms {
        &self.constants.loaded.forms
    }
    fn settings(&self) -> WorkshopSettings {
        WorkshopSettings::default()
    }
    fn texts(&self) -> Texts {
        Texts::default()
    }
    fn language(&self) -> Arc<str> {
        text::of(text::LANGUAGE).into()
    }
    fn moment(&self) -> Moment {
        self.scene.moment(&self.constants.pieces)
    }
    fn rows(&self) -> Vec<Row> {
        self.rows.clone()
    }
    fn row(&self) -> usize {
        self.tree.row()
    }
    fn go_to(&mut self, row: usize) {
        self.tree.go_to(row);
        assert_eq!(self.tree.row(), row);
    }
    fn step(&mut self, side: Side) -> bool {
        let has_moved = self.tree.step(if side == Side::Left { Step::Left } else { Step::Right });
        if has_moved {
            self.rows = rows(&self.tree, self.constants.loaded);
            let can_build = self.rows[self.row()].chosen_place().is_some_and(|place| self.available(place) > 0);
            if can_build && self.scene.situation.contains(Situation::IS_BUILDING) {
                self.perform(Deed::HoldNext { is_wire: false });
            }
        }
        has_moved
    }
    fn wire_icon(&self) -> Option<FormId> {
        Some(self.constants.wire_icon)
    }
    fn title(&self, form: FormId) -> Arc<str> {
        title(form).into()
    }
    fn stored(&self, form: FormId) -> u32 {
        stored(&self.constants.stored, form)
    }
    fn possible(&self, place: &Place) -> u32 {
        let Some(recipe) = place.recipe.and_then(|recipe| self.forms().get(recipe)) else { return 0 };
        let stored = place.form.map_or(0, |form| self.stored(form));
        if self.scene.situation.contains(Situation::IS_FREE) {
            999
        } else {
            possible(&self.scene, &recipe.data, stored)
        }
    }
    fn available(&self, place: &Place) -> u32 {
        let Some(recipe) = place.recipe.and_then(|recipe| self.forms().get(recipe)) else { return 0 };
        let stored = place.form.map_or(0, |form| self.stored(form));
        let count = possible(&self.scene, &recipe.data, 0);
        let is_free = self.scene.situation.contains(Situation::IS_FREE);
        available(stored, Some(count), self.holds(&recipe.data.conditions), is_free)
    }
    fn has_copper(&self) -> bool {
        self.scene.has_copper
    }
    fn wire_recipe(&self) -> Option<Link<Recipe>> {
        self.constants.wire_recipe
    }
    fn meets_conditions(&self, recipe: Link<Recipe>) -> bool {
        self.holds(&self.forms().get(recipe).unwrap().data.conditions)
    }
    fn owned(&self, ingredient: FormId) -> u32 {
        self.scene.owned(ingredient)
    }
    fn needed_for_repair(&self, count: u32) -> u32 {
        (count as f32 * 0.1).max(1.0) as u32
    }
    fn gained_by_scrapping(&self, ingredient: FormId, count: u32) -> u32 {
        gained_by_scrapping(ingredient, count)
    }
    fn is_tagged(&self, ingredient: FormId) -> bool {
        self.scene.tagged.contains(&ingredient)
    }
    fn toggle_tag(&mut self, ingredient: FormId) {
        toggle(&mut self.scene, ingredient);
    }
    fn perk_ranks(&self, perk: FormId) -> u32 {
        ranks(perk)
    }
    fn describe(&self, form: FormId) -> Thing {
        preview(form)
    }
    fn ratings(&self) -> Option<Ratings> {
        Some(self.scene.ratings)
    }
    fn perform(&mut self, deed: Deed) {
        let recipe = self.chosen_recipe().map(|recipe| recipe.id);
        self.scene.perform(deed, recipe);
        match deed {
            // The game does these itself, without calling anything.
            Deed::Forget | Deed::BlurMotion(_) => {}
            Deed::AskForSettlement(purpose) => say_question(purpose, self.constants.is_outpost),
            deed => say(format!("{deed:?}")),
        }
    }
    fn build(&mut self) -> bool {
        say("build");
        self.scene.build()
    }
    fn ask_to_repair(&mut self) -> bool {
        say("ask to repair");
        self.moment().held.is_some_and(|held| held.traits.contains(workshop::Traits::NEEDS_REPAIR))
    }
    fn take_answer(&mut self) -> Option<bool> {
        if std::mem::take(&mut self.has_question) { self.scene.answer } else { None }
    }
    fn scrap(&mut self) {
        say("scrap");
    }
    fn layers(&mut self) -> &mut Layers {
        &mut self.layers
    }
    fn take_hands(&mut self) -> Vec<Hand> {
        std::mem::take(&mut self.hands)
    }
    fn load_model(&mut self, _: FormId) {}
    fn model(&self, form: FormId) -> Option<Shape> {
        let preview = || shown_as(form, self.constants.loaded);
        self.scene.models.contains(&form).then(|| Shape { middle: self.constants.middle, preview: preview() })
    }
    fn has_glass(&self) -> bool {
        self.scene.has_glass
    }
    fn view(&self) -> (View, [u32; 2]) {
        (self.constants.view, SCREEN)
    }
    fn show_notice(&mut self, notice: Notice) {
        let (text, sound) = match notice {
            Notice::CannotBeTold => (text::CANNOT_BE_TOLD, "UIMenuCancel"),
            Notice::CannotMove => (text::CANNOT_MOVE, "UIMenuCancel"),
            Notice::CannotLeadCaravan => (text::CANNOT_LEAD_CARAVAN, "UIMenuCancel"),
            Notice::NotEnoughCopper => (text::NOT_ENOUGH_COPPER, "UIMenuCancel"),
            Notice::IsFull => (text::IS_FULL, "UIMenuCancel"),
            Notice::WouldBeTooMuch => (text::IS_FULL, ""),
        };
        say(format!("message {} {sound}", text::of(text)));
    }
    fn play(&mut self, sound: &str) {
        say(format!("sound {sound}"));
    }
    fn play_form(&mut self, sound: FormId) {
        say(format!("sound of {sound}"));
    }
    fn send(&mut self, message: Message) {
        note(&message);
    }
}

/// Writes down what the menu for settlements is opened with.
fn say_question(purpose: Purpose, is_outpost: bool) {
    let question = match purpose {
        Purpose::Home => text::CONFIRM_HOME,
        _ => text::CONFIRM_CARAVAN,
    };
    let key = References::default().add(Reference::object(FormId(1))).unwrap();
    let asker = Asker { key, name: "".into(), home: None, is_workbench: false };
    let raiders = FormId(get(get(known::RAIDERS, 0), 0x14));
    let request = Request::for_worker(asker, purpose, text::of(question).into(), is_outpost, raiders);
    let lists = [&request.included, &request.excluded];
    let lists = lists.map(|list| list.as_ref().map(|list| list.iter().map(|id| id.0).collect()));
    let truths = [
        request.only_with_people,
        request.only_owned,
        request.has_heading,
        request.only_for_raiders,
        request.disables_reserved,
    ];
    assert_eq!(request.highlighted, None);
    say_request(request.purpose, &request.question, lists, truths);
}

/// The menu, which shows its models to the test after everything that it does.
struct Watched(WorkshopMenu);

impl Watched {
    fn show(&self, engine: &mut Engine) {
        engine.models = self.0.models(engine);
        engine.scene.can_walk = engine.layers.allow_actions(Actions::MOVEMENT);
    }
}

impl Menu<Engine> for Watched {
    fn call(&mut self, function: &str, arguments: &[Value], reach: &mut Reach<'_, Engine>) -> Value {
        self.0.call(function, arguments, reach)
    }
    fn receive(&mut self, message: &Message, reach: &mut Reach<'_, Engine>) -> Reaction {
        let reaction = self.0.receive(message, reach);
        self.show(reach.engine);
        reaction
    }
    fn wants(&self, action: &Action) -> bool {
        Menu::<Engine>::wants(&self.0, action)
    }
    fn act(&mut self, action: &Action, reach: &mut Reach<'_, Engine>) -> bool {
        let is_taken = self.0.act(action, reach);
        self.show(reach.engine);
        is_taken
    }
    fn update(&mut self, seconds: f32, reach: &mut Reach<'_, Engine>) {
        self.0.update(seconds, reach);
        self.show(reach.engine);
    }
    fn redisplay(&mut self, display: Display, reach: &mut Reach<'_, Engine>) {
        self.0.redisplay(display, reach);
    }
}

/// How the menu is registered here.
pub fn kind() -> MenuKind<Engine> {
    let kind = workshop::kind::<Engine>();
    MenuKind { open: Box::new(|_| Box::new(Watched(WorkshopMenu::default()))), ..kind }
}

/// The settings of the game have to be those that the port begins with.
pub fn assert_settings(addresses: &[(&str, usize)]) {
    let found = RefCell::new(0);
    WorkshopSettings::default().visit(&mut |_, name, value| {
        let Setting::Float(ours) = value else { panic!("{name} is no number") };
        if let Some((_, address)) = addresses.iter().find(|(other, _)| name.starts_with(other)) {
            assert_eq!(*ours, get::<f32>(*address, 0), "{name}");
            *found.borrow_mut() += 1;
        }
    });
    assert_eq!(found.into_inner(), addresses.len());
}
