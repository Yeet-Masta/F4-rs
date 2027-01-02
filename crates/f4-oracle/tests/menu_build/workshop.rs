//! The menu for building.

use std::{
    collections::{BTreeMap, HashMap},
    ffi::c_void,
    sync::{Arc, Mutex},
};

use f4_core::{maths::Transform, random::Random};
use f4_forms::{FormId, FormType, Link, keyword::Keyword, list::FormList};
use f4_gameplay::settlement::{
    building::Stored,
    menu::{Menu as Tree, Shelf, wire_recipe},
};
use f4_ui::{
    Movie, Value,
    menu::{Action, Behavior},
    menus::workshop::{self, Hand, Life, Model, News, Traits},
    models::view::View,
    movie::screen::Fit,
    names::{GameMenu, Named},
};
use f4_world::{Message, MessageKind, Payload};
use glam::{Mat3, Vec2, Vec3};

use crate::{
    border::{
        Address, Changed, StandIn, WORLD, World, call, get, global, heard, lock, memory, name, object_with, set,
        set_colors, with_border,
    },
    building::{self, Constants, Engine, text},
    loaded::{Loaded, judge, nothing, set_seed, with_forms},
    names::{name_perk, title, title_in_game},
    original::{self, known_form},
    ours::Ours,
    player::{Replaced, Running},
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

/// Something that happens.
#[derive(Clone, Debug)]
enum Step {
    Act {
        action: &'static str,
        value: f32,
        held: f32,
        is_forbidden: bool,
    },
    Hand(Hand),
    /// The player looks at something else, or at something else about it.
    Look {
        is_other: bool,
    },
    Tell(News),
    /// Time passes, and some models come.
    Wait(u64),
    Change,
    /// The player chooses other colors.
    Recolor,
}

/// All actions that mean something to the menu, and one that does not.
const ACTIONS: [&str; 36] = [
    "YButton",
    "YButton",
    "Accept",
    "Accept",
    "Accept",
    "Activate",
    "Accept",
    "Accept",
    "Accept",
    "YButton",
    "RShoulder",
    "LShoulder",
    "ZoomIn",
    "ZoomOut",
    "LTrigger",
    "RTrigger",
    "AlternateControlsKey",
    "Cancel",
    "Accept",
    "Accept",
    "Activate",
    "XButton",
    "YButton",
    "RShoulder",
    "LShoulder",
    "CloseMenu",
    "Up",
    "Up",
    "Down",
    "Left",
    "Right",
    "Forward",
    "Back",
    "StrafeLeft",
    "StrafeRight",
    "Pause",
];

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

/// What a player does, who presses most keys for a moment.
struct Player {
    /// The key that is down, and for how long.
    key: Option<(&'static str, f32)>,
    /// How many rows they go through first.
    rows: u32,
}

impl Player {
    /// What they do next. Nobody goes through a menu that they do not see yet: if they go back before the glass is there,
    /// the game shows the things of another row later.
    fn next(&mut self, has_glass: bool, random: &mut Random) -> Step {
        if !has_glass {
            return if random.below(3) == 0 { Step::Look { is_other: true } } else { Step::Wait(16) };
        }
        if let Some((action, held)) = self.key {
            // Meanwhile they can move a stick, or press something else.
            match random.below(6) {
                0 => return Step::Hand(some_hand(random)),
                1 => {
                    let usual = ["RShoulder", "LShoulder", "ZoomIn", "ZoomOut"];
                    let action = if random.below(2) == 0 { pick(random, &usual) } else { pick(random, &ACTIONS) };
                    return Step::Act { action, value: 1.0, held: 0.0, is_forbidden: false };
                }
                _ => {}
            }
            let is_up = random.below(2) == 0;
            let held = held + [0.1, 0.3, 1.1][random.below(3) as usize];
            self.key = (!is_up).then_some((action, held));
            let is_forbidden = random.below(12) == 0;
            return Step::Act { action, value: if is_up { 0.0 } else { 1.0 }, held, is_forbidden };
        }
        if self.rows > 0 {
            self.rows -= 1;
            self.key = Some(("Up", 0.0));
            return Step::Act { action: "Up", value: 1.0, held: 0.0, is_forbidden: false };
        }
        match random.below(20) {
            0..=2 => Step::Hand(some_hand(random)),
            3 => Step::Look { is_other: random.below(3) != 0 },
            4 => Step::Tell(News::ALL[random.below(News::ALL.len() as u32) as usize]),
            5..=7 => Step::Wait([16, 100, 700][random.below(3) as usize]),
            8 if random.below(5) == 0 => Step::Recolor,
            8 => Step::Change,
            _ => {
                let action = pick(random, &ACTIONS);
                let value = if random.below(8) == 0 { 0.6 } else { 1.0 };
                self.key = Some((action, 0.0));
                Step::Act { action, value, held: 0.0, is_forbidden: random.below(12) == 0 }
            }
        }
    }
}

/// A movement of a stick or the mouse, which often ends it.
fn some_hand(random: &mut Random) -> Hand {
    let stick = Vec2::new(random.below(3) as f32 - 1.0, random.below(5) as f32 / 2.0 - 1.0);
    match random.below(6) {
        0 | 1 => Hand::LeftStick(stick),
        2 => Hand::RightStick(stick),
        3 => Hand::LeftStick(Vec2::ZERO),
        _ => Hand::Mouse([0, 1].map(|_| random.below(21) as i32 - 10)),
    }
}

/// Both menus.
struct Pair {
    theirs: Theirs,
    ours: Ours<Engine>,
    /// What both did, without the numbers, and how often.
    seen: BTreeMap<String, u32>,
}

/// What a side did.
///
/// The game tells the movie the count and the origin of the chosen thing once for each model that it looks at, while it
/// puts them into their rows. Only the last ones stay, and nobody sees the others.
fn done() -> Vec<String> {
    const REPEATED: [&str; 2] = ["movie SetItemCount", "movie SetItemIsNew"];
    let repeated = |line: &String| REPEATED.iter().position(|name| line.starts_with(name));
    let mut done: Vec<String> = Vec::new();
    let mut last: [Option<String>; 2] = [None, None];
    for line in heard() {
        match repeated(&line) {
            Some(place) => last[place] = Some(line),
            None => {
                done.extend(last.iter_mut().filter_map(Option::take));
                done.push(line);
            }
        }
    }
    done.extend(last.into_iter().flatten());
    done
}

/// What the game's side did.
fn theirs_did() -> Vec<String> {
    // The game plays this text as if it was the name of a sound. Nobody hears that.
    let silent = format!("sound {}", text::of(text::CANNOT_LEAD_CARAVAN));
    done().into_iter().filter(|line| *line != silent).collect()
}

impl Pair {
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
        let mut their_log = theirs_did();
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
    Action { name: f4_core::name::Name::new(name), value, held, is_forbidden }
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
    let (mut ours, theirs) = (sorted(ours), sorted(&models_of(theirs.menu)));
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

#[test]
#[ignore = "needs the game's executable and files"]
fn building_shows_and_does_the_same() {
    const CONSTRUCTOR: usize = 0x1_40be_de90;
    with_forms(|loaded, game| {
        let root: Link<FormList> = loaded.named("WorkshopMenuRootFormList_DO");
        let icon = loaded.named::<Keyword>("WorkshopIconWire").id;
        let tag = |game: &f4_oracle::game::Game| game.create_form(Keyword::TAG).unwrap().address;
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
            set(place, 0, tag(game));
        }
        let raiders = tag(game);
        set(raiders, 0x14, 0xff00_0c00_u32);
        set(known::RAIDERS, 0, raiders);
        set(known::HAPPINESS, 0, game.create_form(f4_formats::plugin::Tag(*b"AVIF")).unwrap().address);
        for (place, form) in [(ROOT_LIST, root.id), (WIRE_ICON, icon)] {
            set(place, 0, loaded.address(form));
        }
        building::assert_settings(&SETTINGS);
        // The label that most recipes are for.
        let mut benches: HashMap<FormId, usize> = HashMap::new();
        for bench in loaded.forms.recipes.iter().filter_map(|recipe| recipe.data.workbench) {
            *benches.entry(bench.id).or_default() += 1;
        }
        let bench = *benches.iter().max_by_key(|(_, count)| **count).unwrap().0;
        let of_bench: Vec<_> =
            loaded.forms.recipes.iter().filter(|recipe| recipe.data.workbench == Some(Link::new(bench))).collect();
        let products: Vec<_> = of_bench.iter().filter_map(|recipe| Some(recipe.data.product?.id)).collect();
        let links: Vec<_> = of_bench.iter().map(|recipe| Link::new(recipe.id)).collect();
        let recipes = loaded.recipes();
        let address: *const f4_oracle::game::Game = &*game;
        let functions: Vec<StandIn> = [(0x1_4015_99b0, title_in_game as *const c_void), (0x1_401f_fdb0, nothing as _)]
            .into_iter()
            .chain(stand_ins::all())
            .collect();
        with_border(game, &functions, || {
            // SAFETY: nobody changes the game while this runs, as all stand-ins are there already.
            let game = unsafe { &*address };
            // What gives the menu the texts of its messages when the program starts.
            [0x1_42a8_e480, 0x1_42a8_e4b0, 0x1_42a8_e4e0].into_iter().for_each(|start| call!(start, (),));
            for perk in loaded.forms.perks.iter() {
                name_perk(loaded.address(perk.id), perk.id);
            }
            let _saves = Changed::new(SAVES_AT_END, true);
            let _menus = Changed::new(global::MENUS, memory(0x1000));
            let _effects = Changed::new(EFFECTS, effects());
            let mut seen = BTreeMap::new();
            for seed in crate::rounds(24) {
                set_seed(seed);
                let mut random = Random::new(seed);
                original::world().keywords.clear();
                original::world().values.clear();
                let labels = [Link::<Keyword>::new(bench)];
                let mut stored: Vec<_> =
                    (0..random.below(3) * 10).map(|_| (pick(&mut random, &products), 1 + random.below(3))).collect();
                stored.sort_unstable();
                stored.dedup_by_key(|(id, _)| *id);
                let workbench = crate::workshop::open_workbench(game, &labels, loaded);
                let is_outpost = random.below(2) == 0;
                if is_outpost {
                    original::world().keywords.insert((workbench, raiders));
                }
                set(SHARED_CONTAINER, 0, get::<u32>(CURRENT_WORKSHOP, 0));
                set(LAST_WORKSHOP, 0, 1_u32);
                set(ROW, 0, 0_u16);
                // The game would remember this from the menu before, so that a key could do nothing at first.
                set(KNOWS_LOOKED_AT, 0, 0_u32);
                set(IS_USED_UP, 0, false);
                set(REPEATED_AT, 0, [0.0_f32; 2]);
                let pieces = Arc::new(furnish(&mut random, &links, game));
                loaded.show();
                let middle = Vec3::new(random.below(30) as f32, -4.0, random.below(9) as f32 * 2.5);
                let view = View::new(None, false, &Default::default());
                let stored = Arc::new(stored);
                let mut scene = Scene { can_walk: true, is_blurred: true, works: true, ..Scene::default() };
                (0..12).for_each(|_| scene.change(&mut random));
                *lock(&STATE) =
                    Some(State::new(scene.clone(), Arc::clone(&pieces), Arc::clone(&stored), loaded, middle, view));
                scene.show(&pieces);

                let in_workbench = Stored::new((*stored).clone());
                let shelf = Shelf {
                    forms: &loaded.forms,
                    recipes: &recipes,
                    workbench: &labels,
                    stored: &in_workbench,
                    unsorted: None,
                    judge: &judge,
                    title: &|id| title(id),
                };
                let tree = Tree::new(&loaded.forms.get(root).unwrap().data, &shelf);
                call!(0x1_4021_22e0, (),);
                choose_first();
                let colors = choose_colors(&mut random);
                set_colors(&colors);
                *lock(&WORLD) = World { open: Vec::new(), uses_gamepad: random.below(2) == 0 };

                heard();
                let mut theirs = Theirs::made_by(CONSTRUCTOR, ROOT);
                theirs.come_on_top();
                let their_log = theirs_did();
                let constants = Constants {
                    pieces,
                    stored,
                    loaded,
                    wire_icon: icon,
                    wire_recipe: wire_recipe(&loaded.forms, icon, &labels).map(|recipe| Link::new(recipe.id)),
                    middle,
                    view,
                    colors,
                    is_outpost,
                };
                let engine = Engine::new(scene, tree, constants);
                let show = Message { menu: GameMenu::Workshop.name(), kind: MessageKind::Show, payload: Payload::None };
                let ours = Ours::open(building::kind(), Fit::Stretch, show, engine);
                assert_eq!(done(), their_log, "{seed}");
                let mut pair = Pair { theirs, ours, seen: std::mem::take(&mut seen) };
                pair.compare(&format!("{seed}: opening"));
                let mut player = Player { key: None, rows: random.below(6) };
                for number in 0..80 {
                    let step = player.next(pair.ours.engine.scene.has_glass, &mut random);
                    pair.step(&step, &mut random, &format!("{seed} {number}: {step:?}"));
                }
                seen = close(pair, random.below(2) == 0, seed);
            }
            let is_missing = |what: &&str| !seen.keys().any(|name| name.starts_with(what));
            let missing: Vec<_> = WANTED.iter().filter(|what| is_missing(what)).collect();
            // Some are too rare for the usual number of menus.
            let most_missing = if std::env::var_os("F4_ALL_MENUS").is_some() { 0 } else { 8 };
            assert!(missing.len() <= most_missing, "{missing:?} never happened: {seen:?}");
        });
    });
}

/// Closes both menus. Gives what they did.
fn close(pair: Pair, is_over: bool, seed: u32) -> BTreeMap<String, u32> {
    let Pair { theirs, ours, seen } = pair;
    heard();
    let data = if is_over { theirs.text("ClosingAllMenus") } else { 0 };
    theirs.receive(message::HIDE, MENU, data);
    theirs.close();
    let their_log = theirs_did();
    let their_scene = with_state(|state| state.scene.clone());
    let payload = if is_over { Payload::Text("ClosingAllMenus".into()) } else { Payload::None };
    let engine = ours.close_with(payload);
    assert_eq!(done(), their_log, "{seed}: closing");
    assert_eq!(engine.scene, their_scene, "{seed}: closing");
    seen
}

/// A workbench where the player builds, with labels for recipes.
fn open_workbench(game: &f4_oracle::game::Game, labels: &[Link<Keyword>], loaded: &Loaded) -> Address {
    let base = loaded.forms.misc_items.iter().next().unwrap().id;
    let workbench = original::make_thing(game, WORKBENCH, loaded.address(base));
    original::world().keywords.extend(labels.iter().map(|label| (workbench, loaded.address(label.id))));
    add_settlement(game, workbench);
    build_at(game, workbench);
    workbench
}
