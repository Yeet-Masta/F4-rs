//! What the menu for building asks the game, and what it lets it do. All of it ends at the [`Scene`].

use std::{
    collections::HashMap,
    ffi::{c_char, c_void},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU32, Ordering},
    },
};

use f4_forms::{FormId, Link, part::Recipe, transform::Transform as Preview};
use f4_gameplay::settlement::building::possible_count;
use f4_ui::{
    menus::{
        caravan::Purpose,
        workshop::{Axis, Deed, Life, Situation, Thing, Traits},
    },
    models::view::View,
};
use glam::{Vec2, Vec3};

use crate::{
    border::{
        Address, SCREEN, StandIn, call, get, instead::nothing, lock, memory, object_with, say, set, text_at, unsay,
    },
    loaded::Loaded,
    original,
    settlement::{JOBS, Piece, Scene, is_component, known, mix, preview, write_values},
};

/// Where the game has the row of the player, and the place for wires in the tree.
pub const ROW: usize = 0x1_458d_f5dc;
const WIRE_NODE: Address = 0x1_458e_08a0;
/// The flag of a form that is only there for a moment, and the type of references.
const IS_TEMPORARY: u32 = 0x4000;
const REFERENCE: u8 = 0x40;
const TYPE: usize = 0x1a;
const BASE: usize = 0xe0;
const EXTRA: usize = 0x100;
const ID: usize = 0x14;
/// Something that is held by so many others that it is never freed.
const MANY: u32 = 1 << 20;

/// What the stand-ins know.
pub struct State {
    pub scene: Scene,
    pub pieces: Arc<Vec<Piece>>,
    pub stored: Arc<Vec<(FormId, u32)>>,
    pub loaded: &'static Loaded,
    /// What models turn around.
    pub middle: Vec3,
    pub view: View,
    /// How little transparent each model is, by its address.
    pub opacity: HashMap<Address, f32>,
    /// What the game wants to have loaded.
    pub tasks: Vec<Address>,
    /// The forms that were added to lists.
    lists: HashMap<Address, Vec<u32>>,
}

pub static STATE: Mutex<Option<State>> = Mutex::new(None);

impl State {
    pub fn new(
        scene: Scene,
        pieces: Arc<Vec<Piece>>,
        stored: Arc<Vec<(FormId, u32)>>,
        loaded: &'static Loaded,
        middle: Vec3,
        view: View,
    ) -> Self {
        let (opacity, tasks, lists) = Default::default();
        Self { scene, pieces, stored, loaded, middle, view, opacity, tasks, lists }
    }
}

pub fn with_state<R>(action: impl FnOnce(&mut State) -> R) -> R {
    let mut state = lock(&STATE);
    let state = state.as_mut().expect("the settlement is there");
    state.scene.follow();
    action(state)
}

/// How often a recipe can be made, with what is stored of its thing. Nothing takes more than one has if it is free.
pub fn possible(scene: &Scene, recipe: &Recipe, stored: u32) -> u32 {
    let parts = recipe.ingredients.iter().map(|(form, count)| (*count, scene.owned(form.id)));
    possible_count(parts).filter(|count| *count != u32::MAX).unwrap_or(0) + stored
}

pub fn stored(stored: &[(FormId, u32)], form: FormId) -> u32 {
    stored.iter().find(|(id, _)| *id == form).map_or(0, |(_, count)| *count)
}

/// What is asked before somebody goes to another settlement.
pub fn say_request(purpose: Purpose, question: &str, [included, excluded]: [Option<Vec<u32>>; 2], truths: [bool; 5]) {
    say(format!("asks {purpose:?} {question:?} {included:x?} {excluded:x?} {truths:?}"));
}

fn id_of(form: Address) -> FormId {
    FormId(if form == 0 { 0 } else { get(form, ID) })
}

/// What is chosen in the game's tree.
fn chosen_node() -> Address {
    call!(0x1_401f_8cd0, (u32, *mut u32) -> Address, u32::from(get::<u16>(ROW, 0)), &mut 0)
}

fn perform(deed: Deed) {
    // The tree is not for wires.
    let node = chosen_node();
    let recipe = if node == 0 { 0 } else { get::<Address>(node, 0x28) };
    with_state(|state| {
        state.scene.perform(deed, (recipe != 0).then(|| id_of(recipe)));
        state.scene.show(&state.pieces);
    });
    say(format!("{deed:?}"));
}

/// Says something about a thing that stands in the settlement, or about one that is not there yet.
fn of<R>(address: Address, action: impl FnOnce(&Thing, Option<&Piece>) -> R) -> R {
    with_state(|state| match state.pieces.iter().position(|piece| piece.address == address) {
        Some(place) => action(&state.scene.thing(place, &state.pieces), Some(&state.pieces[place])),
        None => action(&preview(id_of(get(address, BASE))), None),
    })
}

/// The same for somebody who is asked about by their list of extra data.
fn of_extra<R>(extra: Address, action: impl FnOnce(&Piece) -> R) -> Option<R> {
    with_state(|state| state.pieces.iter().find(|piece| get::<Address>(piece.address, EXTRA) == extra).map(action))
}

/// A function that says whether a thing has all of these traits.
macro_rules! has {
    ($traits:expr) => {{
        extern "win64" fn has(thing: Address) -> usize {
            usize::from(thing != 0 && of(thing, |thing, _| thing.traits.contains($traits)))
        }
        has as *const c_void
    }};
}

/// A function that says whether something is true now.
macro_rules! is {
    ($truth:expr) => {{
        extern "win64" fn is() -> usize {
            usize::from(with_state(|state| state.scene.situation.contains($truth)))
        }
        is as *const c_void
    }};
}

/// A function that does something, whatever it gets.
macro_rules! does {
    ($deed:expr) => {{
        extern "win64" fn act() -> usize {
            perform($deed);
            0
        }
        act as *const c_void
    }};
}

/// A function that gives one of the numbers of the settlement.
macro_rules! rating {
    (|$ratings:ident| $number:expr) => {{
        extern "win64" fn number() -> i64 {
            let $ratings = with_state(|state| state.scene.ratings);
            i64::from($number)
        }
        number as *const c_void
    }};
}

extern "win64" fn move_held(_: Address, with_all: bool) {
    perform(Deed::Move { with_all });
}

extern "win64" fn hold_next(_: Address, is_wire: bool) {
    perform(Deed::HoldNext { is_wire });
}

extern "win64" fn place() -> bool {
    say("build");
    with_state(|state| {
        let works = state.scene.build();
        state.scene.show(&state.pieces);
        works
    })
}

extern "win64" fn repair() -> bool {
    say("ask to repair");
    with_state(|state| {
        let held = state.scene.held.map(|place| state.scene.thing(place, &state.pieces));
        held.is_some_and(|held| held.traits.contains(Traits::NEEDS_REPAIR))
    })
}

extern "win64" fn shift_sideways(_: Address, is_forward: bool, by: f32) {
    perform(Deed::Shift { axis: Axis::Sideways, is_forward, by });
}

extern "win64" fn shift_up(_: Address, is_forward: bool, by: f32) {
    perform(Deed::Shift { axis: Axis::Vertical, is_forward, by });
}

extern "win64" fn shift_away(_: Address, is_forward: bool, by: f32) {
    perform(Deed::Shift { axis: Axis::Away, is_forward, by });
}

extern "win64" fn turn(is_clockwise: bool, by: f32, is_press: bool) {
    perform(Deed::Turn { is_clockwise, by, is_press });
}

extern "win64" fn hold_still(is_still: bool) {
    perform(Deed::HoldStill(is_still));
}

extern "win64" fn keep_place(_: Address, keeps: bool) {
    perform(Deed::KeepPlace(keeps));
}

extern "win64" fn command(_: Address, begins: bool, _: bool) {
    perform(if begins { Deed::BeginCommand } else { Deed::EndCommand });
}

extern "win64" fn end(can_return: bool) {
    perform(Deed::End { can_return });
}

extern "win64" fn can_scrap(only_that: bool) -> bool {
    let truth = if only_that { Situation::CAN_ONLY_SCRAP } else { Situation::CAN_SCRAP };
    with_state(|state| state.scene.situation.contains(truth))
}

extern "win64" fn commanded() -> Address {
    with_state(|state| {
        let is_there = state.scene.situation.contains(Situation::IS_COMMANDING);
        if is_there { state.pieces[6].address } else { 0 }
    })
}

/// `ViewCasterBase::QActivatePickRef`
extern "win64" fn looked_at(_: Address, handle: *mut u32) -> *mut u32 {
    let looked_at = with_state(|state| state.scene.looked_at.map_or(0, |place| state.pieces[place].handle));
    // SAFETY: the game gives a place for the handle.
    unsafe { *handle = looked_at };
    handle
}

extern "win64" fn is_wire(thing: Address) -> bool {
    of(thing, |thing, _| thing.traits.contains(Traits::IS_WIRE))
}

extern "win64" fn gate_kind(thing: Address) -> u32 {
    of(thing, |thing, _| u32::from(thing.traits.contains(Traits::IS_GATE)))
}

extern "win64" fn is_off(thing: Address) -> bool {
    of(thing, |_, piece| piece.is_some_and(|piece| piece.is_off))
}

extern "win64" fn recipe_of(thing: Address) -> Address {
    let recipe = of(thing, |thing, _| thing.recipe);
    recipe.map_or(0, |recipe| with_state(|state| state.loaded.address(recipe.id)))
}

extern "win64" fn display_name(thing: Address) -> *const c_char {
    of(thing, |_, piece| piece.map_or(std::ptr::null(), |piece| piece.name.as_ptr()))
}

extern "win64" fn job(thing: Address) -> u8 {
    of(thing, |thing, _| JOBS.iter().position(|job| *job == thing.job).unwrap() as u8)
}

extern "win64" fn worker(extra: Address) -> Address {
    of_extra(extra, |piece| if piece.thing.traits.contains(Traits::HAS_WORKER) { piece.address } else { 0 })
        .unwrap_or(0)
}

/// `SplineUtils::GetEndPointsForSpline`
extern "win64" fn ends_of(thing: Address, first: *mut u32, kind: *mut u32, second: *mut u32, other_kind: *mut u32) {
    let found = with_state(|state| {
        let piece = state.pieces.iter().find(|piece| piece.address == thing).unwrap();
        piece.ends.map(|(ends, is_reversed)| (ends.map(|end| state.pieces[end].handle), is_reversed))
    });
    let (ends, kinds) = match found {
        // The first one is the input of what power goes to if the other one gives it.
        Some(([from, to], true)) => ([to, from], [1, 2]),
        Some((ends, false)) => (ends, [2, 1]),
        None => ([0; 2], [0; 2]),
    };
    // SAFETY: the game gives places for all four.
    unsafe {
        (*first, *kind) = (ends[0], kinds[0]);
        (*second, *other_kind) = (ends[1], kinds[1]);
    }
}

fn visit_wires(extra: Address, visitor: Address, visit: usize) {
    let wires = of_extra(extra, |piece| piece.wires.clone()).unwrap();
    for (wire, is_input) in wires {
        let handle = with_state(|state| state.pieces[wire].handle);
        call!(visit, (Address, *const u32, u32) -> u32, visitor, &handle, if is_input { 1 } else { 2 });
    }
}

extern "win64" fn visit_inputs(extra: Address, visitor: Address) {
    visit_wires(extra, visitor, 0x1_40bf_85b0);
}

extern "win64" fn visit_outputs(extra: Address, visitor: Address) {
    visit_wires(extra, visitor, 0x1_40bf_88f0);
}

extern "win64" fn is_free() -> bool {
    with_state(|state| state.scene.situation.contains(Situation::IS_FREE))
}

extern "win64" fn size() -> f32 {
    with_state(|state| state.scene.size)
}

/// `Workshop::GetBuildCount`
extern "win64" fn build_count(node: Address, of_these: *mut u32) -> u32 {
    with_state(|state| {
        if node == WIRE_NODE {
            return u32::from(state.scene.has_copper);
        }
        let [recipe, form] = [0x28, 0x38].map(|place| get::<Address>(node, place));
        let count = if form == 0 { 0 } else { stored(&state.stored, id_of(form)) };
        // SAFETY: the game gives a place for the number.
        unsafe { *of_these = count };
        if state.scene.situation.contains(Situation::IS_FREE) {
            return 999;
        }
        let recipe: Link<Recipe> = Link::new(id_of(recipe));
        possible(&state.scene, &state.loaded.forms.get(recipe).unwrap().data, count)
    })
}

extern "win64" fn stored_count(form: Address) -> u32 {
    with_state(|state| stored(&state.stored, id_of(form)))
}

/// `TESObjectREFR::GetInventoryObjectCount`
extern "win64" fn count_things(_: Address, form: Address) -> u32 {
    with_state(|state| if is_component(id_of(form), &state.loaded.forms) { 0 } else { state.scene.owned(id_of(form)) })
}

/// `TESObjectREFR::GetComponentItemCount`
extern "win64" fn count_components(_: Address, form: Address, _: bool) -> u32 {
    with_state(|state| state.scene.owned(id_of(form)))
}

extern "win64" fn gained(_: Address, form: Address, count: u32) -> u32 {
    gained_by_scrapping(id_of(form), count)
}

pub fn gained_by_scrapping(form: FormId, count: u32) -> u32 {
    count / 2 + mix(form.0, 5) % 3
}

extern "win64" fn is_tagged(_: Address, form: Address) -> bool {
    with_state(|state| state.scene.tagged.contains(&id_of(form)))
}

extern "win64" fn toggle_tag(_: Address, form: Address) {
    let form = id_of(form);
    with_state(|state| toggle(&mut state.scene, form));
}

/// Lets the player look for a form, or stop it.
pub fn toggle(scene: &mut Scene, form: FormId) {
    if !scene.tagged.remove(&form) {
        scene.tagged.insert(form);
    }
    say(format!("tag {form}"));
}

extern "win64" fn perk_ranks(_: Address, perk: Address) -> u8 {
    with_state(|state| {
        let is_leader = perk == get::<Address>(known::LEADER, 0);
        let ranks = if is_leader { state.scene.leader_ranks } else { ranks(id_of(perk)) };
        ranks as u8
    })
}

pub fn ranks(perk: FormId) -> u32 {
    mix(perk.0, 9) % 3
}

/// `UIUtils::PlayMenuSound` for a form.
extern "win64" fn play_form(sound: Address, _: bool) {
    say(format!("sound of {}", id_of(sound)));
}

/// `nsWS_Caravan::ShowMenu`
extern "win64" fn ask_for_settlement(
    _: *const u32,
    keyword: Address,
    question: *const *const c_char,
    highlighted: Address,
    included: Address,
    excluded: Address,
    only_with_people: bool,
    only_owned: bool,
    hides_heading: bool,
    only_for_raiders: bool,
    disables_reserved: bool,
) {
    assert_eq!(highlighted, 0);
    let purpose = if keyword == get::<Address>(known::ASSIGN_HOME, 0) { Purpose::Home } else { Purpose::Caravan };
    assert!(purpose == Purpose::Home || keyword == get::<Address>(known::ASSIGN_CARAVAN, 0));
    let lists = [included, excluded].map(|list| with_state(|state| (list != 0).then(|| state.lists[&list].clone())));
    let truths = [only_with_people, only_owned, !hides_heading, only_for_raiders, disables_reserved];
    // SAFETY: a `BSString` begins with its text.
    say_request(purpose, &text_at(unsafe { *question }), lists, truths);
}

/// `BGSListForm::AddScriptAddedForm`
extern "win64" fn add_to_list(list: Address, form: Address) {
    let form = id_of(form).0;
    with_state(|state| state.lists.entry(list).or_default().push(form));
}

/// `TESForm::SetTemporary`, which is the first thing that happens to a reference that the menu makes.
extern "win64" fn make_temporary(form: Address) {
    /// `SetObjectReference`, `Get3D`, and what gives the materials of the model.
    const SET_BASE: usize = 0x550 / 8;
    const MODEL: usize = 0x430 / 8;
    const MATERIALS: usize = 0x480 / 8;
    extern "win64" fn set_base(thing: Address, base: Address) {
        set(thing, BASE, base);
        write_values(thing, &preview(id_of(base)), [0.0; 2]);
    }
    extern "win64" fn model(_: Address) -> Address {
        static NODE: OnceLock<Address> = OnceLock::new();
        *NODE.get_or_init(make_node)
    }
    if get::<u8>(form, TYPE) == REFERENCE {
        let (flags, id, others): (u32, u32, u16) = (get(form, 0x10), get(form, ID), get(form, 0x18));
        original::prepare_thing(form, FormId(id), 0);
        original::world().forms.remove(&id);
        set(form, 0x18, others);
        set(form, 0x10, flags);
        let functions = [(SET_BASE, set_base as *const c_void), (MODEL, model as _), (MATERIALS, nothing as _)];
        original::change_functions(form, 0, &functions);
    }
    set(form, 0x10, get::<u32>(form, 0x10) | IS_TEMPORARY);
}

/// `TESDataHandler::GetNextID`, for forms that the menu makes.
extern "win64" fn next_number() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(0xff01_0000);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Makes a node of a scene without anything.
fn make_node() -> Address {
    let node = memory(0x200);
    call!(0x1_41b9_8920, (Address, u32) -> Address, node, 0);
    set(node, 8, MANY);
    node
}

/// Where the geometry of the menu has the node for its models.
pub const MODELS: usize = 0x28;

/// The constructor of `WorkshopMenuGeometry`, which another test is about.
extern "win64" fn make_geometry(geometry: Address) -> Address {
    set(geometry, 0, get::<Address>(object_with(&[]), 0));
    set(geometry, 0x18, MANY);
    set(geometry, 0x20, make_node());
    set(geometry, MODELS, make_node());
    geometry
}

extern "win64" fn has_glass() -> bool {
    with_state(|state| state.scene.has_glass)
}

/// `QueuedFile::QueueMe`
extern "win64" fn load(task: Address) {
    /// What holds on to the task here.
    const COUNT: usize = 0x30;
    set(task, COUNT, get::<u32>(task, COUNT) + 1);
    let form: Address = get(task, FORM_OF_TASK);
    let holder = holder_of_preview(form);
    with_state(|state| {
        state.tasks.push(task);
        if holder != 0 {
            let number = id_of(form);
            set(holder, 8, preview_of(number).map_or(0, |preview| previews()[preview].1));
        }
    });
}

/// Where a task for loading has the form, and how far it is.
const FORM_OF_TASK: usize = 0xd0;
const PROGRESS: usize = 0x34;

/// Ends tasks for loading whose models are there now.
pub fn finish_tasks() {
    const IS_DONE: u32 = 5;
    with_state(|state| {
        let State { tasks, scene, .. } = state;
        tasks.retain(|task| {
            let is_there = scene.models.contains(&id_of(get(*task, FORM_OF_TASK)));
            if is_there {
                set(*task, PROGRESS, IS_DONE);
            }
            !is_there
        });
    });
}

/// What of a form knows how menus show it, or nothing if this kind of forms has no such thing.
fn holder_of_preview(form: Address) -> Address {
    const PREVIEW: usize = 0x228;
    call!(get::<usize>(get(form, 0), PREVIEW), (Address) -> Address, form)
}

/// How forms can be shown, with the forms of the game for that.
fn previews() -> &'static [(Preview, Address)] {
    static PREVIEWS: OnceLock<Vec<(Preview, Address)>> = OnceLock::new();
    PREVIEWS.get_or_init(|| {
        let preview = |position: [f32; 3], rotation: [f32; 3], scale| {
            let preview = Preview { position: position.into(), rotation: rotation.into(), scale, ..Preview::default() };
            let form = memory(0x50);
            set(form, 0x20, position);
            set(form, 0x2c, rotation);
            set(form, 0x38, scale);
            (preview, form)
        };
        vec![
            preview([0.0, 40.0, 0.0], [0.0, 0.0, 0.0], 1.0),
            preview([3.0, 25.0, -7.5], [0.3, -0.2, 1.1], 0.35),
            preview([0.0, 90.0, 12.0], [-1.5, 0.0, 2.9], -2.0),
        ]
    })
}

fn preview_of(form: FormId) -> Option<usize> {
    (mix(form.0, 21) as usize % (previews().len() + 1)).checked_sub(1)
}

/// How the game shows a form.
pub fn shown_as(form: FormId, loaded: &Loaded) -> Option<Preview> {
    if holder_of_preview(loaded.address(form)) == 0 {
        return None;
    }
    preview_of(form).map(|preview| previews()[preview].0.clone())
}

/// `NiObjectNET::GetExtraData`: every model says around what it turns.
extern "win64" fn extra_data() -> Address {
    crate::border::instead::something()
}

/// `BSConnectPoint::Parents::FindMatch`
extern "win64" fn connection_point(_: Address, found: *mut Address) -> *mut Address {
    let point = memory(0x60);
    set(point, 0, MANY);
    set(point, 0x28, with_state(|state| state.middle).to_array());
    // SAFETY: the game gives a place for the pointer.
    unsafe { *found = point };
    found
}

/// `Interface3D::Renderer::GetWorldPointFromScreenPoint`, which another test compares.
extern "win64" fn point_in_world(_: Address, point: *mut Vec3, place: *const Vec2, distance: f32, _: bool) {
    let view = with_state(|state| state.view);
    // SAFETY: the game gives both places.
    unsafe { *point = view.behind_pixel(*place, SCREEN, distance) };
}

/// `nsWorkshopMenu::Fade3D`
extern "win64" fn fade(model: Address, opacity: f32) {
    with_state(|state| state.opacity.insert(model, opacity));
}

/// `BSInputEnableManager::AllocateNewLayer`
extern "win64" fn add_layer(_: Address, layer: *mut Address) {
    let new = memory(8);
    set(new, 4, 1_u32);
    // SAFETY: the game gives a place for the pointer.
    unsafe { *layer = new };
}

/// `BSInputEnableManager::EnableUserEvent`
extern "win64" fn allow(_: Address, _: u32, actions: u32, is_allowed: bool, sender: u32) {
    assert_eq!((actions, sender), (1, 2));
    with_state(|state| state.scene.can_walk = is_allowed);
}

/// `BSInputEnableLayer::DecRef`
extern "win64" fn remove_layer() -> u32 {
    with_state(|state| state.scene.can_walk = true);
    0
}

/// `ControlMap::PopInputContext`, which comes before the other one.
extern "win64" fn remove_keys() {
    say(format!("{:?}", Deed::UseWireKeys(false)));
}

/// `ControlMap::PushInputContext`
extern "win64" fn add_keys() {
    unsay();
    say(format!("{:?}", Deed::UseWireKeys(true)));
}

/// What can say that the player wants to scrap something.
pub fn callback() -> Address {
    extern "win64" fn scrap() {
        say("scrap");
    }
    object_with(&[(8, scrap as *const c_void)])
}

extern "win64" fn answer() -> bool {
    with_state(|state| state.scene.answer) == Some(true)
}

/// `ExamineConfirmMenu::SetConfirmCallback`
extern "win64" fn forget_question(_: Address) {
    set(QUESTION, 0, 0_usize);
}

/// Who wants to know what the player answers.
pub const QUESTION: usize = 0x1_45a6_7180;

/// Where the forms of the game are from.
pub mod origin {
    use super::*;
    use f4_forms::load_order::ADD_ONS;

    /// `TESDataHandler::GetCompiledFileForFormID`, which gives something with the name of the file.
    pub extern "win64" fn file_of(_: Address, form: u32) -> Address {
        const NAME: usize = 0x70;
        let file = memory(0x200);
        let name = with_state(|state| state.loaded.plugin_of(FormId(form)).1.to_owned());
        for (place, byte) in name.bytes().enumerate() {
            set(file, NAME + place, byte);
        }
        file
    }

    /// `BSGameDataSystemUtility::GetDLCMasterFile`
    pub extern "win64" fn add_on(place: u32) -> Address {
        let name = memory(0x40);
        for (at, byte) in ADD_ONS[place as usize].bytes().enumerate() {
            set(name, at, byte);
        }
        name
    }
}

/// All of them.
pub fn all() -> Vec<StandIn> {
    [for_things(), for_settlement(), for_deeds(), for_stage()].concat()
}

/// About the player, and the things that stand there.
fn for_things() -> Vec<StandIn> {
    vec![
        // The player, and what is in front of them.
        (0x1_401f_8830, nothing as _),
        (0x1_4024_98d0, nothing as _),
        (0x1_4024_e1f0, nothing as _),
        (0x1_409d_ddf0, looked_at as _),
        (0x1_40eb_5ce0, commanded as _),
        (0x1_40d8_a3b0, command as _),
        (0x1_40ea_cf30, does!(Deed::Command)),
        (0x1_40da_6600, perk_ranks as _),
        (0x1_40eb_06b0, nothing as _),
        (0x1_40ea_3ba0, nothing as _),
        // Things.
        (0x1_401e_ec50, has!(Traits::IS_TURRET)),
        (0x1_401e_ecf0, has!(Traits::IS_MANNEQUIN)),
        (0x1_401f_2e00, has!(Traits::IS_OF_SETTLEMENT)),
        (0x1_401f_2e80, has!(Traits::IS_ITEM)),
        (0x1_401f_2f60, has!(Traits::HAS_POWER)),
        (0x1_401f_4780, has!(Traits::HAS_RECIPE)),
        (0x1_401f_49d0, has!(Traits::CAN_SELECT)),
        // Whether it can be scrapped, and is in the area. That it is there is enough for the second one here.
        (0x1_401f_4a60, has!(Traits::CAN_SCRAP)),
        (0x1_401f_4960, yes as _),
        (0x1_401f_b180, has!(Traits::IS_BODY)),
        (0x1_401f_b730, has!(Traits::NEEDS_REPAIR)),
        (0x1_4020_1150, has!(Traits::USES_POWER)),
        (0x1_4020_11b0, has!(Traits::TAKES_WIRES)),
        (0x1_4040_bbf0, has!(Traits::IS_ASH_PILE)),
        (0x1_403f_4070, is_wire as _),
        (0x1_401f_c2e0, gate_kind as _),
        (0x1_401f_c360, is_off as _),
        (0x1_401f_5ba0, recipe_of as _),
        (0x1_4040_b760, display_name as _),
        (0x1_401e_e5a0, job as _),
        (0x1_4008_b090, worker as _),
        (0x1_4020_0a90, ends_of as _),
        (0x1_40bf_d180, visit_inputs as _),
        (0x1_40bf_d0b0, visit_outputs as _),
        (0x1_4047_f0e0, nothing as _),
        (0x1_4015_3f00, make_temporary as _),
        (0x1_4011_5740, next_number as _),
    ]
}

/// About the settlement, and what one can build there.
fn for_settlement() -> Vec<StandIn> {
    vec![
        (0x1_401e_e770, size as _),
        (0x1_401f_3c00, is_free as _),
        (0x1_401e_e7d0, rating!(|ratings| ratings.power)),
        (0x1_401e_e810, rating!(|ratings| ratings.food)),
        (0x1_401e_e850, rating!(|ratings| ratings.water)),
        (0x1_401e_e890, rating!(|ratings| ratings.beds)),
        (0x1_401e_e8d0, rating!(|ratings| ratings.safety)),
        (0x1_401e_e910, rating!(|ratings| ratings.people)),
        (0x1_401e_e950, rating!(|ratings| ratings.happiness)),
        (0x1_401e_e9d0, rating!(|ratings| ratings.trend)),
        (0x1_401e_eab0, rating!(|ratings| -i32::from(ratings.lacks_power))),
        (0x1_401e_eb10, rating!(|ratings| -i32::from(ratings.lacks_food))),
        (0x1_401e_eb70, rating!(|ratings| -i32::from(ratings.lacks_water))),
        (0x1_401e_ebd0, nothing as _),
        (0x1_401e_ec30, rating!(|ratings| -i32::from(ratings.lacks_beds))),
        (0x1_401f_5820, rating!(|ratings| ratings.is_hidden)),
        (0x1_401e_f270, yes as _),
        // What one can build.
        (0x1_4020_6c80, build_count as _),
        (0x1_401f_65f0, stored_count as _),
        (0x1_403f_b480, count_things as _),
        (0x1_4040_0370, count_components as _),
        (0x1_401f_54f0, gained as _),
        (0x1_4127_0710, is_tagged as _),
        (0x1_4127_04b0, toggle_tag as _),
        (0x1_4011_ae30, origin::file_of as _),
        (0x1_4292_baa0, nothing as _),
        (0x1_4292_bca0, origin::add_on as _),
    ]
}

/// What is true now, and what the player does.
fn for_deeds() -> Vec<StandIn> {
    vec![
        // What is true now.
        (0x1_4020_cc70, is!(Situation::CAN_PLACE)),
        (0x1_401f_4d50, is!(Situation::CAN_STORE)),
        (0x1_401f_4dd0, is!(Situation::CAN_SELECT)),
        (0x1_401f_3b70, is!(Situation::CAN_SELECT_ALL)),
        (0x1_4021_3170, can_scrap as _),
        // What the player does.
        (0x1_4020_b0a0, does!(Deed::ToggleBuilding)),
        (0x1_4020_b6e0, does!(Deed::PutBack)),
        (0x1_4020_b9e0, move_held as _),
        (0x1_4021_9cf0, does!(Deed::TakeAll)),
        (0x1_4020_71b0, hold_next as _),
        (0x1_4020_b3d0, does!(Deed::ResetOffset)),
        (0x1_401f_4e50, does!(Deed::Recenter)),
        (0x1_4020_7a20, does!(Deed::BeginWire)),
        (0x1_401f_53c0, does!(Deed::AskToStore)),
        (0x1_401f_5330, does!(Deed::AskToScrap)),
        (0x1_4021_39a0, repair as _),
        (0x1_4020_cda0, place as _),
        (0x1_4020_b290, shift_away as _),
        (0x1_4020_b310, shift_sideways as _),
        (0x1_4020_b370, shift_up as _),
        (0x1_4021_8210, turn as _),
        (0x1_401e_f200, hold_still as _),
        (0x1_4020_b410, keep_place as _),
        (0x1_401e_f1d0, does!(Deed::Leave)),
        (0x1_4020_a7b0, end as _),
        (0x1_40cf_1220, does!(Deed::Save)),
        (0x1_40c0_1480, ask_for_settlement as _),
        (0x1_404b_0ac0, add_to_list as _),
        (0x1_4024_1160, nothing as _),
        (0x1_4020_9520, nothing as _),
        (0x1_412b_e3f0, play_form as _),
        (0x1_41b2_8690, remove_keys as _),
        (0x1_41b2_85a0, add_keys as _),
        (0x1_41b2_0a70, add_layer as _),
        (0x1_41b2_1ea0, allow as _),
        (0x1_41b2_2460, remove_layer as _),
        (0x1_41b2_0890, nothing as _),
        (0x1_41b2_08e0, nothing as _),
        (0x1_40b1_4ed0, answer as _),
        (0x1_40b1_4ee0, forget_question as _),
    ]
}

/// The stage in front of the picture, and its models.
fn for_stage() -> Vec<StandIn> {
    vec![
        (0x1_40bf_7630, make_geometry as _),
        (0x1_4082_1a90, has_glass as _),
        (0x1_4081_d410, nothing as _),
        (0x1_4128_9f80, nothing as _),
        (0x1_4128_a280, nothing as _),
        (0x1_4128_a440, nothing as _),
        (0x1_4128_a6a0, nothing as _),
        (0x1_40ae_5ca0, crate::border::instead::something as _),
        (0x1_40ae_5bc0, does!(Deed::ShowStage(true))),
        (0x1_40ae_5c10, does!(Deed::ShowStage(false))),
        (0x1_40ae_5ad0, nothing as _),
        (0x1_40ae_6e60, point_in_world as _),
        (0x1_41b9_7a10, extra_data as _),
        (0x1_41d6_7a30, connection_point as _),
        (0x1_40bf_7cd0, fade as _),
        (0x1_41ca_7d50, load as _),
        // Nobody listens to what the workshop has to say.
        (0x1_401f_4070, nothing as _),
        (0x1_401f_40a0, nothing as _),
        (0x1_401f_40d0, nothing as _),
        (0x1_401f_4100, nothing as _),
        (0x1_401f_41f0, nothing as _),
        (0x1_401f_4220, nothing as _),
    ]
}

/// Stands for functions that say yes.
extern "win64" fn yes() -> usize {
    1
}

/// `Actor::IsDead`: whether those count too who cannot die, and are down.
pub extern "win64" fn is_dead(somebody: Address, only_for_good: bool) -> bool {
    of(somebody, |thing, _| thing.life == Life::Dead || !only_for_good && thing.life == Life::Down)
}
