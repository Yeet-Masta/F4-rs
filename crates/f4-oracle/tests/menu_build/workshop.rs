//! The menu for building.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use f4_core::{maths::Transform, name::Name, random::Random};
use f4_formats::plugin::Tag;
use f4_forms::{FormId, FormType, Link, keyword::Keyword, list::FormList, part::Recipe};
use f4_gameplay::settlement::{
    building::Stored,
    menu::{Menu as Tree, Node, Shelf, Side, wire_recipe},
};
use f4_oracle::game::Game;
use f4_ui::{
    Movie,
    menu::Action,
    menus::workshop::{self, Life, Model, News, Traits},
    models::view::{CameraSettings, View},
    movie::{Nobody, screen::Fit},
    names::Named,
};
use f4_world::{Message, Payload};
use glam::{Mat3, Vec3};

use crate::{
    border::{
        Address, Changed, StandIn, WORLD, World, call, get, global, heard, lock, memory, set, set_colors, with_border,
    },
    building::{self, Constants, Engine, needs_perk, text},
    loaded::{Loaded, judge, nothing, set_seed, with_forms},
    names::{name_perk, title, title_in_game},
    original,
    ours::Ours,
    play::{Player, Step},
    player::Running,
    settlement::{Scene, effects, furnish, known},
    shown::{assert_same, choose_colors},
    stage::{CURRENT_WORKSHOP, add_settlement, build_at, pick},
    stand_ins::{self, MODELS, QUESTION, ROW, STATE, State, finish_tasks, with_state},
    theirs::{Theirs, message, pass},
};

const MENU: &str = "WorkshopMenu";
const ROOT: &str = "root1.WorkshopBase_mc";
const WORKBENCH: FormId = FormId(0xff00_0100);

/// Where the game has the list with the labels of the first row, the keyword for wires, the keyword of settlements where
/// building is free, the container of the settlement, and the workbench of the last time.
const ROOT_LIST: usize = 0x1_458e_0838;
const WIRE_ICON: usize = 0x1_459d_6fb0;
const FREE_BUILD: usize = 0x1_458e_0758;
const SHARED_CONTAINER: usize = 0x1_458d_fe3c;
/// Whether the game knows what the player looked at when a stick was last moved.
const KNOWS_LOOKED_AT: usize = 0x1_45a6_91d0;
/// Whether the key that is down did something already, and when those to the sides did.
const IS_USED_UP: usize = 0x1_45a6_91c4;
const REPEATED_AT: usize = 0x1_45a6_91bc;
/// The setting that decides whether the game is saved once building is over.
const SAVES_AT_END: usize = 0x1_4378_3700;
/// Where the game has the effects of the picture.
const EFFECTS: usize = 0x1_4672_20e8;
const LAST_WORKSHOP: usize = 0x1_458d_fdc0;
/// The settings that the menu looks at, as far as numbers go.
const SETTINGS: [(&str, usize); 5] = [
    ("fWorkshopAnimTime", 0x1_4378_3590),
    ("fWorkshopRotateSpeed", 0x1_4378_35a8),
    ("fWorkshopFadeOut3DAlpha", 0x1_4378_35c0),
    ("fWorkshopMenuItem3DScale", 0x1_4378_3680),
    ("fWorkshopRepeatTime", 0x1_4378_3718),
];

/// The names of everything that the menu tells its movie but one does not see at once.
const TOLD: [&str; 18] = [
    "language",
    "CClubIndex",
    "size",
    "powerCount",
    "foodCount",
    "waterCount",
    "bedsCount",
    "safetyCount",
    "peopleCount",
    "happyCount",
    "happyTarget",
    "happinessBarVisible",
    "displayPath",
    "displayName",
    "descriptionText",
    "requirementsText",
    "filter",
    "requirements.length",
];

/// Lets the game choose the first thing wherever nothing is chosen yet, which it does when it first looks there.
fn choose_first() {
    const ROWS: u32 = 8;
    for _ in 0..ROWS {
        call!(0x1_401f_8cd0, (u32, *mut u32) -> Address, ROWS, &mut 0);
    }
}

/// How many menus are opened, and from how many on most or all of [`WANTED`] has to happen.
const MENUS: u32 = 24;
const MENUS_FOR_MOST: usize = 24;
const MENUS_FOR_ALL: usize = 100;

/// What has to happen at least once.
const WANTED: [&str; 50] = [
    "AskToScrap",
    "AskToStore",
    "BeginCommand",
    "BeginWire",
    "Command",
    "EndCommand",
    "HoldNext",
    "HoldStill",
    "KeepPlace",
    "Leave",
    "Move",
    "PutBack",
    "Recenter",
    "ResetOffset",
    "Shift",
    "ShowStage",
    "TakeAll",
    "ToggleBuilding",
    "Turn",
    "UseWireKeys",
    "ask to repair",
    "asks Caravan",
    "asks Home",
    "build",
    "message Nothing more can be built. UIMenuCancel",
    "message This person cannot be assigned",
    "message This person cannot be commanded",
    "message This person cannot be moved",
    "message You lack the required copper",
    "movie Animate",
    "movie HideIconCard",
    "movie HidePerkPanels",
    "movie HideRequirements",
    "movie PositionItemCardInformation",
    "movie SetButtonText",
    "movie SetItemCount",
    "movie SetItemIsNew",
    "movie SetValidDirections",
    "scrap",
    "shows perks",
    "shows a gate",
    "shows a repair",
    "shows models",
    "sound UIWorkshopModeItemPutDownFail",
    "sound UIWorkshopModeItemPutDownGeneric",
    "sound UIWorkshopModeMenuHorizontal",
    "sound UIWorkshopModeMenuVerticalBackward",
    "sound UIWorkshopModeMenuVerticalForward",
    "sound of",
    "tag",
];

/// Both menus.
struct Pair {
    theirs: Theirs,
    ours: Ours<Engine>,
    /// What both did, without the numbers, and how often.
    seen: BTreeMap<String, u32>,
    /// What our movie was told last with [`TOLD_LAST`].
    told: [u32; 2],
}

/// The functions of the movie for the origin of the chosen thing, and for how many of it are stored.
const TOLD_LAST: [&str; 2] = ["SetItemIsNew", "SetItemCount"];

fn tell_last(movie: &mut Running, told: [u32; 2]) {
    let root = movie.variable(ROOT).object().unwrap().clone();
    for (value, name) in told.into_iter().zip(TOLD_LAST) {
        movie.invoke(&root, name, &[value.into()], &mut Nobody);
    }
}

/// What a side did.
///
/// The game tells the movie the count and the origin of the chosen thing once for each model that it looks at, while it
/// puts them into their rows. Only the last ones stay, and nobody sees the others. If the last count comes without an
/// origin, as the chosen thing has no picture, an earlier one stays in the movie that is for something else.
/// [`Pair::correct_origin`] takes that back.
fn done() -> Vec<String> {
    done_and_left().0
}

/// The same, and whether such an origin stays.
fn done_and_left() -> (Vec<String>, bool) {
    const COUNT: &str = "movie SetItemCount";
    const ORIGIN: &str = "movie SetItemIsNew";
    let (mut done, mut is_left): (Vec<String>, bool) = (Vec::new(), false);
    // What was told since something else was done.
    let (mut count, mut origin) = (None, None);
    for line in heard() {
        if line.starts_with(COUNT) {
            is_left |= origin.take().is_some();
            count = Some(line);
        } else if line.starts_with(ORIGIN) {
            is_left = false;
            // One that comes before a count is for a thing that the player goes to.
            if count.is_some() { origin = Some(line) } else { done.push(line) }
        } else {
            done.extend(count.take().into_iter().chain(origin.take()));
            done.push(line);
        }
    }
    done.extend(count.into_iter().chain(origin));
    (done, is_left)
}

/// What the game's side did, and whether an origin stays that is for something else.
fn theirs_did() -> (Vec<String>, bool) {
    // The game plays this text as if it was the name of a sound. Nobody hears that.
    let silent = format!("sound {}", text::of(text::CANNOT_LEAD_CARAVAN));
    let (done, is_left) = done_and_left();
    (done.into_iter().filter(|line| *line != silent).collect(), is_left)
}

impl Pair {
    /// Tells the movie of the game the origin that ours has, if it has another one, and the count after it. `log` is what
    /// both did.
    fn correct_origin(&mut self, log: &[String], is_left: bool) {
        for line in log {
            for (value, name) in self.told.iter_mut().zip(TOLD_LAST) {
                if let Some(told) = line.strip_prefix(&format!("movie {name}[")) {
                    *value = told.trim_end_matches(".0]").parse().unwrap();
                }
            }
        }
        if is_left {
            self.tell_again();
        }
    }

    /// Tells both movies what ours was told last. A mark that is hidden keeps the picture that it had, so that both get the
    /// same one before.
    fn tell_again(&mut self) {
        for movie in [&mut *self.ours.movie.borrow_mut(), &mut self.theirs.movie] {
            tell_last(movie, [1, 0]);
            tell_last(movie, self.told);
        }
    }

    /// Notes what one sees now.
    fn note_shown(&mut self) {
        let (models, needs_perk) = (&self.ours.engine.models, self.ours.engine.needs_perk());
        let held = with_state(|state| state.scene.moment(&state.pieces).held).unwrap_or_default();
        let has = |traits| held.traits.contains(traits);
        let shown = [
            ("shows perks", needs_perk),
            ("shows a gate", has(Traits::IS_GATE | Traits::IS_OF_SETTLEMENT)),
            ("shows a repair", has(Traits::NEEDS_REPAIR | Traits::HAS_RECIPE) && held.life == Life::Thing),
            ("shows models", models.len() > 2),
        ];
        for (what, _) in shown.into_iter().filter(|(_, is_shown)| *is_shown) {
            *self.seen.entry(what.to_owned()).or_default() += 1;
        }
    }

    /// Both see the same settlement now.
    fn agree(&mut self, scene: &Scene) {
        with_state(|state| {
            state.scene = scene.clone();
            scene.show(&state.pieces);
        });
        self.ours.engine.scene = scene.clone();
    }

    fn step(&mut self, step: &Step, random: &mut Random, when: &str) {
        choose_first();
        let mut scene = self.ours.engine.scene.clone();
        match step {
            Step::Look { .. } => scene.look_around(random),
            Step::Change => scene.change(random),
            Step::Recolor => {
                let colors = choose_colors(random);
                set_colors(&colors);
                self.ours.engine.recolor(colors);
            }
            Step::Wait(_) => {
                // In the game, models that come before the glass are not seen until the player goes somewhere else.
                let had_glass = scene.has_glass;
                scene.has_glass |= random.below(2) == 0;
                let waiting = with_state(|state| {
                    let forms = state.tasks.iter().map(|task| FormId(get(get(*task, 0xd0), 0x14)));
                    forms.collect::<Vec<_>>()
                });
                scene.models.extend(waiting.into_iter().filter(|_| had_glass && random.below(3) != 0));
                if had_glass && random.below(6) == 0 {
                    scene.answer = Some(random.below(2) == 0);
                    set(QUESTION, 0, stand_ins::callback());
                    self.ours.engine.ask();
                }
            }
            _ => {}
        }
        self.agree(&scene);
        heard();
        let is_taken = self.give_theirs(step);
        let (mut their_log, is_left) = theirs_did();
        let their_scene = with_state(|state| state.scene.clone());
        let is_taken_here = self.give_ours(step);
        let mut our_log = done();
        if matches!(step, Step::Wait(_)) {
            // Our stack of menus shows one again when the menu has done all else.
            for log in [&mut our_log, &mut their_log] {
                log.sort_by_key(|line| !line.starts_with("ShowStage"));
            }
        }
        assert_eq!(our_log, their_log, "{when}");
        self.correct_origin(&our_log, is_left);
        for line in our_log {
            let what = line.split(['[', '{', '(']).next().unwrap().trim_end().to_owned();
            *self.seen.entry(what).or_default() += 1;
        }
        assert_eq!(is_taken_here, is_taken, "{when}");
        self.note_shown();
        assert_eq!(self.ours.engine.scene, their_scene, "{when}");
        self.compare(when);
    }

    fn give_theirs(&mut self, step: &Step) -> bool {
        match step {
            Step::Act { action, value, held, is_forbidden } => {
                return self.theirs.press(&action_of(action, *value, *held, *is_forbidden));
            }
            Step::Hand(hand) => {
                self.theirs.feel(*hand);
                self.theirs.receive(message::UPDATE, MENU, 0);
                self.theirs.advance(0.0);
            }
            Step::Look { is_other } => {
                /// Where the menu hears of it.
                const LISTENER: usize = 0xf0;
                let event = memory(8);
                set(event, 4, [u8::from(*is_other), u8::from(!is_other), 0]);
                call!(0x1_40bf_2f60, (Address, Address, usize) -> u32, self.theirs.menu + LISTENER, event, 0);
                // The menu writes to itself about it.
                let said = heard();
                let letter = format!("{MENU} Custom Text({:?})", News::Buttons.text());
                let is_told = said.contains(&letter);
                said.into_iter().filter(|line| *line != letter).for_each(crate::border::say);
                if is_told {
                    self.theirs.tell(MENU, News::Buttons.text());
                }
            }
            Step::Tell(news) => self.theirs.tell(MENU, news.text()),
            Step::Wait(milliseconds) => {
                pass(*milliseconds);
                finish_tasks();
                self.theirs.receive(message::UPDATE, MENU, 0);
                self.theirs.advance(*milliseconds as f32 / 1000.0);
                pass(0);
            }
            Step::Recolor => {
                self.theirs.receive(message::UPDATE, MENU, 0);
                self.theirs.advance(0.0);
            }
            Step::Change => {}
        }
        true
    }

    fn give_ours(&mut self, step: &Step) -> bool {
        match step {
            Step::Act { action, value, held, is_forbidden } => {
                return self.ours.press(&action_of(action, *value, *held, *is_forbidden));
            }
            Step::Hand(hand) => {
                self.ours.engine.hands.push(*hand);
                self.ours.advance(0.0);
            }
            Step::Look { is_other } => self.tell_ours(workshop::looked(*is_other)),
            Step::Tell(news) => self.tell_ours(workshop::tell(*news)),
            Step::Wait(milliseconds) => self.ours.advance(*milliseconds as f32 / 1000.0),
            Step::Recolor => self.ours.advance(0.0),
            Step::Change => {}
        }
        true
    }

    fn tell_ours(&mut self, message: Message) {
        self.ours.engine.messages.push(message);
        self.ours.process();
    }

    fn compare(&mut self, when: &str) {
        let mut ours = self.ours.movie.borrow_mut();
        for name in TOLD {
            let path = format!("{ROOT}.{name}");
            let [here, there] = [&mut *ours, &mut self.theirs.movie].map(|movie| movie.variable(&path));
            assert_eq!(here, there, "{name} after {when}");
        }
        assert_same(&mut ours, &mut self.theirs.movie, when);
        assert_same_models(&self.ours.engine.models, &self.theirs, when);
    }
}

fn action_of(name: &str, value: f32, held: f32, is_forbidden: bool) -> Action {
    Action { name: Name::new(name), value, held, is_forbidden }
}

/// Where an entry of the menu for a model has its row and its place there.
const ROW_OF: usize = 0x4c;
const COLUMN: usize = 0x48;

/// What the game has in its rows.
fn entries_of(menu: Address) -> impl Iterator<Item = Address> {
    const ENTRIES: usize = 0x160;
    const COUNT: usize = 0x170;
    const SIZE: usize = 0x60;
    let entries: Address = get(menu, ENTRIES);
    (0..get::<u32>(menu, COUNT) as usize).map(move |place| entries + place * SIZE)
}

/// Whether an entry is in front of the picture.
fn is_seen(menu: Address, entry: Address) -> bool {
    const GEOMETRY: usize = 0x380;
    const PARENT: usize = 0x28;
    /// Where the game puts what nobody is to see.
    const AWAY: f32 = 10_000.0;
    let (node, stage): (Address, Address) = (get(entry, 0x10), get(get(menu, GEOMETRY), MODELS));
    get::<Address>(node, PARENT) == stage && Vec3::from_array(get(node, 0x60)) != Vec3::splat(AWAY)
}

/// The models in front of the picture, as the game has them.
fn models_of(menu: Address) -> Vec<Model> {
    let seen = entries_of(menu).filter(|entry| is_seen(menu, *entry));
    seen.map(|entry| {
        let (form, node): (Address, Address) = (get(entry, 0), get(entry, 0x10));
        let rows = [0x30, 0x40, 0x50].map(|row| Vec3::from_array(get(node, row)));
        let rotation = Mat3::from_cols(rows[0], rows[1], rows[2]);
        let translation = Vec3::from_array(get(node, 0x60));
        let opacity = with_state(|state| state.opacity.get(&node).copied()).unwrap();
        let place = Transform { rotation, translation, scale: get(node, 0x6c) };
        Model { form: FormId(get(form, 0x14)), place, opacity }
    })
    .collect()
}

/// Puts a model where it is already, with a function that only plugins call.
fn place_again(menu: Address) {
    const PLACE: usize = 0x1_40bf_5480;
    const ANGLE: usize = 0x40;
    let Some(entry) = entries_of(menu).find(|entry| is_seen(menu, *entry)) else { return };
    let [form, node]: [Address; 2] = [8, 0x10].map(|at| get(entry, at));
    let [row, column] = [ROW_OF, COLUMN].map(|at| u32::from(get::<u16>(entry, at)));
    call!(PLACE, (Address, Address, Address, u32, u32, f32), menu, form, node, row, column, get(entry, ANGLE));
}

/// Where the menu has to which step its rows go: 1 after the player went deeper, and 0 after they went back.
const ROW_ENDS_AT: usize = 0x310;

fn assert_same_models(ours: &[Model], theirs: &Theirs, when: &str) {
    place_again(theirs.menu);
    let sorted = |models: &[Model]| {
        let mut models = models.to_vec();
        models.sort_by(|one, other| {
            (one.form, one.place.translation.x).partial_cmp(&(other.form, other.place.translation.x)).unwrap()
        });
        models
    };
    let their_menu = theirs.menu;
    let has_gone_back = get::<f32>(their_menu, ROW_ENDS_AT) == 0.0;
    let (mut ours, mut theirs) = (sorted(ours), sorted(&models_of(their_menu)));
    // Until the player goes somewhere, the game has everything that is too far to the left in the first place.
    let is_lost = |entry: &Address| {
        /// Where an entry has its place among all things of its row.
        const PLACE: usize = 0x4a;
        const MIDDLE: u32 = 5;
        let mut chosen = 0_u32;
        call!(0x1_401f_8cd0, (u32, *mut u32) -> Address, u32::from(get::<u16>(ROW, 0)), &mut chosen);
        get::<u16>(*entry, COLUMN) == 0 && u32::from(get::<u16>(*entry, PLACE)) + MIDDLE != chosen
    };
    for entry in entries_of(their_menu).filter(|entry| is_seen(their_menu, *entry)).filter(is_lost) {
        let form = FormId(get(get(entry, 0), 0x14));
        theirs.remove(theirs.iter().position(|model| model.form == form).unwrap());
    }
    // After the player has gone back a row, the game has no place for the last thing on the right.
    if has_gone_back {
        let hidden = entries_of(their_menu).find(|entry| [ROW_OF, COLUMN].map(|at| get::<u16>(*entry, at)) == [1, 10]);
        let hidden = hidden.map(|entry| FormId(get(get(entry, 0), 0x14)));
        if let Some(place) = ours.iter().position(|model| Some(model.form) == hidden && ours.len() > theirs.len()) {
            ours.remove(place);
        }
    }
    let forms = |models: &[Model]| models.iter().map(|model| model.form).collect::<Vec<_>>();
    assert_eq!(forms(&ours), forms(&theirs), "models after {when}");
    for (ours, theirs) in ours.iter().zip(&theirs) {
        let is_same = ours.place.translation.abs_diff_eq(theirs.place.translation, 1e-2)
            && ours.place.rotation.abs_diff_eq(theirs.place.rotation, 1e-5)
            && ours.place.scale == theirs.place.scale;
        assert!(is_same && ours.opacity == theirs.opacity, "after {when}: {ours:?} {theirs:?}");
    }
}

/// Calls `visit` for everything that can be built, with the places that lead there in each row.
fn each_way(nodes: &[Node], way: &mut Vec<usize>, visit: &mut impl FnMut(&[usize], &Node)) {
    for (place, node) in nodes.iter().enumerate() {
        way.push(place);
        if node.recipe.is_some() {
            visit(way, node);
        }
        each_way(&node.children, way, visit);
        way.pop();
    }
}

/// The forms that a settlement needs.
struct Owned {
    loaded: &'static Loaded,
    /// The list with the labels of the first row, the keyword for wires, and the one of outposts of raiders.
    root: Link<FormList>,
    icon: FormId,
    raiders: Address,
    /// The label of the workbench, with the recipes for it and what they make.
    label: Link<Keyword>,
    recipes: Vec<Link<Recipe>>,
    products: Vec<FormId>,
}

impl Owned {
    /// Tells the game which ones they are.
    fn new(loaded: &'static Loaded, game: &Game) -> Self {
        let root: Link<FormList> = loaded.named("WorkshopMenuRootFormList_DO");
        let icon = loaded.named::<Keyword>("WorkshopIconWire").id;
        let make = |tag| game.create_form(tag).unwrap().address;
        for place in [
            known::WORKPLACE,
            known::COMMAND,
            known::CARAVAN,
            known::MOVE,
            known::NO_REPAIR,
            known::NO_SCRAP,
            known::ASSIGN_CARAVAN,
            known::ASSIGN_HOME,
            known::LEADER,
            FREE_BUILD,
        ] {
            set(place, 0, make(Keyword::TAG));
        }
        let raiders = make(Keyword::TAG);
        set(raiders, 0x14, 0xff00_0c00_u32);
        set(known::RAIDERS, 0, raiders);
        set(known::HAPPINESS, 0, make(Tag(*b"AVIF")));
        for (place, form) in [(ROOT_LIST, root.id), (WIRE_ICON, icon)] {
            set(place, 0, loaded.address(form));
        }
        for perk in loaded.forms.perks.iter() {
            name_perk(loaded.address(perk.id), perk.id);
        }

        // The label that most recipes are for.
        let mut labels: HashMap<Link<Keyword>, usize> = HashMap::new();
        for label in loaded.forms.recipes.iter().filter_map(|recipe| recipe.data.workbench) {
            *labels.entry(label).or_default() += 1;
        }
        let label = *labels.iter().max_by_key(|(_, count)| **count).unwrap().0;
        let of_label = || loaded.forms.recipes.iter().filter(|recipe| recipe.data.workbench == Some(label));
        let recipes = of_label().map(|recipe| Link::new(recipe.id)).collect();
        let products = of_label().filter_map(|recipe| Some(recipe.data.product?.id)).collect();
        Self { loaded, root, icon, raiders, label, recipes, products }
    }

    /// Makes up a settlement, and opens both menus there.
    fn open(&self, seed: u32, random: &mut Random, game: &Game) -> Pair {
        /// Where the game makes the tree, and the menu.
        const MAKE_TREE: usize = 0x1_4021_22e0;
        const CONSTRUCTOR: usize = 0x1_40be_de90;

        set_seed(seed);
        original::world().keywords.clear();
        original::world().values.clear();
        let mut stored: Vec<_> =
            (0..random.below(3) * 10).map(|_| (pick(random, &self.products), 1 + random.below(3))).collect();
        stored.sort_unstable();
        stored.dedup_by_key(|(id, _)| *id);
        let stored = Arc::new(stored);
        let is_outpost = random.below(2) == 0;
        self.open_workbench(is_outpost, game);
        let pieces = Arc::new(furnish(random, &self.recipes, game));
        self.loaded.show();
        let middle = Vec3::new(random.below(30) as f32, -4.0, random.below(9) as f32 * 2.5);
        let view = View::new(None, false, &CameraSettings::default());
        let mut scene = Scene { can_walk: true, is_blurred: true, works: true, ..Scene::default() };
        (0..12).for_each(|_| scene.change(random));
        scene.show(&pieces);
        let state = State::new(scene.clone(), Arc::clone(&pieces), Arc::clone(&stored), self.loaded, middle, view);
        *lock(&STATE) = Some(state);
        let colors = choose_colors(random);
        set_colors(&colors);
        *lock(&WORLD) = World { open: Vec::new(), uses_gamepad: random.below(2) == 0 };

        let mut tree = self.tree(&stored);
        call!(MAKE_TREE, (),);
        choose_first();
        if random.below(4) != 0 {
            self.go_somewhere(&mut tree, random);
            // That was before the menu opened.
            with_state(|state| state.scene = scene.clone());
            scene.show(&pieces);
        }
        heard();
        let theirs = Theirs::made_by(CONSTRUCTOR, ROOT);
        theirs.come_on_top();
        let (their_log, is_left) = theirs_did();
        let wire_recipe = wire_recipe(&self.loaded.forms, self.icon, &[self.label]);
        let constants = Constants {
            pieces,
            stored,
            loaded: self.loaded,
            wire_icon: self.icon,
            wire_recipe: wire_recipe.map(|recipe| Link::new(recipe.id)),
            middle,
            view,
            colors,
            is_outpost,
        };
        let engine = Engine::new(scene, tree, constants);
        let ours = Ours::open(building::kind(), Fit::Stretch, workshop::opening(), engine);
        assert_eq!(done(), their_log, "{seed}");
        let mut pair = Pair { theirs, ours, seen: BTreeMap::new(), told: [0; 2] };
        if !is_left {
            pair.correct_origin(&their_log, is_left);
            pair.compare(&format!("{seed}: opening"));
        }
        // Until the movie hears of an origin, it shows the mark of none of them. This cannot be brought back.
        pair.tell_again();
        pair
    }

    /// Lets the player be somewhere in both trees, often at something that needs a perk.
    fn go_somewhere(&self, tree: &mut Tree, random: &mut Random) {
        /// `Workshop::ChangeFocusedRowSelection`
        const STEP: usize = 0x1_4020_b580;
        let (mut ways, mut ways_to_perks) = (Vec::new(), Vec::new());
        each_way(tree.nodes(), &mut Vec::new(), &mut |way, node| {
            let recipe = node.recipe.and_then(|recipe| self.loaded.forms.get(recipe));
            let to = if recipe.is_some_and(|recipe| needs_perk(&recipe.data)) { &mut ways_to_perks } else { &mut ways };
            to.push(way.to_vec());
        });
        let ways = if random.below(2) == 0 && !ways_to_perks.is_empty() { ways_to_perks } else { ways };
        let way = &ways[random.below(ways.len() as u32) as usize];
        for (row, steps) in way.iter().enumerate() {
            tree.go_to(row);
            set(ROW, 0, row as u16);
            for _ in 0..*steps {
                assert!(tree.step(Side::Right));
                assert!(call!(STEP, (bool, Address) -> bool, false, memory(0x30)));
            }
            choose_first();
        }
    }

    /// Our tree of what can be built.
    fn tree(&self, stored: &[(FormId, u32)]) -> Tree {
        let Self { loaded, root, label, .. } = self;
        let shelf = Shelf {
            forms: &loaded.forms,
            recipes: &loaded.recipes(),
            workbench: &[*label],
            stored: &Stored::new(stored.to_vec()),
            unsorted: None,
            judge: &judge,
            title: &|id| title(id),
        };
        Tree::new(&loaded.forms.get(*root).unwrap().data, &shelf)
    }

    /// Lets the player build at a workbench, and forget what they did before.
    fn open_workbench(&self, is_outpost: bool, game: &Game) {
        let base = self.loaded.forms.misc_items.iter().next().unwrap().id;
        let workbench = original::make_thing(game, WORKBENCH, self.loaded.address(base));
        let label = self.loaded.address(self.label.id);
        let keywords = [Some(label), is_outpost.then_some(self.raiders)];
        original::world().keywords.extend(keywords.into_iter().flatten().map(|keyword| (workbench, keyword)));
        add_settlement(game, workbench);
        build_at(game, workbench);
        set(SHARED_CONTAINER, 0, get::<u32>(CURRENT_WORKSHOP, 0));
        set(LAST_WORKSHOP, 0, 1_u32);
        set(ROW, 0, 0_u16);
        // The game would remember this from the menu before, so that a key could do nothing at first.
        set(KNOWS_LOOKED_AT, 0, 0_u32);
        set(IS_USED_UP, 0, false);
        set(REPEATED_AT, 0, [0.0_f32; 2]);
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn building_shows_and_does_the_same() {
    with_forms(|loaded, game| {
        let owned = Owned::new(loaded, game);
        building::assert_settings(&SETTINGS);
        let address: *const Game = &*game;
        let names: [StandIn; 2] = [(0x1_4015_99b0, title_in_game as _), (0x1_401f_fdb0, nothing as _)];
        let functions = [names.to_vec(), stand_ins::all()].concat();
        with_border(game, &functions, || {
            // SAFETY: nobody changes the game while this runs, as all stand-ins are there already.
            let game = unsafe { &*address };
            // What gives the menu the texts of its messages when the program starts.
            [0x1_42a8_e480, 0x1_42a8_e4b0, 0x1_42a8_e4e0].into_iter().for_each(|start| call!(start, (),));
            let _saves = Changed::new(SAVES_AT_END, true);
            let _menus = Changed::new(global::MENUS, memory(0x1000));
            let _effects = Changed::new(EFFECTS, effects());
            let mut seen: BTreeMap<String, u32> = BTreeMap::new();
            for seed in crate::rounds(MENUS) {
                let mut random = Random::new(seed);
                let mut pair = owned.open(seed, &mut random, game);
                let mut player = Player::new(random.below(6));
                for number in 0..80 {
                    let step = player.next(pair.ours.engine.scene.has_glass, &mut random);
                    pair.step(&step, &mut random, &format!("{seed} {number}: {step:?}"));
                }
                for (what, count) in close(pair, random.below(2) == 0, seed) {
                    *seen.entry(what).or_default() += count;
                }
            }
            let is_missing = |what: &&str| !seen.keys().any(|name| name.starts_with(what));
            let missing: Vec<_> = WANTED.iter().filter(|what| is_missing(what)).collect();
            // Some are too rare for a few menus.
            let most_missing = match crate::rounds(MENUS).count() {
                ..MENUS_FOR_MOST => WANTED.len(),
                MENUS_FOR_MOST..MENUS_FOR_ALL => 8,
                _ => 0,
            };
            assert!(missing.len() <= most_missing, "{missing:?} never happened: {seen:?}");
        });
    });
}

/// Closes both menus. Gives what they did.
fn close(pair: Pair, is_over: bool, seed: u32) -> BTreeMap<String, u32> {
    let Pair { theirs, ours, seen, .. } = pair;
    heard();
    let data = if is_over { theirs.text("ClosingAllMenus") } else { 0 };
    theirs.receive(message::HIDE, MENU, data);
    theirs.close();
    let (their_log, _) = theirs_did();
    let their_scene = with_state(|state| state.scene.clone());
    let payload = if is_over { Payload::Text("ClosingAllMenus".into()) } else { Payload::None };
    let engine = ours.close_with(payload);
    assert_eq!(done(), their_log, "{seed}: closing");
    assert_eq!(engine.scene, their_scene, "{seed}: closing");
    seen
}
